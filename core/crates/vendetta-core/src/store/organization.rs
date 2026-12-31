//! How the user organized the library: categories, groups, bookmarks, favorite pages, covers and options of single series.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use crate::backup::PageMarkRow;
use crate::error::Result;
use crate::library::category_options::CategoryOptions;
use crate::library::organization::{Bookmark, CategoryRule, SeriesCategory, GroupChoice, GroupRule};
use crate::model::SeriesItem;
use crate::reader::favorites::FavoritePage;
use crate::reader::page_rebuilder::SavedPages;
use crate::series::custom_covers::CustomCover;
use crate::series::options::SeriesOptions;
use super::history::JOIN_MEMBER_OF_TRACKERS;
use super::members::{get_or_create_series, series, upsert_member};
use super::{Store, from_json, now, or_update, to_json};

/// Limits rows `r` to the series with the id `?2` of the first tracker in the JSON list `?1`. Without a series, `?2` is NULL.
fn series_condition(series: Option<&str>) -> &'static str {
    match series {
        Some(_) => "r.series = (SELECT series FROM members WHERE tracker = json_extract(?1, '$[0]') AND id = ?2)",
        None => "?2 IS NULL",
    }
}
fn save_chapter_offset(db: &Connection, tracker: &str, series: &str, o: &SeriesOptions) -> Result<()> {
    match (o.first_chapter, o.chapter_offset) {
        (0, 0) => db.execute("DELETE FROM counting WHERE tracker = ?1 AND series = ?2", [tracker, series])?,
        // Only written if it changed, so that the change log doesn't add it to an action about other options.
        (first, ahead) => db.execute(
            "INSERT INTO counting VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO UPDATE SET first_chapter = ?3, ahead = ?4 WHERE first_chapter != ?3 OR ahead != ?4",
            params![tracker, series, first, ahead],
        )?,
    };
    Ok(())
}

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
                Ok(SeriesCategory { name, series, rule: from_json(&rule)? })
            })
            .collect()
    }
    /// The categories with a rule other than `Shown`, of all trackers.
    pub fn categories_with_rules(&self) -> Result<Vec<(String, SeriesCategory)>> {
        let trackers = {
            let db = self.db();
            let mut q = db.prepare("SELECT DISTINCT tracker FROM categories WHERE rule != ?1")?;
            q.query_map([to_json(&CategoryRule::Shown)?], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?
        };
        let mut categories = vec![];
        for tracker in trackers {
            categories.extend(self.categories(&tracker)?.into_iter().filter(|c| c.rule != CategoryRule::Shown).map(|c| (tracker.clone(), c)));
        }
        Ok(categories)
    }
    pub fn set_category_rule(&self, tracker: &str, name: &str, rule: CategoryRule) -> Result<()> {
        self.db().execute("UPDATE categories SET rule = ?3 WHERE tracker = ?1 AND name = ?2", [tracker, name, &to_json(&rule)?])?;
        Ok(())
    }
    /// The categories with options, of all trackers: the tracker, the options and the series.
    pub fn categories_with_options(&self) -> Result<Vec<(String, CategoryOptions, Vec<String>)>> {
        let db = self.db();
        let mut q = db.prepare("SELECT tracker, name, options FROM categories WHERE options != '{}'")?;
        let mut members = db.prepare("SELECT series FROM category_series WHERE tracker = ?1 AND name = ?2")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?.collect::<Result<Vec<_>, _>>()?;
        rows.into_iter().map(|(tracker, name, options)| {
            let series = members.query_map([&tracker, &name], |r| r.get(0))?.collect::<Result<_, _>>()?;
            Ok((tracker, from_json(&options)?, series))
        }).collect()
    }
    /// The default options if there is no such category.
    pub fn category_options(&self, tracker: &str, name: &str) -> Result<CategoryOptions> {
        let options = self.db().query_row("SELECT options FROM categories WHERE tracker = ?1 AND name = ?2", [tracker, name], |r| r.get::<_, String>(0)).optional()?;
        options.map_or(Ok(CategoryOptions::default()), |options| from_json(&options))
    }
    pub fn set_category_options(&self, tracker: &str, name: &str, options: CategoryOptions) -> Result<()> {
        self.db().execute("UPDATE categories SET options = ?3 WHERE tracker = ?1 AND name = ?2", [tracker, name, &to_json(&options)?])?;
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
    /// Returns false if the new name is empty or already used.
    pub fn rename_category(&self, tracker: &str, name: &str, to: &str) -> Result<bool> {
        self.write_transaction(|tx| {
            let changed = tx.execute("UPDATE OR IGNORE categories SET name = ?3 WHERE tracker = ?1 AND name = ?2 AND ?3 != ''", [tracker, name, to])?;
            if changed > 0 {
                tx.execute("UPDATE category_series SET name = ?3 WHERE tracker = ?1 AND name = ?2", [tracker, name, to])?;
            }
            Ok(changed > 0)
        })
    }
    pub fn remove_category(&self, tracker: &str, name: &str) -> Result<()> {
        self.write_transaction(|tx| {
            for table in ["categories", "category_series"] {
                tx.execute(&format!("DELETE FROM {table} WHERE tracker = ?1 AND name = ?2"), [tracker, name])?;
            }
            Ok(())
        })
    }
    pub fn reorder_categories(&self, tracker: &str, names: &[String]) -> Result<()> {
        self.write_transaction(|tx| {
            for (position, name) in names.iter().enumerate() {
                tx.execute("UPDATE categories SET position = ?3 WHERE tracker = ?1 AND name = ?2", params![tracker, name, position as i64])?;
            }
            Ok(())
        })
    }
    pub fn set_category_membership(&self, tracker: &str, category: &str, series: &[String], member: bool) -> Result<()> {
        self.write_transaction(|tx| {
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
        let mut q = db.prepare(concat!("SELECT name, choice, series = 0 FROM group_rules WHERE tracker = ?1 AND series = 0 OR tracker = '' AND series = ", series!(), " ORDER BY name, series != 0"))?;
        let rows = q.query_map([tracker, series.unwrap_or("")], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?)))?;
        let mut rules: Vec<GroupRule> = vec![];
        for row in rows {
            let (group, choice, is_global) = row?;
            rules.retain(|r| r.group != group);
            rules.push(GroupRule { group, choice: from_json(&choice)?, is_global });
        }
        Ok(rules)
    }
    /// The rules for each series that has some of its own, together with the global rules. The key "" has only the global rules.
    pub fn all_group_rules(&self, tracker: &str) -> Result<HashMap<String, Vec<GroupRule>>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT '' AS id, name, choice FROM group_rules WHERE tracker = ?1 AND series = 0
             UNION ALL SELECT id, name, choice FROM group_rules r JOIN members m USING (series) WHERE r.tracker = '' AND m.tracker = ?1 ORDER BY id, name",
        )?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        let mut rules_by_series: HashMap<String, Vec<GroupRule>> = HashMap::from([(String::new(), vec![])]);
        for row in rows {
            let (series, group, choice) = row?;
            let global_rules = rules_by_series[""].clone();
            let is_global = series.is_empty();
            let rules = rules_by_series.entry(series).or_insert(global_rules);
            rules.retain(|r| r.group != group);
            rules.push(GroupRule { group, choice: from_json(&choice)?, is_global });
        }
        Ok(rules_by_series)
    }
    pub fn set_group_rule(&self, tracker: &str, series: Option<&str>, group: &str, choice: Option<GroupChoice>) -> Result<()> {
        self.write_transaction(|tx| {
            let (tracker, series) = match series {
                Some(series) => ("", get_or_create_series(tx, tracker, series)?),
                None => (tracker, 0),
            };
            match choice {
                Some(choice) => tx.execute(&format!("INSERT INTO group_rules VALUES (?1, ?2, ?3, ?4) {}", or_update(&["tracker", "series", "name"], &["choice"])), params![tracker, series, group, to_json(&choice)?])?,
                None => tx.execute("DELETE FROM group_rules WHERE tracker = ?1 AND series = ?2 AND name = ?3", params![tracker, series, group])?,
            };
            Ok(())
        })
    }
    /// The bookmarks in all series of these trackers or in one series, newest first, each with the tracker of its series.
    pub fn bookmarks(&self, trackers: &[String], series: Option<&str>) -> Result<Vec<(String, Bookmark)>> {
        let db = self.db();
        let mut q = db.prepare(&format!(
            "SELECT m.tracker, m.item, r.chapter, r.name, r.added_at FROM (SELECT *, '' AS tracker FROM bookmarks) r {JOIN_MEMBER_OF_TRACKERS}
             WHERE {} ORDER BY r.added_at DESC, r.series, r.chapter",
            series_condition(series)
        ))?;
        let rows = q.query_map(params![to_json(&trackers)?, series], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
        rows.map(|row| {
            let (tracker, item, chapter, name, added_at) = row?;
            Ok((tracker, Bookmark { item: from_json(&item)?, chapter, name, added_at }))
        })
        .collect()
    }
    pub fn add_bookmark(&self, tracker: &str, b: &Bookmark) -> Result<()> {
        self.write_transaction(|tx| {
            let series = upsert_member(tx, tracker, &b.item)?;
            tx.execute(&format!("INSERT INTO bookmarks VALUES (?1, ?2, ?3, ?4) {}", or_update(&["series", "chapter"], &["name", "added_at"])), params![series, b.chapter, b.name, b.added_at])?;
            Ok(())
        })
    }
    pub fn remove_bookmark(&self, tracker: &str, series: &str, chapter: &str) -> Result<()> {
        self.db().execute(concat!("DELETE FROM bookmarks WHERE series = ", series!(), " AND chapter = ?3"), [tracker, series, chapter])?;
        Ok(())
    }
    /// The favorite pages of all series of these trackers or of one series, newest first, each with the tracker of its series.
    pub fn favorite_pages(&self, trackers: &[String], series: Option<&str>) -> Result<Vec<(String, FavoritePage)>> {
        let db = self.db();
        let mut q = db.prepare(&format!(
            "SELECT m.tracker, {FAVORITE_PAGE_JSON} FROM (SELECT id, series, chapter, page, added_at, '' AS tracker FROM favorite_pages) r {JOIN_MEMBER_OF_TRACKERS}
             WHERE {} ORDER BY r.added_at DESC, r.id",
            series_condition(series)
        ))?;
        let rows = q.query_map(params![to_json(&trackers)?, series], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(tracker, page)| Ok((tracker, from_json(&page)?)))).collect()
    }
    pub fn add_favorite_page(&self, tracker: &str, p: &FavoritePage) -> Result<()> {
        self.write_transaction(|tx| {
            upsert_member(tx, tracker, &p.item)?;
            tx.execute("DELETE FROM favorite_pages WHERE id = ?1", [&p.id])?;
            add_favorite_page(tx, tracker, p)
        })
    }
    pub fn remove_favorite_pages(&self, ids: &[String]) -> Result<()> {
        self.write_transaction(|tx| {
            for id in ids {
                tx.execute("DELETE FROM favorite_pages WHERE id = ?1", [id])?;
            }
            Ok(())
        })
    }
    pub fn page_marks(&self, tracker: &str, series: &str, chapter: &str) -> Result<Vec<PageMarkRow>> {
        let db = self.db();
        let mut q = db.prepare(concat!("SELECT page, pages, mark FROM page_marks WHERE series = ", series!(), " AND chapter = ?3 ORDER BY page"))?;
        let rows = q.query_map([tracker, series, chapter], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|row| {
            let (page, pages, mark) = row?;
            Ok(PageMarkRow { tracker: tracker.to_owned(), series: series.to_owned(), chapter: chapter.to_owned(), pages, page, mark: from_json(&mark)? })
        })
        .collect()
    }
    /// Marks from before all pages of the chapter were found belong to a chapter with this many pages from now on.
    pub fn count_page_marks(&self, tracker: &str, series: &str, chapter: &str, pages: u32) -> Result<()> {
        self.db().execute(concat!("UPDATE OR REPLACE page_marks SET pages = ?4 WHERE series = ", series!(), " AND chapter = ?3 AND pages = 0"), params![tracker, series, chapter, pages])?;
        Ok(())
    }
    /// The pages of a chapter that the user joined or split, for each number of images.
    pub fn rebuilt_pages(&self, tracker: &str, series: &str, chapter: &str) -> Result<Vec<SavedPages>> {
        let db = self.db();
        let mut q = db.prepare_cached(concat!("SELECT pages FROM rebuilt_pages WHERE series = ", series!(), " AND chapter = ?3"))?;
        let rows = q.query_map([tracker, series, chapter], |r| r.get::<_, String>(0))?;
        rows.map(|pages| from_json(&pages?)).collect()
    }
    /// Keeps the pages for good if they are by hand, and otherwise forgets what was kept for this number of images.
    pub fn save_rebuilt_pages(&self, tracker: &str, series: &str, chapter: &str, pages: &SavedPages) -> Result<()> {
        self.write_transaction(|tx| {
            let sql = concat!("DELETE FROM rebuilt_pages WHERE series = ", series!(), " AND chapter = ?3 AND images = ?4");
            tx.execute(sql, params![tracker, series, chapter, pages.images as i64])?;
            if pages.is_by_hand { add_rebuilt_pages(tx, tracker, series, chapter, pages) } else { Ok(()) }
        })
    }
    /// Adds or removes marks of pages that all belong to one chapter.
    pub fn save_page_marks(&self, pages: &[PageMarkRow], is_on: bool) -> Result<()> {
        self.write_transaction(|tx| {
            for r in pages {
                // Marks from when the chapter had another number of pages are deleted.
                tx.execute(
                    concat!("DELETE FROM page_marks WHERE series = ", series!(), " AND chapter = ?3 AND (page = ?4 AND mark = ?6 OR ?5 > 0 AND pages != ?5)"),
                    params![r.tracker, r.series, r.chapter, r.page, r.pages, to_json(&r.mark)?],
                )?;
                if is_on {
                    add_page_mark(tx, r)?;
                }
            }
            Ok(())
        })
    }
    pub fn custom_covers(&self, tracker: &str) -> Result<Vec<CustomCover>> {
        let db = self.db();
        // The original cover is different on each tracker.
        let mut q = db.prepare(
            "SELECT m.tracker, m.id, c.cover, iif(c.tracker = m.tracker, c.original, json_extract(m.item, '$.cover'))
             FROM covers c JOIN members m USING (series) WHERE m.tracker = ?1",
        )?;
        let rows = q.query_map([tracker], |r| Ok(CustomCover { tracker: r.get(0)?, series: r.get(1)?, cover: r.get(2)?, original: r.get(3)? }))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    /// The hashes of all images used by custom covers and favorite pages, including recently removed pages, which can be restored.
    pub fn custom_cover_images(&self) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT cover FROM covers UNION SELECT picture FROM (
                 SELECT json_extract(page, '$.picture') AS picture FROM favorite_pages
                 UNION SELECT json_extract(json_extract(before, '$.page'), '$.picture') FROM changes WHERE place = 'favorite_pages' AND before IS NOT NULL
             ) WHERE picture IS NOT NULL",
        )?;
        Ok(q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }
    pub fn save_custom_cover(&self, c: &CustomCover) -> Result<()> {
        self.write_transaction(|tx| {
            let series = get_or_create_series(tx, &c.tracker, &c.series)?;
            tx.execute(&format!("INSERT INTO covers VALUES (?1, ?2, ?3, ?4) {}", or_update(&["series"], &["cover", "tracker", "original"])), params![series, c.cover, c.tracker, c.original])?;
            Ok(())
        })
    }
    pub fn remove_custom_cover(&self, tracker: &str, series: &str) -> Result<()> {
        self.db().execute(concat!("DELETE FROM covers WHERE series = ", series!()), [tracker, series])?;
        Ok(())
    }
    /// The options of one series.
    pub fn series_options(&self, tracker: &str, series: &str) -> Result<SeriesOptions> {
        let db = self.db();
        let sql = concat!("SELECT options FROM series_options WHERE series = ", series!());
        let options: Option<String> = db.prepare_cached(sql)?.query_row([tracker, series], |r| r.get(0)).optional()?;
        let mut options: SeriesOptions = options.map_or(Ok(Default::default()), |o| from_json(&o))?;
        let chapter_offset = db.prepare_cached("SELECT first_chapter, ahead FROM counting WHERE tracker = ?1 AND series = ?2")?
            .query_row([tracker, series], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        (options.first_chapter, options.chapter_offset) = chapter_offset.unwrap_or_default();
        Ok(options)
    }
    /// The options of all series that have any, by the tracker's ids.
    pub fn all_series_options(&self, tracker: &str) -> Result<HashMap<String, SeriesOptions>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT id, options FROM series_options JOIN members USING (series) WHERE tracker = ?1")?;
        let rows = q.query_map([tracker], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut options_by_series: HashMap<String, SeriesOptions> = rows.map(|row| row.map_err(Into::into).and_then(|(series, options)| Ok((series, from_json(&options)?)))).collect::<Result<_>>()?;
        let mut q = db.prepare_cached("SELECT series, first_chapter, ahead FROM counting WHERE tracker = ?1")?;
        for row in q.query_map([tracker], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
            let (series, first_chapter, chapter_offset) = row?;
            let options = options_by_series.entry(series).or_default();
            (options.first_chapter, options.chapter_offset) = (first_chapter, chapter_offset);
        }
        Ok(options_by_series)
    }
    /// Saves the options of a series. The first chapter and the offset only count for this tracker, and everything else for the linked series,
    /// too.
    pub fn save_series_options(&self, tracker: &str, series: &str, options: &SeriesOptions) -> Result<()> {
        self.write_transaction(|tx| {
            save_chapter_offset(tx, tracker, series, options)?;
            let options = SeriesOptions { first_chapter: 0, chapter_offset: 0, ..options.clone() };
            let series = get_or_create_series(tx, tracker, series)?;
            if options == SeriesOptions::default() {
                tx.execute("DELETE FROM series_options WHERE series = ?1", [series])?;
            } else {
                tx.execute(&format!("INSERT INTO series_options VALUES (?1, ?2) {}", or_update(&["series"], &["options"])), params![series, to_json(&options)?])?;
            }
            Ok(())
        })
    }
    /// The series that the tracker marked as for adults only.
    pub fn mature(&self, tracker: &str) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT series FROM mature WHERE tracker = ?1")?;
        Ok(q.query_map([tracker], |r| r.get(0))?.collect::<Result<_, _>>()?)
    }
    pub fn add_mature(&self, tracker: &str, series: &[&str]) -> Result<()> {
        self.write_transaction(|tx| {
            let mut insert = tx.prepare("INSERT OR IGNORE INTO mature VALUES (?1, ?2)")?;
            series.iter().try_for_each(|s| insert.execute([tracker, s]).map(drop))?;
            Ok(())
        })
    }
    pub fn remove_mature(&self, tracker: &str, series: &str) -> Result<()> {
        self.db().execute("DELETE FROM mature WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        Ok(())
    }
    /// The series that the user ignores, latest first.
    pub fn ignored_series(&self, tracker: &str) -> Result<Vec<SeriesItem>> {
        let db = self.db();
        let mut q = db.prepare("SELECT item FROM unwanted WHERE tracker = ?1 ORDER BY added_at DESC, series")?;
        let rows = q.query_map([tracker], |r| r.get::<_, String>(0))?;
        rows.map(|r| from_json(&r?)).collect()
    }
    pub fn add_ignored_series(&self, tracker: &str, item: &SeriesItem) -> Result<()> {
        self.db().execute(&format!("INSERT INTO unwanted (tracker, series, item, added_at) VALUES (?1, ?2, ?3, ?4) {}", or_update(&["tracker", "series"], &["item", "added_at"])), params![tracker, item.id, to_json(item)?, now()])?;
        Ok(())
    }
    pub fn remove_ignored_series(&self, tracker: &str, series: &str) -> Result<()> {
        self.db().execute("DELETE FROM unwanted WHERE tracker = ?1 AND series = ?2", [tracker, series])?;
        Ok(())
    }
}

