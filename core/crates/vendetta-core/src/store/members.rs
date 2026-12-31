//! Which series on different trackers are the same. Everything that the user stores about a series belongs to our own series number, so that
//! it is kept when they link two series, change trackers, or a tracker changes an id. See docs/STORAGE.md.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result};
use crate::library::Tracking;
use crate::model::SeriesItem;
use crate::series::options::SeriesOptions;
use crate::sources::SourceLink;
use crate::trackers::linked_trackers::TrackerSeries;
use super::downloads::{MovedDownload, move_downloads};
use super::library::{load_entry, save_edit, save_entry};
use super::sources::add_source_link;
use super::{Store, from_json, or_update, to_json};

/// SQL for the number of the series with the tracker `?1` and the id `?2`. NULL if nothing is stored about the series.
macro_rules! series { () => { "(SELECT series FROM members WHERE tracker = ?1 AND id = ?2)" } }
pub(super) use series;

/// The tables with one set of rows for each series, and their columns besides the series number.
const SERIES_TABLES: [(&str, &str); 10] = [
    ("marks", "chapter, name, page, offset, pages, finished, unread, read_at"),
    ("bookmarks", "chapter, name, added_at"),
    ("page_marks", "chapter, page, pages, mark"),
    ("rebuilt_pages", "chapter, images, pages"),
    ("covers", "cover, tracker, original"),
    ("series_options", "options"),
    ("links", "source, manga, link, priority"),
    ("choices", "source, manga, chapter, picked, tracker_number, source_number, chosen_at"),
    ("group_rules", "tracker, name, choice"),
    ("comment_series", "provider, item"),
];

/// The tables whose rows also have the tracker that they came from. When series are unlinked, the rows stay with their tracker.
const TRACKER_TABLES: [&str; 3] = ["readings", "favorite_pages", "members"];

/// Merges two rows about the same chapter. The page comes from the newer one, and a finished chapter stays finished unless the newer row
/// marks it as unread. Rows that add nothing are skipped, because writing them again takes long in a large backup.
pub(super) const MERGE_MARKS: &str = "ON CONFLICT (series, chapter) DO UPDATE SET
    name = iif(excluded.read_at > read_at AND excluded.name != '', excluded.name, name),
    page = iif(excluded.read_at > read_at AND (excluded.pages > 0 OR excluded.unread), excluded.page, page),
    offset = iif(excluded.read_at > read_at AND (excluded.pages > 0 OR excluded.unread), excluded.offset, offset),
    pages = iif(excluded.read_at > read_at AND (excluded.pages > 0 OR excluded.unread), excluded.pages, pages),
    finished = iif(iif(excluded.read_at > read_at, excluded.unread, unread), iif(excluded.read_at > read_at, excluded.finished, finished), max(finished, excluded.finished)),
    unread = iif(excluded.read_at > read_at, excluded.unread, unread),
    read_at = max(read_at, excluded.read_at)
    WHERE excluded.read_at > read_at OR excluded.finished > finished";

pub(super) fn find_series_number(db: &Connection, tracker: &str, id: &str) -> Result<Option<i64>> {
    Ok(db.prepare_cached("SELECT series FROM members WHERE tracker = ?1 AND id = ?2")?.query_row([tracker, id], |r| r.get(0)).optional()?)
}
/// A positive random number, as the id of a series, a reading or an action.
pub(super) fn random_id() -> Result<i64> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(CoreError::internal)?;
    Ok(i64::from_le_bytes(bytes) & i64::MAX)
}
/// The number of a series, which gets one if it has none yet.
pub(super) fn get_or_create_series(db: &Connection, tracker: &str, id: &str) -> Result<i64> {
    upsert_member(db, tracker, &SeriesItem { id: id.to_owned(), ..Default::default() })
}
/// The same, and stores the tracker's data of the series.
pub(super) fn upsert_member(db: &Connection, tracker: &str, item: &SeriesItem) -> Result<i64> {
    let series = match find_series_number(db, tracker, &item.id)? {
        Some(series) if item.title.is_empty() => return Ok(series),
        Some(series) => series,
        None => random_id()?,
    };
    db.prepare_cached("INSERT INTO members (tracker, id, series, item) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET item = ?4 WHERE item != ?4")?
        .execute(params![tracker, item.id, series, to_json(item)?])?;
    Ok(series)
}
/// The same, but only stores the data if there is none yet.
pub(super) fn insert_member(db: &Connection, tracker: &str, item: &SeriesItem) -> Result<i64> {
    let is_described = "SELECT EXISTS (SELECT 1 FROM members WHERE tracker = ?1 AND id = ?2 AND json_extract(item, '$.title') != '')";
    if db.prepare_cached(is_described)?.query_row([tracker, &item.id], |r| r.get(0))? { get_or_create_series(db, tracker, &item.id) } else { upsert_member(db, tracker, item) }
}

