//! Links to sources, chapters matched by the user, and installed extensions.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result, SourceFault};
use crate::library::volumes::{Released, ReleasedVolume};
use crate::sources::{SourceBackend, SourceLink};
use crate::sources::extensions::InstalledExtension;
use crate::sources::chapter_matching::ChapterChoice;
use super::members::{get_or_create_series, series};
use super::{Store, from_json, now, or_update, to_json};

pub struct StoredExtensionRepository {
    pub url: String,
    pub name: String,
    /// SHA-256 of the certificate that signs its extensions.
    pub key: String,
    pub contents: Vec<u8>,
    pub checked_at: i64,
}

/// Why the source of a series didn't answer when it was last asked for chapters.
#[derive(Debug, Clone, PartialEq)]
pub struct FailedCheck {
    pub source_name: String,
    pub error: CoreError,
    pub failed_at: i64,
}

pub(super) fn add_source_link(db: &Connection, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
    db.execute(
        &format!("INSERT INTO links SELECT ?1, ?2, ?3, ?4, coalesce(max(priority), 0) + 1 FROM links WHERE series = ?1 {}", or_update(&["series", "source", "manga"], &["link", "priority"])),
        params![get_or_create_series(db, tracker, series)?, link.source, link.manga, to_json(link)?],
    )?;
    Ok(())
}

/// How the last requests to a source went.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceRecord {
    /// At most `COUNTED_REQUESTS`.
    pub request_count: u32,
    pub failed_count: u32,
    /// How long answers usually take. `None` if there was none.
    pub response_time: Option<Duration>,
}

/// How many requests the record of a source covers.
const COUNTED_REQUESTS: u32 = 30;

fn forget_failed_check(db: &Connection, tracker: &str, series: &str) -> Result<()> {
    db.prepare_cached("DELETE FROM failed_checks WHERE tracker = ?1 AND series = ?2")?.execute([tracker, series])?;
    Ok(())
}
/// An error that this version of the app can't read counts as one without details.
fn read_failed_check(row: &rusqlite::Row, first: usize) -> rusqlite::Result<FailedCheck> {
    let error = from_json(&row.get::<_, String>(first + 1)?).unwrap_or_else(|_| CoreError::source_fault(SourceFault::Unreachable));
    Ok(FailedCheck { source_name: row.get(first)?, error, failed_at: row.get(first + 2)? })
}

/// The columns that can contain URLs of images.
const IMAGE_URL_COLUMNS: [(&str, &str); 5] = [("links", "link"), ("library", "entry"), ("members", "item"), ("unwanted", "item"), ("comment_series", "item")];

