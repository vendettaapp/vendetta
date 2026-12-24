//! What was read, when, and for how long.

use std::collections::HashMap;

use rusqlite::params;

use crate::error::Result;
use crate::library::history::{HistoryEntry, Reading, ReadingTotals};
use crate::library::statistics::TimeRow;
use crate::model::SeriesItem;
use crate::reader::hidden_pages::{HiddenPage, PageLook};
use super::{Store, now, parse, text};

pub(super) fn time_row(r: &rusqlite::Row) -> rusqlite::Result<TimeRow> {
    Ok(TimeRow { tracker: r.get(0)?, series: r.get(1)?, hour: r.get(2)?, seconds: r.get(3)?, chapters: r.get(4)? })
}

pub(super) fn hidden_page(r: &rusqlite::Row) -> rusqlite::Result<HiddenPage> {
    Ok(HiddenPage { look: PageLook { bits: r.get(0)?, aspect: r.get(1)? }, picture: r.get(2)? })
}

impl Store {
    pub fn record(&self, tracker: &str, item: &SeriesItem, r: &Reading, seconds: u32) -> Result<()> {
        self.change(|tx| {
            let was_finished: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM history h WHERE tracker = ?1 AND series = ?2 AND chapter = ?3 AND finished
                 AND NOT EXISTS (SELECT 1 FROM unread u WHERE u.tracker = ?1 AND u.series = ?2 AND u.chapter = ?3))",
                [tracker, &item.id, &r.chapter],
                |row| row.get(0),
            )?;
            tx.execute(
                "INSERT INTO reading_times VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT DO UPDATE SET seconds = seconds + ?4, chapters = chapters + ?5",
                params![tracker, item.id, r.read_at / 3600, seconds, r.finished && !was_finished],
            )?;
            tx.execute(
                "INSERT INTO history VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (tracker, series, chapter) DO UPDATE
                 SET item = ?4, reading = ?5, seconds = seconds + ?7, read_at = ?8, finished = iif(
                     EXISTS (SELECT 1 FROM unread u WHERE u.tracker = ?1 AND u.series = ?2 AND u.chapter = ?3), ?6, max(finished, ?6))",
                params![tracker, item.id, r.chapter, text(item)?, text(r)?, r.finished, seconds, r.read_at, r.read_at],
            )?;
            if r.finished {
                tx.execute("DELETE FROM unread WHERE tracker = ?1 AND series = ?2 AND chapter = ?3", [tracker, &item.id, &r.chapter])?;
            } else {
                // Within the same second it still came after.
                tx.execute(
                    "UPDATE unread SET marked_at = min(marked_at, ?4 - 1) WHERE tracker = ?1 AND series = ?2 AND chapter = ?3",
                    params![tracker, item.id, r.chapter, r.read_at],
                )?;
            }
            Ok(())
        })
    }
    /// Leaves where a chapter was stopped alone.
    pub fn mark_read(&self, tracker: &str, item: &SeriesItem, chapters: &[Reading]) -> Result<()> {
        self.change(|tx| {
            let item_text = text(item)?;
            for r in chapters {
                tx.execute(
                    "INSERT INTO history VALUES (?1, ?2, ?3, ?4, ?5, 1, 0, ?6, ?6)
                     ON CONFLICT (tracker, series, chapter) DO UPDATE SET finished = 1",
                    params![tracker, item.id, r.chapter, item_text, text(r)?, r.read_at],
                )?;
                tx.execute("DELETE FROM unread WHERE tracker = ?1 AND series = ?2 AND chapter = ?3", [tracker, &item.id, &r.chapter])?;
            }
            Ok(())
        })
    }
    /// The history keeps when they were read before, unless they were only marked.
    pub fn mark_unread(&self, tracker: &str, series: &str, chapters: &[String]) -> Result<()> {
        self.change(|tx| {
            for chapter in chapters {
                tx.execute(
                    "DELETE FROM history WHERE tracker = ?1 AND series = ?2 AND chapter = ?3 AND json_extract(reading, '$.pages') = 0",
                    [tracker, series, chapter],
                )?;
                tx.execute("INSERT OR REPLACE INTO unread VALUES (?1, ?2, ?3, ?4)", params![tracker, series, chapter, now()])?;
            }
            Ok(())
        })
    }
    /// The chapters to read again, and since when.
    pub fn unread(&self, tracker: &str, series: &str) -> Result<HashMap<String, i64>> {
        let db = self.db();
        let mut q = db.prepare("SELECT chapter, marked_at FROM unread WHERE tracker = ?1 AND series = ?2")?;
        let rows = q.query_map([tracker, series], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
    pub fn forget_unread(&self, tracker: &str, series: Option<&str>) -> Result<()> {
        self.db().execute("DELETE FROM unread WHERE tracker = ?1 AND (?2 IS NULL OR series = ?2)", params![tracker, series])?;
        Ok(())
    }
    /// Newest first. Everything of one series, or a page of all that was opened.
    /// `latest` leaves only the last one of each series.
    pub fn history(&self, tracker: &str, series: Option<&str>, title: &str, latest: bool, skip: u32, limit: u32) -> Result<Vec<HistoryEntry>> {
        let db = self.db();
        let mut q = db.prepare(
            "WITH opened AS (
                 SELECT *, CASE WHEN ?6 THEN row_number() OVER (PARTITION BY series ORDER BY read_at DESC, chapter DESC) ELSE 1 END AS place
                 FROM history WHERE tracker = ?1 AND CASE WHEN ?2 IS NULL THEN json_extract(reading, '$.pages') > 0 ELSE series = ?2 END
             )
             SELECT item, reading, finished FROM opened
             WHERE place = 1 AND (?3 = '' OR instr(lower(json_extract(item, '$.title')), lower(?3)) > 0)
             ORDER BY read_at DESC, series, chapter LIMIT ?4 OFFSET ?5",
        )?;
        let rows = q.query_map(params![tracker, series, title, limit, skip, latest], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, bool>(2)?))
        })?;
        rows.map(|row| {
            let (item, reading, finished) = row?;
            Ok(HistoryEntry { item: parse(&item)?, reading: Reading { finished, ..parse(&reading)? } })
        })
        .collect()
    }
    /// One chapter, one series, or all of it.
    pub fn forget_history(&self, tracker: &str, series: Option<&str>, chapter: Option<&str>) -> Result<()> {
        self.change(|tx| {
            tx.execute(
                "DELETE FROM history WHERE tracker = ?1 AND (?2 IS NULL OR series = ?2) AND (?3 IS NULL OR chapter = ?3)",
                params![tracker, series, chapter],
            )?;
            if chapter.is_none() {
                tx.execute("DELETE FROM reading_times WHERE tracker = ?1 AND (?2 IS NULL OR series = ?2)", params![tracker, series])?;
            }
            Ok(())
        })
    }
    pub fn forget_history_since(&self, tracker: &str, since: i64) -> Result<()> {
        self.change(|tx| {
            tx.execute("DELETE FROM history WHERE tracker = ?1 AND read_at >= ?2", params![tracker, since])?;
            tx.execute("DELETE FROM reading_times WHERE tracker = ?1 AND hour >= ?2", params![tracker, since / 3600])?;
            Ok(())
        })
    }
    pub fn times(&self, tracker: &str) -> Result<Vec<TimeRow>> {
        let db = self.db();
        let mut q = db.prepare("SELECT tracker, series, hour, seconds, chapters FROM reading_times WHERE tracker = ?1")?;
        Ok(q.query_map([tracker], time_row)?.collect::<Result<_, _>>()?)
    }
    pub fn hidden_pages(&self) -> Result<Vec<HiddenPage>> {
        let db = self.db();
        let mut q = db.prepare("SELECT bits, aspect, picture FROM hidden_pages ORDER BY added_at DESC, bits")?;
        Ok(q.query_map([], hidden_page)?.collect::<Result<_, _>>()?)
    }
    pub fn add_hidden_page(&self, page: &HiddenPage, at: i64) -> Result<()> {
        self.db().execute("INSERT OR IGNORE INTO hidden_pages VALUES (?1, ?2, ?3, ?4)", params![page.look.bits, page.look.aspect, page.picture, at])?;
        Ok(())
    }
    pub fn remove_hidden_page(&self, look: &PageLook) -> Result<()> {
        self.db().execute("DELETE FROM hidden_pages WHERE bits = ?1", [&look.bits])?;
        Ok(())
    }
    pub fn reading_totals(&self, tracker: &str) -> Result<ReadingTotals> {
        let sql = "SELECT coalesce(sum(finished), 0), count(DISTINCT series), coalesce(sum(seconds), 0) FROM history WHERE tracker = ?1";
        let row = |r: &rusqlite::Row| Ok(ReadingTotals { chapters: r.get(0)?, series: r.get(1)?, seconds: r.get(2)? });
        Ok(self.db().query_row(sql, [tracker], row)?)
    }
}