/// The id of a series on a tracker.
pub(super) fn member_id(db: &Connection, series: i64, tracker: &str) -> Result<Option<String>> {
    Ok(db.query_row("SELECT id FROM members WHERE series = ?1 AND tracker = ?2 AND NOT former", params![series, tracker], |r| r.get(0)).optional()?)
}
/// Whether two series can be merged. They can't if a tracker has both.
pub(super) fn can_merge(db: &Connection, a: i64, b: i64) -> Result<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM members a JOIN members b USING (tracker) WHERE a.series = ?1 AND b.series = ?2 AND NOT a.former AND NOT b.former)";
    Ok(!db.query_row(sql, [a, b], |r| r.get::<_, bool>(0))?)
}
/// Merges two series under the smaller number, so that every device chooses the same one. Where only one value is possible, such as for
/// the cover, that of `first` is kept, and its sources are preferred.
pub(super) fn merge_series(db: &Connection, first: i64, second: i64) -> Result<i64> {
    if first == second {
        return Ok(first);
    }
    db.execute(
        "UPDATE links SET priority = priority - 1 + (SELECT coalesce(min(priority), 1) FROM links WHERE series = ?1) - (SELECT max(priority) FROM links WHERE series = ?2)
         WHERE series = ?2",
        [first, second],
    )?;
    // Everything else in the options has one value, but both notes were written by the user.
    db.execute(
        "UPDATE series_options SET options = json_set(series_options.options, '$.note', (series_options.options ->> '$.note') || char(10) || (o.options ->> '$.note'))
         FROM (SELECT options FROM series_options WHERE series = ?2) o
         WHERE series = ?1 AND series_options.options ->> '$.note' != '' AND o.options ->> '$.note' != '' AND instr(series_options.options ->> '$.note', o.options ->> '$.note') = 0",
        [first, second],
    )?;
    for (table, columns) in SERIES_TABLES {
        let merge = match table {
            "marks" => MERGE_MARKS,
            "series_options" => {
                let other: Option<String> = db.query_row("DELETE FROM series_options WHERE series = ?1 RETURNING options", [second], |r| r.get(0)).optional()?;
                other.map_or(Ok(()), |other| merge_options(db, first, from_json(&other)?))?;
                continue;
            }
            _ => "ON CONFLICT DO NOTHING",
        };
        db.execute(&format!("INSERT INTO {table} (series, {columns}) SELECT ?1, {columns} FROM {table} WHERE series = ?2 {merge}"), [first, second])?;
        db.execute(&format!("DELETE FROM {table} WHERE series = ?1"), [second])?;
    }
    db.execute("INSERT OR IGNORE INTO settings SELECT 'series:' || ?1, key, value, changed_at FROM settings WHERE scope = 'series:' || ?2", [first, second])?;
    db.execute("DELETE FROM settings WHERE scope = 'series:' || ?1", [second])?;
    for table in TRACKER_TABLES {
        db.execute(&format!("UPDATE {table} SET series = ?1 WHERE series = ?2"), [first, second])?;
    }
    update_change_log_series(db, second, first)?;
    if first < second {
        return Ok(first);
    }
    for table in SERIES_TABLES.iter().map(|(table, _)| *table).chain(TRACKER_TABLES) {
        db.execute(&format!("UPDATE {table} SET series = ?1 WHERE series = ?2"), [second, first])?;
    }
    db.execute("UPDATE settings SET scope = 'series:' || ?1 WHERE scope = 'series:' || ?2", [second, first])?;
    update_change_log_series(db, first, second)?;
    Ok(second)
}
/// Adds options to those of a series, whose own count more.
pub(super) fn merge_options(db: &Connection, series: i64, added: SeriesOptions) -> Result<()> {
    let own: Option<String> = db.query_row("SELECT options FROM series_options WHERE series = ?1", [series], |r| r.get(0)).optional()?;
    let options = own.map(|own| from_json::<SeriesOptions>(&own)).transpose()?.unwrap_or_default().merged_with(added);
    db.execute("INSERT INTO series_options VALUES (?1, ?2) ON CONFLICT (series) DO UPDATE SET options = excluded.options", params![series, to_json(&options)?])?;
    Ok(())
}
/// Changes the series number in the change log. Otherwise, undoing a change would restore rows of a series that no longer exists.
fn update_change_log_series(db: &Connection, old: i64, new: i64) -> Result<()> {
    db.execute(
        "UPDATE changes SET before = json_set(before, '$.series', ?2), after = json_set(after, '$.series', ?2),
             key = CASE place WHEN 'favorite_pages' THEN key WHEN 'group_rules' THEN json_set(key, '$[1]', ?2) ELSE json_set(key, '$[0]', ?2) END
         WHERE place IN ('marks', 'bookmarks', 'favorite_pages', 'links', 'group_rules', 'series_options') AND json_extract(coalesce(before, after), '$.series') = ?1",
        [old, new],
    )?;
    Ok(())
}
/// Makes the series of one tracker a separate one again. Its readings on that tracker move with it, and everything else is copied.
pub(super) fn split_series(db: &Connection, series: i64, tracker: &str) -> Result<()> {
    let has_others: bool = db.query_row("SELECT EXISTS (SELECT 1 FROM members WHERE series = ?1 AND tracker != ?2 AND NOT former)", params![series, tracker], |r| r.get(0))?;
    if !has_others || member_id(db, series, tracker)?.is_none() {
        return Ok(());
    }
    separate_series(db, series, tracker).map(drop)
}
/// Returns the number of the new series.
fn separate_series(db: &Connection, series: i64, tracker: &str) -> Result<i64> {
    let new_series = random_id()?;
    for (table, columns) in SERIES_TABLES {
        db.execute(&format!("INSERT INTO {table} (series, {columns}) SELECT ?1, {columns} FROM {table} WHERE series = ?2"), [new_series, series])?;
    }
    db.execute("INSERT INTO settings SELECT 'series:' || ?1, key, value, changed_at FROM settings WHERE scope = 'series:' || ?2", [new_series, series])?;
    for table in TRACKER_TABLES {
        db.execute(&format!("UPDATE {table} SET series = ?1 WHERE series = ?2 AND tracker = ?3"), params![new_series, series, tracker])?;
    }
    db.execute(
        "UPDATE changes SET before = json_set(before, '$.series', ?1), after = json_set(after, '$.series', ?1)
         WHERE place = 'favorite_pages' AND json_extract(coalesce(before, after), '$.series') = ?2 AND json_extract(coalesce(before, after), '$.tracker') = ?3",
        params![new_series, series, tracker],
    )?;
    Ok(new_series)
}

