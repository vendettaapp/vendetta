//! The SQLite database with everything that the app stores.

mod backup_tables;
mod cache;
mod change_log;
mod checkpoint;
mod downloads;
mod history;
mod jobs;
mod library;
mod local_files;
mod members;
mod migration_backup;
pub(crate) mod migration_progress;
mod migrations;
mod organization;
mod plugins;
mod releases;
mod renumbering;
mod set_aside;
mod settings;
mod sources;

pub(crate) use self::cache::PAGE_FRESH_SECONDS;
pub use self::change_log::{ActionScope, RowChange, begin_action};
pub use self::members::{JoinPlan, JoinedEntry};
pub use self::migration_backup::{LIBRARY_KEY, RESTORED_COPY, list_copies, random_id, restore_copy};
pub use self::history::{ReadingRow, ReadingTime};
pub use self::downloads::MovedDownload;
pub use self::jobs::{Job, JobKind, MAX_BACKOFF_SECONDS, NewJob, SourceBackoff};
pub use self::plugins::{InstalledTracker, StoredRepository};
pub use self::releases::ChapterListKey;
pub use self::set_aside::{count_series, fold_log};
pub use self::sources::{SourceRecord, StoredExtensionRepository};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::trace::{TraceEvent, TraceEventCodes};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result};
use crate::log::{LogArea, LogOption, is_recording, write_log_detail};
use crate::t;
pub(crate) use self::migrations::MIGRATIONS;

const PAGE_CACHE_MAX_AGE_SECONDS: i64 = 30 * 24 * 3600;
/// The database can only be locked by a connection that is still being closed, such as after the demo. With a slow disk that takes many
/// seconds, and waiting is better than failing to open the library.
const BUSY_TIMEOUT: Duration = Duration::from_secs(60);

