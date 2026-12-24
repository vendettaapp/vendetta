//! Links to sources, chapters that were matched by hand, and what is installed to read from.

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, params};

use crate::error::Result;
use crate::sources::SourceLink;
use crate::sources::extensions::Installed;
use crate::sources::matching::ChapterChoice;
use super::{Store, now, parse, text};

pub struct StoredExtensions {
    pub url: String,
    pub name: String,
    /// SHA-256 of the certificate that signs its extensions.
    pub key: String,
    pub contents: Vec<u8>,
    pub checked_at: i64,
}

impl Store {
    pub fn remember_series(&self, all: &[(String, SourceLink)]) -> Result<()> {
        self.change(|tx| {
            for (series, link) in all {
                tx.execute(
                    "INSERT INTO source_series (series, link, seen_at) VALUES (?1, ?2, ?3) ON CONFLICT (series) DO UPDATE SET link = ?2, seen_at = ?3",
                    params![series, text(link)?, now()],
                )?;
            }
            Ok(())
        })
    }
    pub fn remembered_series(&self, series: &str) -> Result<Option<SourceLink>> {
        let link: Option<String> = self.db().query_row("SELECT link FROM source_series WHERE series = ?1", [series], |r| r.get(0)).optional()?;
        link.as_deref().map(parse).transpose()
    }
    /// When each was last looked at for new chapters.
    pub fn checked_series(&self) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, checked_at FROM source_series WHERE checked_at > 0")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn check_series(&self, series: &str) -> Result<()> {
        self.db().execute("UPDATE source_series SET checked_at = ?2 WHERE series = ?1", params![series, now()])?;
        Ok(())
    }
    pub fn links(&self, tracker: &str, series: &str) -> Result<Vec<SourceLink>> {
        let db = self.db();
        let mut q = db.prepare("SELECT link FROM links WHERE tracker = ?1 AND series = ?2 ORDER BY priority DESC")?;
        let rows = q.query_map([tracker, series], |r| r.get::<_, String>(0))?;
        rows.map(|r| parse(&r?)).collect()
    }
    /// The names of the sources by series.
    pub fn linked_sources(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, link FROM links WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut all: HashMap<_, HashSet<_>> = HashMap::new();
        for row in rows {
            let (series, link) = row?;
            all.entry(series).or_default().insert(parse::<SourceLink>(&link)?.source_name);
        }
        Ok(all)
    }
    /// By series, the preferred ones first.
    pub fn all_links(&self, tracker: &str) -> Result<Vec<(String, SourceLink)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, link FROM links WHERE tracker = ?1 ORDER BY series, priority DESC")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(series, link)| Ok((series, parse(&link)?)))).collect()
    }
    pub fn link(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO links SELECT ?1, ?2, ?3, ?4, ?5, coalesce(max(priority), 0) + 1
             FROM links WHERE tracker = ?1 AND series = ?2",
            params![tracker, series, link.source, link.manga, text(link)?],
        )?;
        Ok(())
    }
    pub fn unlink(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
        self.change(|tx| {
            for table in ["links", "choices"] {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE tracker = ?1 AND series = ?2 AND source = ?3 AND manga = ?4"),
                    [tracker, series, &link.source, &link.manga],
                )?;
            }
            Ok(())
        })
    }
    pub fn choose(
        &self,
        tracker: &str,
        series: &str,
        link: &SourceLink,
        chapter: &str,
        picked: &str,
        numbers: Option<ChapterChoice>,
        time: i64,
    ) -> Result<()> {
        let (ours, theirs) = numbers.map(|n| (n.tracker, n.source)).unzip();
        self.db().execute(
            "INSERT OR REPLACE INTO choices VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![tracker, series, link.source, link.manga, chapter, picked, ours, theirs, time],
        )?;
        Ok(())
    }
    pub fn chosen(&self, tracker: &str, series: &str, link: &SourceLink, chapter: &str) -> Result<Option<String>> {
        let sql = "SELECT picked FROM choices WHERE tracker = ?1 AND series = ?2 AND source = ?3 AND manga = ?4 AND chapter = ?5";
        Ok(self.db().query_row(sql, [tracker, series, &link.source, &link.manga, chapter], |r| r.get(0)).optional()?)
    }
    /// Newest last.
    pub fn choices(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<Vec<ChapterChoice>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT tracker_number, source_number FROM choices WHERE tracker = ?1 AND series = ?2 AND source = ?3 AND manga = ?4
             AND tracker_number IS NOT NULL ORDER BY chosen_at, rowid",
        )?;
        let rows = q.query_map([tracker, series, &link.source, &link.manga], |r| {
            Ok(ChapterChoice { tracker: r.get(0)?, source: r.get(1)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// In the order they were added.
    pub fn extension_repositories(&self) -> Result<Vec<StoredExtensions>> {
        let db = self.db();
        let mut q = db.prepare("SELECT url, name, key, contents, checked_at FROM extension_repositories ORDER BY rowid")?;
        let rows = q.query_map([], |r| {
            Ok(StoredExtensions { url: r.get(0)?, name: r.get(1)?, key: r.get(2)?, contents: r.get(3)?, checked_at: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn save_extension_repository(&self, r: &StoredExtensions) -> Result<()> {
        self.db().execute(
            "INSERT INTO extension_repositories VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (url) DO UPDATE SET name = ?2, key = ?3, contents = ?4, checked_at = ?5",
            params![r.url, r.name, r.key, r.contents, r.checked_at],
        )?;
        Ok(())
    }
    pub fn remove_extension_repository(&self, url: &str) -> Result<()> {
        self.db().execute("DELETE FROM extension_repositories WHERE url = ?1", [url])?;
        Ok(())
    }
    pub fn extensions(&self) -> Result<Vec<Installed>> {
        let db = self.db();
        let mut q = db.prepare("SELECT extension FROM extensions")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| parse(&r?)).collect()
    }
    pub fn save_extension(&self, e: &Installed) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO extensions VALUES (?1, ?2)", params![e.package, text(e)?])?;
        Ok(())
    }
    pub fn remove_extension(&self, package: &str) -> Result<()> {
        self.db().execute("DELETE FROM extensions WHERE package = ?1", [package])?;
        Ok(())
    }
    /// When the linked source was asked about each series, for those whose tracker doesn't know the newest chapter.
    pub fn asked_sources(&self, tracker: &str) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, checked_at FROM source_chapters WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn save_source_chapter(&self, tracker: &str, series: &str, newest: Option<(String, String)>) -> Result<()> {
        let (chapter, date) = newest.unzip();
        self.db().execute("INSERT OR REPLACE INTO source_chapters VALUES (?1, ?2, ?3, ?4, ?5)", params![tracker, series, chapter, date, now()])?;
        Ok(())
    }
}
