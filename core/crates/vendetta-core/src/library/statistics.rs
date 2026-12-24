//! When how much was read, for the statistics of a week, a month or a year.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::dates::{date_of, day_of};
use crate::model::SeriesItem;
use crate::settings::options::choices;
use crate::store::now;
use crate::t;
use crate::{Result, Vendetta};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

choices! {
    StatisticsPeriod { Week = t::statistics_period::WEEK, #[default] Month = t::statistics_period::MONTH, Year = t::statistics_period::YEAR, All = t::statistics_period::ALL }
}

/// What was read of a series within an hour. A row for each keeps this small, and still falls into the right day everywhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeRow {
    pub tracker: String,
    pub series: String,
    /// Hours since 1970.
    pub hour: i64,
    pub seconds: i64,
    /// Finished for the first time.
    pub chapters: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum BarSpan {
    Day,
    Month,
    Year,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingBar {
    /// When it starts: seconds since 1970 as if the reader's clock showed UTC.
    pub starts_at: i64,
    pub seconds: i64,
    pub chapters: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadSeries {
    pub item: SeriesItem,
    pub seconds: i64,
    pub chapters: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingStatistics {
    pub seconds: i64,
    pub chapters: u32,
    pub series: u32,
    /// Days on which anything was read, and how many there are in a row up to now. Yesterday's still count today.
    pub days: u32,
    pub streak: u32,
    pub span: BarSpan,
    /// Without holes, the oldest first.
    pub bars: Vec<ReadingBar>,
    /// By time, the ten most read.
    pub most_read: Vec<ReadSeries>,
}

/// Months since the year 0.
fn month(day: i64) -> i64 {
    let (year, month, _) = date_of(day);
    year * 12 + month - 1
}
fn first_day(month: i64) -> i64 {
    day_of(month.div_euclid(12), month.rem_euclid(12) + 1, 1)
}

fn count(rows: &[TimeRow], today: i64, offset: i64, period: StatisticsPeriod) -> ReadingStatistics {
    let day = |r: &TimeRow| (r.hour * HOUR + offset).div_euclid(DAY);
    let all_days: BTreeSet<i64> = rows.iter().map(day).collect();
    let mut last = if all_days.contains(&today) { today } else { today - 1 };
    let mut streak = 0;
    while all_days.contains(&last) {
        (streak, last) = (streak + 1, last - 1);
    }
    let first = all_days.first().copied().unwrap_or(today).min(today);
    // Bars are counted in days, months or years.
    let (span, from, to) = match period {
        StatisticsPeriod::Week => (BarSpan::Day, today - 6, today),
        StatisticsPeriod::Month => (BarSpan::Day, today - 29, today),
        StatisticsPeriod::Year => (BarSpan::Month, month(today) - 11, month(today)),
        StatisticsPeriod::All if month(today) - month(first) < 24 => (BarSpan::Month, month(first).min(month(today) - 5), month(today)),
        StatisticsPeriod::All => (BarSpan::Year, month(first).div_euclid(12), month(today).div_euclid(12)),
    };
    let place = |day: i64| match span {
        BarSpan::Day => day,
        BarSpan::Month => month(day),
        BarSpan::Year => month(day).div_euclid(12),
    };
    let start = |place: i64| match span {
        BarSpan::Day => place,
        BarSpan::Month => first_day(place),
        BarSpan::Year => first_day(place * 12),
    } * DAY;
    let mut bars: BTreeMap<i64, ReadingBar> = (from..=to).map(|p| (p, ReadingBar { starts_at: start(p), seconds: 0, chapters: 0 })).collect();
    let (mut seconds, mut chapters, mut days) = (0, 0, BTreeSet::new());
    for r in rows {
        let Some(bar) = bars.get_mut(&place(day(r))) else { continue };
        bar.seconds += r.seconds;
        bar.chapters += r.chapters;
        seconds += r.seconds;
        chapters += r.chapters;
        days.insert(day(r));
    }
    ReadingStatistics { seconds, chapters, series: 0, days: days.len() as u32, streak, span, bars: bars.into_values().collect(), most_read: vec![] }
}

#[uniffi::export]
impl Vendetta {
    /// `offset` is how many seconds the reader's clock is ahead of UTC.
    pub fn reading_statistics(&self, tracker: String, period: StatisticsPeriod, offset: i32) -> Result<ReadingStatistics> {
        let trackers = if tracker == BUILT_IN { self.all_trackers()? } else { vec![tracker.clone()] };
        let mut rows = vec![];
        for t in &trackers {
            rows.extend(self.store.times(t)?);
        }
        let offset = i64::from(offset);
        let today = (now() + offset).div_euclid(DAY);
        let mut found = count(&rows, today, offset, period);
        let since = found.bars.first().map_or(0, |b| b.starts_at) - offset;
        let mut by_series: HashMap<(String, String), (i64, u32)> = HashMap::new();
        for r in rows.into_iter().filter(|r| r.hour * HOUR >= since) {
            let sum = by_series.entry((r.tracker, r.series)).or_default();
            *sum = (sum.0 + r.seconds, sum.1 + r.chapters);
        }
        found.series = by_series.len() as u32;
        let mut most: Vec<_> = by_series.into_iter().collect();
        most.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let apart = self.apart()?;
        for ((from, series), (seconds, chapters)) in most.into_iter().filter(|((from, series), _)| !self.is_locked(&apart, from, series)).take(10) {
            let Some(entry) = self.store.history(&from, Some(&series), "", false, 0, 1)?.into_iter().next() else { continue };
            let Some(entry) = self.dressed(&from, vec![entry])?.into_iter().next() else { continue };
            let item = if tracker == BUILT_IN { listed_item(&from, entry.item) } else { entry.item };
            found.most_read.push(ReadSeries { item, seconds, chapters });
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::history::Reading;
    use crate::tests::Fixture;

    #[test]
    fn months_go_both_ways() {
        assert_eq!(month(0), 1970 * 12);
        assert_eq!(first_day(1970 * 12), 0);
        // 29 February 2024 and the day after.
        assert_eq!([month(19_782), month(19_783)], [2024 * 12 + 1, 2024 * 12 + 2]);
        for m in 1969 * 12..2101 * 12 {
            assert_eq!([month(first_day(m)), month(first_day(m) - 1)], [m, m - 1]);
        }
    }

    #[test]
    fn counts_by_the_readers_own_days() {
        let row = |hour, seconds, chapters| TimeRow { tracker: "t".into(), series: "a".into(), hour, seconds, chapters };
        // The last hour of day 100 in UTC is already day 101 two hours further east.
        let rows = [row(100 * 24 + 23, 60, 1), row(102 * 24, 30, 2), row(103 * 24 + 1, 10, 0)];
        let of = |offset, today| count(&rows, today, offset, StatisticsPeriod::Week);
        assert_eq!((of(0, 103).streak, of(2 * HOUR, 103).streak), (2, 3));
        assert_eq!((of(0, 104).streak, of(0, 105).streak), (2, 0));
        let week = of(0, 103);
        assert_eq!((week.seconds, week.chapters, week.days, week.bars.len()), (100, 3, 3, 7));
        assert_eq!(week.bars.iter().map(|b| b.seconds).collect::<Vec<_>>(), [0, 0, 0, 60, 0, 30, 10]);
        assert_eq!(count(&rows, 200, 0, StatisticsPeriod::Week).seconds, 0);
        let all = count(&rows, 103, 0, StatisticsPeriod::All);
        assert_eq!((all.seconds, all.bars.len()), (100, 6));
        assert!(matches!(count(&rows, 2000, 0, StatisticsPeriod::All).span, BarSpan::Year));
    }

    #[test]
    fn reading_adds_up() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        let read = |id: &str, finished, seconds| {
            let reading = Reading { chapter: "1".into(), name: "1".into(), page: 1, offset: 0.0, pages: 9, finished, read_at: 0 };
            core.record_reading("test".into(), item(id), reading, seconds).unwrap();
        };
        read("a", false, 20);
        read("a", true, 20);
        // The same chapter again takes time, but isn't another one.
        read("a", true, 5);
        read("b", false, 100);
        let of = || core.reading_statistics("test".into(), StatisticsPeriod::Week, 0).unwrap();
        let found = of();
        assert_eq!((found.seconds, found.chapters, found.series, found.streak), (145, 1, 2, 1));
        assert_eq!(found.most_read.iter().map(|s| (s.item.id.as_str(), s.seconds)).collect::<Vec<_>>(), [("b", 100), ("a", 45)]);
        // Backups have it, and restoring one twice doesn't count twice.
        let tables = core.store.tables().unwrap();
        core.forget_history("test".into(), Some("b".into()), None).unwrap();
        assert_eq!(of().seconds, 45);
        for _ in 0..2 {
            core.store.merge(&tables, |_| true).unwrap();
        }
        assert_eq!(of().seconds, 145);
        core.forget_history("test".into(), None, None).unwrap();
        // An older backup only has the history itself.
        core.store.merge(&crate::backup::Tables { times: vec![], ..tables }, |_| true).unwrap();
        assert_eq!((of().seconds, of().chapters), (145, 1));
    }
}