/// Whether the user stored anything about a series besides having it in the library. Links to other trackers don't count, because the app
/// also creates them by itself, and the series is still there on the other tracker.
pub(super) fn has_user_data(db: &Connection, tracker: &str, id: &str) -> Result<bool> {
    let by_id = ["counting", "category_series", "downloads"].map(|table| format!("EXISTS (SELECT 1 FROM {table} WHERE tracker = ?1 AND series = ?2)"));
    let series = find_series_number(db, tracker, id)?;
    let options: Option<String> = db.query_row("SELECT options FROM series_options WHERE series = ?1", [series], |r| r.get(0)).optional()?;
    let options: SeriesOptions = options.as_deref().map(from_json).transpose()?.unwrap_or_default();
    // The app stores these by itself, too.
    let by_user = SeriesOptions { imported_progress: None, ambiguous_trackers: vec![], excluded_trackers: vec![], ..options };
    if by_user != SeriesOptions::default() {
        return Ok(true);
    }
    let tables = SERIES_TABLES.iter().map(|(table, _)| *table).filter(|table| *table != "series_options").chain(["readings", "favorite_pages"]);
    let by_number = tables.map(|table| format!("EXISTS (SELECT 1 FROM {table} WHERE series = ?3)"));
    let has_settings = "EXISTS (SELECT 1 FROM settings WHERE scope = 'series:' || ?3)".to_owned();
    let conditions = by_id.into_iter().chain(by_number).chain([has_settings]).collect::<Vec<_>>();
    Ok(db.query_row(&format!("SELECT {}", conditions.join(" OR ")), params![tracker, id, series], |r| r.get(0))?)
}
pub(super) fn is_linked(db: &Connection, tracker: &str, id: &str) -> Result<bool> {
    let sql = concat!("SELECT EXISTS (SELECT 1 FROM members WHERE series = ", series!(), " AND tracker != ?1 AND NOT former)");
    Ok(db.query_row(sql, [tracker, id], |r| r.get(0))?)
}
/// Moves everything that is stored about a series to the new id that the tracker gave it. If the new series is linked to another series of
/// a tracker that the old one is linked to as well, both links stay, and the data is copied. Returns the downloads whose files have to be moved.
pub(super) fn replace_member_id(db: &Connection, tracker: &str, old: &str, new: &SeriesItem) -> Result<Vec<MovedDownload>> {
    if let Some(mut series) = find_series_number(db, tracker, old)? {
        db.execute("UPDATE members SET former = 1 WHERE tracker = ?1 AND id = ?2", [tracker, old])?;
        let new_series = upsert_member(db, tracker, new)?;
        if series != new_series && !can_merge(db, series, new_series)? {
            series = separate_series(db, series, tracker)?;
        }
        merge_series(db, series, new_series)?;
    }
    move_rows(db, tracker, old, &new.id)
}
/// Moves what is kept by a tracker's id instead of our number. Where only one value is possible, that of `new` stays.
fn move_rows(db: &Connection, tracker: &str, old: &str, new: &str) -> Result<Vec<MovedDownload>> {
    if old == new {
        return Ok(vec![]);
    }
    for table in ["category_series", "source_chapters", "released_volumes", "mature", "unwanted", "visits", "counting"] {
        db.execute(&format!("UPDATE OR IGNORE {table} SET series = ?3 WHERE tracker = ?1 AND series = ?2"), [tracker, old, new])?;
        db.execute(&format!("DELETE FROM {table} WHERE tracker = ?1 AND series = ?2"), [tracker, old])?;
    }
    db.execute("UPDATE OR IGNORE release_lists SET manga = ?3 WHERE place = 'tracker' AND source = ?1 AND manga = ?2", [tracker, old, new])?;
    let old_list = "FROM release_lists WHERE place = 'tracker' AND source = ?1 AND manga = ?2";
    db.execute(&format!("DELETE FROM releases WHERE list IN (SELECT id {old_list})"), [tracker, old])?;
    db.execute(&format!("DELETE {old_list}"), [tracker, old])?;
    move_downloads(db, tracker, old, new)
}

