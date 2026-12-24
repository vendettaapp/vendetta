//! The list of downloads.

use std::collections::HashSet;

use rusqlite::{OptionalExtension, params};

use crate::downloads::Wanted;
use crate::error::Result;
use super::{Store, parse, text};

impl Store {
    pub fn add_download(&self, w: &Wanted) -> Result<()> {
        self.db().execute(
            "INSERT OR IGNORE INTO downloads (tracker, series, chapter, waits, download) VALUES (?1, ?2, ?3, 1, ?4)",
            params![w.tracker, w.item.id, w.chapter.id, text(w)?],
        )?;
        Ok(())
    }
    /// Returns whether it is still there to save.
    pub fn save_download(&self, w: &Wanted) -> Result<bool> {
        let waits = !w.is_done && w.failure.is_none();
        let count = self.db().execute(
            "UPDATE downloads SET waits = ?4, download = ?5 WHERE tracker = ?1 AND series = ?2 AND chapter = ?3",
            params![w.tracker, w.item.id, w.chapter.id, waits, text(w)?],
        )?;
        Ok(count > 0)
    }
    pub fn remove_download(&self, w: &Wanted) -> Result<()> {
        self.db().execute("DELETE FROM downloads WHERE tracker = ?1 AND series = ?2 AND chapter = ?3", [&w.tracker, &w.item.id, &w.chapter.id])?;
        Ok(())
    }
    /// Of one tracker's series, or all.
    pub fn downloads(&self, of: Option<(&str, &str)>) -> Result<Vec<Wanted>> {
        let db = self.db();
        let mut q = db.prepare("SELECT download FROM downloads WHERE ?1 IS NULL OR (tracker = ?1 AND series = ?2) ORDER BY position")?;
        let rows = q.query_map(params![of.map(|o| o.0), of.map(|o| o.1)], |r| r.get::<_, String>(0))?;
        rows.map(|r| parse(&r?)).collect()
    }
    /// The tracker and id of each series that has a chapter here.
    pub fn downloaded(&self) -> Result<HashSet<(String, String)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT DISTINCT tracker, series FROM downloads WHERE NOT waits AND json_extract(download, '$.is_done')")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// Makes it the next one, whatever is being fetched.
    pub fn download_first(&self, tracker: &str, series: &str, chapter: &str) -> Result<()> {
        self.db().execute(
            "UPDATE downloads SET position = (SELECT min(position) FROM downloads) - 1 WHERE tracker = ?1 AND series = ?2 AND chapter = ?3 AND waits",
            [tracker, series, chapter],
        )?;
        Ok(())
    }
    pub fn next_download(&self) -> Result<Option<Wanted>> {
        let row: Option<String> = self.db().query_row("SELECT download FROM downloads WHERE waits ORDER BY position LIMIT 1", [], |r| r.get(0)).optional()?;
        row.as_deref().map(parse).transpose()
    }
}
