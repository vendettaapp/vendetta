//! Everything at once, for backups.

use std::collections::BTreeMap;

use rusqlite::{Connection, params};

use crate::backup::{BookmarkRow, CategoryRow, ChoiceRow, CommentSeriesRow, GroupRow, HistoryRow, LibraryRow, LinkRow, SeriesOptionsRow, Tables, UnreadRow, UnwantedRow};
use crate::error::Result;
use crate::library::history::Reading;
use crate::trackers::other_trackers::Twin;
use super::history::{hidden_page, time_row};
use super::library::optional;
use super::shelf::own_cover;
use super::{Store, now, parse, text};

impl Store {
    pub fn tables(&self) -> Result<Tables> {
        let db = self.db();
        fn rows<T>(db: &Connection, sql: &str, read: impl Fn(&rusqlite::Row) -> rusqlite::Result<Result<T>>) -> Result<Vec<T>> {
            let mut q = db.prepare(sql)?;
            let rows = q.query_map([], |r| read(r))?.collect::<Result<Vec<_>, _>>()?;
            rows.into_iter().collect()
        }
        let column = |r: &rusqlite::Row, i: usize| r.get::<_, String>(i);
        let library = rows(
            &db,
            "SELECT l.tracker, entry, o.series IS NOT NULL, o.base FROM library l LEFT JOIN outbox o USING (tracker, series) ORDER BY l.tracker, l.series",
            |r| {
                let (tracker, entry, waits, base) = (column(r, 0)?, column(r, 1)?, r.get(2)?, r.get::<_, Option<String>>(3)?);
                let row = || Ok(LibraryRow { tracker, entry: parse(&entry)?, waits, base: base.as_deref().map(parse).transpose()? });
                Ok(row())
            },
        )?;
        let links = rows(&db, "SELECT tracker, series, link FROM links ORDER BY tracker, series, priority", |r| {
            let (tracker, series, link) = (column(r, 0)?, column(r, 1)?, column(r, 2)?);
            Ok(parse(&link).map(|link| LinkRow { tracker, series, link }))
        })?;
        let choices = rows(&db, "SELECT tracker, series, source, manga, chapter, picked, tracker_number, source_number, chosen_at FROM choices ORDER BY rowid", |r| {
            Ok(Ok(ChoiceRow {
                tracker: r.get(0)?,
                series: r.get(1)?,
                source: r.get(2)?,
                manga: r.get(3)?,
                chapter: r.get(4)?,
                picked: r.get(5)?,
                tracker_number: r.get(6)?,
                source_number: r.get(7)?,
                chosen_at: r.get(8)?,
            }))
        })?;
        let history = rows(&db, "SELECT tracker, item, reading, finished, seconds, first_read_at FROM history ORDER BY tracker, series, chapter", |r| {
            let (tracker, item, reading, finished) = (column(r, 0)?, column(r, 1)?, column(r, 2)?, r.get(3)?);
            let (seconds, first_read_at) = (r.get(4)?, r.get(5)?);
            let row = || Ok(HistoryRow { tracker, item: parse(&item)?, reading: Reading { finished, ..parse(&reading)? }, seconds, first_read_at });
            Ok(row())
        })?;
        let mut categories = rows(&db, "SELECT tracker, name, rule FROM categories ORDER BY tracker, position, name", |r| {
            let (tracker, name, rule) = (column(r, 0)?, column(r, 1)?, column(r, 2)?);
            Ok(parse(&rule).map(|rule| CategoryRow { tracker, name, series: vec![], rule }))
        })?;
        for c in &mut categories {
            let mut q = db.prepare("SELECT series FROM category_series WHERE tracker = ?1 AND name = ?2 ORDER BY series")?;
            c.series = q.query_map([&c.tracker, &c.name], |r| r.get(0))?.collect::<Result<_, _>>()?;
        }
        let group_rules = rows(&db, "SELECT tracker, series, name, choice FROM group_rules ORDER BY tracker, series, name", |r| {
            let (tracker, series, group, choice) = (column(r, 0)?, column(r, 1)?, column(r, 2)?, column(r, 3)?);
            Ok(parse(&choice).map(|choice| GroupRow { tracker, series, group, choice }))
        })?;
        let bookmarks = rows(&db, "SELECT tracker, bookmark FROM bookmarks ORDER BY tracker, series, chapter", |r| {
            let (tracker, bookmark) = (column(r, 0)?, column(r, 1)?);
            Ok(parse(&bookmark).map(|bookmark| BookmarkRow { tracker, bookmark }))
        })?;
        let covers = rows(&db, "SELECT tracker, series, cover, original FROM covers ORDER BY tracker, series", |r| own_cover(r).map(Ok))?;
        let unread = rows(&db, "SELECT tracker, series, chapter, marked_at FROM unread ORDER BY tracker, series, chapter", |r| {
            Ok(Ok(UnreadRow { tracker: r.get(0)?, series: r.get(1)?, chapter: r.get(2)?, marked_at: r.get(3)? }))
        })?;
        let twins = rows(&db, "SELECT cluster, tracker, item FROM twins ORDER BY cluster, tracker", |r| {
            let (cluster, tracker, item) = (column(r, 0)?, column(r, 1)?, column(r, 2)?);
            Ok(parse(&item).map(|item| Twin { cluster, tracker, item }))
        })?;
        let series_options = rows(&db, "SELECT tracker, series, options FROM series_options ORDER BY tracker, series", |r| {
            let (tracker, series, options) = (column(r, 0)?, column(r, 1)?, column(r, 2)?);
            Ok(parse(&options).map(|options| SeriesOptionsRow { tracker, series, options }))
        })?;
        let unwanted = rows(&db, "SELECT tracker, item, added_at FROM unwanted ORDER BY tracker, series", |r| {
            let (tracker, item, added_at) = (column(r, 0)?, column(r, 1)?, r.get(2)?);
            Ok(parse(&item).map(|item| UnwantedRow { tracker, item, added_at }))
        })?;
        let times = rows(&db, "SELECT tracker, series, hour, seconds, chapters FROM reading_times ORDER BY tracker, series, hour", |r| time_row(r).map(Ok))?;
        let hidden_pages = rows(&db, "SELECT bits, aspect, picture FROM hidden_pages ORDER BY added_at DESC, bits", |r| hidden_page(r).map(Ok))?;
        let comment_series = rows(&db, "SELECT provider, tracker, series, item FROM comment_series ORDER BY provider, tracker, series", |r| {
            let (provider, tracker, series, item) = (column(r, 0)?, column(r, 1)?, column(r, 2)?, column(r, 3)?);
            Ok(parse(&item).map(|item| CommentSeriesRow { provider, tracker, series, item }))
        })?;
        Ok(Tables { comment_series, library, links, choices, history, categories, group_rules, bookmarks, covers, unread, twins, series_options, unwanted, times, hidden_pages })
    }
    /// Adds these rows, all or none. What is already here stays, unless it is older.
    pub fn merge(&self, t: &Tables, takes_library: impl Fn(&str) -> bool) -> Result<()> {
        self.change(|tx| {
            for r in t.library.iter().filter(|r| takes_library(&r.tracker)) {
                let id = &r.entry.item.id;
                let is_new = tx.execute("INSERT OR IGNORE INTO library VALUES (?1, ?2, ?3)", params![r.tracker, id, text(&r.entry)?])? > 0;
                if is_new && r.waits {
                    let wanted = text(&r.entry.tracking)?;
                    tx.execute("INSERT OR IGNORE INTO outbox VALUES (?1, ?2, ?3, ?4)", params![r.tracker, id, optional(&r.base)?, wanted])?;
                }
            }
            // The preferred ones first, each below those that are here.
            for r in t.links.iter().rev() {
                tx.execute(
                    "INSERT OR IGNORE INTO links SELECT ?1, ?2, ?3, ?4, ?5, coalesce(min(priority), 1) - 1 FROM links WHERE tracker = ?1 AND series = ?2",
                    params![r.tracker, r.series, r.link.source, r.link.manga, text(&r.link)?],
                )?;
            }
            for r in &t.choices {
                tx.execute(
                    "INSERT OR IGNORE INTO choices VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![r.tracker, r.series, r.source, r.manga, r.chapter, r.picked, r.tracker_number, r.source_number, r.chosen_at],
                )?;
            }
            for r in &t.history {
                let read_at = r.reading.read_at;
                tx.execute(
                    "INSERT INTO history VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                     ON CONFLICT (tracker, series, chapter) DO UPDATE SET
                     item = iif(?8 > read_at, ?4, item), reading = iif(?8 > read_at, ?5, reading), finished = max(finished, ?6),
                     seconds = max(seconds, ?7), read_at = max(read_at, ?8), first_read_at = min(first_read_at, ?9)",
                    params![r.tracker, r.item.id, r.reading.chapter, text(&r.item)?, text(&r.reading)?, r.reading.finished, r.seconds, read_at, r.first_read_at],
                )?;
            }
            for r in t.categories.iter().filter(|r| !r.name.trim().is_empty()) {
                tx.execute(
                    "INSERT OR IGNORE INTO categories SELECT ?1, ?2, coalesce(max(position), 0) + 1, ?3 FROM categories WHERE tracker = ?1",
                    [&r.tracker, &r.name, &text(&r.rule)?],
                )?;
                for series in &r.series {
                    tx.execute("INSERT OR IGNORE INTO category_series VALUES (?1, ?2, ?3)", [&r.tracker, &r.name, series])?;
                }
            }
            for r in &t.group_rules {
                tx.execute("INSERT OR IGNORE INTO group_rules VALUES (?1, ?2, ?3, ?4)", params![r.tracker, r.series, r.group, text(&r.choice)?])?;
            }
            for r in &t.bookmarks {
                let b = &r.bookmark;
                tx.execute("INSERT OR IGNORE INTO bookmarks VALUES (?1, ?2, ?3, ?4, ?5)", params![r.tracker, b.item.id, b.chapter, text(b)?, b.added_at])?;
            }
            for c in &t.covers {
                tx.execute("INSERT OR IGNORE INTO covers VALUES (?1, ?2, ?3, ?4)", params![c.tracker, c.series, c.cover, c.original])?;
            }
            for r in &t.unread {
                // One that was finished here since then stays read.
                tx.execute(
                    "INSERT OR IGNORE INTO unread SELECT ?1, ?2, ?3, ?4 WHERE NOT EXISTS
                     (SELECT 1 FROM history WHERE tracker = ?1 AND series = ?2 AND chapter = ?3 AND finished AND read_at > ?4)",
                    params![r.tracker, r.series, r.chapter, r.marked_at],
                )?;
            }
            for t in &t.twins {
                tx.execute("INSERT OR IGNORE INTO twins VALUES (?1, ?2, ?3, ?4)", params![t.tracker, t.item.id, t.cluster, text(&t.item)?])?;
            }
            for r in &t.series_options {
                tx.execute("INSERT OR IGNORE INTO series_options VALUES (?1, ?2, ?3)", params![r.tracker, r.series, text(&r.options)?])?;
            }
            for r in &t.unwanted {
                tx.execute("INSERT OR IGNORE INTO unwanted VALUES (?1, ?2, ?3, ?4)", params![r.tracker, r.item.id, text(&r.item)?, r.added_at])?;
            }
            for r in &t.comment_series {
                tx.execute("INSERT OR IGNORE INTO comment_series VALUES (?1, ?2, ?3, ?4)", params![r.provider, r.tracker, r.series, text(&r.item)?])?;
            }
            // Older backups only have the last time of each chapter.
            let mut old: BTreeMap<(&str, &str, i64), (i64, u32)> = BTreeMap::new();
            for r in t.history.iter().filter(|r| t.times.is_empty() && r.reading.pages > 0) {
                let sum = old.entry((&r.tracker, &r.item.id, r.reading.read_at / 3600)).or_default();
                *sum = (sum.0 + r.seconds, sum.1 + u32::from(r.reading.finished));
            }
            let times = t.times.iter().map(|r| ((r.tracker.as_str(), r.series.as_str(), r.hour), (r.seconds, r.chapters)));
            for ((tracker, series, hour), (seconds, chapters)) in times.chain(old) {
                tx.execute(
                    "INSERT INTO reading_times VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT DO UPDATE SET seconds = max(seconds, ?4), chapters = max(chapters, ?5)",
                    params![tracker, series, hour, seconds, chapters],
                )?;
            }
            for (i, h) in t.hidden_pages.iter().enumerate() {
                let at = now() - i as i64;
                tx.execute("INSERT OR IGNORE INTO hidden_pages VALUES (?1, ?2, ?3, ?4)", params![h.look.bits, h.look.aspect, h.picture, at])?;
            }
            Ok(())
        })
    }
}
