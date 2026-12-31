//! Moves what is stored about the chapters of Komga series to their new ids after an update from version 0.1.2 or older. Those versions
//! took the position of a file for its number, so chapter 0 of a series was chapter 1. The ids of chapters contain the number.
//!
//! The last list that such a version saved says which file had which number. It is replaced in the same transaction, so this happens once. If
//! anything about a series leaves a doubt, nothing of it is moved.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::all_sources::{BUILT_IN, series_id, to_uploads};
use crate::downloads::DownloadRecord;
use crate::error::Result;
use crate::library::Tracking;
use crate::library::text_search::parse_number;
use crate::series::chapters::{Chapter, group_uploads};
use crate::series::options::SeriesOptions;
use crate::sources::SourceBackend;
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::servers::ServerKind;
use super::downloads::{MovedDownload, move_chapter_download};
use super::history::rename_in_options;
use super::library::{load_entry, save_entry};
use super::members::MERGE_MARKS;
use super::releases::{ChapterListKey, StoredRelease};
use super::{Store, from_json};

/// The setting with the time of the update to 0.1.3, which its database migration has saved.
const UPDATED_AT: &str = "volumes-since";

/// The chapters of a series before and after the update.
struct Renumbering {
    old: Vec<Chapter>,
    new: Vec<Chapter>,
    /// The new ids of the chapters by the ids of their files.
    by_file: HashMap<String, String>,
}

impl Store {
    /// Whether the saved list of a source is from a version that numbered the chapters of Komga by their position.
    pub fn has_positions_as_numbers(&self, key: &ChapterListKey) -> Result<bool> {
        is_from_old_version(&self.db(), key)
    }
}

fn is_from_old_version(db: &Connection, key: &ChapterListKey) -> Result<bool> {
    if key.place != SourceBackend::MediaServer.stored_name() || !key.source.starts_with(ServerKind::Komga.id_prefix()) {
        return Ok(false);
    }
    let sql = "SELECT 1 FROM release_lists WHERE place = ?1 AND source = ?2 AND manga = ?3 AND checked_at < (SELECT CAST(value AS INTEGER) FROM settings WHERE scope = '' AND key = ?4)";
    Ok(db.query_row(sql, [key.place.as_str(), &key.source, &key.manga, UPDATED_AT], |_| Ok(())).optional()?.is_some())
}

/// Must be called before the list `stored` is replaced by `chapters`. Returns the downloads whose folders have to be moved.
pub(super) fn move_renumbered_chapters(tx: &Transaction, key: &ChapterListKey, stored: &[StoredRelease], chapters: &[SourceChapter]) -> Result<Vec<MovedDownload>> {
    if !is_from_old_version(tx, key)? {
        return Ok(vec![]);
    }
    let Some(renumbering) = Renumbering::new(stored, chapters) else { return Ok(vec![]) };
    let mut q = tx.prepare("SELECT series FROM links WHERE source = ?1 AND manga = ?2 UNION SELECT series FROM members WHERE tracker = ?3 AND id = ?4")?;
    let own_id = series_id(SourceBackend::MediaServer, &key.source, &key.manga);
    let series = q.query_map([&key.source, &key.manga, BUILT_IN, &own_id], |r| r.get(0))?.collect::<Result<Vec<i64>, _>>()?;
    let mut moved = vec![];
    for series in series {
        moved.extend(renumbering.apply(tx, key, series)?);
    }
    Ok(moved)
}

