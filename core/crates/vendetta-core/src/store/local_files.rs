//! Comics that the user added as files.

use rusqlite::{OptionalExtension, params};

use crate::error::Result;
use crate::sources::local_files::{StoredLocalChapter, StoredLocalSeries};
use super::{Store, from_json, to_json};

impl Store {
    pub fn local_series(&self) -> Result<Vec<StoredLocalSeries>> {
        let db = self.db();
        let mut q = db.prepare("SELECT data FROM own_series")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    pub fn local_chapters(&self) -> Result<Vec<StoredLocalChapter>> {
        let db = self.db();
        let mut q = db.prepare("SELECT data FROM own_chapters")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    pub fn local_chapter(&self, id: &str) -> Result<Option<StoredLocalChapter>> {
        let data: Option<String> = self.db().query_row("SELECT data FROM own_chapters WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        data.as_deref().map(from_json).transpose()
    }
    /// Series without chapters are deleted, too.
    pub fn save_local_files(&self, series: &[StoredLocalSeries], chapters: &[StoredLocalChapter], removed_chapter_ids: &[String]) -> Result<()> {
        self.write_transaction(|tx| {
            for s in series {
                tx.execute("INSERT OR REPLACE INTO own_series VALUES (?1, ?2)", params![s.id, to_json(s)?])?;
            }
            for c in chapters {
                tx.execute("INSERT OR REPLACE INTO own_chapters VALUES (?1, ?2, ?3)", params![c.id, c.series, to_json(c)?])?;
            }
            for id in removed_chapter_ids {
                tx.execute("DELETE FROM own_chapters WHERE id = ?1", [id])?;
            }
            tx.execute("DELETE FROM own_series WHERE id NOT IN (SELECT series FROM own_chapters)", [])?;
            Ok(())
        })
    }
}
