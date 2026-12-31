//! Exports all tables for a backup and imports them again.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, params};

use crate::all_sources::same_series::{SeriesKeys, count_series};
use crate::all_sources::{BUILT_IN, series_id};
use crate::backup::{
    BookmarkRow, CategoryRow, ChapterMatchRow, CommentSeriesRow, ChapterOffsetRow, FavoritePageRow, GroupRuleRow, LibraryRow, LinkRow, ChapterMarkRow, MemberRow, PageMarkRow, RebuiltPagesRow, SeriesOptionsRow, SettingRow, BackupTables, IgnoredSeriesRow,
};
use crate::backup::parts::BackupCounts;
use crate::error::Result;
use crate::library::LibraryEntry;
use crate::library::organization::Bookmark;
use crate::series::custom_covers::CustomCover;
use crate::series::options::SeriesOptions;
use crate::sources::SourceLink;
use super::history::{JOIN_ORIGINAL_MEMBER, load_readings, parse_hidden_page, upsert_reading};
use super::library::optional_json;
use super::members::{MERGE_MARKS, can_merge, find_series_number, get_or_create_series, insert_member, merge_options, merge_series, random_id, upsert_member};
use super::organization::{FAVORITE_PAGE_JSON, add_favorite_page, add_page_mark, add_rebuilt_pages};
use super::{Store, from_json, now, to_json};

/// Joins the tracker, id and data of a series in the backup, which are those of its first tracker.
const JOIN_FIRST_MEMBER: &str = "JOIN (SELECT series, min(tracker) AS tracker, id, item FROM members WHERE NOT former GROUP BY series) m USING (series)";
/// The scope of a series' settings ends with its number. A backup has the tracker's id instead, because the number can differ elsewhere.
const SERIES_SCOPE_PREFIX: &str = "series:";

