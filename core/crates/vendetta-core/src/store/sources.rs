//! Links to sources, chapters matched by the user, and installed extensions.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::Result;
use crate::sources::SourceLink;
use crate::sources::extensions::InstalledExtension;
use crate::sources::chapter_matching::ChapterChoice;
use super::members::{get_or_create_series, series};
use super::{Store, from_json, now, or_update, to_json};

pub struct StoredExtensionRepository {
    pub url: String,
    pub name: String,
    /// SHA-256 of the certificate that signs its extensions.
    pub key: String,
    pub contents: Vec<u8>,
    pub checked_at: i64,
}

pub(super) fn add_source_link(db: &Connection, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
    db.execute(
        &format!("INSERT INTO links SELECT ?1, ?2, ?3, ?4, coalesce(max(priority), 0) + 1 FROM links WHERE series = ?1 {}", or_update(&["series", "source", "manga"], &["link", "priority"])),
        params![get_or_create_series(db, tracker, series)?, link.source, link.manga, to_json(link)?],
    )?;
    Ok(())
}

/// The columns that can contain URLs of images.
const IMAGE_URL_COLUMNS: [(&str, &str); 5] = [("links", "link"), ("library", "entry"), ("members", "item"), ("unwanted", "item"), ("comment_series", "item")];

