//! Caches of responses and pages, which can be fetched again.

use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use super::{PAGE_CACHE_MAX_AGE_SECONDS, Store, now};

/// Expired rows are also deleted after this many writes, for an app that stays open for days.
const PRUNE_INTERVAL: u32 = 500;
/// How long a cached page is recent enough at most to be used without a request.
pub(crate) const PAGE_FRESH_SECONDS: i64 = 600;

pub(super) fn prune(db: &Connection) -> Result<()> {
    // Those that expire later than any can were saved while the clock was wrong.
    db.execute("DELETE FROM http_cache WHERE expires_at NOT BETWEEN ?1 AND ?1 + ?2", [now(), PAGE_CACHE_MAX_AGE_SECONDS])?;
    db.execute("DELETE FROM page_cache WHERE stored_at < ?1", [now() - PAGE_CACHE_MAX_AGE_SECONDS])?;
    Ok(())
}

impl Store {
    pub fn clear_cache(&self, tracker: Option<&str>) -> Result<()> {
        let db = self.db();
        for table in ["http_cache", "page_cache"] {
            db.execute(&format!("DELETE FROM {table} WHERE ?1 IS NULL OR tracker = ?1"), [tracker])?;
        }
        // SQLite doesn't shrink the file when rows are deleted.
        if tracker.is_none() { db.execute_batch("VACUUM")? }
        Ok(())
    }
    /// In bytes.
    pub fn cache_size(&self) -> Result<i64> {
        let sql = "SELECT (SELECT coalesce(sum(length(body)), 0) FROM http_cache) + (SELECT coalesce(sum(length(value)), 0) FROM page_cache)";
        Ok(self.db().query_row(sql, [], |r| r.get(0))?)
    }
    pub fn cached_response(&self, tracker: &str, url: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .db()
            .query_row(
                "SELECT body FROM http_cache WHERE tracker = ?1 AND url = ?2 AND expires_at > ?3 AND expires_at <= ?3 + ?4",
                params![tracker, url, now(), PAGE_CACHE_MAX_AGE_SECONDS],
                |r| r.get(0),
            )
            .optional()?)
    }
    pub fn cache_response(&self, tracker: &str, url: &str, body: &[u8], seconds: u32) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO http_cache VALUES (?1, ?2, ?3, ?4)",
            params![tracker, url, body, now() + i64::from(seconds).min(PAGE_CACHE_MAX_AGE_SECONDS)],
        )?;
        self.prune_periodically()
    }
    /// The stored value and its age in seconds. One from the future counts as old, because the clock was wrong when it was saved.
    pub fn cached_page(&self, tracker: &str, key: &str) -> Result<Option<(String, i64)>> {
        Ok(self
            .db()
            .query_row(
                "SELECT value, stored_at FROM page_cache WHERE tracker = ?1 AND key = ?2",
                [tracker, key],
                |r| Ok((r.get(0)?, Some(now() - r.get::<_, i64>(1)?).filter(|age| *age >= 0).unwrap_or(PAGE_CACHE_MAX_AGE_SECONDS))),
            )
            .optional()?)
    }
    pub fn cache_page(&self, tracker: &str, key: &str, value: &str) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO page_cache VALUES (?1, ?2, ?3, ?4)",
            params![tracker, key, value, now()],
        )?;
        self.prune_periodically()
    }
    /// Everything that is cached is loaded again when it is shown the next time. It stays for when there is no connection.
    pub fn expire_cached_pages(&self) -> Result<()> {
        self.db().execute("UPDATE page_cache SET stored_at = stored_at - ?1", [PAGE_FRESH_SECONDS])?;
        Ok(())
    }
    /// Makes cached pages and chapter lists older by this many seconds.
    #[cfg(test)]
    pub fn backdate_cache(&self, seconds: i64) {
        let db = self.db();
        db.execute("UPDATE page_cache SET stored_at = stored_at - ?1", [seconds]).unwrap();
        db.execute("UPDATE release_lists SET checked_at = checked_at - ?1", [seconds]).unwrap();
    }
    fn prune_periodically(&self) -> Result<()> {
        if self.cache_write_count.fetch_add(1, Ordering::Relaxed) % PRUNE_INTERVAL == PRUNE_INTERVAL - 1 { prune(&self.db()) } else { Ok(()) }
    }
}
