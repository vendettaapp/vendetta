//! Progress of the database migration that runs when a new version of the app opens an old library. It can take many seconds with a large
//! library on a slow phone, so the apps show it.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags, Result};

use crate::log::{LogArea, LogLevel};
use super::MIGRATIONS;

/// When the migration started, and when its statements were done, while one is running.
static RUNNING: Mutex<Option<(Instant, Option<Instant>)>> = Mutex::new(None);
/// Both count thousands of instructions of SQLite's virtual machine. The total is an estimate from the number of rows.
static COMPLETED: AtomicU64 = AtomicU64::new(0);
static TOTAL: AtomicU64 = AtomicU64::new(1);
/// What each thousand instructions adds to `COMPLETED`.
static WEIGHT: AtomicU64 = AtomicU64::new(1);
/// The backup copy before the migration needs few instructions, but about a third of the time.
const COPY_WEIGHT: u64 = 10;
/// The share of the time after the last statement, when SQLite writes everything to the disk. It runs no instructions then.
const WRITING_SHARE: f64 = 0.4;

/// Progress of the running migration from 0 to 1, or nothing if none is running.
#[uniffi::export]
pub fn migration_progress() -> Option<f64> {
    let (started_at, writing_since) = (*running())?;
    let statements = (COMPLETED.load(Relaxed) as f64 / TOTAL.load(Relaxed) as f64).min(1.0) * (1.0 - WRITING_SHARE);
    Some(writing_since.map_or(statements, |since| writing_progress(statements, since - started_at, since.elapsed())))
}

/// The progress while SQLite writes, which nothing reports. The time is estimated from that of the statements, and the progress slows down
/// towards the end, so that it neither stands still nor is full too early if the disk takes longer.
fn writing_progress(start: f64, statements: Duration, writing: Duration) -> f64 {
    let expected = statements.as_secs_f64() * WRITING_SHARE / (1.0 - WRITING_SHARE);
    start + (1.0 - start) * (1.0 - (-2.0 * writing.as_secs_f64() / expected.max(0.001)).exp())
}

fn running() -> MutexGuard<'static, Option<(Instant, Option<Instant>)>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether opening the library would start a migration. Widgets and background tasks only get a few seconds from the system and should
/// not open the library then.
#[uniffi::export]
pub fn is_migration_pending(data_dir: String) -> bool {
    let path = Path::new(&data_dir).join("vendetta.db");
    let read_version = |db: Connection| db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0));
    path.exists() && Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).and_then(read_version).is_ok_and(|v| (1..MIGRATIONS.len() as i64).contains(&v))
}

/// Reports progress until it is dropped.
pub(super) struct MigrationProgress {
    started_at: Instant,
}

pub(super) fn begin(db: &mut Connection) -> Result<MigrationProgress> {
    // Before version 0.2, nearly all rows were in these two tables.
    let count_rows = |table: &str| db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).unwrap_or(0) as u64;
    let (chapters, hours) = (count_rows("history"), count_rows("reading_times"));
    TOTAL.store((180 * chapters + 115 * hours + COPY_WEIGHT * 6 * (chapters + hours)) / 1000 + 20, Relaxed);
    WEIGHT.store(COPY_WEIGHT, Relaxed);
    COMPLETED.store(0, Relaxed);
    let progress = MigrationProgress { started_at: Instant::now() };
    *running() = Some((progress.started_at, None));
    db.progress_handler(1000, Some(|| {
        COMPLETED.fetch_add(WEIGHT.load(Relaxed), Relaxed);
        false
    }))?;
    Ok(progress)
}

impl MigrationProgress {
    /// Call this between the backup copy and the migration itself.
    pub(super) fn finish_copy(&self) {
        WEIGHT.store(1, Relaxed);
    }
    /// Call this after the last statement, before the commit.
    pub(super) fn finish_statements(&self) {
        *running() = Some((self.started_at, Some(Instant::now())));
    }
    /// Call this once everything is on the disk.
    pub(super) fn finish(self) {
        let writing_seconds = (*running()).and_then(|(_, since)| since).map_or(0.0, |since| since.elapsed().as_secs_f64());
        crate::log::write_log(LogLevel::Normal, LogArea::Library, format!("Updated the library to version {} in {:.1} s, {writing_seconds:.1} s of it to write to the disk", MIGRATIONS.len(), self.started_at.elapsed().as_secs_f64()));
    }
}
impl Drop for MigrationProgress {
    fn drop(&mut self) {
        *running() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_while_writing_neither_jumps_nor_stops() {
        let at = |seconds: u64| writing_progress(0.5, Duration::from_secs(18), Duration::from_secs(seconds));
        assert_eq!(at(0), 0.5, "it continues where the statements ended");
        assert!((0.9..0.95).contains(&at(12)), "{}", at(12));
        let steps: Vec<_> = (0..24).map(|n| at(n + 1) - at(n)).collect();
        assert!(steps.iter().all(|step| (0.001..0.1).contains(step)), "{steps:?}");
        assert!(at(60) < 1.0);
    }
}
