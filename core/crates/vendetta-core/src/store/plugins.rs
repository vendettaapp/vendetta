//! Installed plugins and the repositories they came from.

use rusqlite::params;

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
    pub fn save_tracker(&self, id: &str, version: &str, sha256: &str, repository: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO trackers (id, version, sha256, installed_at, repository) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (id) DO UPDATE SET version = excluded.version, sha256 = excluded.sha256, repository = excluded.repository",
            params![id, version, sha256, now(), repository],
        )?;
        Ok(())
    }
    /// They are listed in the order in which they came.
    pub fn order_trackers(&self, ids: &[String]) -> Result<()> {
        self.change(|tx| {
            for (place, id) in ids.iter().enumerate() {
                tx.execute("UPDATE trackers SET installed_at = ?2 WHERE id = ?1", params![id, place as i64])?;
            }
            Ok(())
        })
    }
    /// What the reader did themselves stays for when it comes back: the history, links to sources, bookmarks, categories and
    /// covers. `settings` are those that only it has.
    pub fn remove_tracker(&self, id: &str, settings: &[String]) -> Result<()> {
        self.change(|tx| {
            for table in ["library", "outbox", "source_chapters", "http_cache", "page_cache", "mature"] {
                tx.execute(&format!("DELETE FROM {table} WHERE tracker = ?1"), [id])?;
            }
            for key in settings.iter().cloned().chain(["account", "last-account", "latest"].map(|name| format!("{name}:{id}"))) {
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