impl Store {
    /// Stores the source links of series that were shown while browsing, so that they can be opened again.
    pub fn cache_source_links(&self, links: &[(String, SourceLink)]) -> Result<()> {
        self.write_transaction(|tx| {
            for (series, link) in links {
                tx.execute(
                    "INSERT INTO source_series (series, link, seen_at) VALUES (?1, ?2, ?3) ON CONFLICT (series) DO UPDATE SET link = ?2, seen_at = ?3",
                    params![series, to_json(link)?, now()],
                )?;
            }
            Ok(())
        })
    }
    pub fn cached_source_link(&self, series: &str) -> Result<Option<SourceLink>> {
        let link: Option<String> = self.db().query_row("SELECT link FROM source_series WHERE series = ?1", [series], |r| r.get(0)).optional()?;
        link.as_deref().map(from_json).transpose()
    }
    /// When each series was last checked for new chapters.
    pub fn chapter_check_times(&self) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, checked_at FROM source_series WHERE checked_at > 0")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn mark_chapters_checked(&self, series: &str) -> Result<()> {
        self.db().execute("UPDATE source_series SET checked_at = ?2 WHERE series = ?1", params![series, now()])?;
        Ok(())
    }
    pub fn source_links(&self, tracker: &str, series: &str) -> Result<Vec<SourceLink>> {
        let db = self.db();
        let mut q = db.prepare_cached(concat!("SELECT link FROM links WHERE series = ", series!(), " ORDER BY priority DESC"))?;
        let rows = q.query_map([tracker, series], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    /// Changes the start of image URLs from older versions of the app.
    pub fn replace_image_url_prefix(&self, old: &str, new: &str) -> Result<()> {
        self.write_transaction(|tx| {
            for (table, column) in IMAGE_URL_COLUMNS {
                tx.execute(&format!("UPDATE {table} SET {column} = replace({column}, ?1, ?2) WHERE instr({column}, ?1)"), [old, new])?;
            }
            Ok(())
        })
    }
    /// The names of the linked sources by series.
    pub fn linked_source_names(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        /// Skipping the rest of the link is much faster than parsing it.
        #[derive(Deserialize)]
        struct SourceName {
            source_name: String,
        }
        let db = self.db();
        let mut q = db.prepare("SELECT id, link FROM links JOIN members USING (series) WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut names: HashMap<_, HashSet<_>> = HashMap::new();
        for row in rows {
            let (series, link) = row?;
            names.entry(series).or_default().insert(from_json::<SourceName>(&link)?.source_name);
        }
        Ok(names)
    }
    /// The ids of the series with a linked source.
    pub fn series_with_links(&self, tracker: &str) -> Result<HashSet<String>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id FROM members m WHERE tracker = ?1 AND EXISTS (SELECT 1 FROM links l WHERE l.series = m.series)")?;
        Ok(q.query_map([tracker], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }
    /// The source links of all series, preferred ones first.
    pub fn all_source_links(&self, tracker: &str) -> Result<Vec<(String, SourceLink)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id, link FROM links JOIN members USING (series) WHERE tracker = ?1 ORDER BY id, priority DESC")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(series, link)| Ok((series, from_json(&link)?)))).collect()
    }
    pub fn add_source_link(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
        self.write_transaction(|tx| {
            add_source_link(tx, tracker, series, link)?;
            forget_failed_check(tx, tracker, series)
        })
    }
    pub fn remove_source_link(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
        self.write_transaction(|tx| {
            for table in ["links", "choices"] {
                tx.execute(
                    &format!(concat!("DELETE FROM {} WHERE series = ", series!(), " AND source = ?3 AND manga = ?4"), table),
                    [tracker, series, &link.source, &link.manga],
                )?;
            }
            forget_failed_check(tx, tracker, series)
        })
    }
    /// Copies what is known about the chapters of one page of a source to another page of the same source, such as the user's matches.
    pub fn copy_chapter_matches(&self, tracker: &str, series: &str, from: &SourceLink, to: &SourceLink) -> Result<()> {
        self.db().execute(
            concat!(
                "INSERT OR IGNORE INTO choices (series, source, manga, chapter, picked, tracker_number, source_number, chosen_at)
                 SELECT series, source, ?5, chapter, picked, tracker_number, source_number, chosen_at FROM choices
                 WHERE series = ", series!(), " AND source = ?3 AND manga = ?4 ORDER BY chosen_at, rowid"
            ),
            [tracker, series, &from.source, &from.manga, &to.manga],
        )?;
        Ok(())
    }
    /// Notes that `source_name` failed for each of the series, with the same error.
    pub fn save_failed_checks(&self, tracker: &str, failed: &[(&str, &str)], error: &CoreError) -> Result<()> {
        let error = to_json(error)?;
        self.write_transaction(|tx| {
            let mut save = tx.prepare_cached("INSERT OR REPLACE INTO failed_checks (tracker, series, source_name, error, failed_at) VALUES (?1, ?2, ?3, ?4, ?5)")?;
            for (series, source_name) in failed {
                save.execute(params![tracker, series, source_name, error, now()])?;
            }
            Ok(())
        })
    }
    pub fn forget_failed_check(&self, tracker: &str, series: &str) -> Result<()> {
        forget_failed_check(&self.db(), tracker, series)
    }
    /// All failed checks by tracker and series.
    pub fn failed_checks(&self) -> Result<HashMap<(String, String), FailedCheck>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT tracker, series, source_name, error, failed_at FROM failed_checks")?;
        let rows = q.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), read_failed_check(r, 2)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn failed_check(&self, tracker: &str, series: &str) -> Result<Option<FailedCheck>> {
        let sql = "SELECT source_name, error, failed_at FROM failed_checks WHERE tracker = ?1 AND series = ?2";
        Ok(self.db().query_row(sql, [tracker, series], |r| read_failed_check(r, 0)).optional()?)
    }
    /// How many series of a tracker had their sources asked since `time` and got an answer.
    pub fn answered_check_count(&self, tracker: &str, time: i64) -> Result<u32> {
        let sql = if tracker == BUILT_IN { "SELECT count(*) FROM source_series WHERE checked_at >= ?2 AND ?1 != ''" } else { "SELECT count(*) FROM source_chapters WHERE tracker = ?1 AND checked_at >= ?2" };
        Ok(self.db().query_row(sql, params![tracker, time], |r| r.get(0))?)
    }
    /// Saves which chapter of a source belongs to a tracker's chapter. `numbers` are for guessing the chapters after it.
    pub fn save_chapter_match(
        &self,
        tracker: &str,
        series: &str,
        link: &SourceLink,
        chapter: &str,
        picked: &str,
        numbers: Option<ChapterChoice>,
        time: i64,
    ) -> Result<()> {
        let (tracker_number, source_number) = numbers.map(|n| (n.tracker_chapter, n.source_chapter)).unzip();
        self.write_transaction(|tx| {
            tx.execute(
                &format!("INSERT INTO choices VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) {}", or_update(&["series", "source", "manga", "chapter"], &["picked", "tracker_number", "source_number", "chosen_at"])),
                params![get_or_create_series(tx, tracker, series)?, link.source, link.manga, chapter, picked, tracker_number, source_number, time],
            )?;
            Ok(())
        })
    }
    pub fn chapter_match(&self, tracker: &str, series: &str, link: &SourceLink, chapter: &str) -> Result<Option<String>> {
        let sql = concat!("SELECT picked FROM choices WHERE series = ", series!(), " AND source = ?3 AND manga = ?4 AND chapter = ?5");
        Ok(self.db().query_row(sql, [tracker, series, &link.source, &link.manga, chapter], |r| r.get(0)).optional()?)
    }
    /// The numbers of the matched chapters, newest last.
    pub fn chapter_matches(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<Vec<ChapterChoice>> {
        let db = self.db();
        let mut q = db.prepare(concat!(
            "SELECT tracker_number, source_number FROM choices WHERE series = ", series!(), " AND source = ?3 AND manga = ?4
             AND tracker_number IS NOT NULL ORDER BY chosen_at, rowid"
        ))?;
        let rows = q.query_map([tracker, series, &link.source, &link.manga], |r| {
            Ok(ChapterChoice { tracker_chapter: r.get(0)?, source_chapter: r.get(1)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// Adds a request to the record of a source.
    pub fn record_request(&self, backend: SourceBackend, source: &str, response_time: Duration, has_failed: bool) -> Result<()> {
        let milliseconds = (!has_failed).then(|| response_time.as_millis() as i64);
        self.db().prepare_cached(
            "INSERT INTO source_records (place, source, failures, request_count, response_time) VALUES (?1, ?2, ?3, 1, ?4)
             ON CONFLICT DO UPDATE SET failures = ((failures << 1) | ?3) & ((1 << ?5) - 1), request_count = min(request_count + 1, ?5),
             response_time = CASE WHEN ?4 IS NULL THEN response_time WHEN response_time IS NULL THEN ?4 ELSE (response_time * 3 + ?4) / 4 END",
        )?.execute(params![backend.stored_name(), source, has_failed, milliseconds, COUNTED_REQUESTS])?;
        Ok(())
    }
    /// The records of all sources at a place, by their ids.
    pub fn source_records(&self, backend: SourceBackend) -> Result<HashMap<String, SourceRecord>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT source, failures, request_count, response_time FROM source_records WHERE place = ?1")?;
        let rows = q.query_map([backend.stored_name()], |r| {
            let response_time = r.get::<_, Option<i64>>(3)?.map(|ms| Duration::from_millis(ms.max(0) as u64));
            Ok((r.get(0)?, SourceRecord { failed_count: r.get::<_, i64>(1)?.count_ones(), request_count: r.get(2)?, response_time }))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// In the order they were added.
    pub fn extension_repositories(&self) -> Result<Vec<StoredExtensionRepository>> {
        let db = self.db();
        let mut q = db.prepare("SELECT url, name, key, contents, checked_at FROM extension_repositories ORDER BY rowid")?;
        let rows = q.query_map([], |r| {
            Ok(StoredExtensionRepository { url: r.get(0)?, name: r.get(1)?, key: r.get(2)?, contents: r.get(3)?, checked_at: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn save_extension_repository(&self, r: &StoredExtensionRepository) -> Result<()> {
        self.db().execute(
            "INSERT INTO extension_repositories VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (url) DO UPDATE SET name = ?2, key = ?3, contents = ?4, checked_at = ?5",
            params![r.url, r.name, r.key, r.contents, r.checked_at],
        )?;
        Ok(())
    }
    pub fn remove_extension_repository(&self, url: &str) -> Result<()> {
        self.db().execute("DELETE FROM extension_repositories WHERE url = ?1", [url])?;
        Ok(())
    }
    pub fn extensions(&self) -> Result<Vec<InstalledExtension>> {
        let db = self.db();
        let mut q = db.prepare("SELECT extension FROM extensions")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    pub fn save_extension(&self, e: &InstalledExtension) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO extensions VALUES (?1, ?2)", params![e.package, to_json(e)?])?;
        Ok(())
    }
    pub fn remove_extension(&self, package: &str) -> Result<()> {
        self.db().execute("DELETE FROM extensions WHERE package = ?1", [package])?;
        Ok(())
    }
    /// When the linked source was last checked for each series whose tracker doesn't provide the latest chapter.
    pub fn source_check_times(&self, tracker: &str) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, checked_at FROM source_chapters WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// Returns whether it changed.
    pub fn save_released(&self, tracker: &str, series: &str, released: &Released) -> Result<bool> {
        let (db, key) = (self.db(), [tracker, series]);
        let count = if *released == Released::default() {
            db.prepare_cached("DELETE FROM released_volumes WHERE tracker = ?1 AND series = ?2")?.execute(key)?
        } else {
            let sql = "INSERT INTO released_volumes (tracker, series, volumes, dates) VALUES (?1, ?2, ?3, ?4)
                       ON CONFLICT DO UPDATE SET volumes = ?3, dates = ?4 WHERE volumes != ?3 OR dates != ?4";
            db.prepare_cached(sql)?.execute(params![tracker, series, to_json(&released.volumes)?, to_json(&released.dates)?])?
        };
        Ok(count > 0)
    }
    /// Empty if the numbers don't start again in the volumes, or if this isn't known yet.
    pub fn released_volumes(&self, tracker: &str, series: &str) -> Result<Vec<ReleasedVolume>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT volumes FROM released_volumes WHERE tracker = ?1 AND series = ?2")?;
        let volumes: Option<String> = q.query_row([tracker, series], |r| r.get(0)).optional()?;
        volumes.map_or(Ok(vec![]), |json| from_json(&json))
    }
    /// Clears the source's latest chapter, so that the next update of the library fetches it again.
    pub fn clear_latest_source_chapter(&self, tracker: &str, series: &str) -> Result<()> {
        self.save_released(tracker, series, &Released::default())?;
        self.db().execute("UPDATE source_chapters SET chapter = NULL, updated_at = NULL, checked_at = 0 WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        Ok(())
    }
    pub fn save_latest_source_chapter(&self, tracker: &str, series: &str, latest: Option<(String, String)>) -> Result<()> {
        let (chapter, date) = latest.unzip();
        self.db().execute("INSERT OR REPLACE INTO source_chapters VALUES (?1, ?2, ?3, ?4, ?5)", params![tracker, series, chapter, date, now()])?;
        Ok(())
    }
}