/// SQL for the JSON of a favorite page `r` with the data of its series from the member `m`.
pub(super) const FAVORITE_PAGE_JSON: &str = "json_set(r.page, '$.item', json(m.item), '$.chapter', r.chapter)";

/// Adds a favorite page unless one with its id exists.
pub(super) fn add_favorite_page(tx: &rusqlite::Connection, tracker: &str, p: &FavoritePage) -> Result<()> {
    // The empty text makes the value a plain text. Otherwise, the triggers of the change log would nest it as JSON.
    tx.execute(
        "INSERT OR IGNORE INTO favorite_pages VALUES (?1, ?2, ?3, ?4, json_remove(?5, '$.item') || '', ?6)",
        params![p.id, get_or_create_series(tx, tracker, &p.item.id)?, tracker, p.chapter, to_json(p)?, p.added_at],
    )?;
    Ok(())
}
pub(super) fn add_rebuilt_pages(tx: &rusqlite::Connection, tracker: &str, series: &str, chapter: &str, pages: &SavedPages) -> Result<()> {
    let series = get_or_create_series(tx, tracker, series)?;
    tx.execute("INSERT OR IGNORE INTO rebuilt_pages VALUES (?1, ?2, ?3, ?4)", params![series, chapter, pages.images as i64, to_json(pages)?])?;
    Ok(())
}
pub(super) fn add_page_mark(tx: &rusqlite::Connection, r: &PageMarkRow) -> Result<()> {
    let series = get_or_create_series(tx, &r.tracker, &r.series)?;
    tx.execute("INSERT OR IGNORE INTO page_marks VALUES (?1, ?2, ?3, ?4, ?5)", params![series, r.chapter, r.page, r.pages, to_json(&r.mark)?])?;
    Ok(())
}