impl Store {
    /// Whether there is nothing to back up yet.
    pub fn is_empty(&self) -> Result<bool> {
        let has_rows = ["library", "marks", "readings", "links", "bookmarks", "favorite_pages", "categories"].map(|table| format!("EXISTS (SELECT 1 FROM {table})")).join(" OR ");
        Ok(self.db().query_row(&format!("SELECT NOT ({has_rows})"), [], |r| r.get(0))?)
    }
    /// All data for a backup.
    pub fn export_tables(&self) -> Result<BackupTables> {
        let db = self.open_snapshot()?;
        fn rows<T>(db: &Connection, sql: &str, read: impl Fn(&rusqlite::Row) -> rusqlite::Result<Result<T>>) -> Result<Vec<T>> {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([], |r| read(r))?.collect::<Result<Vec<_>, _>>()?;
            rows.into_iter().collect()
        }
        let column = |r: &rusqlite::Row, i: usize| r.get::<_, String>(i);
        let library = rows(
            &db,
            "SELECT l.tracker, entry, o.series IS NOT NULL, o.base FROM library l LEFT JOIN outbox o USING (tracker, series) ORDER BY l.tracker, l.series",
            |r| {
                let (tracker, entry, waits, base) = (column(r, 0)?, column(r, 1)?, r.get(2)?, r.get::<_, Option<String>>(3)?);
                let row = || Ok(LibraryRow { tracker, entry: from_json(&entry)?, is_pending: waits, base: base.as_deref().map(from_json).transpose()? });
                Ok(row())
            },
        )?;
        let links = rows(&db, &format!("SELECT m.tracker, m.id, link FROM links {JOIN_FIRST_MEMBER} ORDER BY 1, 2, priority"), |r| {
            let (tracker, series, link) = (column(r, 0)?, column(r, 1)?, column(r, 2)?);
            Ok(from_json(&link).map(|link| LinkRow { tracker, series, link }))
        })?;
        let choices = rows(&db, &format!("SELECT m.tracker, m.id, source, manga, chapter, picked, tracker_number, source_number, chosen_at FROM choices c {JOIN_FIRST_MEMBER} ORDER BY chosen_at, c.rowid"), |r| {
            Ok(Ok(ChapterMatchRow {
                tracker: r.get(0)?,
                series: r.get(1)?,
                source: r.get(2)?,
                manga: r.get(3)?,
                chapter: r.get(4)?,
                picked: r.get(5)?,
                tracker_number: r.get(6)?,
                source_number: r.get(7)?,
                chosen_at: r.get(8)?,
            }))
        })?;
        let marks = rows(&db, &format!("SELECT m.tracker, m.id, chapter, name, page, offset, pages, finished, unread, read_at FROM marks {JOIN_FIRST_MEMBER} ORDER BY 1, 2, chapter"), |r| {
            Ok(Ok(ChapterMarkRow {
                tracker: r.get(0)?, series: r.get(1)?, chapter: r.get(2)?, name: r.get(3)?, page: r.get(4)?, offset: r.get(5)?, pages: r.get(6)?,
                finished: r.get(7)?, unread: r.get(8)?, read_at: r.get(9)?,
            }))
        })?;
        let mut categories = rows(&db, "SELECT tracker, name, rule, options FROM categories ORDER BY tracker, position, name", |r| {
            let (tracker, name, rule, options) = (column(r, 0)?, column(r, 1)?, column(r, 2)?, column(r, 3)?);
            Ok(from_json(&rule).and_then(|rule| Ok(CategoryRow { tracker, name, series: vec![], rule, options: from_json(&options)? })))
        })?;
        for c in &mut categories {
            let mut q = db.prepare("SELECT series FROM category_series WHERE tracker = ?1 AND name = ?2 ORDER BY series")?;
            c.series = q.query_map([&c.tracker, &c.name], |r| r.get(0))?.collect::<Result<_, _>>()?;
        }
        let rules = format!("SELECT tracker, '', name, choice FROM group_rules WHERE series = 0 UNION ALL SELECT m.tracker, m.id, name, choice FROM group_rules r {JOIN_FIRST_MEMBER} ORDER BY 1, 2, 3");
        let group_rules = rows(&db, &rules, |r| {
            let (tracker, series, group, choice) = (column(r, 0)?, column(r, 1)?, column(r, 2)?, column(r, 3)?);
            Ok(from_json(&choice).map(|choice| GroupRuleRow { tracker, series, group, choice }))
        })?;
        let bookmarks = rows(&db, &format!("SELECT m.tracker, m.item, chapter, name, added_at FROM bookmarks {JOIN_FIRST_MEMBER} ORDER BY 1, m.id, chapter"), |r| {
            let (tracker, item, chapter, name, added_at) = (column(r, 0)?, column(r, 1)?, r.get(2)?, r.get(3)?, r.get(4)?);
            Ok(from_json(&item).map(|item| BookmarkRow { tracker, bookmark: Bookmark { item, chapter, name, added_at } }))
        })?;
        let favorite_pages = rows(&db, &format!("SELECT m.tracker, {FAVORITE_PAGE_JSON} FROM favorite_pages r {JOIN_ORIGINAL_MEMBER} ORDER BY r.added_at DESC, r.id"), |r| {
            let (tracker, page) = (column(r, 0)?, column(r, 1)?);
            Ok(from_json(&page).map(|page| FavoritePageRow { tracker, page }))
        })?;
        let covers = rows(&db, "SELECT m.tracker, m.id, c.cover, iif(m.tracker = c.tracker, original, json_extract(m.item, '$.cover')) FROM covers c JOIN members m ON m.series = c.series AND NOT m.former
             AND m.tracker = (SELECT tracker FROM members WHERE series = c.series AND NOT former ORDER BY tracker != c.tracker, tracker LIMIT 1) ORDER BY 1, 2", |r| {
            Ok(Ok(CustomCover { tracker: r.get(0)?, series: r.get(1)?, cover: r.get(2)?, original: r.get(3)? }))
        })?;
        let members = rows(&db, "SELECT series, tracker, item, former FROM members ORDER BY series, tracker, id", |r| {
            let (group, tracker, item, former) = (r.get::<_, i64>(0)?.to_string(), column(r, 1)?, column(r, 2)?, r.get(3)?);
            Ok(from_json(&item).map(|item| MemberRow { group, tracker, item, is_former: former }))
        })?;
        let series_options = rows(&db, &format!("SELECT m.tracker, m.id, options FROM series_options {JOIN_FIRST_MEMBER} ORDER BY 1, 2"), |r| {
            let (tracker, series, options) = (column(r, 0)?, column(r, 1)?, column(r, 2)?);
            Ok(from_json(&options).map(|options| SeriesOptionsRow { tracker, series, options }))
        })?;
        let counting = rows(&db, "SELECT tracker, series, first_chapter, ahead FROM counting ORDER BY 1, 2", |r| {
            Ok(Ok(ChapterOffsetRow { tracker: r.get(0)?, series: r.get(1)?, first_chapter: r.get(2)?, offset: r.get(3)? }))
        })?;
        let unwanted = rows(&db, "SELECT tracker, item, added_at FROM unwanted ORDER BY tracker, series", |r| {
            let (tracker, item, added_at) = (column(r, 0)?, column(r, 1)?, r.get(2)?);
            Ok(from_json(&item).map(|item| IgnoredSeriesRow { tracker, item, added_at }))
        })?;
        let settings_query = format!("SELECT m.tracker, m.id, key, value FROM (SELECT CAST(substr(scope, 8) AS INTEGER) AS series, key, value FROM settings WHERE substr(scope, 1, 7) = '{SERIES_SCOPE_PREFIX}') {JOIN_FIRST_MEMBER} ORDER BY 1, 2, 3");
        let own_settings = rows(&db, &settings_query, |r| Ok(Ok(SettingRow { tracker: r.get(0)?, series: r.get(1)?, key: r.get(2)?, value: r.get(3)? })))?;
        let hidden_pages = rows(&db, "SELECT bits, aspect, picture, piece FROM hidden_pages ORDER BY added_at DESC, bits", |r| parse_hidden_page(r).map(Ok))?;
        let comment_series = rows(&db, &format!("SELECT provider, m.tracker, m.id, c.item FROM comment_series c {JOIN_FIRST_MEMBER} ORDER BY 1, 2, 3"), |r| {
            let (provider, tracker, series, item) = (column(r, 0)?, column(r, 1)?, column(r, 2)?, column(r, 3)?);
            Ok(from_json(&item).map(|item| CommentSeriesRow { provider, tracker, series, item }))
        })?;
        let page_marks = rows(&db, &format!("SELECT m.tracker, m.id, chapter, pages, page, mark FROM page_marks {JOIN_FIRST_MEMBER} ORDER BY 1, 2, 3, 5, 6"), |r| {
            let (tracker, series, chapter, pages, page) = (column(r, 0)?, column(r, 1)?, column(r, 2)?, r.get(3)?, r.get(4)?);
            Ok(from_json(&column(r, 5)?).map(|mark| PageMarkRow { tracker, series, chapter, pages, page, mark }))
        })?;
        let rebuilt_pages = rows(&db, &format!("SELECT m.tracker, m.id, chapter, pages FROM rebuilt_pages {JOIN_FIRST_MEMBER} ORDER BY 1, 2, 3, images"), |r| {
            let (tracker, series, chapter) = (column(r, 0)?, column(r, 1)?, column(r, 2)?);
            Ok(from_json(&column(r, 3)?).map(|pages| RebuiltPagesRow { tracker, series, chapter, pages }))
        })?;
        let readings = load_readings(&db, "true", &[])?;
        Ok(BackupTables { members, library, links, chapter_matches: choices, chapter_marks: marks, readings, categories, group_rules, bookmarks, favorite_pages, page_marks, rebuilt_pages, covers, series_options, chapter_offsets: counting, ignored_series: unwanted, series_settings: own_settings, hidden_pages, comment_series, ..Default::default() })
    }
    /// Adds the rows of a backup to the database, all or none. Existing rows are only replaced by newer ones.
    pub fn import_tables(&self, t: &BackupTables, library_filter: impl Fn(&str) -> bool) -> Result<()> {
        self.write_transaction(|tx| import_tables(tx, t, library_filter))
    }
    /// What an import would add, and how many series it would skip. Runs the whole import and rolls it back.
    pub fn preview_import(&self, t: &BackupTables, library_filter: impl Fn(&str) -> bool) -> Result<(BackupCounts, u32)> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let before = count_contents(&tx)?;
        import_tables(&tx, t, library_filter)?;
        let after = count_contents(&tx)?;
        let stored: HashSet<(String, String)> = tx.prepare("SELECT tracker, series FROM library")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let restored_count = t.count_series(|r| stored.contains(&(r.tracker.clone(), r.entry.item.id.clone())));
        // An entry that stays out can be what two others are recognized by.
        let skipped_count = t.count_series(|_| true).saturating_sub(restored_count);
        tx.rollback()?;
        // Merging two series can lower a count.
        let additions = BackupCounts {
            series_count: after.series_count.saturating_sub(before.series_count),
            read_chapter_count: after.read_chapter_count.saturating_sub(before.read_chapter_count),
            source_link_count: after.source_link_count.saturating_sub(before.source_link_count),
            bookmark_count: after.bookmark_count.saturating_sub(before.bookmark_count),
            category_count: after.category_count.saturating_sub(before.category_count),
            row_count: after.row_count.saturating_sub(before.row_count),
            library_count: 0,
        };
        Ok((additions, skipped_count))
    }
}

