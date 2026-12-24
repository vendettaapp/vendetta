//! The library, and edits that the tracker does not have yet.

use rusqlite::{OptionalExtension, Transaction, params};

use crate::error::Result;
use crate::library::searching::number;
use crate::library::{Edit, LibraryEntry, Tracking};
use crate::model::SeriesItem;
use super::{Store, parse, text};

impl Store {
    /// Replaces what is known about a series in the library. Not its tracking.
    pub fn update_item(&self, tracker: &str, item: SeriesItem) -> Result<()> {
        self.change(|tx| {
            let id = item.id.clone();
            let key = [tracker, id.as_str()];
            if let Some(e) = entry(tx, key)? {
                put(tx, key, Some(&LibraryEntry { item, ..e }))?;
            }
            Ok(())
        })
    }
    pub fn library(&self, tracker: &str) -> Result<Vec<LibraryEntry>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT entry, o.series IS NOT NULL, c.chapter, c.updated_at FROM library l
             LEFT JOIN outbox o USING (tracker, series) LEFT JOIN source_chapters c USING (tracker, series) WHERE l.tracker = ?1",
        )?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, Option<String>>(2)?, r.get(3)?)))?;
        rows.map(|row| {
            let (entry, pending, chapter, date) = row?;
            let mut entry = LibraryEntry { pending, ..parse(&entry)? };
            if chapter.is_some() && number(chapter.as_deref()) > number(entry.item.chapter.as_deref()) {
                (entry.item.chapter, entry.item.updated_at) = (chapter, date);
            }
            entry.unread = entry.tracking.unread(entry.item.chapter.as_deref());
            entry.progress = entry.tracking.progress(entry.item.chapter.as_deref());
            Ok(entry)
        })
        .collect()
    }
    /// Applies an edit here and queues it. Editing back to where the tracker is cancels it.
    pub fn edit(&self, tracker: &str, item: SeriesItem, wanted: Option<Tracking>) -> Result<()> {
        self.change(|tx| {
            let key = [tracker, item.id.as_str()];
            let entry = entry(tx, key)?;
            let waiting: Option<Option<String>> = tx
                .query_row("SELECT base FROM outbox WHERE tracker = ?1 AND series = ?2", key, |r| r.get(0))
                .optional()?;
            let base = match waiting {
                Some(base) => base.as_deref().map(parse).transpose()?,
                None => entry.as_ref().map(|e| e.tracking.clone()),
            };
            if wanted == base {
                tx.execute("DELETE FROM outbox WHERE tracker = ?1 AND series = ?2", key)?;
            } else {
                tx.execute(
                    "INSERT OR REPLACE INTO outbox VALUES (?1, ?2, ?3, ?4)",
                    params![tracker, item.id, optional(&base)?, optional(&wanted)?],
                )?;
            }
            let time: Option<String> = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')", [], |r| r.get(0))?;
            let edited = wanted.map(|tracking| LibraryEntry {
                read_at: match &entry {
                    Some(e) if e.tracking.chapter == tracking.chapter => e.read_at.clone(),
                    _ => time.clone().filter(|_| tracking.chapter.is_some()),
                },
                added_at: entry.as_ref().map_or(time.clone(), |e| e.added_at.clone()),
                item: entry.map_or(item.clone(), |e| e.item),
                tracking,
                updated_at: time,
                pending: false,
                unread: None,
                progress: None,
                saved_in: vec![],
                also: vec![],
            });
            put(tx, key, edited.as_ref())?;
            Ok(())
        })
    }
    /// As it was, with its dates, if it is still there.
    pub fn restore_entry(&self, tracker: &str, e: &LibraryEntry) -> Result<()> {
        self.change(|tx| {
            let key = [tracker, e.item.id.as_str()];
            if entry(tx, key)?.is_some() { put(tx, key, Some(e)) } else { Ok(()) }
        })
    }
    pub fn edits(&self, tracker: &str) -> Result<Vec<Edit>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, base, wanted FROM outbox WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.map(|row| {
            let (series, base, wanted): (_, Option<String>, Option<String>) = row?;
            let read = |t: Option<String>| t.as_deref().map(parse).transpose();
            Ok(Edit { series, base: read(base)?, wanted: read(wanted)? })
        })
        .collect()
    }
    /// The tracker now holds `remote`. The reader may have edited the series again in the meantime.
    pub fn settle(&self, tracker: &str, sent: &Edit, remote: Option<&Tracking>) -> Result<()> {
        self.change(|tx| {
            let key = [tracker, sent.series.as_str()];
            let done = tx.execute(
                "DELETE FROM outbox WHERE tracker = ?1 AND series = ?2 AND wanted IS ?3",
                params![tracker, sent.series, optional(&sent.wanted)?],
            )?;
            if done == 0 {
                // What changed here since then goes on top, even if that was going back to how it was.
                let entry = entry(tx, key)?;
                let local = entry.as_ref().map(|e| e.tracking.clone());
                let since = Edit { series: sent.series.clone(), base: sent.wanted.clone(), wanted: local.clone() };
                let wanted = if since.wanted == since.base { remote.cloned() } else { since.onto(remote) };
                tx.execute("DELETE FROM outbox WHERE tracker = ?1 AND series = ?2", key)?;
                if wanted.as_ref() != remote {
                    let base = remote.map(text).transpose()?;
                    tx.execute("INSERT INTO outbox VALUES (?1, ?2, ?3, ?4)", params![tracker, sent.series, base, optional(&wanted)?])?;
                }
                if let (Some(e), Some(t)) = (entry, wanted) {
                    put(tx, key, Some(&LibraryEntry { tracking: t, ..e }))?;
                }
            } else {
                let entry = entry(tx, key)?;
                match (entry, remote) {
                    (Some(e), Some(t)) => put(tx, key, Some(&LibraryEntry { tracking: t.clone(), ..e }))?,
                    (_, None) => put(tx, key, None)?,
                    // A refused removal comes back with the download that follows.
                    (None, Some(_)) => {}
                }
            }
            Ok(())
        })
    }
    /// Takes over the tracker's copy, except where edits are waiting.
    pub fn replace_library(&self, tracker: &str, entries: &[LibraryEntry]) -> Result<()> {
        self.change(|tx| {
            tx.execute(
                "DELETE FROM library WHERE tracker = ?1 AND series NOT IN (SELECT series FROM outbox WHERE tracker = ?1)",
                [tracker],
            )?;
            {
                let mut insert = tx.prepare(
                    "INSERT OR REPLACE INTO library SELECT ?1, ?2, ?3
                     WHERE NOT EXISTS (SELECT 1 FROM outbox WHERE tracker = ?1 AND series = ?2)",
                )?;
                for e in entries {
                    insert.execute(params![tracker, e.item.id, text(e)?])?;
                }
            }
            Ok(())
        })
    }
    pub fn clear_library(&self, tracker: &str) -> Result<()> {
        self.change(|tx| {
            for table in ["library", "outbox", "source_chapters"] {
                tx.execute(&format!("DELETE FROM {table} WHERE tracker = ?1"), [tracker])?;
            }
            Ok(())
        })
    }
}

pub(super) fn optional(value: &Option<Tracking>) -> Result<Option<String>> {
    value.as_ref().map(text).transpose()
}

pub(super) fn entry(tx: &Transaction, key: [&str; 2]) -> Result<Option<LibraryEntry>> {
    let found: Option<String> =
        tx.query_row("SELECT entry FROM library WHERE tracker = ?1 AND series = ?2", key, |r| r.get(0)).optional()?;
    found.as_deref().map(parse).transpose()
}

pub(super) fn put(tx: &Transaction, [tracker, series]: [&str; 2], entry: Option<&LibraryEntry>) -> Result<()> {
    match entry {
        Some(e) => tx.execute("INSERT OR REPLACE INTO library VALUES (?1, ?2, ?3)", params![tracker, series, text(e)?])?,
        None => tx.execute("DELETE FROM library WHERE tracker = ?1 AND series = ?2", [tracker, series])?,
    };
    Ok(())
}
