//! Comics that the reader added as files.

use rusqlite::{OptionalExtension, params};

use crate::error::Result;
use crate::sources::files::{OwnChapter, OwnSeries};
use super::{Store, parse, text};

impl Store {
    pub fn own_series(&self) -> Result<Vec<OwnSeries>> {
        let db = self.db();
        let mut q = db.prepare("SELECT data FROM own_series")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| parse(&r?)).collect()
    }
    pub fn own_chapters(&self) -> Result<Vec<OwnChapter>> {
        let db = self.db();
        let mut q = db.prepare("SELECT data FROM own_chapters")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| parse(&r?)).collect()
    }
    pub fn own_chapter(&self, id: &str) -> Result<Option<OwnChapter>> {
        let data: Option<String> = self.db().query_row("SELECT data FROM own_chapters WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        data.as_deref().map(parse).transpose()
    }
    /// Series that nothing is left of go too.
    pub fn save_own(&self, series: &[OwnSeries], chapters: &[OwnChapter], gone: &[String]) -> Result<()> {
        self.change(|tx| {
            for s in series {
                tx.execute("INSERT OR REPLACE INTO own_series VALUES (?1, ?2)", params![s.id, text(s)?])?;
            }
            for c in chapters {
                tx.execute("INSERT OR REPLACE INTO own_chapters VALUES (?1, ?2, ?3)", params![c.id, c.series, text(c)?])?;
            }
            for id in gone {
                tx.execute("DELETE FROM own_chapters WHERE id = ?1", [id])?;
            }
            tx.execute("DELETE FROM own_series WHERE id NOT IN (SELECT series FROM own_chapters)", [])?;
            Ok(())
        })
    }
}