pub struct Store {
    db: Mutex<Connection>,
    path: PathBuf,
    /// The library of each tracker as it was last loaded.
    library_cache: Mutex<HashMap<String, Arc<library::CachedLibrary>>>,
    changed_series: library::ChangedSeries,
    /// How many rows were written to the cache since the app started.
    cache_write_count: AtomicU32,
    /// Below `db`, because fields are dropped in order and its connection has to close first.
    checkpoints: Mutex<Option<checkpoint::Checkpoints>>,
    is_closed: AtomicBool,
    /// Whether each statement is logged, which the user can turn on.
    is_traced: AtomicBool,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
/// Whether `at` is less than this many seconds ago. A time in the future isn't: the clock was wrong when it was saved, and what waits for it
/// to pass could wait for years.
pub fn is_within(at: i64, seconds: i64) -> bool {
    (0..seconds).contains(&(now() - at))
}

/// Test builds that could sync devices left triggers in the database of a linked device. They call functions that this version doesn't have, so
/// every change would fail.
fn remove_sync_triggers(db: &Connection) -> Result<()> {
    let names: Vec<String> = db.prepare("SELECT name FROM sqlite_master WHERE type = 'trigger' AND name GLOB 'sync_*'")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(names.iter().try_for_each(|name| db.execute_batch(&format!("DROP TRIGGER {name}")))?)
}

/// Logs a statement without its values, which can be titles or logins.
fn log_statement(event: TraceEvent<'_>) {
    if let TraceEvent::Profile(statement, duration) = event {
        let sql = statement.sql().split_whitespace().collect::<Vec<_>>().join(" ");
        write_log_detail(LogOption::Database, LogArea::Library, format!("{:.1} ms: {sql}", duration.as_secs_f64() * 1000.0), None);
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(BUSY_TIMEOUT)?;
        // A deferred transaction that reads first and writes later fails at once if another connection wrote in between, whatever the timeout.
        db.set_transaction_behavior(TransactionBehavior::Immediate);
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        // See checkpoint.rs.
        db.pragma_update(None, "wal_autocheckpoint", 0)?;
        // 16 MB, because rows with random ids are spread over the whole file.
        db.pragma_update(None, "cache_size", -16_000)?;
        let version: usize = db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
        if version > MIGRATIONS.len() {
            return Err(CoreError::internal(t::errors::THIS_DATA_IS_FROM_A_NEWER_VERSION.get()));
        }
        if version > 0 {
            cache::prune(&db)?;
        }
        remove_sync_triggers(&db)?;
        let progress = if (1..MIGRATIONS.len()).contains(&version) { Some(migration_progress::begin(&mut db)?) } else { None };
        if version < MIGRATIONS.len() {
            if let Some(progress) = &progress {
                migration_backup::create(&db, path)?;
                progress.finish_copy();
            }
            // One transaction, so that an interrupted migration changes nothing.
            let tx = db.transaction()?;
            MIGRATIONS[version..].iter().try_for_each(|sql| tx.execute_batch(sql))?;
            tx.pragma_update(None, "user_version", MIGRATIONS.len() as i64)?;
            if let Some(progress) = &progress {
                progress.finish_statements();
            }
            tx.commit()?;
            db.progress_handler(0, None::<fn() -> bool>)?;
        }
        // Earlier versions could leave changes of the built-in library here, which are never sent.
        db.execute("DELETE FROM outbox WHERE tracker = ?1", [BUILT_IN])?;
        releases::prune(&db)?;
        // A series that the user removed can come back days later. Without its volumes and dates, it would look as if it was hardly read.
        for (table, exception) in [("failed_checks", ""), ("released_volumes", "AND NOT EXISTS (SELECT 1 FROM members m WHERE m.tracker = released_volumes.tracker AND m.id = released_volumes.series)")] {
            db.execute(&format!("DELETE FROM {table} WHERE NOT EXISTS (SELECT 1 FROM library l WHERE l.tracker = {table}.tracker AND l.series = {table}.series) {exception}"), [])?;
        }
        migration_backup::clean_up(path);
        let changed_series = library::ChangedSeries::default();
        change_log::install_triggers(&db, changed_series.clone())?;
        let used_series_filter: Vec<_> = [("series", "library"), ("series", "downloads"), ("series", "jobs"), ("id", "members")].iter()
            .map(|(id, table)| format!("AND series NOT IN (SELECT {id} FROM {table} WHERE tracker = ?2)"))
            .collect();
        db.execute(&format!("DELETE FROM source_series WHERE seen_at < ?1 {}", used_series_filter.join(" ")), params![now() - PAGE_CACHE_MAX_AGE_SECONDS, BUILT_IN])?;
        // After a migration, this copies the whole library into the database, which takes about a third of the time.
        let checkpoints = checkpoint::start(&mut db, path)?;
        if let Some(progress) = progress {
            progress.finish();
        }
        Ok(Self { db: Mutex::new(db), path: path.to_owned(), library_cache: Default::default(), changed_series, cache_write_count: AtomicU32::new(0), checkpoints: Mutex::new(Some(checkpoints)), is_closed: AtomicBool::new(false), is_traced: AtomicBool::new(false) })
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        let mut db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let should_trace = is_recording(LogOption::Database);
        if self.is_traced.swap(should_trace, Ordering::Relaxed) != should_trace {
            // Logging is no reason to fail.
            let _ = db.trace_v2(TraceEventCodes::SQLITE_TRACE_PROFILE, should_trace.then_some(log_statement));
        }
        db
    }
    /// Opens a connection with a read transaction for queries that take seconds with a large library. They would block all other calls through
    /// the shared connection.
    fn open_snapshot(&self) -> Result<Connection> {
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(CoreError::Cancelled);
        }
        let db = open_connection(&self.path)?;
        db.execute_batch("BEGIN")?;
        Ok(db)
    }
    /// The number of rows changed since the app started. It grows with every write.
    pub fn change_count(&self) -> u64 {
        self.db().total_changes()
    }
    /// Call this when the user leaves the app, because the next commit after a restart can wait for the disk.
    pub fn restart_log(&self) {
        self.checkpoints.lock().unwrap().iter().for_each(checkpoint::Checkpoints::restart_log);
    }
    /// Closes the connections, so that the file can be renamed. Later calls find an empty database without tables and fail.
    pub fn close(&self) -> Result<()> {
        self.is_closed.store(true, Ordering::Relaxed);
        // The connection has to close before the thread, see `Checkpoints`.
        *self.db.lock().unwrap_or_else(|e| e.into_inner()) = Connection::open_in_memory()?;
        drop(self.checkpoints.lock().unwrap().take());
        Ok(())
    }
    /// Runs `write` in one transaction, which is rolled back if it fails.
    fn write_transaction<T>(&self, write: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let result = write(&tx)?;
        tx.commit()?;
        Ok(result)
    }
}

/// Opens another connection to the same database.
fn open_connection(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(BUSY_TIMEOUT)?;
    // Not SQLite's default, with which each commit holds the write lock until the disk has it.
    db.pragma_update(None, "synchronous", "NORMAL")?;
    db.pragma_update(None, "wal_autocheckpoint", 0)?;
    Ok(db)
}

/// The end of an `INSERT` that updates the row if there already is one with the same key. `INSERT OR REPLACE` would delete the old row and
/// insert a new one, and triggers would take that for the end of the row.
fn or_update(key: &[&str], other_columns: &[&str]) -> String {
    let updates: Vec<_> = other_columns.iter().map(|c| format!("{c} = excluded.{c}")).collect();
    let action = if updates.is_empty() { "NOTHING".to_owned() } else { format!("UPDATE SET {}", updates.join(", ")) };
    format!("ON CONFLICT ({}) DO {action}", key.join(", "))
}

fn to_json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(CoreError::internal)
}
fn from_json<T: DeserializeOwned>(json: &str) -> Result<T> {
    serde_json::from_str(json).map_err(CoreError::internal)
}
