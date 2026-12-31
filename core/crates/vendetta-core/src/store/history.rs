//! The reading history: which chapters were read, when, and for how long.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::error::Result;
use crate::library::history::{ChapterProgress, HistoryQuery, ReadingTotals};
use crate::model::SeriesItem;
use crate::reader::hidden_pages::{HiddenPage, ImageHash};
use crate::SeriesOptions;
use super::downloads::{MovedDownload, move_chapter_download};
use super::members::{MERGE_MARKS, find_series_number, get_or_create_series, random_id, series, upsert_member};
use super::{Store, from_json, now, or_update, to_json};

/// Opening a chapter again within this many seconds continues the same reading.
const SESSION_GAP_SECONDS: i64 = 3600;

/// The number in the id of a chapter, such as "1.5" in "v2 c1.5".
pub(super) fn chapter_number(id: &str) -> Option<&str> {
    id.strip_prefix('c').or_else(|| id.split_once(" c").map(|(_, number)| number))
}

/// Changes the ids of chapters in the user's corrections and ignored gaps of a series.
pub(super) fn rename_in_options(tx: &Connection, series: i64, renamed: &[(String, String)]) -> Result<()> {
    let options: Option<String> = tx.query_row("SELECT options FROM series_options WHERE series = ?1", [series], |r| r.get(0)).optional()?;
    let Some(options) = options else { return Ok(()) };
    let mut options: SeriesOptions = from_json(&options)?;
    let mut has_changed = false;
    let corrected = options.corrected_numbers.iter_mut().map(|corrected| &mut corrected.chapter);
    for id in corrected.chain(options.ignored_gaps.iter_mut().flat_map(|gap| [&mut gap.older, &mut gap.newer])) {
        if let Some((_, new_id)) = renamed.iter().find(|(old_id, _)| old_id == id) {
            (*id, has_changed) = (new_id.clone(), true);
        }
    }
    if has_changed {
        tx.execute("UPDATE series_options SET options = ?2 WHERE series = ?1", params![series, to_json(&options)?])?;
    }
    Ok(())
}

/// A reading in the history, with the tracker and the series.
#[derive(Debug, Clone)]
pub struct StoredReading {
    pub id: i64,
    pub tracker: String,
    pub item: SeriesItem,
    pub reading: ChapterProgress,
}

/// The duration of one reading.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadingTime {
    pub series: i64,
    /// The end of the reading in seconds since 1970.
    pub at: i64,
    pub seconds: i64,
    /// The number of chapters finished for the first time.
    pub chapters: u32,
}

/// A reading as it is stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingRow {
    pub id: i64,
    pub tracker: String,
    /// The tracker's id of the series. The database has our own number instead.
    pub series: String,
    pub chapter: Option<String>,
    pub name: String,
    pub page: u32,
    pub offset: f64,
    pub pages: u32,
    pub finished: bool,
    pub continued: bool,
    pub chapters: u32,
    pub seconds: i64,
    pub started_at: i64,
    pub ended_at: i64,
}

/// The series that any of the trackers in the JSON list `?1` has.
const SERIES_OF_TRACKERS: &str = "(SELECT series FROM members WHERE NOT former AND tracker IN (SELECT value FROM json_each(?1)))";
/// Joins the tracker's id and data for the series of a row `r`. If several trackers in the JSON list `?1` have the series, the one that it
/// was read on is preferred. `CROSS` keeps SQLite from starting with the members, which takes this subquery for each of them.
pub(super) const JOIN_MEMBER_OF_TRACKERS: &str = "CROSS JOIN members m ON m.series = r.series AND NOT m.former AND m.tracker = (
    SELECT o.tracker FROM members o JOIN json_each(?1) t ON t.value = o.tracker WHERE o.series = r.series AND NOT o.former ORDER BY o.tracker != r.tracker, t.key LIMIT 1)";
/// The same for all trackers.
pub(super) const JOIN_ORIGINAL_MEMBER: &str = "CROSS JOIN members m ON m.series = r.series AND NOT m.former AND m.tracker = (
    SELECT o.tracker FROM members o WHERE o.series = r.series AND NOT o.former ORDER BY o.tracker != r.tracker, o.tracker LIMIT 1)";