impl Renumbering {
    /// `None` if the numbers are the same, or if the positions weren't the same all the time.
    fn new(stored: &[StoredRelease], chapters: &[SourceChapter]) -> Option<Self> {
        let files: HashSet<&str> = chapters.iter().map(|c| c.id.as_str()).collect();
        // A file that is gone, or that was added between others, has changed the positions of those after it.
        if stored.iter().any(|r| !r.is_listed || !files.contains(r.id.as_str())) {
            return None;
        }
        let mut found: Vec<_> = stored.iter().filter_map(|r| Some((parse_number(r.chapter.number.as_deref())?, r.found_at))).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        if !found.is_sorted_by_key(|(_, found_at)| *found_at) {
            return None;
        }
        let old = group_uploads(to_uploads(&stored.iter().map(|r| r.chapter.clone()).collect::<Vec<_>>()));
        let new = group_uploads(to_uploads(chapters));
        let by_file: HashMap<_, _> = new.iter().flat_map(|c| c.uploads.iter().map(|u| (u.id.clone(), c.id.clone()))).collect();
        let is_same = old.iter().all(|c| c.uploads.iter().all(|u| by_file.get(&u.id) == Some(&c.id)));
        (!is_same).then_some(Self { old, new, by_file })
    }
    /// The chapter that has all files of an old one.
    fn new_chapter(&self, old: &Chapter) -> Option<&Chapter> {
        let ids: HashSet<_> = old.uploads.iter().map(|u| self.by_file.get(&u.id)).collect();
        let [Some(id)] = ids.into_iter().collect::<Vec<_>>()[..] else { return None };
        self.new.iter().find(|c| c.id == *id)
    }
    /// The files that count as read with the number of a library. Those without a number now are left out, as no number includes them.
    fn read_files(&self, chapters: &[Chapter], tracking: &Tracking) -> HashSet<String> {
        let old_files: HashSet<_> = self.old.iter().flat_map(|c| &c.uploads).map(|u| &u.id).collect();
        let numbered: HashSet<_> = self.new.iter().filter(|c| c.number.is_some()).flat_map(|c| &c.uploads).map(|u| &u.id).collect();
        let read = chapters.iter().filter(|c| c.is_read_with(Some(tracking))).flat_map(|c| &c.uploads).map(|u| &u.id);
        read.filter(|id| old_files.contains(id) && numbered.contains(id)).cloned().collect()
    }
    /// The tracking with the new number, or `None` if there is none with which the same files are read.
    fn converted(&self, tracking: &Tracking) -> Option<Tracking> {
        if tracking.chapter.is_none() {
            return Some(tracking.clone());
        }
        // A number that isn't in the list has another origin.
        if !self.old.iter().any(|c| c.is_read_with(Some(tracking)) && parse_number(c.progress(None).chapter.as_deref()) == parse_number(tracking.chapter.as_deref())) {
            return None;
        }
        let read = self.read_files(&self.old, tracking);
        let candidates = self.new.iter().filter(|c| c.number.is_some() && c.uploads.iter().any(|u| read.contains(&u.id)));
        let candidates = candidates.map(|c| Tracking { status: tracking.status, ..c.progress(Some(tracking.clone())) });
        candidates.into_iter().find(|t| self.read_files(&self.new, t) == read)
    }

