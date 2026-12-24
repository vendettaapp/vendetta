//! SQLite. Everything the app remembers goes through here.

mod cache;
mod downloads;
mod files;
mod history;
mod library;
mod migrations;
mod plugins;
mod settings;
mod shelf;
mod sources;
mod tables;
mod twins;

pub use self::plugins::{InstalledTracker, StoredRepository};
pub use self::sources::StoredExtensions;

use std::path::Path;
use std::sync::atomic::AtomicU32;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, Transaction, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result};
use crate::t;
use self::migrations::MIGRATIONS;

const PAGE_CACHE_SECONDS: i64 = 30 * 24 * 3600;

pub struct Store {
    db: Mutex<Connection>,
    /// How often something was put in the cache since the app started.
    cached: AtomicU32,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: usize = db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? as usize;
        if version > MIGRATIONS.len() {
            return Err(CoreError::internal(t::errors::THIS_DATA_IS_FROM_A_NEWER_VERSION.get()));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = db.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        cache::prune(&db)?;
        let kept: Vec<_> = ["library", "history", "bookmarks", "links", "downloads"].iter()
            .map(|table| format!("AND series NOT IN (SELECT series FROM {table} WHERE tracker = ?2)"))
            .collect();
        db.execute(&format!("DELETE FROM source_series WHERE seen_at < ?1 {}", kept.join(" ")), params![now() - PAGE_CACHE_SECONDS, BUILT_IN])?;
        Ok(Self { db: Mutex::new(db), cached: AtomicU32::new(0) })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// All of it or nothing.
    fn change<T>(&self, change: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let result = change(&tx)?;
        tx.commit()?;
        Ok(result)
    }
}

fn text(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(CoreError::internal)
}
fn parse<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(CoreError::internal)
}