/// What joining series changes. It was calculated from `members` and the tracking in `entries`, so it must not be applied if these changed.
pub struct JoinPlan {
    /// The series on all trackers. The data of the earlier ones is preferred.
    pub members: Vec<TrackerSeries>,
    pub entries: Vec<JoinedEntry>,
    /// The links of series from sources that have none yet, with the id of the series.
    pub links: Vec<(String, SourceLink)>,
}
/// The library entry of a joined series.
pub struct JoinedEntry {
    pub tracker: String,
    pub item: SeriesItem,
    pub previous: Tracking,
    pub updated: Tracking,
}

impl Store {
    /// The same series on other trackers.
    pub fn linked_series(&self, tracker: &str, series: &str) -> Result<Vec<TrackerSeries>> {
        let db = self.db();
        let mut q = db.prepare_cached(concat!("SELECT tracker, item FROM members WHERE series = ", series!(), " AND tracker != ?1 AND NOT former ORDER BY tracker"))?;
        let rows = q.query_map([tracker, series], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(tracker, item)| Ok(TrackerSeries { tracker, item: from_json(&item)? }))).collect()
    }
    /// All series that are on several trackers, with their series numbers.
    pub fn all_linked_series(&self) -> Result<Vec<(i64, TrackerSeries)>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT series, tracker, item FROM members WHERE NOT former
             AND series IN (SELECT series FROM members WHERE NOT former GROUP BY series HAVING count(*) > 1) ORDER BY series, tracker",
        )?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(series, tracker, item)| Ok((series, TrackerSeries { tracker, item: from_json(&item)? })))).collect()
    }
    /// The same with only the tracker and the id of each series, which is much faster.
    pub fn all_linked_ids(&self) -> Result<Vec<(i64, String, String)>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT series, tracker, id FROM members WHERE NOT former
             AND series IN (SELECT series FROM members WHERE NOT former GROUP BY series HAVING count(*) > 1) ORDER BY series, tracker",
        )?;
        Ok(q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?)
    }
    /// The series numbers by tracker and id.
    pub fn series_numbers(&self) -> Result<HashMap<(String, String), i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT tracker, id, series FROM members")?;
        Ok(q.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?.collect::<Result<_, _>>()?)
    }
    /// The same for one tracker, by id.
    pub fn series_numbers_of(&self, tracker: &str) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, series FROM members WHERE tracker = ?1")?;
        Ok(q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }
    /// The tracker's data of a series, or nothing if none is stored.
    pub fn stored_item(&self, tracker: &str, id: &str) -> Result<Option<SeriesItem>> {
        let json: Option<String> = self.db().query_row("SELECT item FROM members WHERE tracker = ?1 AND id = ?2", [tracker, id], |r| r.get(0)).optional()?;
        Ok(json.map(|item| from_json::<SeriesItem>(&item)).transpose()?.filter(|item| !item.title.is_empty()))
    }
    /// Replaces the data that history and statistics show, which they have even for a series that isn't in the library.
    pub fn store_item(&self, tracker: &str, item: &SeriesItem) -> Result<()> {
        self.write_transaction(|tx| upsert_member(tx, tracker, item).map(drop))
    }
    /// Links a series to the same one on another tracker. Both keep their other links, unless a tracker would be there twice: then the first
    /// series keeps its links, and the second one loses them.
    pub fn link_series(&self, first: (&str, &SeriesItem), second: (&str, &SeriesItem)) -> Result<()> {
        self.write_transaction(|tx| {
            let is_alone = |series: i64| tx.query_row("SELECT count(*) = 1 FROM members WHERE series = ?1 AND NOT former", [series], |r| r.get::<_, bool>(0));
            let (mut a, mut b) = (upsert_member(tx, first.0, first.1)?, upsert_member(tx, second.0, second.1)?);
            if a == b || can_merge(tx, a, b)? {
                return merge_series(tx, a, b).map(drop);
            }
            // The first series joins the group of the second one if it is alone, and a tracker must not be there twice.
            let joins_second = is_alone(a)? && !is_alone(b)?;
            if joins_second {
                split_series(tx, b, first.0)?;
            } else {
                split_series(tx, b, second.0)?;
                split_series(tx, a, second.0)?;
            }
            let numbers = || Ok::<_, CoreError>((get_or_create_series(tx, first.0, &first.1.id)?, get_or_create_series(tx, second.0, &second.1.id)?));
            (a, b) = numbers()?;
            // An ID that its tracker replaced doesn't count as being there, so it can still be with another entry that is in the way.
            let tracker = if joins_second { first.0 } else { second.0 };
            for is_first in [!joins_second, joins_second] {
                let series = if is_first { a } else { b };
                let has_entry = || tx.query_row("SELECT EXISTS (SELECT 1 FROM members WHERE series = ?1 AND tracker = ?2)", params![series, tracker], |r| r.get::<_, bool>(0));
                if !can_merge(tx, a, b)? && has_entry()? {
                    separate_series(tx, series, tracker)?;
                    (a, b) = numbers()?;
                }
            }
            merge_series(tx, a, b).map(drop)
        })
    }
    /// Makes one series of several, completely or not at all. The first series of the built-in library stays there, and the ids of the others
    /// become former ids of it. Returns the downloads whose files have to be moved, or nothing if a series changed since the plan was made.
    pub fn join_series(&self, plan: &JoinPlan) -> Result<Option<Vec<MovedDownload>>> {
        self.write_transaction(|tx| {
            let planned: HashSet<_> = plan.members.iter().map(|m| (m.tracker.clone(), m.item.id.clone())).collect();
            for m in &plan.members {
                let mut linked = tx.prepare_cached(concat!("SELECT tracker, id FROM members WHERE NOT former AND series = ", series!()))?;
                let linked = linked.query_map([&m.tracker, &m.item.id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<_>, _>>()?;
                let planned_tracking = plan.entries.iter().find(|e| e.tracker == m.tracker && e.item.id == m.item.id).map(|e| &e.previous);
                let entry = load_entry(tx, [&m.tracker, &m.item.id])?;
                if !linked.iter().all(|id| planned.contains(id)) || entry.as_ref().map(|e| &e.tracking) != planned_tracking {
                    return Ok(None);
                }
            }
            for (id, link) in &plan.links {
                add_source_link(tx, BUILT_IN, id, link)?;
            }
            let mut local_ids = plan.members.iter().filter(|m| m.tracker == BUILT_IN).map(|m| m.item.id.as_str());
            let kept = local_ids.next();
            let gone: Vec<_> = local_ids.collect();
            for m in &plan.members {
                upsert_member(tx, &m.tracker, &m.item)?;
            }
            for id in &gone {
                tx.execute("UPDATE members SET former = 1 WHERE tracker = ?1 AND id = ?2", [BUILT_IN, id])?;
            }
            let mut joined = None;
            for m in &plan.members {
                let series = get_or_create_series(tx, &m.tracker, &m.item.id)?;
                joined = Some(match joined {
                    Some(first) if first != series && !can_merge(tx, first, series)? => return Err(CoreError::internal("a tracker has both of these series")),
                    Some(first) => merge_series(tx, first, series)?,
                    None => series,
                });
            }
            if let Some(kept) = kept {
                // The user can have added a series again that was joined with another one before.
                tx.execute("UPDATE members SET former = 0 WHERE tracker = ?1 AND id = ?2", [BUILT_IN, kept])?;
            }
            let mut moved = vec![];
            let mut dates = vec![];
            for (kept, gone) in kept.iter().flat_map(|kept| gone.iter().map(move |gone| (*kept, *gone))) {
                // Its progress was converted to the chapter numbers of the series that stays.
                tx.execute("DELETE FROM counting WHERE tracker = ?1 AND series = ?2 AND ahead != 0", [BUILT_IN, gone])?;
                moved.extend(move_rows(tx, BUILT_IN, gone, kept)?);
                dates.extend(load_entry(tx, [BUILT_IN, gone])?.map(|e| (e.added_at, e.read_at)));
                save_edit(tx, BUILT_IN, SeriesItem { id: gone.to_owned(), ..Default::default() }, None)?;
            }
            for e in plan.entries.iter().filter(|e| e.updated != e.previous && !(e.tracker == BUILT_IN && gone.contains(&e.item.id.as_str()))) {
                save_edit(tx, &e.tracker, e.item.clone(), Some(e.updated.clone()))?;
            }
            if let Some(kept) = kept && let Some(mut entry) = load_entry(tx, [BUILT_IN, kept])? {
                for (added_at, read_at) in dates {
                    entry.added_at = entry.added_at.into_iter().chain(added_at).min();
                    entry.read_at = entry.read_at.max(read_at);
                }
                save_entry(tx, [BUILT_IN, kept], Some(&entry))?;
            }
            Ok(Some(moved))
        })
    }
    pub fn unlink_series(&self, tracker: &str, series: &str, other_tracker: &str) -> Result<()> {
        self.write_transaction(|tx| match find_series_number(tx, tracker, series)? {
            Some(series) => split_series(tx, series, other_tracker),
            None => Ok(()),
        })
    }
    /// The other trackers with pending edits of series that are on this tracker, too.
    pub fn linked_trackers_with_pending_edits(&self, tracker: &str) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT DISTINCT o.tracker FROM outbox o JOIN members m ON m.tracker = o.tracker AND m.id = o.series
             JOIN members own ON own.series = m.series AND own.tracker = ?1 WHERE o.tracker != ?1 AND NOT own.former",
        )?;
        let rows = q.query_map([tracker], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// The series at the provider of comments that belongs to a tracker's series.
    pub fn comment_series(&self, provider: &str, tracker: &str, series: &str) -> Result<Option<SeriesItem>> {
        let sql = concat!("SELECT item FROM comment_series WHERE provider = ?3 AND series = ", series!());
        let json: Option<String> = self.db().query_row(sql, [tracker, series, provider], |r| r.get(0)).optional()?;
        json.map(|item| from_json(&item)).transpose()
    }
    pub fn save_comment_series(&self, provider: &str, tracker: &str, series: &str, item: Option<&SeriesItem>) -> Result<()> {
        self.write_transaction(|tx| {
            let series = get_or_create_series(tx, tracker, series)?;
            match item {
                Some(item) => tx.execute(&format!("INSERT INTO comment_series VALUES (?1, ?2, ?3) {}", or_update(&["provider", "series"], &["item"])), params![provider, series, to_json(item)?])?,
                None => tx.execute("DELETE FROM comment_series WHERE provider = ?1 AND series = ?2", params![provider, series])?,
            };
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::history::ChapterProgress;
    use crate::library::last_activity::ImportedProgress;
    use crate::library::statistics::StatisticsPeriod;
    use crate::tests::Fixture;
    use crate::{LibraryEntry, Tracking, TrackingStatus, Vendetta};

    fn item(id: &str, title: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: title.into(), ..Default::default() }
    }
    fn record_reading(core: &Vendetta, tracker: &str, id: &str, chapter: &str, at: i64) {
        let reading = ChapterProgress { chapter: chapter.into(), name: chapter.into(), page: 8, page_offset: 0.0, page_count: 9, is_finished: true, read_at: at };
        core.store.record_reading(tracker, &item(id, id), &reading, 10).unwrap();
    }
    fn chapters(core: &Vendetta, tracker: &str, id: &str) -> Vec<String> {
        let mut chapters: Vec<_> = core.store.chapter_marks(tracker, id).unwrap().0.into_iter().map(|r| r.chapter).collect();
        chapters.sort();
        chapters
    }

    #[test]
    fn linked_series_share_history_and_keep_it_when_unlinked() {
        let core = Fixture::new().open();
        ["one", "two"].iter().for_each(|t| core.store.save_tracker(t, "1.0.0", "", "", "").unwrap());
        record_reading(&core, "one", "a", "c1", 1_700_000_000);
        record_reading(&core, "two", "x", "c1", 1_700_100_000);
        record_reading(&core, "two", "x", "c2", 1_700_200_000);
        core.store.link_series(("one", &item("a", "a")), ("two", &item("x", "x"))).unwrap();
        for (tracker, id) in [("one", "a"), ("two", "x")] {
            assert_eq!(chapters(&core, tracker, id), ["c1", "c2"]);
        }
        let reading_count = |tracker: &str| core.store.history(&[tracker.to_owned()], &Default::default(), 0, 10).unwrap().len();
        assert_eq!((reading_count("one"), reading_count("two")), (3, 3));
        assert_eq!(core.store.reading_totals(&["one".into(), "two".into()], &Default::default()).unwrap().chapter_count, 2, "one series, although two trackers have it");

        core.store.unlink_series("one", "a", "two").unwrap();
        assert!(core.store.linked_series("one", "a").unwrap().is_empty());
        assert_eq!((reading_count("one"), reading_count("two")), (1, 2), "each keeps the readings on its own tracker");
        for (tracker, id) in [("one", "a"), ("two", "x")] {
            assert_eq!(chapters(&core, tracker, id), ["c1", "c2"], "both keep all read chapters");
        }
        let statistics = core.reading_statistics(crate::all_sources::BUILT_IN.into(), StatisticsPeriod::All, 0, vec![]).unwrap();
        assert_eq!(statistics.seconds, 30, "nothing counts twice");
    }

    #[test]
    fn linking_merges_options_except_chapter_offset() {
        let core = Fixture::new().open();
        let set = |tracker: &str, id: &str, options| core.store.save_series_options(tracker, id, &options).unwrap();
        set("one", "a", SeriesOptions { is_muted: true, note: "Mine".into(), chapter_offset: 100, ..Default::default() });
        set("two", "x", SeriesOptions { note: "Theirs".into(), title: "X".into(), excluded_trackers: vec!["three".into()], first_chapter: 5, ..Default::default() });
        core.store.link_series(("one", &item("a", "a")), ("two", &item("x", "x"))).unwrap();
        let both = SeriesOptions { is_muted: true, note: "Mine\nTheirs".into(), title: "X".into(), excluded_trackers: vec!["three".into()], ..Default::default() };
        let options_in_list = |tracker: &str| core.store.all_series_options(tracker).unwrap().into_values().next().unwrap();
        assert_eq!((options_in_list("one"), options_in_list("two")), (core.store.series_options("one", "a").unwrap(), core.store.series_options("two", "x").unwrap()), "loading one series and all gives the same options");
        assert_eq!(core.store.series_options("one", "x").unwrap(), SeriesOptions::default());
        assert_eq!((options_in_list("one"), options_in_list("two")), (SeriesOptions { chapter_offset: 100, ..both.clone() }, SeriesOptions { first_chapter: 5, ..both }));
    }

    #[test]
    fn replacing_an_id_keeps_user_data() {
        let core = Fixture::new().open();
        let entry = |id: &str, title: &str| LibraryEntry {
            item: item(id, title), tracking: Tracking { status: TrackingStatus::Reading, chapter: Some("3".into()), ..Default::default() },
            updated_at: None, read_at: None, added_at: Some("2020-01-01T00:00:00Z".into()), previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        let fetch = |entries: &[LibraryEntry]| core.store.replace_library("one", entries).unwrap();
        fetch(&[entry("old", "The Series"), entry("b", "Another"), entry("c", "Untouched")]);
        record_reading(&core, "one", "old", "c1", 1_700_000_000);
        record_reading(&core, "one", "b", "c1", 1_700_000_000);
        core.store.add_category("one", "Best").unwrap();
        core.store.set_category_membership("one", "Best", &["old".into()], true).unwrap();

        fetch(&[LibraryEntry { added_at: None, ..entry("new", "The series") }]);
        assert_eq!(chapters(&core, "one", "new"), ["c1"]);
        assert_eq!(chapters(&core, "one", "old"), ["c1"], "the old id still works");
        assert_eq!(core.store.categories("one").unwrap()[0].series, ["new"]);
        assert_eq!(core.store.library("one").unwrap()[0].added_at.as_deref(), Some("2020-01-01T00:00:00Z"));
        // Series that the tracker removed keep their data, and those with data are reported to the user.
        assert_eq!(chapters(&core, "one", "b"), ["c1"]);
        let removed = || core.store.removed_series("one").unwrap();
        assert_eq!(removed().iter().map(|e| e.item.id.as_str()).collect::<Vec<_>>(), ["b"]);
        fetch(&[entry("new", "The series"), entry("b", "Another")]);
        assert!(removed().is_empty(), "the series is on the tracker again");
    }

    #[test]
    fn series_with_former_id_keeps_its_number() {
        let core = Fixture::new().open();
        core.store.link_series(("one", &item("old", "A")), ("two", &item("x", "X"))).unwrap();
        core.store.link_series(("one", &item("new", "A")), ("two", &item("y", "Y"))).unwrap();
        replace_member_id(&core.store.db(), "one", "old", &item("new", "A")).unwrap();
        let before = core.store.series_number("two", "x").unwrap();
        core.store.unlink_series("two", "x", "two").unwrap();
        assert_eq!(core.store.series_number("two", "x").unwrap(), before);
    }

    #[test]
    fn a_series_with_a_former_id_can_be_linked() {
        let core = Fixture::new().open();
        let link = |a: (&str, &str), b: (&str, &str)| core.store.link_series((a.0, &item(a.1, a.1)), (b.0, &item(b.1, b.1)));
        link(("one", "old"), ("two", "x")).unwrap();
        link(("one", "new"), ("two", "y")).unwrap();
        replace_member_id(&core.store.db(), "one", "old", &item("new", "new")).unwrap();
        let number = |tracker: &str, id: &str| core.store.series_number(tracker, id).unwrap();
        // The old ID is still with `x`, which is the only one there that counts.
        link(("one", "old"), ("two", "z")).unwrap();
        assert_eq!(number("one", "old"), number("two", "z"));
        assert_ne!(number("two", "x"), number("two", "z"));
        link(("two", "x"), ("one", "old")).unwrap();
        assert_eq!(number("two", "x"), number("one", "old"));
        assert_ne!(number("two", "x"), number("two", "z"));
    }

    #[test]
    fn removed_series_with_any_user_data_are_reported() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let ids = ["plain", "imported", "sorted", "downloaded", "adjusted", "private"];
        let entry = |id: &str| LibraryEntry {
            item: item(id, id), tracking: Tracking { status: TrackingStatus::Reading, ..Default::default() }, updated_at: None, read_at: None, added_at: None, previous_tracking: None,
            is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, tracker_names: vec![], other_ids: vec![],
        };
        core.store.replace_library("one", &ids.map(entry)).unwrap();
        core.store.add_category("one", "Best").unwrap();
        core.store.set_category_membership("one", "Best", &["sorted".into()], true).unwrap();
        core.store.db().execute("INSERT INTO downloads (tracker, series, chapter, download) VALUES ('one', 'downloaded', 'c1', '{}')", []).unwrap();
        core.set_reader_mode(crate::ReaderScope::Series { tracker: "one".into(), id: "adjusted".into() }, Some(crate::ReaderMode::LongStrip)).unwrap();
        // The import and the search for the series on other trackers store these, not the user.
        let by_app = SeriesOptions { imported_progress: Some(ImportedProgress { chapter: "5".into(), read_at: 5 }), excluded_trackers: vec!["two".into()], ..Default::default() };
        core.store.save_series_options("one", "imported", &by_app).unwrap();
        core.store.save_series_options("one", "private", &SeriesOptions { is_private: true, ..by_app }).unwrap();
        core.store.replace_library("one", &[]).unwrap();
        let mut removed: Vec<_> = core.store.removed_series("one").unwrap().into_iter().map(|e| e.item.id).collect();
        removed.sort();
        assert_eq!(removed, ["adjusted", "downloaded", "private", "sorted"]);
    }

    #[test]
    fn merging_keeps_the_lists_of_both_options() {
        use crate::series::chapter_numbers::{CorrectedNumber, IgnoredGap};
        let number = |chapter: &str, number: &str| CorrectedNumber { chapter: chapter.into(), number: Some(number.into()) };
        let gap = |older: &str| IgnoredGap { older: older.into(), newer: "z".into() };
        let ours = SeriesOptions { corrected_numbers: vec![number("a", "1"), number("b", "2")], ignored_gaps: vec![gap("a")], excluded_trackers: vec!["x".into()], ..Default::default() };
        let theirs = SeriesOptions {
            corrected_numbers: vec![number("b", "9"), number("c", "3")], ignored_gaps: vec![gap("a"), gap("b")], excluded_trackers: vec!["y".into()], ambiguous_trackers: vec!["x".into(), "z".into()], ..Default::default()
        };
        let both = SeriesOptions {
            corrected_numbers: vec![number("a", "1"), number("b", "2"), number("c", "3")], ignored_gaps: vec![gap("a"), gap("b")], excluded_trackers: vec!["x".into(), "y".into()], ambiguous_trackers: vec!["z".into()],
            ..Default::default()
        };
        let fixtures = [(); 3].map(|()| Fixture::new());
        let [core, other, target] = fixtures.each_ref().map(|f| f.open());
        core.store.save_series_options("one", "a", &ours).unwrap();
        core.store.save_series_options("two", "x", &theirs).unwrap();
        core.store.link_series(("one", &item("a", "a")), ("two", &item("x", "x"))).unwrap();
        assert_eq!(core.store.series_options("one", "a").unwrap(), both, "linking");

        other.store.save_series_options("one", "a", &theirs).unwrap();
        target.store.save_series_options("one", "a", &ours).unwrap();
        for _ in 0..2 {
            target.store.import_tables(&other.store.export_tables().unwrap(), |_| true).unwrap();
            assert_eq!(target.store.series_options("one", "a").unwrap(), both, "restoring");
        }
    }
}