    /// Moves all of one series, or nothing.
    fn apply(&self, tx: &Transaction, key: &ChapterListKey, series: i64) -> Result<Vec<MovedDownload>> {
        let exists = |sql: &str| Ok::<bool, crate::CoreError>(tx.query_row(&format!("SELECT EXISTS ({sql})"), [series], |r| r.get(0))?);
        // The numbers can come from another source, from the tracker, or from the user, who may have corrected them.
        let has_other_source = tx.query_row("SELECT EXISTS (SELECT 1 FROM links WHERE series = ?1 AND NOT (source = ?2 AND manga = ?3))", params![series, key.source, key.manga], |r| r.get(0))?;
        let options: Option<String> = tx.query_row("SELECT options FROM series_options WHERE series = ?1", [series], |r| r.get(0)).optional()?;
        let options: SeriesOptions = options.as_deref().map(from_json).transpose()?.unwrap_or_default();
        if has_other_source || !options.corrected_numbers.is_empty()
            || exists("SELECT 1 FROM choices WHERE series = ?1")?
            || exists("SELECT 1 FROM counting JOIN members m ON m.tracker = counting.tracker AND m.id = counting.series WHERE m.series = ?1 AND (first_chapter != 0 OR ahead != 0)")?
            || exists(&format!("SELECT 1 FROM members m WHERE series = ?1 AND NOT former AND tracker != '{BUILT_IN}' AND NOT EXISTS (SELECT 1 FROM source_chapters s WHERE s.tracker = m.tracker AND s.series = m.id)"))?
        {
            return Ok(vec![]);
        }

        let mut q = tx.prepare("SELECT tracker, id FROM members WHERE series = ?1")?;
        let members = q.query_map([series], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(String, String)>, _>>()?;
        let mut q = tx.prepare(
            "SELECT chapter FROM marks WHERE series = ?1 UNION SELECT chapter FROM readings WHERE series = ?1 AND chapter IS NOT NULL UNION SELECT chapter FROM bookmarks WHERE series = ?1
             UNION SELECT chapter FROM favorite_pages WHERE series = ?1 UNION SELECT chapter FROM page_marks WHERE series = ?1
             UNION SELECT chapter FROM rebuilt_pages WHERE series = ?1
             UNION SELECT chapter FROM downloads d JOIN members m ON m.tracker = d.tracker AND m.id = d.series WHERE m.series = ?1
             UNION SELECT key FROM jobs j JOIN members m ON m.tracker = j.tracker AND m.id = j.series WHERE m.series = ?1 AND kind = 'download'",
        )?;
        let used_ids = q.query_map([series], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
        let mut renamed = vec![];
        for id in used_ids {
            match self.old.iter().find(|c| c.id == id).map(|old| self.new_chapter(old)) {
                Some(Some(new)) if new.id != id => renamed.push((id, new)),
                Some(Some(_)) => {}
                // Its files are different chapters now.
                Some(None) => return Ok(vec![]),
                // Nobody knows which file this was.
                None if self.new.iter().any(|c| c.id == id) => return Ok(vec![]),
                None => {}
            }
        }
        let mut entries = vec![];
        for (tracker, id) in members.iter().filter(|(tracker, _)| tracker == BUILT_IN) {
            let Some(mut entry) = load_entry(tx, [tracker, id])? else { continue };
            let Some(tracking) = self.converted(&entry.tracking) else { return Ok(vec![]) };
            let previous = entry.previous_tracking.as_ref().map(|t| self.converted(t));
            if previous == Some(None) {
                return Ok(vec![]);
            }
            (entry.tracking, entry.previous_tracking) = (tracking, previous.flatten());
            entries.push((tracker, id, entry));
        }

        for (tracker, id, entry) in &entries {
            save_entry(tx, [tracker, id], Some(entry))?;
        }
        let all_ids: Vec<_> = self.old.iter().filter_map(|old| Some((old.id.clone(), self.new_chapter(old)?.id.clone()))).filter(|(old, new)| old != new).collect();
        rename_in_options(tx, series, &all_ids)?;
        rename_in_tables(tx, series, &renamed)?;
        // They have the old ids and numbers, so undoing them would change other chapters.
        tx.execute("DELETE FROM changes WHERE place IN ('marks', 'bookmarks', 'favorite_pages', 'series_options') AND json_extract(coalesce(after, before), '$.series') = ?1", [series])?;
        let mut moved = vec![];
        for (tracker, id) in &members {
            if tracker == BUILT_IN {
                self.convert_last_seen(tx, id)?;
            }
            // Trackers have their own numbers, but the marks on the server belong to chapters.
            let places = if tracker == BUILT_IN { "'library', 'server_marks'" } else { "'server_marks'" };
            tx.execute(&format!("DELETE FROM changes WHERE place IN ({places}) AND json_extract(coalesce(after, before), '$.tracker') = ?1 AND json_extract(coalesce(after, before), '$.series') = ?2"), [tracker, id])?;
            // Lists with the old numbers.
            tx.execute("DELETE FROM page_cache WHERE tracker = ?1 AND CASE WHEN json_valid(key) THEN json_extract(key, '$[0]') = 'chapters' AND json_extract(key, '$[1][0]') = ?2 END", [tracker, id])?;
            self.rename_reports(tx, key, tracker, id)?;
            moved.extend(self.move_downloads(tx, tracker, id, &renamed)?);
        }
        Ok(moved)
    }
    /// The latest chapter when the series was last opened. The chapters after it are shown as new.
    fn convert_last_seen(&self, tx: &Transaction, id: &str) -> Result<()> {
        let seen: Option<f64> = tx.query_row("SELECT chapter FROM visits WHERE tracker = ?1 AND series = ?2 AND volume IS NULL", [BUILT_IN, id], |r| r.get(0)).optional()?;
        let converted = seen.and_then(|n| self.converted(&Tracking { chapter: Some(n.to_string()), ..Default::default() }));
        if let Some(number) = converted.and_then(|t| parse_number(t.chapter.as_deref())) {
            tx.execute("UPDATE visits SET chapter = ?3 WHERE tracker = ?1 AND series = ?2", params![BUILT_IN, id, number])?;
        }
        Ok(())
    }
    /// Progress that waits to be sent to the server.
    fn rename_reports(&self, tx: &Transaction, key: &ChapterListKey, tracker: &str, id: &str) -> Result<()> {
        let of_list = "kind = 'tell' AND tracker = ?1 AND series = ?2 AND json_extract(data, '$.link.manga') = ?3";
        let mut q = tx.prepare(&format!("SELECT id, json_extract(data, '$.source.id') FROM jobs WHERE {of_list} ORDER BY id"))?;
        let jobs = q.query_map([tracker, id, &key.manga], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<Vec<(i64, String)>, _>>()?;
        tx.execute(&format!("UPDATE jobs SET key = '~' || key WHERE {of_list}"), [tracker, id, &key.manga])?;
        for (job, file) in jobs {
            let Some(chapter) = self.by_file.get(&file) else { continue };
            // As in `queue_marks`, for several files with the same number.
            if tx.execute("UPDATE OR IGNORE jobs SET key = ?2 WHERE id = ?1", params![job, chapter])? == 0 {
                tx.execute("UPDATE jobs SET key = ?2 WHERE id = ?1", params![job, format!("{chapter} {file}")])?;
            }
        }
        Ok(())
    }
    /// In two steps, so that a chapter doesn't take the place of the next one before that has moved.
    fn move_downloads(&self, tx: &Transaction, tracker: &str, id: &str, renamed: &[(String, &Chapter)]) -> Result<Vec<MovedDownload>> {
        let mut waiting = vec![];
        for (old_id, new) in renamed {
            let temporary_id = format!("~{old_id}");
            if let Some(moved) = move_chapter_download(tx, tracker, id, old_id, |record| record.chapter.id = temporary_id.clone())? {
                waiting.push((moved.old, temporary_id, *new));
            }
        }
        let mut result = vec![];
        for (old, temporary_id, new) in waiting {
            let moved = move_chapter_download(tx, tracker, id, &temporary_id, |record| {
                let DownloadRecord { chapter, source, .. } = record;
                (chapter.id, chapter.number, chapter.volume) = (new.id.clone(), new.number.clone(), new.volume.clone());
                (chapter.name, chapter.title, chapter.subtitle) = (new.name.clone(), new.title.clone(), new.subtitle.clone());
                if let Some((_, source)) = source {
                    (source.number, source.volume) = new.uploads.iter().find(|u| u.id == source.id).map(|u| (u.number.clone(), u.volume.clone())).unwrap_or_default();
                }
            })?;
            result.extend(moved.map(|m| MovedDownload { old, new: m.new }));
        }
        Ok(result)
    }
}

/// In two steps, too.
fn rename_in_tables(tx: &Transaction, series: i64, renamed: &[(String, &Chapter)]) -> Result<()> {
    const TABLES: [&str; 6] = ["marks", "readings", "bookmarks", "favorite_pages", "page_marks", "rebuilt_pages"];
    for (old_id, _) in renamed {
        for table in TABLES {
            tx.execute(&format!("UPDATE {table} SET chapter = '~' || chapter WHERE series = ?1 AND chapter = ?2"), params![series, old_id])?;
        }
    }
    for (old_id, new) in renamed {
        let ids = params![series, format!("~{old_id}"), new.id];
        for table in ["marks", "readings", "bookmarks"] {
            tx.execute(&format!("UPDATE {table} SET name = ?3 WHERE series = ?1 AND chapter = ?2"), params![series, format!("~{old_id}"), new.name])?;
        }
        tx.execute("UPDATE favorite_pages SET page = json_set(page, '$.name', ?3) WHERE series = ?1 AND chapter = ?2", params![series, format!("~{old_id}"), new.name])?;
        // Two files can have the same number now, and then they are one chapter.
        tx.execute(&format!("INSERT INTO marks SELECT series, ?3, name, page, offset, pages, finished, unread, read_at FROM marks WHERE series = ?1 AND chapter = ?2 {MERGE_MARKS}"), ids)?;
        for table in &TABLES[1..] {
            tx.execute(&format!("UPDATE OR IGNORE {table} SET chapter = ?3 WHERE series = ?1 AND chapter = ?2"), ids)?;
        }
        for table in TABLES {
            tx.execute(&format!("DELETE FROM {table} WHERE series = ?1 AND chapter = ?2"), params![series, format!("~{old_id}")])?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use super::*;
    use crate::jobs::lock;
    use crate::library::organization::Bookmark;
    use crate::sources::SourceLink;
    use crate::sources::progress::RemoteProgress;
    use crate::store::{JobKind, now};
    use crate::tests::Fixture;
    use crate::{ChapterProgress, SeriesItem, TrackingStatus, Vendetta};

    /// Files whose ids say their real numbers, newest first as in the lists of sources.
    fn list(files: &[(&str, &str)]) -> Vec<SourceChapter> {
        let chapter = |(file, number): &(&str, &str)| SourceChapter {
            id: format!("file {file}"), name: String::new(), number: Some((*number).into()), volume: None, group: None, released_at: None, detail: None,
        };
        files.iter().rev().map(chapter).collect()
    }
    /// The chapters 0, 1, 2, 2.5 and 3, numbered from 1 as before, and with their own numbers.
    fn old_list() -> Vec<SourceChapter> { list(&[("0", "1"), ("1", "2"), ("2", "3"), ("2.5", "4"), ("3", "5")]) }
    fn new_list() -> Vec<SourceChapter> { list(&[("0", "0"), ("1", "1"), ("2", "2"), ("2.5", "2.5"), ("3", "3")]) }

    fn link() -> SourceLink {
        SourceLink { backend: SourceBackend::MediaServer, source: "komga".into(), source_name: "Komga".into(), manga: "m".into(), title: String::new(), cover: None, detail: None }
    }
    fn item() -> SeriesItem {
        SeriesItem { id: series_id(SourceBackend::MediaServer, "komga", "m"), title: "A".into(), ..Default::default() }
    }
    fn t() -> String { BUILT_IN.to_owned() }
    fn key() -> ChapterListKey { ChapterListKey::from(&link()) }

    /// The app right after the update, where chapter 2.5 was read to the end as 4 and chapter 3 was opened as 5.
    fn after_update(fixture: &Fixture) -> Arc<Vendetta> {
        let core = fixture.open();
        core.set_tracking(t(), item(), Some(Tracking { status: TrackingStatus::Reading, chapter: Some("4".into()), ..Default::default() })).unwrap();
        core.link_source(t(), item().id, link()).unwrap();
        assert!(core.store.cache_chapter_list(&key(), &old_list()).unwrap());
        core.store.db().execute("UPDATE release_lists SET checked_at = 1000", []).unwrap();
        for (chapter, page, is_finished) in [("c4", 8, true), ("c5", 3, false)] {
            let progress = ChapterProgress { chapter: chapter.into(), name: format!("Chapter {}", &chapter[1..]), page, page_offset: 0.0, page_count: 9, is_finished, read_at: 0 };
            core.record_reading(t(), item(), progress, 60).unwrap();
        }
        core
    }
    fn progress(core: &Vendetta) -> Vec<(String, String, u32, bool)> {
        let mut all: Vec<_> = core.series_history(t(), item().id).unwrap().into_iter().map(|r| (r.chapter, r.name, r.page, r.is_finished)).collect();
        all.sort();
        all
    }
    fn number(core: &Vendetta) -> Option<String> {
        core.store.entry(BUILT_IN, &item().id).unwrap().unwrap().tracking.chapter
    }
    fn replace_list(core: &Vendetta, chapters: &[SourceChapter]) {
        assert!(core.save_chapter_list(&key(), chapters).unwrap());
    }
    fn add_download(core: &Vendetta, chapter: &Chapter, list: &[SourceChapter]) {
        let source = list.iter().find(|c| c.id == chapter.uploads[0].id).unwrap().clone();
        let record = DownloadRecord { tracker: t(), item: item(), chapter: chapter.clone(), source: Some((link(), source)), page_count: 1, total_bytes: 1, is_automatic: false };
        let json = super::super::to_json(&record).unwrap();
        core.store.db().execute("INSERT INTO downloads (tracker, series, chapter, download) VALUES (?1, ?2, ?3, ?4)", params![record.tracker, record.item.id, chapter.id, json]).unwrap();
        let folder = core.download_folder(&record);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("0000"), &chapter.uploads[0].id).unwrap();
    }
    fn assert_downloaded(core: &Vendetta, number: &str) {
        let download = core.store.downloads(None).unwrap().into_iter().find(|d| d.chapter.id == format!("c{number}")).unwrap();
        assert_eq!((download.chapter.number.as_deref(), download.source.as_ref().unwrap().1.number.as_deref()), (Some(number), Some(number)));
        assert_eq!(fs::read_to_string(core.download_folder(&download).join("0000")).unwrap(), format!("file {number}"));
    }
    fn old_progress() -> Vec<(String, String, u32, bool)> {
        vec![("c4".into(), "Chapter 4".into(), 8, true), ("c5".into(), "Chapter 5".into(), 3, false)]
    }

    #[test]
    fn everything_moves_to_the_new_numbers_once() {
        let fixture = Fixture::new();
        let core = after_update(&fixture);
        let old = group_uploads(to_uploads(&old_list()));
        for id in ["c3", "c4", "c5"] {
            core.add_bookmark(t(), Bookmark { item: item(), chapter: id.into(), name: format!("Chapter {}", &id[1..]), added_at: 0 }).unwrap();
        }
        old.iter().take(3).for_each(|chapter| add_download(&core, chapter, &old_list()));
        for (id, images) in [("c4", 4), ("c5", 5)] {
            let pages = serde_json::from_value(serde_json::json!({ "images": images, "is_by_hand": true, "heights": [], "pages": [], "next": [0, 0] })).unwrap();
            core.store.save_rebuilt_pages(BUILT_IN, &item().id, id, &pages).unwrap();
        }
        core.queue_marks(&t(), &item().id, &HashMap::from(["c4", "c5"].map(|id| (id.to_owned(), RemoteProgress::of_mark(true, 0))))).unwrap();

        replace_list(&core, &new_list());
        let expected = vec![("c2.5".to_owned(), "Chapter 2.5".to_owned(), 8, true), ("c3".to_owned(), "Chapter 3".to_owned(), 3, false)];
        assert_eq!((progress(&core), number(&core).as_deref()), (expected.clone(), Some("2.5")));
        let ids = |sql: &str| {
            let db = core.store.db();
            let mut q = db.prepare(sql).unwrap();
            q.query_map([], |r| r.get(0)).unwrap().collect::<Result<Vec<String>, _>>().unwrap()
        };
        assert_eq!(ids("SELECT chapter FROM readings ORDER BY chapter"), ["c2.5", "c3"]);
        assert_eq!(ids("SELECT chapter || name FROM bookmarks ORDER BY chapter"), ["c2Chapter 2", "c2.5Chapter 2.5", "c3Chapter 3"]);
        assert_eq!(ids("SELECT chapter || ' ' || images FROM rebuilt_pages ORDER BY chapter"), ["c2.5 4", "c3 5"]);
        assert_eq!(ids("SELECT key || json_extract(data, '$.source.id') FROM jobs WHERE kind = 'tell' ORDER BY key"), ["c2.5file 2.5", "c3file 3"]);
        ["2", "2.5", "3"].into_iter().for_each(|file| assert_downloaded(&core, file));
        // From now on, the numbers are right, even if the files are renamed.
        replace_list(&core, &new_list());
        assert_eq!(progress(&core), expected);
        replace_list(&core, &old_list());
        assert_eq!((progress(&core), number(&core).as_deref()), (expected, Some("2.5")));
    }

    #[test]
    fn numbers_can_also_rise() {
        let fixture = Fixture::new();
        let core = after_update(&fixture);
        // The first files of the series are missing on the server.
        let old = list(&[("4", "1"), ("5", "2"), ("6", "3"), ("7", "4"), ("8", "5")]);
        core.store.cache_chapter_list(&key(), &old).unwrap();
        core.store.db().execute("DELETE FROM releases WHERE position IS NULL", []).unwrap();
        core.store.db().execute("UPDATE releases SET found_at = 0", []).unwrap();
        core.store.db().execute("UPDATE release_lists SET checked_at = 1000", []).unwrap();
        group_uploads(to_uploads(&old)).iter().for_each(|chapter| add_download(&core, chapter, &old));
        replace_list(&core, &list(&["4", "5", "6", "7", "8"].map(|n| (n, n))));
        assert_eq!((progress(&core).into_iter().map(|r| r.0).collect::<Vec<_>>(), number(&core).as_deref()), (vec!["c7".to_owned(), "c8".to_owned()], Some("7")));
        ["4", "5", "6", "7", "8"].into_iter().for_each(|number| assert_downloaded(&core, number));
    }

    #[test]
    fn nothing_moves_if_anything_is_unclear() {
        let stays = |what: &str, prepare: &dyn Fn(&Vendetta), chapters: Vec<SourceChapter>| {
            let fixture = Fixture::new();
            let core = after_update(&fixture);
            prepare(&core);
            replace_list(&core, &chapters);
            assert_eq!((progress(&core), number(&core).is_some_and(|n| n != "2.5")), (old_progress(), true), "{what}");
        };
        let run = |sql: &'static str| move |core: &Vendetta| assert!(core.store.db().execute(sql, []).unwrap() > 0);
        stays("a file is gone", &|_| (), new_list().into_iter().filter(|c| c.id != "file 1").collect());
        stays("a file was gone before", &run("UPDATE releases SET position = NULL WHERE id = 'file 0'"), new_list());
        stays("a file was added between others", &run("UPDATE releases SET found_at = 2000 WHERE id = 'file 1'"), new_list());
        stays("the list is from this version", &|core| drop(core.store.db().execute("UPDATE release_lists SET checked_at = ?1", [now() + 1]).unwrap()), new_list());
        stays("the number isn't from this list", &run("UPDATE library SET entry = json_set(entry, '$.tracking.chapter', '40')"), new_list());
        stays("another source", &|core| core.link_source(t(), item().id, SourceLink { manga: "other".into(), ..link() }).unwrap(), new_list());
        stays("the user has set where the chapters start", &|core| {
            core.store.db().execute("INSERT INTO counting VALUES (?1, ?2, 3, 0)", [t(), item().id]).unwrap();
        }, new_list());
    }

    #[test]
    fn files_that_were_added_at_the_end_or_since_dont_matter() {
        let fixture = Fixture::new();
        let core = after_update(&fixture);
        core.store.db().execute("UPDATE releases SET found_at = 2000 WHERE id = 'file 3'", []).unwrap();
        replace_list(&core, &list(&[("0", "0"), ("0.5", "0.5"), ("1", "1"), ("2", "2"), ("2.5", "2.5"), ("3", "3"), ("4", "4")]));
        assert_eq!(progress(&core).into_iter().map(|r| r.0).collect::<Vec<_>>(), ["c2.5", "c3"]);
    }

    #[test]
    fn a_series_that_is_being_read_waits() {
        let fixture = Fixture::new();
        let core = after_update(&fixture);
        assert!(core.store.has_positions_as_numbers(&key()).unwrap());
        lock(&core.job_state.opened_chapters).insert((t(), item().id, "c5".into()), (link(), old_list().remove(0)));
        // There is no server, so asking it would fail.
        assert_eq!(futures::executor::block_on(core.chapters_with_max_age(link(), 0)).unwrap(), old_list());
        lock(&core.job_state.opened_chapters).clear();
        assert!(futures::executor::block_on(core.chapters_with_max_age(link(), 0)).is_err());
        replace_list(&core, &new_list());
        assert!(!core.store.has_positions_as_numbers(&key()).unwrap());
        // The app has to load its library again, once.
        let has_changed = || futures::executor::block_on(core.fetch_remote_progress(t(), item().id, vec![])).unwrap();
        assert!(has_changed() && !has_changed());
        assert!(core.store.jobs(None).unwrap().iter().all(|j| j.kind != JobKind::ReportProgress));
    }
}
