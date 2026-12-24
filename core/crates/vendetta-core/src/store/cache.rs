//! What can be fetched again.

use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use super::{PAGE_CACHE_SECONDS, Store, now};

/// Whoever leaves the app open for days doesn't pile up answers either.
const PRUNE_EVERY: u32 = 500;

pub(super) fn prune(db: &Connection) -> Result<()> {
    db.execute("DELETE FROM http_cache WHERE expires_at < ?1", [now()])?;
    db.execute("DELETE FROM page_cache WHERE stored_at < ?1", [now() - PAGE_CACHE_SECONDS])?;
    Ok(())
}

impl Store {
    pub fn clear_cache(&self, tracker: Option<&str>) -> Result<()> {
        let db = self.db();
        for table in ["http_cache", "page_cache"] {
            db.execute(&format!("DELETE FROM {table} WHERE ?1 IS NULL OR tracker = ?1"), [tracker])?;
        }
        // Deleting alone leaves the file as large as it was.
        if tracker.is_none() { db.execute_batch("VACUUM")? }
        Ok(())
    }
    /// In bytes.
    pub fn cache_size(&self) -> Result<i64> {
        let sql = "SELECT (SELECT coalesce(sum(length(body)), 0) FROM http_cache) + (SELECT coalesce(sum(length(value)), 0) FROM page_cache)";
        Ok(self.db().query_row(sql, [], |r| r.get(0))?)
    }
    pub fn http_cached(&self, tracker: &str, url: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db()
            .query_row(
                "SELECT body FROM http_cache WHERE tracker = ?1 AND url = ?2 AND expires_at > ?3",
                params![tracker, url, now()],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn cache_http(&self, tracker: &str, url: &str, body: &[u8], seconds: u32) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO http_cache VALUES (?1, ?2, ?3, ?4)",
            params![tracker, url, body, now() + i64::from(seconds)],
        )?;
        self.prune_sometimes()
    }
    /// The stored value and its age in seconds.
    pub fn page_cached(&self, tracker: &str, key: &str) -> Result<Option<(String, i64)>> {
        Ok(self
            .db()
            .query_row(
                "SELECT value, stored_at FROM page_cache WHERE tracker = ?1 AND key = ?2",
                [tracker, key],
                |r| Ok((r.get(0)?, now() - r.get::<_, i64>(1)?)),
            )
            .optional()?)
    }
    pub fn cache_page(&self, tracker: &str, key: &str, value: &str) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO page_cache VALUES (?1, ?2, ?3, ?4)",
            params![tracker, key, value, now()],
        )?;
        self.prune_sometimes()
    }
    fn prune_sometimes(&self) -> Result<()> {
        if self.cached.fetch_add(1, Ordering::Relaxed) % PRUNE_EVERY == PRUNE_EVERY - 1 { prune(&self.db()) } else { Ok(()) }
    }
}