pub(super) fn parse_hidden_page(r: &Row) -> rusqlite::Result<HiddenPage> {
    Ok(HiddenPage { hash: ImageHash { bits: r.get(0)?, aspect_ratio: r.get(1)? }, thumbnail: r.get(2)?, pattern: r.get(3)? })
}
/// Reads the columns `chapter, name, page, offset, pages, finished` and the time.
fn parse_progress(r: &Row) -> rusqlite::Result<ChapterProgress> {
    Ok(ChapterProgress { chapter: r.get(0)?, name: r.get(1)?, page: r.get(2)?, page_offset: r.get(3)?, page_count: r.get(4)?, is_finished: r.get(5)?, read_at: r.get(6)? })
}

fn parse_reading_time(r: &Row) -> rusqlite::Result<ReadingTime> {
    Ok(ReadingTime { series: r.get(0)?, at: r.get(1)?, seconds: r.get(2)?, chapters: r.get(3)? })
}

fn record_reading(tx: &Connection, tracker: &str, item: &SeriesItem, r: &ChapterProgress, seconds: u32) -> Result<()> {
    let series = upsert_member(tx, tracker, item)?;
    let previous: Option<(bool, bool)> = tx
        .prepare_cached("SELECT finished, unread FROM marks WHERE series = ?1 AND chapter = ?2")?
        .query_row(params![series, r.chapter], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let is_new = r.is_finished && !previous.is_some_and(|(finished, unread)| finished && !unread);
    tx.prepare_cached(
        "INSERT INTO marks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8) ON CONFLICT DO UPDATE
         SET name = ?3, page = ?4, offset = ?5, pages = ?6, finished = max(finished, ?7), unread = unread AND NOT ?7, read_at = ?8",
    )?
    .execute(params![series, r.chapter, r.name, r.page, r.page_offset, r.page_count, r.is_finished, r.read_at])?;

    // Without pages, the chapter was only marked as read, and the history doesn't list it.
    if r.page_count == 0 {
        return Ok(());
    }
    let latest: Option<(i64, i64, bool)> = tx
        .prepare_cached("SELECT id, ended_at, finished FROM readings WHERE series = ?1 AND chapter = ?2 AND NOT continued ORDER BY ended_at DESC LIMIT 1")?
        .query_row(params![series, r.chapter], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?;
    match latest {
        Some((id, ended_at, _)) if r.read_at - ended_at < SESSION_GAP_SECONDS => tx
            .prepare_cached(
                "UPDATE readings SET name = ?2, page = ?3, offset = ?4, pages = ?5, finished = max(finished, ?6), chapters = chapters + ?7,
                 seconds = seconds + ?8, ended_at = max(ended_at, ?9) WHERE id = ?1",
            )?
            .execute(params![id, r.name, r.page, r.page_offset, r.page_count, r.is_finished, is_new, seconds, r.read_at])?,
        latest => {
            if let Some((id, _, false)) = latest {
                tx.execute("UPDATE readings SET continued = 1 WHERE id = ?1", [id])?;
            }
            let started_at = r.read_at - i64::from(seconds);
            tx.prepare_cached("INSERT INTO readings VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?11, ?12, ?13)")?.execute(params![
                random_id()?, series, tracker, r.chapter, r.name, r.page, r.page_offset, r.page_count, r.is_finished, is_new, seconds, started_at, r.read_at,
            ])?
        }
    };
    Ok(())
}

impl Store {
    pub fn record_reading(&self, tracker: &str, item: &SeriesItem, r: &ChapterProgress, seconds: u32) -> Result<()> {
        self.write_transaction(|tx| record_reading(tx, tracker, item, r, seconds))
    }
    /// How long each chapter of a series was read, in seconds.
    pub fn seconds_by_chapter(&self, tracker: &str, series: &str) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut rows = db.prepare_cached(concat!("SELECT chapter, sum(seconds) FROM readings WHERE series = ", series!(), " AND chapter IS NOT NULL GROUP BY chapter"))?;
        let times = rows.query_map([tracker, series], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(times)
    }
    /// The seconds per page in the latest finished readings of a series.
    pub fn recent_seconds_per_page(&self, tracker: &str, series: &str) -> Result<Vec<f64>> {
        let db = self.db();
        let mut rows = db.prepare(concat!(
            "SELECT seconds * 1.0 / pages FROM readings WHERE series = ", series!(), " AND chapter IS NOT NULL
             AND finished AND seconds > 0 AND pages > 0 ORDER BY ended_at DESC LIMIT 30"
        ))?;
        let times = rows.query_map([tracker, series], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(times)
    }
    /// How many seconds the last finished chapters of a series took.
    pub fn chapter_times(&self, tracker: &str, series: &str) -> Result<Vec<f64>> {
        let db = self.db();
        let mut rows = db.prepare_cached(concat!(
            "SELECT seconds * 1.0 FROM readings WHERE series = ", series!(), " AND chapter IS NOT NULL
             AND finished AND seconds > 0 AND pages > 0 ORDER BY ended_at DESC LIMIT 30"
        ))?;
        let times = rows.query_map([tracker, series], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(times)
    }
    /// Returns the last opened chapter of each series on these trackers, the most recent first. A chapter that was finished and then marked
    /// unread is not finished here.
    pub fn last_opened_chapters(&self, trackers: &[String], since: i64) -> Result<Vec<(i64, ChapterProgress)>> {
        let db = self.db();
        let mut q = db.prepare_cached(&format!(
            "SELECT chapter, name, page, offset, pages, finished AND NOT unread, read_at, series FROM marks WHERE pages > 0 AND read_at > ?2 AND series IN {SERIES_OF_TRACKERS}
             ORDER BY read_at DESC"
        ))?;
        let chapters: Vec<_> = q.query_map(params![to_json(&trackers)?, since], |r| Ok((r.get(7)?, parse_progress(r)?)))?.collect::<Result<_, _>>()?;
        let mut seen = HashSet::new();
        Ok(chapters.into_iter().filter(|(series, _)| seen.insert(*series)).collect())
    }
    /// Marks chapters as read without changing the page at which they were left.
    pub fn mark_chapters_read(&self, tracker: &str, item: &SeriesItem, chapters: &[ChapterProgress]) -> Result<()> {
        self.write_transaction(|tx| {
            let series = upsert_member(tx, tracker, item)?;
            let mut insert = tx.prepare(
                "INSERT INTO marks VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 0, ?7)
                 ON CONFLICT DO UPDATE SET finished = 1, unread = 0, read_at = iif(finished, read_at, ?7) WHERE NOT finished OR unread",
            )?;
            chapters.iter().try_for_each(|r| insert.execute(params![series, r.chapter, r.name, r.page, r.page_offset, r.page_count, r.read_at]).map(drop))?;
            Ok(())
        })
    }
    /// Adds chapters that were read on another device.
    pub fn import_readings(&self, tracker: &str, item: &SeriesItem, readings: &[ChapterProgress]) -> Result<()> {
        self.write_transaction(|tx| readings.iter().try_for_each(|r| record_reading(tx, tracker, item, r, 0)))
    }
    /// Marks chapters as unread. The history keeps their earlier readings.
    pub fn mark_chapters_unread(&self, tracker: &str, series: &str, chapters: &[String]) -> Result<()> {
        self.write_transaction(|tx| {
            let series = get_or_create_series(tx, tracker, series)?;
            let mut insert = tx.prepare(
                "INSERT INTO marks VALUES (?1, ?2, '', 0, 0, 0, 0, 1, ?3)
                 ON CONFLICT DO UPDATE SET page = 0, offset = 0, pages = 0, finished = 0, unread = 1, read_at = ?3",
            )?;
            chapters.iter().try_for_each(|chapter| insert.execute(params![series, chapter, now()]).map(drop))?;
            Ok(())
        })
    }
    /// Marks all read chapters except for one as unread for a reread. `clear_unread_marks` can restore them.
    pub fn start_reread(&self, tracker: &str, series: &str, except: Option<&str>) -> Result<()> {
        let sql = concat!("UPDATE marks SET page = 0, offset = 0, pages = 0, unread = 1, read_at = ?4 WHERE series = ", series!(), " AND chapter IS NOT ?3");
        self.db().execute(sql, params![tracker, series, except, now()])?;
        Ok(())
    }
    /// Changes the ids of chapters in everything that is stored about them. `renamed` has the old and new ids. Returns the downloads whose
    /// files have to be moved.
    pub fn rename_chapters(&self, tracker: &str, series: &str, renamed: &[(String, String)]) -> Result<Vec<MovedDownload>> {
        // Most series have no chapters with old ids.
        let of_series = concat!("series = ", series!());
        let of_tracker = "tracker = ?1 AND series = ?2";
        let queries = ["marks", "readings", "choices", "bookmarks", "favorite_pages", "page_marks", "rebuilt_pages"].map(|table| (table, "chapter", of_series)).into_iter();
        let queries = queries.chain([("downloads", "chapter", of_tracker), ("jobs", "key", of_tracker)]);
        // A few numbers inside of JSON may look like old ids too. Then nothing is found to change.
        let queries = queries.chain([("series_options", "options", of_series), ("library", "entry ->> '$.tracking.chapter'", of_tracker)]);
        let queries: Vec<_> = queries.map(|(table, id, condition)| format!("EXISTS (SELECT 1 FROM {table} WHERE {condition} AND ({id} GLOB '*v* c*' OR {id} GLOB '*.[0-9][0-9][0-9][0-9]*'))")).collect();
        let has_any: bool = self.db().query_row(&format!("SELECT {}", queries.join(" OR ")), [tracker, series], |r| r.get(0))?;
        if !has_any {
            return Ok(vec![]);
        }
        self.write_transaction(|tx| {
            let series_number = get_or_create_series(tx, tracker, series)?;
            rename_in_options(tx, series_number, renamed)?;
            let mut moved = vec![];
            for (old_id, new_id) in renamed {
                // The chapter may have marks under both ids.
                tx.execute(
                    &format!("INSERT INTO marks SELECT series, ?3, name, page, offset, pages, finished, unread, read_at FROM marks WHERE series = ?1 AND chapter = ?2 {MERGE_MARKS}"),
                    params![series_number, old_id, new_id],
                )?;
                tx.execute("DELETE FROM marks WHERE series = ?1 AND chapter = ?2", params![series_number, old_id])?;
                for table in ["readings", "bookmarks", "favorite_pages", "page_marks", "rebuilt_pages", "choices"] {
                    tx.execute(&format!("UPDATE OR IGNORE {table} SET chapter = ?3 WHERE series = ?1 AND chapter = ?2"), params![series_number, old_id, new_id])?;
                    tx.execute(&format!("DELETE FROM {table} WHERE series = ?1 AND chapter = ?2"), params![series_number, old_id])?;
                }
                let numbers = chapter_number(old_id).zip(chapter_number(new_id)).filter(|(old, new)| old != new);
                if let Some((old_number, new_number)) = numbers {
                    for table in ["marks", "readings", "bookmarks"] {
                        let sql = format!("UPDATE {table} SET name = replace(name, ?3, ?4) WHERE series = ?1 AND chapter = ?2");
                        tx.execute(&sql, params![series_number, new_id, old_number, new_number])?;
                    }
                    tx.execute(
                        "UPDATE favorite_pages SET page = json_set(page, '$.name', replace(json_extract(page, '$.name'), ?3, ?4)) WHERE series = ?1 AND chapter = ?2",
                        params![series_number, new_id, old_number, new_number],
                    )?;
                    // Other trackers have their own number.
                    if tracker == BUILT_IN {
                        let sql = "UPDATE library SET entry = json_set(entry, '$.tracking.chapter', ?4) WHERE tracker = ?1 AND series = ?2 AND json_extract(entry, '$.tracking.chapter') = ?3";
                        tx.execute(sql, [tracker, series, old_number, new_number])?;
                    }
                }
                moved.extend(move_chapter_download(tx, tracker, series, old_id, |record| {
                    let chapter = &mut record.chapter;
                    chapter.id = new_id.clone();
                    if let Some((old_number, new_number)) = numbers {
                        chapter.number = Some(new_number.to_owned());
                        chapter.name = chapter.name.replace(old_number, new_number);
                    }
                })?);
            }
            Ok(moved)
        })
    }
    /// The progress of a series' chapters, most recently opened first, and the ids of the chapters marked as unread.
    pub fn chapter_marks(&self, tracker: &str, series: &str) -> Result<(Vec<ChapterProgress>, HashSet<String>)> {
        let rows = self.chapter_marks_with_unread(tracker, series)?;
        let unread = rows.iter().filter(|(_, unread)| *unread).map(|(r, _)| r.chapter.clone()).collect();
        Ok((rows.into_iter().filter(|(r, unread)| !unread || r.page_count > 0).map(|(r, _)| r).collect(), unread))
    }
    /// The progress of a series' chapters and whether each is marked as unread. `read_at` is the time of the mark then.
    pub fn chapter_marks_with_unread(&self, tracker: &str, series: &str) -> Result<Vec<(ChapterProgress, bool)>> {
        let db = self.db();
        let mut q = db.prepare_cached(concat!("SELECT chapter, name, page, offset, pages, finished AND NOT unread, read_at, unread FROM marks WHERE series = ", series!(), " ORDER BY read_at DESC, chapter"))?;
        let rows = q.query_map([tracker, series], |r| Ok((parse_progress(r)?, r.get(7)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// Clears the marks of unread chapters, so that only the tracker's progress counts. With `restores`, chapters that were read before a
    /// reread are read again.
    pub fn clear_unread_marks(&self, tracker: &str, series: &str, restores: bool) -> Result<()> {
        self.write_transaction(|tx| {
            let Some(series) = find_series_number(tx, tracker, series)? else { return Ok(()) };
            if !restores {
                tx.execute("UPDATE marks SET finished = 0 WHERE series = ?1 AND unread AND finished", [series])?;
            }
            tx.execute("DELETE FROM marks WHERE series = ?1 AND unread AND pages = 0 AND NOT finished", [series])?;
            tx.execute("UPDATE marks SET unread = 0 WHERE series = ?1 AND unread", [series])?;
            Ok(())
        })
    }
    /// Gives chapters another name whose name is one of `previous`. In all of them, `{number}` stands for the number in the chapter's id.
    pub fn rename_numbered_chapters(&self, previous: &[String], name: &str) -> Result<()> {
        self.write_transaction(|tx| {
            for table in ["marks", "readings", "bookmarks"] {
                tx.execute(
                    &format!("UPDATE {table} SET name = replace(?2, '{{number}}', substr(chapter, 2)) WHERE name IN (SELECT replace(value, '{{number}}', substr(chapter, 2)) FROM json_each(?1))"),
                    params![to_json(&previous)?, name],
                )?;
            }
            Ok(())
        })
    }
    /// The readings of the series that these trackers have, newest first.
    pub fn history(&self, trackers: &[String], query: &HistoryQuery, skip: u32, limit: u32) -> Result<Vec<StoredReading>> {
        let db = self.db();
        let latest_condition = if query.latest_only { "AND r.id = (SELECT l.id FROM readings l WHERE l.series = r.series AND l.chapter IS NOT NULL AND NOT l.continued ORDER BY l.ended_at DESC, l.id LIMIT 1)" } else { "" };
        // The first condition on the series is redundant, but it is the only cheap one if most readings belong to other trackers. The plus keeps
        // SQLite from using it for another index than the one in the order of the result. The one with all matching titles keeps a search from
        // reading the title of a series again for each of its chapters.
        let title_condition = if query.title.is_empty() { "?2 = ''" } else {
            "+r.series IN (SELECT series FROM members WHERE tracker IN (SELECT value FROM json_each(?1)) AND instr(lower(json_extract(item, '$.title')), lower(?2)) > 0) AND instr(lower(json_extract(m.item, '$.title')), lower(?2)) > 0"
        };
        let mut q = db.prepare_cached(&format!(
            "SELECT r.chapter, r.name, r.page, r.offset, r.pages, r.finished, r.ended_at, r.id, m.tracker, m.item FROM readings r {JOIN_MEMBER_OF_TRACKERS}
             WHERE r.chapter IS NOT NULL AND NOT r.continued AND +r.series IN {SERIES_OF_TRACKERS} AND {title_condition} {latest_condition}
                 AND NOT (?5 AND r.finished) AND r.series NOT IN (SELECT value FROM json_each(?6))
             ORDER BY r.ended_at DESC, r.id LIMIT ?3 OFFSET ?4"
        ))?;
        let rows = q.query_map(params![to_json(&trackers)?, query.title, limit, skip, query.unfinished_only, to_json(&query.excluded_series)?], |r| Ok((parse_progress(r)?, r.get(7)?, r.get(8)?, r.get::<_, String>(9)?)))?;
        rows.map(|row| {
            let (reading, id, tracker, item) = row?;
            Ok(StoredReading { id, tracker, item: from_json(&item)?, reading })
        })
        .collect()
    }
    /// Clears the history of some chapters, one series, or all series. The reading time stays in the statistics, and chapters stay read.
    /// Returns the removed readings for `restore_history`.
    pub fn clear_history(&self, trackers: &[String], series: Option<(&str, &str)>, chapters: &[String], since: i64) -> Result<Vec<ReadingRow>> {
        self.write_transaction(|tx| {
            let series_number = match series {
                Some((tracker, id)) => match find_series_number(tx, tracker, id)? {
                    None => return Ok(vec![]),
                    series_number => series_number,
                },
                None => None,
            };
            let (trackers, chapters) = (to_json(&trackers)?, to_json(&chapters)?);
            let condition = format!("chapter IS NOT NULL AND ended_at >= ?4 AND (?2 IS NULL OR r.series = ?2) AND (?3 = '[]' OR chapter IN (SELECT value FROM json_each(?3))) AND r.series IN {SERIES_OF_TRACKERS}");
            let condition = (condition, params![trackers, series_number, chapters, since]);
            let removed = load_readings(tx, &condition.0, condition.1)?;
            tx.execute(&format!("DELETE FROM readings AS r WHERE {} AND seconds = 0 AND chapters = 0", condition.0), condition.1)?;
            tx.execute(&format!("UPDATE readings AS r SET chapter = NULL, name = '', page = 0, offset = 0, pages = 0, finished = 0 WHERE {}", condition.0), condition.1)?;
            Ok(removed)
        })
    }
    pub fn restore_history(&self, rows: &[ReadingRow]) -> Result<()> {
        self.write_transaction(|tx| rows.iter().try_for_each(|r| upsert_reading(tx, r)))
    }
    /// The tracker's id of each series and the time when it was last read.
    pub fn last_read_times(&self, tracker: &str) -> Result<Vec<(String, i64)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id, (SELECT ended_at FROM readings r WHERE r.series = m.series AND chapter IS NOT NULL ORDER BY ended_at DESC LIMIT 1) AS at FROM members m WHERE tracker = ?1 AND NOT former AND at IS NOT NULL")?;
        Ok(q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }
    pub fn reading_times(&self, trackers: &[String]) -> Result<Vec<ReadingTime>> {
        let db = self.db();
        let mut q = db.prepare(&format!(
            "SELECT series, ended_at, seconds, chapters FROM readings WHERE (seconds > 0 OR chapters > 0) AND series IN {SERIES_OF_TRACKERS}"
        ))?;
        Ok(q.query_map([to_json(&trackers)?], parse_reading_time)?.collect::<Result<_, _>>()?)
    }
    /// The reading times of these series.
    pub fn reading_times_of(&self, series: &HashSet<i64>) -> Result<Vec<ReadingTime>> {
        let db = self.db();
        let mut q = db.prepare_cached(
            "SELECT series, ended_at, seconds, chapters FROM readings WHERE (seconds > 0 OR chapters > 0) AND series IN (SELECT value FROM json_each(?1))",
        )?;
        Ok(q.query_map([to_json(series)?], parse_reading_time)?.collect::<Result<_, _>>()?)
    }
    /// The tracker and data of each series, from the first of these trackers that has it.
    pub fn items_by_series(&self, series: &[i64], trackers: &[String]) -> Result<HashMap<i64, (String, SeriesItem)>> {
        let db = self.db();
        // Later rows replace earlier ones in the map, so the preferred tracker comes last.
        let mut q = db.prepare_cached(
            "SELECT series, tracker, item FROM members JOIN json_each(?1) t ON t.value = tracker WHERE series IN (SELECT value FROM json_each(?2)) AND NOT former
             ORDER BY json_extract(item, '$.title') != '', t.key DESC",
        )?;
        let rows = q.query_map(params![to_json(&trackers)?, to_json(&series)?], |r| Ok((r.get(0)?, (r.get::<_, String>(1)?, r.get::<_, String>(2)?))))?;
        let items = rows.collect::<Result<HashMap<i64, _>, _>>()?;
        items.into_iter().map(|(series, (tracker, item))| Ok((series, (tracker, from_json(&item)?)))).collect()
    }
    pub fn reading_totals(&self, trackers: &[String], excluded_series: &HashSet<i64>) -> Result<ReadingTotals> {
        let condition = format!("series IN {SERIES_OF_TRACKERS} AND series NOT IN (SELECT value FROM json_each(?2))");
        let sql = format!(
            "SELECT (SELECT count(*) FROM marks WHERE finished AND {condition}),
                (SELECT count(*) FROM (SELECT series FROM marks WHERE (finished OR pages > 0) AND {condition} UNION SELECT series FROM readings WHERE {condition})),
                (SELECT coalesce(sum(seconds), 0) FROM readings WHERE {condition})"
        );
        let row = |r: &Row| Ok(ReadingTotals { chapter_count: r.get(0)?, series_count: r.get(1)?, seconds: r.get(2)? });
        Ok(self.db().query_row(&sql, [to_json(&trackers)?, to_json(excluded_series)?], row)?)
    }
    pub fn hidden_pages(&self) -> Result<Vec<HiddenPage>> {
        let db = self.db();
        let mut q = db.prepare("SELECT bits, aspect, picture, piece FROM hidden_pages ORDER BY added_at DESC, bits")?;
        Ok(q.query_map([], parse_hidden_page)?.collect::<Result<_, _>>()?)
    }
    pub fn add_hidden_page(&self, page: &HiddenPage, at: i64) -> Result<()> {
        self.db().execute(&format!("INSERT INTO hidden_pages (bits, aspect, picture, added_at, piece) VALUES (?1, ?2, ?3, ?4, ?5) {}", or_update(&["bits"], &["aspect", "picture", "added_at", "piece"])), params![page.hash.bits, page.hash.aspect_ratio, page.thumbnail, at, page.pattern])?;
        Ok(())
    }
    /// Returns the removed pages with the times when they were added.
    pub fn remove_hidden_pages(&self, hashes: &[ImageHash]) -> Result<Vec<(HiddenPage, i64)>> {
        self.write_transaction(|tx| {
            let mut q = tx.prepare("DELETE FROM hidden_pages WHERE bits = ?1 RETURNING bits, aspect, picture, piece, added_at")?;
            let mut removed = vec![];
            for hash in hashes {
                removed.extend(q.query_map([&hash.bits], |r| Ok((parse_hidden_page(r)?, r.get(4)?)))?.collect::<Result<Vec<_>, _>>()?);
            }
            Ok(removed)
        })
    }
    /// Whether more than one chapter was opened, so more than the first one that is open now.
    pub fn has_read_multiple_chapters(&self) -> Result<bool> {
        Ok(self.db().query_row("SELECT count(*) > 1 FROM (SELECT 1 FROM marks WHERE finished OR pages > 0 LIMIT 2)", [], |r| r.get(0))?)
    }
}

/// Loads readings for a backup, with the id at the tracker where each was read, or at the first one that has the series.
pub(super) fn load_readings(db: &Connection, condition: &str, values: &[&dyn rusqlite::ToSql]) -> Result<Vec<ReadingRow>> {
    let mut q = db.prepare(&format!(
        "SELECT r.id, m.tracker, m.id, chapter, name, page, offset, pages, finished, continued, chapters, seconds, started_at, ended_at
         FROM readings r {JOIN_ORIGINAL_MEMBER} WHERE {condition} ORDER BY r.ended_at, r.id"
    ))?;
    let rows = q.query_map(values, |r| {
        Ok(ReadingRow {
            id: r.get(0)?, tracker: r.get(1)?, series: r.get(2)?, chapter: r.get(3)?, name: r.get(4)?, page: r.get(5)?, offset: r.get(6)?, pages: r.get(7)?,
            finished: r.get(8)?, continued: r.get(9)?, chapters: r.get(10)?, seconds: r.get(11)?, started_at: r.get(12)?, ended_at: r.get(13)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
/// Adds a reading or merges it with the stored one: its chapter is restored if it was cleared from the history, and the longer duration
/// counts. The same reading can have another id if it is from before readings had ids.
pub(super) fn upsert_reading(db: &Connection, r: &ReadingRow) -> Result<()> {
    let series = get_or_create_series(db, &r.tracker, &r.series)?;
    db.prepare_cached(
        "INSERT INTO readings SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14
         WHERE NOT EXISTS (SELECT 1 FROM readings WHERE series = ?2 AND ended_at = ?14 AND started_at = ?13 AND chapter IS ?4 AND id != ?1
             AND (?4 IS NOT NULL OR tracker = ?3 AND seconds = ?12 AND chapters = ?11))
         ON CONFLICT DO UPDATE SET
             (chapter, name, page, offset, pages) = (SELECT excluded.chapter, excluded.name, excluded.page, excluded.offset, excluded.pages
                 WHERE excluded.chapter IS NOT NULL AND (readings.chapter IS NULL OR excluded.ended_at > readings.ended_at)
                 UNION ALL SELECT readings.chapter, readings.name, readings.page, readings.offset, readings.pages LIMIT 1),
             finished = max(finished, excluded.finished), continued = max(continued, excluded.continued), chapters = max(chapters, excluded.chapters),
             seconds = max(seconds, excluded.seconds), ended_at = max(ended_at, excluded.ended_at)
         WHERE excluded.finished > finished OR excluded.continued > continued OR excluded.chapters > chapters OR excluded.seconds > seconds OR excluded.ended_at > ended_at
             OR readings.chapter IS NULL AND excluded.chapter IS NOT NULL",
    )?
    .execute(params![r.id, series, r.tracker, r.chapter, r.name, r.page, r.offset, r.pages, r.finished, r.continued, r.chapters, r.seconds, r.started_at, r.ended_at])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn rereading_keeps_first_reading() {
        let core = Fixture::new().open();
        let trackers = ["one".to_owned()];
        let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        let read = |page: u32, finished: bool, at: i64| {
            let r = ChapterProgress { chapter: "c1".into(), name: "1".into(), page, page_offset: 0.0, page_count: 9, is_finished: finished, read_at: at };
            core.store.record_reading("one", &item, &r, 10).unwrap();
        };
        let list = || core.store.history(&trackers, &HistoryQuery::default(), 0, 10).unwrap().into_iter().map(|r| (r.reading.page, r.reading.is_finished, r.reading.read_at)).collect::<Vec<_>>();
        let day = |n: i64| 1_700_000_000 + n * 86_400;
        // A chapter that was read on two evenings is one reading.
        read(3, false, day(0));
        read(5, false, day(0) + 60);
        read(8, true, day(1));
        assert_eq!(list(), [(8, true, day(1))]);
        read(2, false, day(30));
        assert_eq!(list(), [(2, false, day(30)), (8, true, day(1))]);
        let mark = core.store.chapter_marks("one", "a").unwrap().0.remove(0);
        assert_eq!((mark.page, mark.is_finished), (2, true), "the page is the new one, and the chapter stays read");
        read(8, true, day(30) + 60);
        let totals = core.store.reading_totals(&trackers, &HashSet::new()).unwrap();
        assert_eq!((totals.chapter_count, totals.seconds), (1, 50));
        assert_eq!(core.store.reading_times(&trackers).unwrap().iter().map(|t| t.chapters).sum::<u32>(), 1);

        // Clearing the history keeps the totals.
        let removed = core.store.clear_history(&trackers, None, &[], 0).unwrap();
        assert!(list().is_empty());
        assert_eq!(core.store.reading_totals(&trackers, &HashSet::new()).unwrap(), totals);
        core.store.restore_history(&removed).unwrap();
        assert_eq!(list().len(), 2);
    }

    #[test]
    fn history_skips_readings_of_other_trackers_quickly() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        const READINGS: u32 = 2000;
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.store.record_reading("one", &item, &ChapterProgress { chapter: "c1".into(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 1 }, 10).unwrap();
        let copies = "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
            INSERT INTO readings SELECT i, series, tracker, 'c' || i, name, page, offset, pages, finished, continued, chapters, seconds, started_at, ended_at + i FROM n, (SELECT * FROM readings LIMIT 1)";
        core.store.db().execute(copies, [READINGS]).unwrap();
        let steps = Arc::new(AtomicU32::new(0));
        let counter = steps.clone();
        core.store.db().progress_handler(10, Some(move || { counter.fetch_add(10, Relaxed); false })).unwrap();
        assert!(core.store.history(&["two".to_owned()], &HistoryQuery { latest_only: true, ..Default::default() }, 0, 60).unwrap().is_empty());
        let steps = steps.load(Relaxed);
        assert!(steps < READINGS * 20, "{steps} steps of SQLite for {READINGS} readings");
    }
}
