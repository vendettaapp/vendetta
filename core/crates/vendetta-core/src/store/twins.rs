//! What a series is called elsewhere: on other trackers, and where its comments come from.

use rusqlite::{OptionalExtension, params};

use crate::error::{CoreError, Result};
use crate::model::SeriesItem;
use crate::trackers::other_trackers::Twin;
use super::{Store, parse, text};

impl Store {
    /// The others, not the one that is asked about.
    pub fn twins(&self, tracker: &str, series: &str) -> Result<Vec<Twin>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT t.cluster, t.tracker, t.item FROM twins t JOIN twins own USING (cluster)
             WHERE own.tracker = ?1 AND own.series = ?2 AND t.tracker != ?1 ORDER BY t.tracker",
        )?;
        let rows = q.query_map([tracker, series], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(cluster, tracker, item)| Ok(Twin { cluster, tracker, item: parse(&item)? }))).collect()
    }
    pub fn comment_series(&self, provider: &str, tracker: &str, series: &str) -> Result<Option<SeriesItem>> {
        let sql = "SELECT item FROM comment_series WHERE provider = ?1 AND tracker = ?2 AND series = ?3";
        let found: Option<String> = self.db().query_row(sql, [provider, tracker, series], |r| r.get(0)).optional()?;
        found.map(|item| parse(&item)).transpose()
    }
    pub fn save_comment_series(&self, provider: &str, tracker: &str, series: &str, item: Option<&SeriesItem>) -> Result<()> {
        match item {
            Some(item) => self.db().execute("INSERT OR REPLACE INTO comment_series VALUES (?1, ?2, ?3, ?4)", params![provider, tracker, series, serde_json::to_string(item).map_err(CoreError::internal)?])?,
            None => self.db().execute("DELETE FROM comment_series WHERE provider = ?1 AND tracker = ?2 AND series = ?3", [provider, tracker, series])?,
        };
        Ok(())
    }
    pub fn all_twins(&self) -> Result<Vec<Twin>> {
        let db = self.db();
        let mut q = db.prepare("SELECT cluster, tracker, item FROM twins ORDER BY cluster, tracker")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| r.map_err(Into::into).and_then(|(cluster, tracker, item)| Ok(Twin { cluster, tracker, item: parse(&item)? }))).collect()
    }
    /// The first one's others come along. Whatever the second was with before, it leaves.
    pub fn join_twins(&self, one: (&str, &SeriesItem), other: (&str, &SeriesItem)) -> Result<()> {
        self.change(|tx| {
            let cluster = |t: &str, s: &str| tx.query_row("SELECT cluster FROM twins WHERE tracker = ?1 AND series = ?2", [t, s], |r| r.get::<_, String>(0)).optional();
            let (own, theirs) = (cluster(one.0, &one.1.id)?, cluster(other.0, &other.1.id)?);
            let name = match (own, theirs) {
                (Some(own), _) => own,
                // It joins the other's group, when there is room for it.
                (None, Some(theirs)) => {
                    tx.execute("DELETE FROM twins WHERE cluster = ?1 AND tracker = ?2", [&theirs, one.0])?;
                    theirs
                }
                // Never one that was there before: some of its members may still be together.
                (None, None) => crate::trackers::auth::random()?,
            };
            for (tracker, item) in [one, other] {
                tx.execute("DELETE FROM twins WHERE (cluster = ?1 AND tracker = ?2) OR (tracker = ?2 AND series = ?3)", [&name, tracker, &item.id])?;
                tx.execute("INSERT INTO twins VALUES (?1, ?2, ?3, ?4)", params![tracker, item.id, name, text(item)?])?;
            }
            Ok(())
        })
    }
    pub fn leave_twins(&self, tracker: &str, series: &str, other: &str) -> Result<()> {
        self.db().execute(
            "DELETE FROM twins WHERE tracker = ?3 AND cluster = (SELECT cluster FROM twins WHERE tracker = ?1 AND series = ?2)",
            [tracker, series, other],
        )?;
        Ok(())
    }
    /// Those with edits of series that are on this tracker too.
    pub fn twin_trackers_waiting(&self, tracker: &str) -> Result<Vec<String>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT DISTINCT o.tracker FROM outbox o JOIN twins t USING (tracker, series) JOIN twins own USING (cluster)
             WHERE own.tracker = ?1 AND o.tracker != ?1",
        )?;
        let rows = q.query_map([tracker], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
