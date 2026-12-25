//! What the reader arranged: categories, groups, bookmarks, covers and options of single series.

use std::collections::HashMap;

use rusqlite::params;

use crate::error::Result;
use crate::library::shelf::{Bookmark, CategoryRule, SeriesCategory, GroupChoice, GroupRule};
use crate::model::SeriesItem;
use crate::series::covers::OwnCover;
use crate::series::options::SeriesOptions;
use super::{Store, now, parse, text};

impl Store {
    pub fn categories(&self, tracker: &str) -> Result<Vec<SeriesCategory>> {
        let db = self.db();
        let mut q = db.prepare("SELECT name, rule FROM categories WHERE tracker = ?1 ORDER BY position, name")?;
        let mut members = db.prepare("SELECT series FROM category_series WHERE tracker = ?1 AND name = ?2")?;
        let names = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
        names
            .into_iter()
            .map(|(name, rule)| {
                let series = members.query_map([tracker, &name], |r| r.get(0))?.collect::<Result<_, _>>()?;
                Ok(SeriesCategory { name, series, rule: parse(&rule)? })
            })
            .collect()
    }
    /// Those that aren't shown everywhere, of all trackers.
    pub fn ruled_categories(&self) -> Result<Vec<(String, SeriesCategory)>> {
        let trackers = {
            let db = self.db();
            let mut q = db.prepare("SELECT DISTINCT tracker FROM categories WHERE rule != ?1")?;
            q.query_map([text(&CategoryRule::Shown)?], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?
        };
        let mut all = vec![];
        for tracker in trackers {
            all.extend(self.categories(&tracker)?.into_iter().filter(|c| c.rule != CategoryRule::Shown).map(|c| (tracker.clone(), c)));
        }
        Ok(all)
    }
    pub fn set_category_rule(&self, tracker: &str, name: &str, rule: CategoryRule) -> Result<()> {
        self.db().execute("UPDATE categories SET rule = ?3 WHERE tracker = ?1 AND name = ?2", [tracker, name, &text(&rule)?])?;
        Ok(())
    }
    pub fn add_category(&self, tracker: &str, name: &str) -> Result<()> {
        if name.is_empty() {
            return Ok(());
        }
        self.db().execute(
            "INSERT OR IGNORE INTO categories (tracker, name, position) SELECT ?1, ?2, coalesce(max(position), 0) + 1 FROM categories WHERE tracker = ?1",
            [tracker, name],
        )?;
        Ok(())
    }
    pub fn rename_category(&self, tracker: &str, name: &str, to: &str) -> Result<()> {
        self.change(|tx| {
            let changed = tx.execute("UPDATE OR IGNORE categories SET name = ?3 WHERE tracker = ?1 AND name = ?2 AND ?3 != ''", [tracker, name, to])?;
            if changed > 0 {
                tx.execute("UPDATE category_series SET name = ?3 WHERE tracker = ?1 AND name = ?2", [tracker, name, to])?;
            }
            Ok(())
        })
    }
    pub fn remove_category(&self, tracker: &str, name: &str) -> Result<()> {
        self.change(|tx| {
            for table in ["categories", "category_series"] {
                tx.execute(&format!("DELETE FROM {table} WHERE tracker = ?1 AND name = ?2"), [tracker, name])?;
            }
            Ok(())
        })
    }
    pub fn arrange_categories(&self, tracker: &str, names: &[String]) -> Result<()> {
        self.change(|tx| {
            for (position, name) in names.iter().enumerate() {
                tx.execute("UPDATE categories SET position = ?3 WHERE tracker = ?1 AND name = ?2", params![tracker, name, position as i64])?;
            }
            Ok(())
        })
    }
    pub fn categorize(&self, tracker: &str, category: &str, series: &[String], member: bool) -> Result<()> {
        self.change(|tx| {
            for series in series {
                let sql = if member {
                    "INSERT OR IGNORE INTO category_series SELECT tracker, name, ?3 FROM categories WHERE tracker = ?1 AND name = ?2"
                } else {
                    "DELETE FROM category_series WHERE tracker = ?1 AND name = ?2 AND series = ?3"
                };
                tx.execute(sql, [tracker, category, series])?;
            }
            Ok(())
        })
    }
    pub fn group_rules(&self, tracker: &str, series: Option<&str>) -> Result<Vec<GroupRule>> {
        let db = self.db();
        // The series' own rules sort last and replace the others.
        let mut q = db.prepare("SELECT name, choice, series = '' FROM group_rules WHERE tracker = ?1 AND series IN ('', ?2) ORDER BY name, series")?;
        let rows = q.query_map([tracker, series.unwrap_or("")], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?)))?;
        let mut rules: Vec<GroupRule> = vec![];
        for row in rows {
            let (group, choice, everywhere) = row?;
            rules.retain(|r| r.group != group);
            rules.push(GroupRule { group, choice: parse(&choice)?, everywhere });
        }
        Ok(rules)
    }
    pub fn set_group_rule(&self, tracker: &str, series: Option<&str>, group: &str, choice: Option<GroupChoice>) -> Result<()> {
        let series = series.unwrap_or("");
        match choice {
            Some(choice) => self.db().execute("INSERT OR REPLACE INTO group_rules VALUES (?1, ?2, ?3, ?4)", params![tracker, series, group, text(&choice)?])?,
            None => self.db().execute("DELETE FROM group_rules WHERE tracker = ?1 AND series = ?2 AND name = ?3", [tracker, series, group])?,
        };
        Ok(())
    }
    pub fn bookmarks(&self, tracker: &str, series: Option<&str>) -> Result<Vec<Bookmark>> {
        let db = self.db();
        let mut q = db.prepare("SELECT bookmark FROM bookmarks WHERE tracker = ?1 AND (?2 IS NULL OR series = ?2) ORDER BY added_at DESC, series, chapter")?;
        let rows = q.query_map(params![tracker, series], |r| r.get::<_, String>(0))?;
        rows.map(|r| parse(&r?)).collect()
    }
    pub fn add_bookmark(&self, tracker: &str, b: &Bookmark) -> Result<()> {
        self.db().execute(
            "INSERT OR REPLACE INTO bookmarks VALUES (?1, ?2, ?3, ?4, ?5)",
            params![tracker, b.item.id, b.chapter, text(b)?, b.added_at],
        )?;
        Ok(())
    }
    pub fn remove_bookmark(&self, tracker: &str, series: &str, chapter: &str) -> Result<()> {
        self.db().execute("DELETE FROM bookmarks WHERE tracker = ?1 AND series = ?2 AND chapter = ?3", [tracker, series, chapter])?;
        Ok(())
    }
    pub fn covers(&self, tracker: &str) -> Result<Vec<OwnCover>> {
        let db = self.db();
        let mut q = db.prepare("SELECT tracker, series, cover, original FROM covers WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], own_cover)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// Only what they are.
    pub fn all_covers(&self) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare("SELECT cover FROM covers")?;
        Ok(q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }
    pub fn save_cover(&self, c: &OwnCover) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO covers VALUES (?1, ?2, ?3, ?4)", params![c.tracker, c.series, c.cover, c.original])?;
        Ok(())
    }
    pub fn forget_cover(&self, tracker: &str, series: &str) -> Result<()> {
        self.db().execute("DELETE FROM covers WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        Ok(())
    }
    pub fn series_options(&self, tracker: &str) -> Result<HashMap<String, SeriesOptions>> {
        let db = self.db();
        let mut q = db.prepare("SELECT series, options FROM series_options WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|row| row.map_err(Into::into).and_then(|(series, options)| Ok((series, parse(&options)?)))).collect()
    }
    pub fn set_series_options(&self, tracker: &str, series: &str, options: &SeriesOptions) -> Result<()> {
        if *options == SeriesOptions::default() {
            self.db().execute("DELETE FROM series_options WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        } else {
            self.db().execute("INSERT OR REPLACE INTO series_options (tracker, series, options) VALUES (?1, ?2, ?3)", params![tracker, series, text(options)?])?;
        }
        Ok(())
    }
    /// Those that were left out last come first.
    /// Series that are known to be for adults only.
    pub fn mature(&self, tracker: &str) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT series FROM mature WHERE tracker = ?1")?;
        Ok(q.query_map([tracker], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }
    pub fn add_mature(&self, tracker: &str, series: &[&str]) -> Result<()> {
        self.change(|tx| {
            let mut insert = tx.prepare("INSERT OR IGNORE INTO mature VALUES (?1, ?2)")?;
            series.iter().try_for_each(|s| insert.execute([tracker, s]).map(drop))?;
            Ok(())
        })
    }
    pub fn remove_mature(&self, tracker: &str, series: &str) -> Result<()> {
        self.db().execute("DELETE FROM mature WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        Ok(())
    }
    pub fn unwanted(&self, tracker: &str) -> Result<Vec<SeriesItem>> {
        let db = self.db();
        let mut q = db.prepare("SELECT item FROM unwanted WHERE tracker = ?1 ORDER BY added_at DESC, series")?;
        let rows = q.query_map([tracker], |r| r.get::<_, String>(0))?;
        rows.map(|r| parse(&r?)).collect()
    }
    pub fn add_unwanted(&self, tracker: &str, item: &SeriesItem) -> Result<()> {
        self.db().execute("INSERT OR REPLACE INTO unwanted (tracker, series, item, added_at) VALUES (?1, ?2, ?3, ?4)", params![tracker, item.id, text(item)?, now()])?;
        Ok(())
    }
    pub fn remove_unwanted(&self, tracker: &str, series: &str) -> Result<()> {
        self.db().execute("DELETE FROM unwanted WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        Ok(())
    }
}

pub(super) fn own_cover(r: &rusqlite::Row) -> rusqlite::Result<OwnCover> {
    Ok(OwnCover { tracker: r.get(0)?, series: r.get(1)?, cover: r.get(2)?, original: r.get(3)? })
}
