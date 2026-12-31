//! Installed plugins and the repositories they came from.

use rusqlite::{OptionalExtension, params};

use crate::error::Result;
use super::{Store, now};

pub struct InstalledTracker {
    pub id: String,
    pub version: String,
    pub sha256: String,
    pub repository: String,
}

pub struct StoredRepository {
    pub url: String,
    pub index: String,
    pub key: Option<String>,
    pub offered_key: Option<String>,
    pub checked_at: i64,
}

impl Store {
    pub fn trackers(&self) -> Result<Vec<InstalledTracker>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id, version, sha256, repository FROM trackers ORDER BY installed_at, id")?;
        let rows = q.query_map([], |r| Ok(InstalledTracker { id: r.get(0)?, version: r.get(1)?, sha256: r.get(2)?, repository: r.get(3)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// The trackers for which something is stored about a series with this id.
    pub fn trackers_with_series(&self, series: &str) -> Result<Vec<String>> {
        let db = self.db();
        let sql = [("series", "library"), ("id", "members"), ("series", "downloads")].map(|(id, table)| format!("SELECT tracker FROM {table} WHERE {id} = ?1")).join(" UNION ");
        let mut q = db.prepare(&sql)?;
        let rows = q.query_map([series], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// `sha256` is the checksum of the package, and `files` the checksum of the installed files.
    pub fn save_tracker(&self, id: &str, version: &str, sha256: &str, files: &str, repository: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO trackers (id, version, sha256, files, installed_at, repository) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (id) DO UPDATE SET version = excluded.version, sha256 = excluded.sha256, files = excluded.files, repository = excluded.repository",
            params![id, version, sha256, files, now(), repository],
        )?;
        Ok(())
    }
    /// The checksum of an installed tracker's files. A tracker from before checksums were stored gets `current`.
    pub fn files_checksum_or_set(&self, id: &str, current: &str) -> Result<Option<String>> {
        let db = self.db();
        let stored: Option<String> = db.query_row("SELECT files FROM trackers WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if stored.as_ref().is_some_and(String::is_empty) {
            db.execute("UPDATE trackers SET files = ?2 WHERE id = ?1", [id, current])?;
            return Ok(Some(current.to_owned()));
        }
        Ok(stored)
    }
    /// Sets the order of the trackers, which is that of their installation times.
    pub fn reorder_trackers(&self, ids: &[String]) -> Result<()> {
        self.write_transaction(|tx| {
            for (position, id) in ids.iter().enumerate() {
                tx.execute("UPDATE trackers SET installed_at = ?2 WHERE id = ?1", params![id, position as i64])?;
            }
            Ok(())
        })
    }
    /// Removes a tracker with its settings. What the user made stays for a new installation: the history, source links, bookmarks,
    /// categories and covers. `settings` are the keys of settings that only this tracker has.
    pub fn remove_tracker(&self, id: &str, settings: &[String]) -> Result<()> {
        self.write_transaction(|tx| {
            for table in ["library", "outbox", "source_chapters", "released_volumes", "http_cache", "page_cache", "mature"] {
                tx.execute(&format!("DELETE FROM {table} WHERE tracker = ?1"), [id])?;
            }
            for key in settings.iter().cloned().chain(["account", "last-account", "latest", "gone", "to-send"].map(|name| format!("{name}:{id}"))) {
                tx.execute("DELETE FROM settings WHERE key = ?1", [key])?;
            }
            tx.execute("DELETE FROM comment_series WHERE provider = ?1", [id])?;
            tx.execute("DELETE FROM trackers WHERE id = ?1", [id])?;
            Ok(())
        })
    }
    pub fn repositories(&self) -> Result<Vec<StoredRepository>> {
        let db = self.db();
        let mut q = db.prepare("SELECT url, contents, key, offered_key, checked_at FROM repositories ORDER BY rowid")?;
        let rows = q.query_map([], |r| {
            Ok(StoredRepository {
                url: r.get(0)?,
                index: r.get(1)?,
                key: r.get(2)?,
                offered_key: r.get(3)?,
                checked_at: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn save_repository(&self, r: &StoredRepository) -> Result<()> {
        self.db().execute(
            "INSERT INTO repositories VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (url) DO UPDATE SET
             contents = excluded.contents, key = excluded.key, offered_key = excluded.offered_key, checked_at = excluded.checked_at",
            params![r.url, r.index, r.key, r.offered_key, r.checked_at],
        )?;
        Ok(())
    }
    pub fn remove_repository(&self, url: &str) -> Result<()> {
        self.db().execute("DELETE FROM repositories WHERE url = ?1", [url])?;
        Ok(())
    }
}