fn count_contents(db: &Connection) -> Result<BackupCounts> {
    let count = |rows: &str| db.query_row(&format!("SELECT count(*) FROM {rows}"), [], |r| r.get::<_, u32>(0));
    Ok(BackupCounts {
        series_count: count_library(db)?.0,
        library_count: 0,
        read_chapter_count: count("marks WHERE finished")?,
        source_link_count: count("links")?,
        bookmark_count: count("bookmarks")?,
        category_count: count("(SELECT DISTINCT name FROM categories)")?,
        row_count: count("library")? + count("categories")?,
    })
}
/// The number of different series in the libraries of all trackers, and the number of these libraries.
pub(super) fn count_library(db: &Connection) -> Result<(u32, u32)> {
    let mut links: HashMap<i64, Vec<String>> = HashMap::new();
    for row in db.prepare("SELECT series, link FROM links")?.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))? {
        let (series, link) = row?;
        let link: SourceLink = from_json(&link)?;
        links.entry(series).or_default().push(series_id(link.backend, &link.source, &link.manga));
    }
    let mut libraries: BTreeMap<String, Vec<SeriesKeys>> = BTreeMap::new();
    let mut rows = db.prepare("SELECT l.tracker, l.entry, m.series FROM library l LEFT JOIN members m ON m.tracker = l.tracker AND m.id = l.series")?;
    for row in rows.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))? {
        let (tracker, entry, number) = row?;
        let links = number.and_then(|number| links.get(&number)).cloned().unwrap_or_default();
        let keys = SeriesKeys::new(&tracker, &from_json::<LibraryEntry>(&entry)?.item, links, number);
        libraries.entry(tracker).or_default().push(keys);
    }
    let library_count = libraries.len() as u32;
    Ok((count_series(libraries.into_values()), library_count))
}

