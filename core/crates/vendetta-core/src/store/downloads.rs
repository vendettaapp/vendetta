//! Downloaded chapters.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};

use crate::downloads::DownloadRecord;
use crate::error::{CoreError, Result};
use crate::model::SeriesItem;
use super::{Store, from_json, to_json};

/// A download whose series or chapter got another id, so that its folder has another name. `new` is missing if there already was one.
#[derive(Debug, Clone)]
pub struct MovedDownload {
    pub old: DownloadRecord,
    pub new: Option<DownloadRecord>,
}

/// Moves the downloads and jobs of a series to another id of the same tracker.
pub(super) fn move_downloads(db: &Connection, tracker: &str, old: &str, new: &str) -> Result<Vec<MovedDownload>> {
    let mut records = db.prepare_cached("SELECT download FROM downloads WHERE tracker = ?1 AND series = ?2 UNION ALL SELECT data FROM jobs WHERE kind = 'download' AND tracker = ?1 AND series = ?2")?;
    let records = records.query_map([tracker, old], |r| r.get::<_, String>(0))?.map(|r| from_json::<DownloadRecord>(&r?)).collect::<Result<Vec<_>>>()?;
    let is_downloaded = "SELECT chapter FROM downloads WHERE tracker = ?1 AND series = ?2";
    // A finished download replaces one that is still pending.
    db.execute(&format!("DELETE FROM jobs WHERE kind = 'download' AND tracker = ?1 AND series = ?3 AND key IN ({is_downloaded})"), [tracker, old, new])?;
    let mut chapters = db.prepare_cached(&format!("{is_downloaded} UNION SELECT key FROM jobs WHERE kind = 'download' AND tracker = ?1 AND series = ?2"))?;
    let existing: HashSet<String> = chapters.query_map([tracker, new], |r| r.get(0))?.collect::<Result<_, _>>()?;

    db.execute("UPDATE OR IGNORE downloads SET series = ?3, download = json_set(download, '$.item.id', ?3) WHERE tracker = ?1 AND series = ?2", [tracker, old, new])?;
    db.execute("DELETE FROM downloads WHERE tracker = ?1 AND series = ?2", [tracker, old])?;
    // The jobs get new ids, so that one that is running now doesn't finish under the old series.
    db.execute(
        "INSERT OR IGNORE INTO jobs (kind, tracker, series, key, position, tries, failure, done_at, lane, data)
         SELECT kind, tracker, ?3, key, position, tries, failure, done_at, lane, iif(json_extract(data, '$.item.id') IS NULL, data, json_set(data, '$.item.id', ?3)) FROM jobs
         WHERE tracker = ?1 AND series = ?2 AND NOT (kind = 'download' AND key IN (SELECT chapter FROM downloads WHERE tracker = ?1 AND series = ?3))",
        [tracker, old, new],
    )?;
    db.execute("DELETE FROM jobs WHERE tracker = ?1 AND series = ?2", [tracker, old])?;
    Ok(records.into_iter().map(|record| {
        let moved = || DownloadRecord { item: SeriesItem { id: new.to_owned(), ..record.item.clone() }, ..record.clone() };
        MovedDownload { new: (!existing.contains(&record.chapter.id)).then(moved), old: record }
    }).collect())
}