impl Store {
    /// Stores the source links of series that were shown while browsing, so that they can be opened again.
    pub fn cache_source_links(&self, links: &[(String, SourceLink)]) -> Result<()> {
        self.write_transaction(|tx| {
            for (series, link) in links {
                tx.execute(
                    "INSERT INTO source_series (series, link, seen_at) VALUES (?1, ?2, ?3) ON CONFLICT (series) DO UPDATE SET link = ?2, seen_at = ?3",
                    params![series, to_json(link)?, now()],
                )?;
            }
            Ok(())
        })
    }
    pub fn cached_source_link(&self, series: &str) -> Result<Option<SourceLink>> {
        let link: Option<String> = self.db().query_row("SELECT link FROM source_series WHERE series = ?1", [series], |r| r.get(0)).optional()?;
        link.as_deref().map(from_json).transpose()
    }
    /// When each series was last checked for new chapters.
    pub fn chapter_check_times(&self) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, checked_at FROM source_series WHERE checked_at > 0")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn mark_chapters_checked(&self, series: &str) -> Result<()> {
        self.db().execute("UPDATE source_series SET checked_at = ?2 WHERE series = ?1", params![series, now()])?;
        Ok(())
    }
    pub fn source_links(&self, tracker: &str, series: &str) -> Result<Vec<SourceLink>> {
        let db = self.db();
        let mut q = db.prepare_cached(concat!("SELECT link FROM links WHERE series = ", series!(), " ORDER BY priority DESC"))?;
        let rows = q.query_map([tracker, series], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    /// Changes the start of image URLs from older versions of the app.
    pub fn replace_image_url_prefix(&self, old: &str, new: &str) -> Result<()> {
        self.write_transaction(|tx| {
            for (table, column) in IMAGE_URL_COLUMNS {
                tx.execute(&format!("UPDATE {table} SET {column} = replace({column}, ?1, ?2) WHERE instr({column}, ?1)"), [old, new])?;
            }
            Ok(())
        })
    }
    /// The names of the linked sources by series.
    pub fn linked_source_names(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id, link FROM links JOIN members USING (series) WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut names: HashMap<_, HashSet<_>> = HashMap::new();
        for row in rows {
            let (series, link) = row?;
            names.entry(series).or_default().insert(from_json::<SourceLink>(&link)?.source_name);
        }
        Ok(names)
    }
    /// The source links of all series, preferred ones first.
    pub fn all_source_links(&self, tracker: &str) -> Result<Vec<(String, SourceLink)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id, link FROM links JOIN members USING (series) WHERE tracker = ?1 ORDER BY id, priority DESC")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(series, link)| Ok((series, from_json(&link)?)))).collect()
    }
    pub fn add_source_link(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
        self.write_transaction(|tx| add_source_link(tx, tracker, series, link))
    }
    pub fn remove_source_link(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<()> {
        self.write_transaction(|tx| {
            for table in ["links", "choices"] {
                tx.execute(
                    &format!(concat!("DELETE FROM {} WHERE series = ", series!(), " AND source = ?3 AND manga = ?4"), table),
                    [tracker, series, &link.source, &link.manga],
                )?;
            }
            Ok(())
        })
    }
    /// Saves which chapter of a source belongs to a tracker's chapter. `numbers` are for guessing the chapters after it.
    pub fn save_chapter_match(
        &self,
        tracker: &str,
        series: &str,
        link: &SourceLink,
        chapter: &str,
        picked: &str,
        numbers: Option<ChapterChoice>,
        time: i64,
    ) -> Result<()> {
        let (tracker_number, source_number) = numbers.map(|n| (n.tracker_chapter, n.source_chapter)).unzip();
        self.write_transaction(|tx| {
            tx.execute(
                &format!("INSERT INTO choices VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) {}", or_update(&["series", "source", "manga", "chapter"], &["picked", "tracker_number", "source_number", "chosen_at"])),
                params![get_or_create_series(tx, tracker, series)?, link.source, link.manga, chapter, picked, tracker_number, source_number, time],
            )?;
            Ok(())
        })
    }
    pub fn chapter_match(&self, tracker: &str, series: &str, link: &SourceLink, chapter: &str) -> Result<Option<String>> {
        let sql = concat!("SELECT picked FROM choices WHERE series = ", series!(), " AND source = ?3 AND manga = ?4 AND chapter = ?5");
        Ok(self.db().query_row(sql, [tracker, series, &link.source, &link.manga, chapter], |r| r.get(0)).optional()?)
    }
    /// The numbers of the matched chapters, newest last.
    pub fn chapter_matches(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<Vec<ChapterChoice>> {
        let db = self.db();
        let mut q = db.prepare(concat!(
            "SELECT tracker_number, source_number FROM choices WHERE series = ", series!(), " AND source = ?3 AND manga = ?4
             AND tracker_number IS NOT NULL ORDER BY chosen_at, rowid"
        ))?;
        let rows = q.query_map([tracker, series, &link.source, &link.manga], |r| {
            Ok(ChapterChoice { tracker_chapter: r.get(0)?, source_chapter: r.get(1)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// In the order they were added.
    pub fn extension_repositories(&self) -> Result<Vec<StoredExtensionRepository>> {
        let db = self.db();
        let mut q = db.prepare("SELECT url, name, key, contents, checked_at FROM extension_repositories ORDER BY rowid")?;
        let rows = q.query_map([], |r| {
            Ok(StoredExtensionRepository { url: r.get(0)?, name: r.get(1)?, key: r.get(2)?, contents: r.get(3)?, checked_at: r.get(4)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn save_extension_repository(&self, r: &StoredExtensionRepository) -> Result<()> {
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
    pub fn extensions(&self) -> Result<Vec<InstalledExtension>> {
        let db = self.db();
        let mut q = db.prepare("SELECT extension FROM extensions")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    pub fn save_extension(&self, e: &InstalledExtension) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO extensions VALUES (?1, ?2)", params![e.package, to_json(e)?])?;
        Ok(())
    }
    pub fn remove_extension(&self, package: &str) -> Result<()> {
        self.db().execute("DELETE FROM extensions WHERE package = ?1", [package])?;
        Ok(())
    }
    /// When the linked source was last checked for each series whose tracker doesn't provide the latest chapter.
    pub fn source_check_times(&self, tracker: &str) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, checked_at FROM source_chapters WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// Clears the source's latest chapter, so that the next update of the library fetches it again.
    pub fn clear_latest_source_chapter(&self, tracker: &str, series: &str) -> Result<()> {
        self.db().execute("UPDATE source_chapters SET chapter = NULL, updated_at = NULL, checked_at = 0 WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        Ok(())
    }
    pub fn save_latest_source_chapter(&self, tracker: &str, series: &str, latest: Option<(String, String)>) -> Result<()> {
        let (chapter, date) = latest.unzip();
        self.db().execute("INSERT OR REPLACE INTO source_chapters VALUES (?1, ?2, ?3, ?4, ?5)", params![tracker, series, chapter, date, now()])?;
        Ok(())
    }
}