fn import_tables(tx: &Connection, t: &BackupTables, library_filter: impl Fn(&str) -> bool) -> Result<()> {
    import_members(tx, &t.members)?;
    for r in t.library.iter().filter(|r| library_filter(&r.tracker)) {
        let id = &r.entry.item.id;
        let is_new = tx.prepare_cached("INSERT OR IGNORE INTO library VALUES (?1, ?2, ?3)")?.execute(params![r.tracker, id, to_json(&r.entry)?])? > 0;
        // Backups from before can have pending changes of the built-in library, which are never sent.
        if is_new && r.is_pending && r.tracker != BUILT_IN {
            let wanted = to_json(&r.entry.tracking)?;
            tx.prepare_cached("INSERT OR IGNORE INTO outbox VALUES (?1, ?2, ?3, ?4)")?.execute(params![r.tracker, id, optional_json(&r.base)?, wanted])?;
        }
    }
    // Preferred links come first, and existing links stay preferred to all of them.
    for r in t.links.iter().rev() {
        tx.prepare_cached(
            "INSERT OR IGNORE INTO links SELECT ?1, ?2, ?3, ?4, coalesce(min(priority), 1) - 1 FROM links WHERE series = ?1",
        )?
        .execute(params![get_or_create_series(tx, &r.tracker, &r.series)?, r.link.source, r.link.manga, to_json(&r.link)?])?;
    }
    for r in &t.chapter_matches {
        tx.prepare_cached(
            "INSERT OR IGNORE INTO choices VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?
        .execute(params![get_or_create_series(tx, &r.tracker, &r.series)?, r.source, r.manga, r.chapter, r.picked, r.tracker_number, r.source_number, r.chosen_at])?;
    }
    for r in &t.history {
        let (series, progress) = (insert_member(tx, &r.tracker, &r.item)?, &r.reading);
        merge_mark(tx, series, (&progress.chapter, &progress.name), (progress.page, progress.page_offset, progress.page_count), (progress.is_finished, false), progress.read_at)?;
        if progress.page_count > 0 {
            // The duration is in `times`.
            tx.prepare_cached(
                "INSERT INTO readings SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                     NOT ?9 AND EXISTS (SELECT 1 FROM readings WHERE series = ?2 AND chapter = ?4 AND ended_at > ?11), 0, 0, min(?10, ?11), ?11
                 WHERE NOT EXISTS (SELECT 1 FROM readings WHERE series = ?2 AND chapter = ?4 AND ?11 BETWEEN started_at AND ended_at)",
            )?
            .execute(params![random_id()?, series, r.tracker, progress.chapter, progress.name, progress.page, progress.page_offset, progress.page_count, progress.is_finished, r.first_read_at, progress.read_at])?;
        }
    }
    // Inserting in the order of the table takes half the time, here and for the readings.
    let mut marks = t.chapter_marks.iter().map(|r| Ok((get_or_create_series(tx, &r.tracker, &r.series)?, r))).collect::<Result<Vec<_>>>()?;
    marks.sort_by_key(|(series, _)| *series);
    for (series, r) in marks {
        merge_mark(tx, series, (&r.chapter, &r.name), (r.page, r.offset, r.pages), (r.finished, r.unread), r.read_at)?;
    }
    let mut readings: Vec<_> = t.readings.iter().collect();
    readings.sort_by_key(|r| r.id);
    readings.into_iter().try_for_each(|r| upsert_reading(tx, r))?;
    for r in t.categories.iter().filter(|r| !r.name.trim().is_empty()) {
        tx.prepare_cached(
            "INSERT OR IGNORE INTO categories SELECT ?1, ?2, coalesce(max(position), 0) + 1, ?3, ?4 FROM categories WHERE tracker = ?1",
        )?
        .execute([&r.tracker, &r.name, &to_json(&r.rule)?, &to_json(&r.options)?])?;
        for series in &r.series {
            tx.prepare_cached("INSERT OR IGNORE INTO category_series VALUES (?1, ?2, ?3)")?.execute([&r.tracker, &r.name, series])?;
        }
    }
    for r in &t.group_rules {
        let (tracker, series) = if r.series.is_empty() { (r.tracker.as_str(), 0) } else { ("", get_or_create_series(tx, &r.tracker, &r.series)?) };
        tx.prepare_cached("INSERT OR IGNORE INTO group_rules VALUES (?1, ?2, ?3, ?4)")?.execute(params![tracker, series, r.group, to_json(&r.choice)?])?;
    }
    for r in &t.bookmarks {
        let (series, b) = (insert_member(tx, &r.tracker, &r.bookmark.item)?, &r.bookmark);
        tx.prepare_cached("INSERT OR IGNORE INTO bookmarks VALUES (?1, ?2, ?3, ?4)")?.execute(params![series, b.chapter, b.name, b.added_at])?;
    }
    for FavoritePageRow { tracker, page } in &t.favorite_pages {
        insert_member(tx, tracker, &page.item)?;
        add_favorite_page(tx, tracker, page)?;
    }
    for r in &t.page_marks {
        add_page_mark(tx, r)?;
    }
    for r in &t.rebuilt_pages {
        add_rebuilt_pages(tx, &r.tracker, &r.series, &r.chapter, &r.pages)?;
    }
    for c in &t.covers {
        tx.prepare_cached("INSERT OR IGNORE INTO covers VALUES (?1, ?2, ?3, ?4)")?.execute(params![get_or_create_series(tx, &c.tracker, &c.series)?, c.cover, c.tracker, c.original])?;
    }
    for r in &t.unread {
        // Earlier progress is kept, for when the user stops the reread.
        tx.prepare_cached(
            "INSERT INTO marks VALUES (?1, ?2, '', 0, 0, 0, 0, 1, ?3) ON CONFLICT DO UPDATE SET unread = unread OR NOT (finished AND read_at > ?3),
             page = iif(read_at > ?3, page, 0), offset = iif(read_at > ?3, offset, 0), pages = iif(read_at > ?3, pages, 0), read_at = max(read_at, ?3)",
        )?
        .execute(params![get_or_create_series(tx, &r.tracker, &r.series)?, r.chapter, r.marked_at])?;
    }
    let add_chapter_offset = |r: &ChapterOffsetRow| -> Result<()> {
        tx.prepare_cached("INSERT OR IGNORE INTO counting VALUES (?1, ?2, ?3, ?4)")?.execute(params![r.tracker, r.series, r.first_chapter, r.offset])?;
        Ok(())
    };
    for r in &t.series_options {
        let (first_chapter, ahead) = (r.options.first_chapter, r.options.chapter_offset);
        if (first_chapter, ahead) != (0, 0) {
            add_chapter_offset(&ChapterOffsetRow { tracker: r.tracker.clone(), series: r.series.clone(), first_chapter, offset: ahead })?;
        }
        let options = SeriesOptions { first_chapter: 0, chapter_offset: 0, ..r.options.clone() };
        merge_options(tx, get_or_create_series(tx, &r.tracker, &r.series)?, options)?;
    }
    t.chapter_offsets.iter().try_for_each(add_chapter_offset)?;
    for r in &t.series_settings {
        let scope = format!("{SERIES_SCOPE_PREFIX}{}", get_or_create_series(tx, &r.tracker, &r.series)?);
        tx.prepare_cached("INSERT OR IGNORE INTO settings VALUES (?1, ?2, ?3, ?4)")?.execute(params![scope, r.key, r.value, now()])?;
    }
    for r in &t.ignored_series {
        tx.prepare_cached("INSERT OR IGNORE INTO unwanted VALUES (?1, ?2, ?3, ?4)")?.execute(params![r.tracker, r.item.id, to_json(&r.item)?, r.added_at])?;
    }
    for r in &t.comment_series {
        tx.prepare_cached("INSERT OR IGNORE INTO comment_series VALUES (?1, ?2, ?3)")?.execute(params![r.provider, get_or_create_series(tx, &r.tracker, &r.series)?, to_json(&r.item)?])?;
    }
    // Older backups only have the last reading of each chapter.
    let mut times_from_history: BTreeMap<(&str, &str, i64), (i64, u32)> = BTreeMap::new();
    for r in t.history.iter().filter(|r| t.times.is_empty() && r.reading.page_count > 0) {
        let sum = times_from_history.entry((&r.tracker, &r.item.id, r.reading.read_at / 3600)).or_default();
        *sum = (sum.0 + r.seconds, sum.1 + u32::from(r.reading.is_finished));
    }
    let times = t.times.iter().map(|r| ((r.tracker.as_str(), r.series.as_str(), r.hour), (r.seconds, r.chapters)));
    // The reading time that the database already has for each hour and that no other row of the same series has used up.
    let mut remaining: HashMap<(i64, i64), (i64, u32)> = HashMap::new();
    for ((tracker, series, hour), (seconds, chapters)) in times.chain(times_from_history) {
        let (series, start) = (get_or_create_series(tx, tracker, series)?, hour * 3600);
        let counted = match remaining.entry((series, hour)) {
            Entry::Occupied(counted) => counted.into_mut(),
            Entry::Vacant(entry) => {
                let sum = "SELECT coalesce(sum(seconds), 0), coalesce(sum(chapters), 0) FROM readings WHERE series = ?1 AND ended_at BETWEEN ?2 AND ?2 + 3599";
                entry.insert(tx.prepare_cached(sum)?.query_row([series, start], |r| Ok((r.get(0)?, r.get(1)?)))?)
            }
        };
        let (counted_seconds, counted_chapters) = (counted.0.min(seconds), counted.1.min(chapters));
        *counted = (counted.0 - counted_seconds, counted.1 - counted_chapters);
        let (seconds, chapters) = (seconds - counted_seconds, chapters - counted_chapters);
        if seconds > 0 || chapters > 0 {
            tx.prepare_cached("INSERT INTO readings VALUES (?1, ?2, ?3, NULL, '', 0, 0, 0, 0, 0, ?4, ?5, ?6, ?6)")?
                .execute(params![random_id()?, series, tracker, chapters, seconds, start])?;
        }
    }
    for (i, h) in t.hidden_pages.iter().enumerate() {
        let at = now() - i as i64;
        tx.prepare_cached("INSERT OR IGNORE INTO hidden_pages (bits, aspect, picture, added_at, piece) VALUES (?1, ?2, ?3, ?4, ?5)")?.execute(params![h.hash.bits, h.hash.aspect_ratio, h.thumbnail, at, h.pattern])?;
    }
    Ok(())
}

fn merge_mark(db: &Connection, series: i64, (chapter, name): (&str, &str), (page, offset, pages): (u32, f64, u32), (finished, unread): (bool, bool), at: i64) -> Result<()> {
    db.prepare_cached(&format!("INSERT INTO marks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) {MERGE_MARKS}"))?
        .execute(params![series, chapter, name, page, offset, pages, finished, unread, at])?;
    Ok(())
}

/// Links the series that are linked in the backup, unless a tracker would get two of the same series. Series keep their numbers from the
/// backup, so that two devices with the same backup use the same ones.
fn import_members(db: &Connection, rows: &[MemberRow]) -> Result<()> {
    let mut groups: BTreeMap<&str, Vec<&MemberRow>> = BTreeMap::new();
    rows.iter().for_each(|m| groups.entry(&m.group).or_default().push(m));
    let mut used_numbers: HashSet<i64> = db.prepare("SELECT series FROM members")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    for (group, members) in groups {
        let stored_numbers = members.iter().map(|m| find_series_number(db, &m.tracker, &m.item.id)).collect::<Result<Vec<_>>>()?;
        let mut series = match stored_numbers.iter().flatten().next() {
            Some(series) => *series,
            None => match group.parse().ok().filter(|n| *n > 0) {
                Some(n) if used_numbers.insert(n) => n,
                _ => random_id()?,
            },
        };
        for (m, stored_number) in members.iter().zip(stored_numbers) {
            // Merging may have changed the number.
            let stored_number = stored_number.and(find_series_number(db, &m.tracker, &m.item.id)?);
            match stored_number {
                Some(number) if number != series && can_merge(db, series, number)? => series = merge_series(db, series, number)?,
                Some(_) => {}
                None => {
                    let added = db.prepare_cached("INSERT OR IGNORE INTO members VALUES (?1, ?2, ?3, ?4, ?5)")?.execute(params![m.tracker, m.item.id, series, to_json(&m.item)?, m.is_former])?;
                    // The tracker already has a series with this number, so this one gets a number of its own.
                    if added == 0 {
                        upsert_member(db, &m.tracker, &m.item)?;
                    }
                }
            }
        }
    }
    Ok(())
}
