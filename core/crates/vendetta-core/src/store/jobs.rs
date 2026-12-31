//! The queue of background jobs, and the sources that are skipped for a while after errors.

use std::collections::HashMap;

use rusqlite::{Row, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{CoreError, Result};
use crate::sources::SourceLink;
use super::{Store, from_json, now, to_json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobKind {
    /// Downloads a chapter. The key is the chapter.
    Download,
    /// Searches a source for a series.
    Link,
    /// Finds the next chapters of a series and downloads them. Added by the user if there is a key, otherwise by the app.
    AutoDownload,
    /// Reports the progress of a chapter to a server. The key is the chapter.
    ReportProgress,
}
impl JobKind {
    /// The name in the database, which must not change.
    pub fn stored_name(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Link => "link",
            Self::AutoDownload => "ready",
            Self::ReportProgress => "tell",
        }
    }
    /// Whether the job leads to downloaded chapters.
    pub fn is_download(self) -> bool {
        matches!(self, Self::Download | Self::AutoDownload)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub id: i64,
    pub kind: JobKind,
    pub tracker: String,
    pub series: String,
    pub key: String,
    /// The number of failed attempts.
    pub attempts: u32,
    /// Why the job was given up.
    pub failure: Option<CoreError>,
    /// When the job was done, for jobs whose result is checked later.
    pub done_at: Option<i64>,
    /// The lane that the job is waiting for although it could use an earlier one, as long as that one is backing off.
    pub lane: Option<String>,
    pub data: String,
}
/// A job to add. The tracker, series and key identify it.
pub struct NewJob {
    pub tracker: String,
    pub series: String,
    pub key: String,
    pub data: String,
}
impl NewJob {
    pub fn new(tracker: &str, series: &str, key: &str, data: &impl Serialize) -> Result<Self> {
        Ok(Self { tracker: tracker.into(), series: series.into(), key: key.into(), data: to_json(data)? })
    }
}
impl Job {
    pub fn is_pending(&self) -> bool {
        self.failure.is_none() && self.done_at.is_none()
    }
    pub fn parse_data<T: DeserializeOwned>(&self) -> Result<T> {
        from_json(&self.data)
    }
}

/// A source that isn't used for a while because it failed.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceBackoff {
    /// The number of failures in a row.
    pub attempts: u32,
    /// `None` if the user has to do something first.
    pub until: Option<i64>,
    pub error: CoreError,
}
/// No source is left alone for longer, whatever it asks for.
pub const MAX_BACKOFF_SECONDS: i64 = 24 * 3600;
impl SourceBackoff {
    /// One that ends later than any can comes from a clock that was wrong.
    pub fn is_active(&self) -> bool {
        self.until.is_none_or(|until| (1..=MAX_BACKOFF_SECONDS).contains(&(until - now())))
    }
}

const COLUMNS: &str = "id, kind, tracker, series, key, tries, failure, done_at, lane, data";

impl Store {
    /// Adds jobs at the end of the queue unless they are in it already. Returns how many were added.
    pub fn add_jobs(&self, kind: JobKind, jobs: &[NewJob]) -> Result<usize> {
        self.write_transaction(|tx| {
            let mut add = tx.prepare_cached(
                "INSERT OR IGNORE INTO jobs (kind, tracker, series, key, position, data) SELECT ?1, ?2, ?3, ?4, coalesce(max(position), 0) + 1, ?5 FROM jobs",
            )?;
            let mut count = 0;
            for job in jobs {
                count += add.execute(params![kind.stored_name(), job.tracker, job.series, job.key, job.data])?;
            }
            Ok(count)
        })
    }
    /// Adds a quick job at the start of the queue and replaces an existing one with the same key.
    pub fn replace_job(&self, kind: JobKind, job: &NewJob) -> Result<()> {
        self.replace_jobs(kind, std::slice::from_ref(job))
    }
    pub fn replace_jobs(&self, kind: JobKind, jobs: &[NewJob]) -> Result<()> {
        self.write_transaction(|tx| {
            let mut replace = tx.prepare_cached(
                "INSERT OR REPLACE INTO jobs (kind, tracker, series, key, position, data) SELECT ?1, ?2, ?3, ?4, coalesce(min(position), 0) - 1, ?5 FROM jobs",
            )?;
            jobs.iter().try_for_each(|job| replace.execute(params![kind.stored_name(), job.tracker, job.series, job.key, job.data]).map(drop))?;
            Ok(())
        })
    }
    /// The jobs of one series or all jobs, in the order of the queue.
    pub fn jobs(&self, series: Option<(&str, &str)>) -> Result<Vec<Job>> {
        let db = self.db();
        // The index starts with the kind.
        let condition = if series.is_some() { "kind IN ('download', 'link', 'ready', 'tell') AND tracker = ?1 AND series = ?2" } else { "?1 IS NULL AND ?2 IS NULL" };
        let mut q = db.prepare_cached(&format!("SELECT {COLUMNS} FROM jobs WHERE {condition} ORDER BY position"))?;
        let rows = q.query_map(params![series.map(|s| s.0), series.map(|s| s.1)], parse_row)?;
        rows.map(|r| r.map_err(Into::into).and_then(|(job, failure)| Ok(Job { failure: failure.as_deref().map(from_json).transpose()?, ..job }))).collect()
    }
    /// Saves a job unless the user removed it in the meantime, and returns whether it still exists. An automatic download that the user
    /// requested in the meantime stays requested.
    pub fn save_job(&self, job: &Job) -> Result<bool> {
        let failure = job.failure.as_ref().map(to_json).transpose()?;
        Ok(self.db().execute("UPDATE jobs SET tries = ?2, failure = ?3, done_at = ?4, lane = ?5,
            data = iif(json_extract(data, '$.by_itself') = 0, json_set(?6, '$.by_itself', json('false')), ?6) WHERE id = ?1", params![job.id, job.attempts, failure, job.done_at, job.lane, job.data])? > 0)
    }
    pub fn has_job(&self, id: i64) -> Result<bool> {
        Ok(self.db().prepare_cached("SELECT 1 FROM jobs WHERE id = ?1")?.exists([id])?)
    }
    pub fn remove_jobs(&self, ids: impl IntoIterator<Item = i64>) -> Result<()> {
        self.write_transaction(|tx| {
            let mut remove = tx.prepare_cached("DELETE FROM jobs WHERE id = ?1")?;
            ids.into_iter().try_for_each(|id| remove.execute([id]).map(|_| ())).map_err(Into::into)
        })
    }
    /// Moves a download to the start of the queue.
    pub fn prioritize_job(&self, tracker: &str, series: &str, key: &str) -> Result<()> {
        self.db().execute(
            "UPDATE jobs SET position = (SELECT min(position) FROM jobs) - 1, tries = 0 WHERE kind IN ('download', 'ready') AND tracker = ?1 AND series = ?2 AND key = ?3 AND failure IS NULL AND done_at IS NULL",
            [tracker, series, key],
        )?;
        Ok(())
    }
    /// Makes the failed jobs of one series or all failed jobs pending again.
    pub fn retry_jobs(&self, series: Option<(&str, &str)>) -> Result<()> {
        self.db().execute("UPDATE jobs SET tries = 0, failure = NULL, lane = NULL WHERE ?1 IS NULL OR (tracker = ?1 AND series = ?2)", params![series.map(|s| s.0), series.map(|s| s.1)])?;
        Ok(())
    }
    /// The source links of all series with jobs, preferred ones first.
    pub fn source_links_of_jobs(&self) -> Result<HashMap<(String, String), Vec<SourceLink>>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT tracker, id, link FROM links JOIN members USING (series) WHERE (tracker, id) IN (SELECT tracker, series FROM jobs) ORDER BY priority DESC")?;
        let rows = q.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), r.get::<_, String>(2)?)))?;
        let mut links: HashMap<_, Vec<_>> = HashMap::new();
        for row in rows {
            let (series, link) = row?;
            links.entry(series).or_default().push(from_json(&link)?);
        }
        Ok(links)
    }

    /// The sources that are backing off, by lane.
    pub fn source_backoffs(&self) -> Result<HashMap<String, SourceBackoff>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT lane, tries, until, why FROM resting")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?)))?;
        rows.map(|r| {
            let (lane, attempts, until, error) = r?;
            Ok((lane, SourceBackoff { attempts, until, error: from_json(&error)? }))
        }).collect()
    }
    pub fn back_off(&self, lane: &str, backoff: &SourceBackoff) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO resting (lane, tries, until, why) VALUES (?1, ?2, ?3, ?4)", params![lane, backoff.attempts, backoff.until, to_json(&backoff.error)?])?;
        Ok(())
    }
    /// Uses one source again, or all of them.
    pub fn clear_backoff(&self, lane: Option<&str>) -> Result<()> {
        self.db().execute("DELETE FROM resting WHERE ?1 IS NULL OR lane = ?1", [lane])?;
        Ok(())
    }
}

/// Reads `COLUMNS`. The second value is the JSON of the failure.
fn parse_row(r: &Row) -> rusqlite::Result<(Job, Option<String>)> {
    let kind = match r.get::<_, String>(1)?.as_str() {
        "link" => JobKind::Link,
        "ready" => JobKind::AutoDownload,
        "tell" => JobKind::ReportProgress,
        _ => JobKind::Download,
    };
    let job = Job { id: r.get(0)?, kind, tracker: r.get(2)?, series: r.get(3)?, key: r.get(4)?, attempts: r.get(5)?, failure: None, done_at: r.get(7)?, lane: r.get(8)?, data: r.get(9)? };
    Ok((job, r.get(6)?))
}