/// Moves the download of a chapter, or the job for it, to another chapter id. A finished download is kept over one that is still pending.
pub(super) fn move_chapter_download(db: &Connection, tracker: &str, series: &str, old_id: &str, rename: impl FnOnce(&mut DownloadRecord)) -> Result<Option<MovedDownload>> {
    let find = |sql: &str, chapter: &str| Ok::<_, CoreError>(db.query_row(sql, [tracker, series, chapter], |r| r.get::<_, String>(0)).optional()?);
    let (downloads, jobs) = ("SELECT download FROM downloads WHERE tracker = ?1 AND series = ?2 AND chapter = ?3", "SELECT data FROM jobs WHERE kind = 'download' AND tracker = ?1 AND series = ?2 AND key = ?3");
    let (is_downloaded, old) = match find(downloads, old_id)? {
        Some(old) => (true, old),
        None => match find(jobs, old_id)? {
            Some(old) => (false, old),
            None => return Ok(None),
        },
    };
    let old: DownloadRecord = from_json(&old)?;
    let mut new = old.clone();
    rename(&mut new);
    let new_id = new.chapter.id.as_str();
    let is_replaced = find(downloads, new_id)?.is_none() && (is_downloaded || find(jobs, new_id)?.is_none());
    if is_replaced && is_downloaded {
        db.execute("DELETE FROM jobs WHERE kind = 'download' AND tracker = ?1 AND series = ?2 AND key = ?3", [tracker, series, new_id])?;
        db.execute("INSERT INTO downloads (tracker, series, chapter, download) VALUES (?1, ?2, ?3, ?4)", params![tracker, series, new_id, to_json(&new)?])?;
    } else if is_replaced {
        // The job gets a new id, so that it doesn't finish under the old chapter if it is running now.
        db.execute(
            "INSERT INTO jobs (kind, tracker, series, key, position, tries, failure, done_at, lane, data)
             SELECT kind, tracker, series, ?4, position, tries, failure, done_at, lane, json_set(data, '$.chapter', json(?5), '$.from', json(?6)) FROM jobs
             WHERE kind = 'download' AND tracker = ?1 AND series = ?2 AND key = ?3",
            params![tracker, series, old_id, new_id, to_json(&new.chapter)?, to_json(&new.source)?],
        )?;
    }
    db.execute("DELETE FROM downloads WHERE tracker = ?1 AND series = ?2 AND chapter = ?3", [tracker, series, old_id])?;
    db.execute("DELETE FROM jobs WHERE kind = 'download' AND tracker = ?1 AND series = ?2 AND key = ?3", [tracker, series, old_id])?;
    Ok(Some(MovedDownload { new: is_replaced.then_some(new), old }))
}

impl Store {
    /// Replaces a finished job with its download. Returns false if the job was removed in the meantime.
    pub fn finish_download(&self, job: i64, w: &DownloadRecord) -> Result<bool> {
        self.write_transaction(|tx| {
            let by_itself: Option<Option<bool>> = tx.query_row("DELETE FROM jobs WHERE id = ?1 RETURNING json_extract(data, '$.by_itself')", [job], |r| r.get(0)).optional()?;
            let Some(by_itself) = by_itself else { return Ok(false) };
            // The user may have requested an automatic download while it was running.
            let w = &DownloadRecord { is_automatic: w.is_automatic && by_itself != Some(false), ..w.clone() };
            tx.execute(
                "INSERT OR REPLACE INTO downloads (tracker, series, chapter, download) VALUES (?1, ?2, ?3, ?4)",
                params![w.tracker, w.item.id, w.chapter.id, to_json(w)?],
            )?;
            Ok(true)
        })
    }
    /// Marks downloads and download jobs as requested by the user, so that they aren't deleted automatically.
    pub fn mark_downloads_requested(&self, tracker: &str, series: &str, chapters: &[&str]) -> Result<()> {
        self.write_transaction(|tx| {
            for (table, column, data) in [("downloads", "chapter", "download"), ("jobs", "key", "data")] {
                let mut update = tx.prepare_cached(&format!(
                    "UPDATE {table} SET {data} = json_set({data}, '$.by_itself', json('false')) WHERE tracker = ?1 AND series = ?2 AND {column} = ?3 AND json_extract({data}, '$.by_itself')",
                ))?;
                chapters.iter().try_for_each(|c| update.execute([tracker, series, c]).map(|_| ()))?;
            }
            Ok(())
        })
    }
    pub fn remove_download(&self, w: &DownloadRecord) -> Result<()> {
        self.db().execute("DELETE FROM downloads WHERE tracker = ?1 AND series = ?2 AND chapter = ?3", [&w.tracker, &w.item.id, &w.chapter.id])?;
        Ok(())
    }
    /// The downloads of one series, or all.
    pub fn downloads(&self, series: Option<(&str, &str)>) -> Result<Vec<DownloadRecord>> {
        let db = self.db();
        // One condition for both would keep SQLite from using the index.
        let condition = if series.is_some() { "tracker = ?1 AND series = ?2" } else { "?1 IS NULL AND ?2 IS NULL" };
        let mut q = db.prepare_cached(&format!("SELECT download FROM downloads WHERE {condition} ORDER BY position"))?;
        let rows = q.query_map(params![series.map(|s| s.0), series.map(|s| s.1)], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    /// The tracker and id of each series with a downloaded chapter.
    pub fn series_with_downloads(&self) -> Result<HashSet<(String, String)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT DISTINCT tracker, series FROM downloads")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// The size of all downloads in bytes.
    pub fn downloads_size(&self) -> Result<u64> {
        let size: i64 = self.db().query_row("SELECT coalesce(sum(json_extract(download, '$.size')), 0) FROM downloads", [], |r| r.get(0))?;
        Ok(size.max(0) as u64)
    }
}
