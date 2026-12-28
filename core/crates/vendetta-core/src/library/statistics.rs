//! Reading statistics by day, month and year.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::dates::{date_from_days, days_from_date};
use crate::library::days::{DAY_SECONDS, LocalDays, UtcOffsetChange};
use crate::model::SeriesItem;
use crate::settings::options::choices;
use crate::store::ReadingTime;
use crate::t;
use crate::{Result, Vendetta};

choices! {
    StatisticsPeriod { Week = t::statistics_period::WEEK, #[default] Month = t::statistics_period::MONTH, Year = t::statistics_period::YEAR, All = t::statistics_period::ALL }
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum BarSpan {
    Day,
    Month,
    Year,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingBar {
    /// Seconds since 1970, with the user's local time read as UTC.
    pub starts_at: i64,
    pub seconds: i64,
    pub chapter_count: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SeriesReadingTime {
    pub item: SeriesItem,
    pub seconds: i64,
    pub chapter_count: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingStatistics {
    pub seconds: i64,
    pub chapter_count: u32,
    pub series_count: u32,
    /// The number of days with reading. `streak` is the number of consecutive days up to today or yesterday.
    pub active_day_count: u32,
    pub streak: u32,
    pub longest_streak: u32,
    pub span: BarSpan,
    /// Oldest first, including days, months or years without reading.
    pub bars: Vec<ReadingBar>,
    /// The ten series with the longest reading time.
    pub most_read: Vec<SeriesReadingTime>,
    pub breakdowns: Vec<ReadingBreakdown>,
    /// Whether any year has enough reading for `year_in_review`.
    pub has_year_in_review: bool,
}

/// The reading time by time of day, or by genre.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingBreakdown {
    pub title: String,
    pub shares: Vec<ReadingShare>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingShare {
    pub name: String,
    pub seconds: i64,
    /// Of all reading time in the period, from 0 to 1.
    pub share: f64,
    /// Sorted by reading time.
    pub series: Vec<SeriesReadingTime>,
}

/// The highlights of a year of reading.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct YearInReview {
    pub year: i32,
    /// The closest other years with enough reading.
    pub earlier_year: Option<i32>,
    pub later_year: Option<i32>,
    pub seconds: i64,
    pub chapter_count: u32,
    pub series_count: u32,
    pub active_day_count: u32,
    pub longest_streak: u32,
    /// The month with the most reading, in the format of `ReadingBar.starts_at`.
    pub busiest_month: Option<i64>,
    /// Such as "Evening".
    pub time_of_day: Option<String>,
    /// Up to three, sorted by reading time.
    pub genres: Vec<String>,
    /// Up to six series.
    pub most_read: Vec<SeriesReadingTime>,
}

/// The reading of a single series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SeriesReadingStatistics {
    /// Covers the whole time since the series was started. `series_count` and `most_read` stay empty.
    pub statistics: ReadingStatistics,
    pub seconds_per_chapter: Option<i64>,
    /// The first and the last day with reading, in the format of `ReadingBar::starts_at`.
    pub first_read_day: i64,
    pub last_read_day: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CalendarDay {
    /// In the format of `ReadingBar::starts_at`.
    pub starts_at: i64,
    /// From 0 for no reading to 4 for the day of the month with the longest reading time.
    pub intensity: u8,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingMonth {
    pub starts_at: i64,
    pub seconds: i64,
    pub chapter_count: u32,
    /// All days of the month.
    pub days: Vec<CalendarDay>,
    /// The number of empty cells before the first day in the first week.
    pub leading_blank_count: u8,
    /// Whether the user read anything before this month.
    pub has_earlier_months: bool,
    /// Longest reading time first.
    pub read_series: Vec<SeriesReadingTime>,
}

/// The number of the month of a day, counted from the year 0.
fn month_index(day: i64) -> i64 {
    let (year, month, _) = date_from_days(day);
    year * 12 + month - 1
}
fn first_day_of_month(month: i64) -> i64 {
    days_from_date(month.div_euclid(12), month.rem_euclid(12) + 1, 1)
}

/// A reading time with its local day.
type DatedReading = (i64, ReadingTime);

fn calculate_statistics(rows: &[DatedReading], today: i64, period: StatisticsPeriod) -> ReadingStatistics {
    let reading_days: BTreeSet<i64> = rows.iter().map(|(day, _)| *day).collect();
    let last_day = if reading_days.contains(&today) { today } else { today - 1 };
    // The number of consecutive days up to each day.
    let (mut streaks, mut current_streak) = (HashMap::new(), 0);
    for day in &reading_days {
        current_streak = if reading_days.contains(&(day - 1)) { current_streak + 1 } else { 1 };
        streaks.insert(*day, current_streak);
    }
    let (streak, longest_streak) = (streaks.get(&last_day).copied().unwrap_or(0), streaks.values().copied().max().unwrap_or(0));
    let first = reading_days.first().copied().unwrap_or(today).min(today);
    // The index of a bar is a day, a month or a year.
    let (span, from, to) = match period {
        StatisticsPeriod::Week => (BarSpan::Day, today - 6, today),
        StatisticsPeriod::Month => (BarSpan::Day, today - 29, today),
        StatisticsPeriod::Year => (BarSpan::Month, month_index(today) - 11, month_index(today)),
        StatisticsPeriod::All if month_index(today) - month_index(first) < 24 => (BarSpan::Month, month_index(first).min(month_index(today) - 5), month_index(today)),
        StatisticsPeriod::All => (BarSpan::Year, month_index(first).div_euclid(12), month_index(today).div_euclid(12)),
    };
    let bar_index = |day: i64| match span {
        BarSpan::Day => day,
        BarSpan::Month => month_index(day),
        BarSpan::Year => month_index(day).div_euclid(12),
    };
    let bar_start = |bar_index: i64| match span {
        BarSpan::Day => bar_index,
        BarSpan::Month => first_day_of_month(bar_index),
        BarSpan::Year => first_day_of_month(bar_index * 12),
    } * DAY_SECONDS;
    let mut bars: BTreeMap<i64, ReadingBar> = (from..=to).map(|p| (p, ReadingBar { starts_at: bar_start(p), seconds: 0, chapter_count: 0 })).collect();
    let (mut seconds, mut chapter_count, mut active_days) = (0, 0, BTreeSet::new());
    for (day, r) in rows {
        let Some(bar) = bars.get_mut(&bar_index(*day)) else { continue };
        bar.seconds += r.seconds;
        bar.chapter_count += r.chapters;
        seconds += r.seconds;
        chapter_count += r.chapters;
        active_days.insert(*day);
    }
    ReadingStatistics { seconds, chapter_count, series_count: 0, active_day_count: active_days.len() as u32, streak, longest_streak, span,
        bars: bars.into_values().collect(), most_read: vec![], breakdowns: vec![], has_year_in_review: false }
}

#[uniffi::export]
impl Vendetta {
    /// `clock` has the user's offsets from UTC, oldest first.
    pub fn reading_statistics(&self, tracker: String, period: StatisticsPeriod, clock: Vec<UtcOffsetChange>) -> Result<ReadingStatistics> {
        let days = self.local_days(clock)?;
        let rows = self.reading_times_by_day(&tracker, &days)?;
        let mut statistics = calculate_statistics(&rows, days.today(), period);
        statistics.has_year_in_review = !years_to_review(&rows).is_empty();
        let first = statistics.bars.first().map_or(0, |b| b.starts_at / DAY_SECONDS);
        let rows: Vec<_> = rows.into_iter().filter(|(day, _)| *day >= first).collect();
        (statistics.series_count, statistics.most_read) = self.top_series_by_time(&tracker, rows.iter().cloned(), usize::MAX)?;
        statistics.breakdowns = vec![self.by_time_of_day(&tracker, &rows, &days)?, by_genre(&statistics.most_read)];
        statistics.breakdowns.retain(|b| !b.shares.is_empty());
        statistics.most_read.truncate(10);
        Ok(statistics)
    }
    /// Uses the last year with enough reading if `year` is missing. Returns `None` if no year has enough.
    pub fn year_in_review(&self, tracker: String, year: Option<i32>, clock: Vec<UtcOffsetChange>) -> Result<Option<YearInReview>> {
        let days = self.local_days(clock)?;
        let mut rows = self.reading_times_by_day(&tracker, &days)?;
        let years = years_to_review(&rows);
        let Some(year) = year.map(i64::from).filter(|year| years.contains(year)).or_else(|| years.last().copied()) else { return Ok(None) };
        rows.retain(|(day, _)| year_of(*day) == year);
        let all = calculate_statistics(&rows, first_day_of_month(year * 12 + 11), StatisticsPeriod::All);
        let (series_count, read) = self.top_series_by_time(&tracker, rows.iter().cloned(), usize::MAX)?;
        let time_of_day = self.by_time_of_day(&tracker, &rows, &days)?.shares.into_iter().max_by_key(|share| share.seconds);
        Ok(Some(YearInReview {
            year: year as i32,
            earlier_year: years.range(..year).next_back().map(|y| *y as i32),
            later_year: years.range(year + 1..).next().map(|y| *y as i32),
            seconds: all.seconds,
            chapter_count: all.chapter_count,
            series_count,
            active_day_count: all.active_day_count,
            longest_streak: all.longest_streak,
            busiest_month: all.bars.iter().max_by_key(|bar| bar.seconds).filter(|bar| bar.seconds > 0).map(|bar| bar.starts_at),
            time_of_day: time_of_day.map(|share| share.name),
            genres: by_genre(&read).shares.into_iter().take(3).map(|share| share.name).collect(),
            most_read: read.into_iter().take(6).collect(),
        }))
    }
    /// Returns `None` for a series that wasn't read on this device.
    pub fn series_reading_statistics(&self, tracker: String, series: String, clock: Vec<UtcOffsetChange>) -> Result<Option<SeriesReadingStatistics>> {
        let days = self.local_days(clock)?;
        // The built-in library can merge series that aren't linked, so all ids of the entry are used.
        let entry = if tracker == BUILT_IN { self.library(tracker.clone())? } else { vec![] }.into_iter().find(|e| e.item.id == series || e.other_ids.contains(&series));
        let ids = entry.into_iter().flat_map(|e| e.other_ids.into_iter().chain([e.item.id])).chain([series]).map(|id| self.resolve_series(tracker.clone(), id));
        let numbers: HashSet<_> = ids.map(|(tracker, id)| self.store.series_number(&tracker, &id)).collect::<Result<Vec<_>>>()?.into_iter().flatten().collect();
        let rows: Vec<_> = self.store.reading_times_of(&numbers)?.into_iter().map(|r| (days.day_of(r.at), r)).collect();
        let (Some(first), Some(last)) = (rows.iter().map(|r| r.0).min(), rows.iter().map(|r| r.0).max()) else { return Ok(None) };
        let today = days.today();
        let statistics = calculate_statistics(&rows, today, if today - first < 30 { StatisticsPeriod::Month } else { StatisticsPeriod::All });
        let per_chapter = (statistics.chapter_count > 0).then(|| statistics.seconds / i64::from(statistics.chapter_count));
        Ok(Some(SeriesReadingStatistics { statistics, seconds_per_chapter: per_chapter, first_read_day: first * DAY_SECONDS, last_read_day: last * DAY_SECONDS }))
    }
    /// `back` is the number of months before the current one. Weeks begin on `week_start`, from 0 for Monday.
    pub fn reading_month(&self, tracker: String, back: u32, week_start: u8, clock: Vec<UtcOffsetChange>) -> Result<ReadingMonth> {
        let days = self.local_days(clock)?;
        let rows = self.reading_times_by_day(&tracker, &days)?;
        let month = month_index(days.today()) - i64::from(back);
        let (from, to) = (first_day_of_month(month), first_day_of_month(month + 1));
        let has_earlier = rows.iter().any(|(day, _)| *day < from);
        let rows: Vec<_> = rows.into_iter().filter(|(day, _)| (from..to).contains(day)).collect();
        let mut seconds: BTreeMap<i64, i64> = (from..to).map(|day| (day, 0)).collect();
        for (day, r) in &rows {
            // Chapters that were marked as read have no reading time, but the day still counts.
            *seconds.entry(*day).or_default() += r.seconds.max(1);
        }
        let longest = seconds.values().copied().max().unwrap_or(0).max(1);
        Ok(ReadingMonth {
            starts_at: from * DAY_SECONDS,
            seconds: rows.iter().map(|(_, r)| r.seconds).sum(),
            chapter_count: rows.iter().map(|(_, r)| r.chapters).sum(),
            days: seconds.into_iter().map(|(day, seconds)| CalendarDay { starts_at: day * DAY_SECONDS, intensity: ((seconds * 4 + longest - 1) / longest) as u8 }).collect(),
            // Day 0, 1 January 1970, was a Thursday.
            leading_blank_count: (from + 3 - i64::from(week_start)).rem_euclid(7) as u8,
            has_earlier_months: has_earlier,
            read_series: self.top_series_by_time(&tracker, rows.into_iter(), usize::MAX)?.1,
        })
    }
    /// The series that were read on a day of a `ReadingMonth`, longest reading time first.
    pub fn series_read_on_day(&self, tracker: String, starts_at: i64, clock: Vec<UtcOffsetChange>) -> Result<Vec<SeriesReadingTime>> {
        let rows = self.reading_times_by_day(&tracker, &self.local_days(clock)?)?;
        Ok(self.top_series_by_time(&tracker, rows.into_iter().filter(|(day, _)| *day == starts_at.div_euclid(DAY_SECONDS)), usize::MAX)?.1)
    }
}

fn year_of(day: i64) -> i64 {
    month_index(day).div_euclid(12)
}
/// The years with at least 30 days of reading.
fn years_to_review(rows: &[DatedReading]) -> BTreeSet<i64> {
    let mut days: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    rows.iter().for_each(|(day, _)| { days.entry(year_of(*day)).or_default().insert(*day); });
    days.into_iter().filter(|(_, days)| days.len() >= 30).map(|(year, _)| year).collect()
}

/// The five genres with the most reading time. A series counts for each of its genres.
fn by_genre(read: &[SeriesReadingTime]) -> ReadingBreakdown {
    let mut genres: HashMap<&str, Vec<SeriesReadingTime>> = HashMap::new();
    for one in read.iter().filter(|one| one.seconds > 0) {
        one.item.genres.iter().for_each(|genre| genres.entry(genre).or_default().push(one.clone()));
    }
    let all: i64 = read.iter().map(|one| one.seconds).sum();
    let mut shares: Vec<_> = genres.into_iter().map(|(name, series)| {
        let seconds = series.iter().map(|one| one.seconds).sum();
        ReadingShare { name: name.to_owned(), seconds, share: seconds as f64 / all as f64, series }
    }).collect();
    shares.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
    shares.truncate(5);
    ReadingBreakdown { title: t::library::GENRES.get().to_owned(), shares }
}

impl Vendetta {
    fn by_time_of_day(&self, tracker: &str, rows: &[DatedReading], days: &LocalDays) -> Result<ReadingBreakdown> {
        let parts = [(5..12, t::statistics::MORNING), (12..18, t::statistics::AFTERNOON), (18..23, t::statistics::EVENING), (0..0, t::statistics::NIGHT)];
        let place = |at: i64| parts.iter().position(|(hours, _)| hours.contains(&days.hour_of(at))).unwrap_or(parts.len() - 1);
        let all: i64 = rows.iter().map(|(_, r)| r.seconds).sum();
        let mut shares = vec![];
        for (index, (_, name)) in parts.iter().enumerate() {
            let rows: Vec<_> = rows.iter().filter(|(_, r)| r.seconds > 0 && place(r.at) == index).cloned().collect();
            let seconds: i64 = rows.iter().map(|(_, r)| r.seconds).sum();
            if seconds > 0 {
                let series = self.top_series_by_time(tracker, rows.into_iter(), usize::MAX)?.1;
                shares.push(ReadingShare { name: name.get().to_owned(), seconds, share: seconds as f64 / all as f64, series });
            }
        }
        Ok(ReadingBreakdown { title: t::statistics::TIME_OF_DAY.get().to_owned(), shares })
    }
    /// Leaves out restricted series, so that the statistics don't reveal them.
    fn reading_times_by_day(&self, tracker: &str, days: &LocalDays) -> Result<Vec<DatedReading>> {
        let (rows, locked) = (self.store.reading_times(&self.trackers_in(tracker.to_owned())?)?, self.restricted_series()?.locked_series_numbers);
        Ok(rows.into_iter().filter(|r| !locked.contains(&r.series)).map(|r| (days.day_of(r.at), r)).collect())
    }
    /// The number of series, and the series with the longest reading time.
    fn top_series_by_time(&self, tracker: &str, rows: impl Iterator<Item = DatedReading>, limit: usize) -> Result<(u32, Vec<SeriesReadingTime>)> {
        let mut by_series: HashMap<i64, (i64, u32)> = HashMap::new();
        for (_, r) in rows {
            let total = by_series.entry(r.series).or_default();
            *total = (total.0 + r.seconds, total.1 + r.chapters);
        }
        let mut sorted: Vec<_> = by_series.into_iter().collect();
        sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let (trackers, mut items, mut totals) = (self.trackers_in(tracker.to_owned())?, vec![], vec![]);
        // Series without a title are left out, so each query loads more than `limit` can need.
        for chunk in sorted.chunks(limit.clamp(50, 500)) {
            let mut items_by_series = self.store.items_by_series(&chunk.iter().map(|(series, _)| *series).collect::<Vec<_>>(), &trackers)?;
            for (series, total) in chunk {
                if let Some(item) = items_by_series.remove(series).filter(|(_, item)| !item.title.is_empty()) {
                    items.push(item);
                    totals.push(*total);
                }
            }
            if items.len() >= limit {
                break;
            }
        }
        items.truncate(limit);
        let items = self.with_display_details_for_all(items)?.into_iter().map(|(owner, item)| if tracker == BUILT_IN { listed_item(&owner, item) } else { item });
        Ok((sorted.len() as u32, items.zip(totals).map(|(item, (seconds, chapters))| SeriesReadingTime { item, seconds, chapter_count: chapters }).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::now;
    use crate::library::history::ChapterProgress;
    use crate::tests::Fixture;

    #[test]
    fn month_index_round_trips() {
        assert_eq!(month_index(0), 1970 * 12);
        assert_eq!(first_day_of_month(1970 * 12), 0);
        // 29 February 2024 and the day after.
        assert_eq!([month_index(19_782), month_index(19_783)], [2024 * 12 + 1, 2024 * 12 + 2]);
        for m in 1969 * 12..2101 * 12 {
            assert_eq!([month_index(first_day_of_month(m)), month_index(first_day_of_month(m) - 1)], [m, m - 1]);
        }
    }

    #[test]
    fn statistics_use_local_days() {
        const HOUR: i64 = 3600;
        let row = |hour, seconds, chapters| ReadingTime { series: 1, at: hour * HOUR, seconds, chapters };
        // The last hour of day 100 in UTC is already day 101 two hours further east.
        let rows = [row(100 * 24 + 23, 60, 1), row(102 * 24, 30, 2), row(103 * 24 + 1, 10, 0)];
        let on = |offset: i64| rows.iter().map(|r| ((r.at + offset).div_euclid(DAY_SECONDS), r.clone())).collect::<Vec<_>>();
        let of = |offset, today| calculate_statistics(&on(offset), today, StatisticsPeriod::Week);
        assert_eq!((of(0, 103).streak, of(2 * HOUR, 103).streak), (2, 3));
        assert_eq!((of(0, 104).streak, of(0, 105).streak), (2, 0));
        let week = of(0, 103);
        assert_eq!((week.seconds, week.chapter_count, week.active_day_count, week.bars.len()), (100, 3, 3, 7));
        assert_eq!(week.bars.iter().map(|b| b.seconds).collect::<Vec<_>>(), [0, 0, 0, 60, 0, 30, 10]);
        assert_eq!(calculate_statistics(&on(0), 200, StatisticsPeriod::Week).seconds, 0);
        let all = calculate_statistics(&on(0), 103, StatisticsPeriod::All);
        assert_eq!((all.seconds, all.bars.len()), (100, 6));
        assert_eq!((of(0, 200).longest_streak, of(2 * HOUR, 200).longest_streak), (2, 3));
        assert!(matches!(calculate_statistics(&on(0), 2000, StatisticsPeriod::All).span, BarSpan::Year));
    }

    fn month_now() -> i64 {
        month_index(now().div_euclid(DAY_SECONDS))
    }

    #[test]
    fn statistics_handle_half_hour_offsets_and_dst() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        // Ten minutes past midnight, local time. The second reading was before the offset changed by an hour.
        let today = now().div_euclid(DAY_SECONDS);
        let (new, old) = (today - 2, today - 200);
        let clock = || vec![UtcOffsetChange { starts_at: 0, offset_seconds: 23_400 }, UtcOffsetChange { starts_at: (today - 100) * DAY_SECONDS, offset_seconds: 19_800 }];
        for (n, at) in [new * DAY_SECONDS + 600 - 19_800, old * DAY_SECONDS + 600 - 23_400].into_iter().enumerate() {
            let reading = ChapterProgress { chapter: n.to_string(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: at };
            core.store.record_reading("test", &SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }, &reading, 60).unwrap();
        }
        let own = core.series_reading_statistics(t(), "a".into(), clock()).unwrap().unwrap();
        assert_eq!((own.first_read_day / DAY_SECONDS, own.last_read_day / DAY_SECONDS), (old, new));
        let on = |day: i64| core.series_read_on_day(t(), day * DAY_SECONDS, clock()).unwrap().len();
        assert_eq!([old - 1, old, new - 1, new].map(on), [0, 1, 0, 1]);
    }

    #[test]
    fn reading_time_is_divided_by_time_of_day_and_genre() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let today = now().div_euclid(DAY_SECONDS) * DAY_SECONDS;
        for (id, genres, hour, seconds) in [("a", vec!["Drama", "Action"], 8, 60), ("a", vec!["Drama", "Action"], 23, 30), ("b", vec!["Drama"], 2, 10)] {
            let reading = ChapterProgress { chapter: hour.to_string(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: today - DAY_SECONDS + hour * 3600 };
            let item = SeriesItem { id: id.into(), title: id.into(), genres: genres.into_iter().map(Into::into).collect(), ..Default::default() };
            core.store.record_reading("test", &item, &reading, seconds).unwrap();
        }
        let found = core.reading_statistics("test".into(), StatisticsPeriod::Week, vec![]).unwrap().breakdowns;
        let shares = |b: &ReadingBreakdown| b.shares.iter().map(|s| (s.name.clone(), s.seconds, s.series.len())).collect::<Vec<_>>();
        assert_eq!(shares(&found[0]), [("Morning".to_owned(), 60, 1), ("Night".to_owned(), 40, 2)]);
        assert_eq!(shares(&found[1]), [("Drama".to_owned(), 100, 2), ("Action".to_owned(), 90, 1)]);
        assert_eq!(found[1].shares[1].share, 0.9);
    }

    #[test]
    fn a_year_with_enough_reading_can_be_looked_back_on() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let read = |id: &str, from: i64, count: i64, seconds: u32| {
            for day in from..from + count {
                let reading = ChapterProgress { chapter: day.to_string(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: day * DAY_SECONDS + 20 * 3600 };
                let item = SeriesItem { id: id.into(), title: id.into(), genres: vec!["Drama".into()], ..Default::default() };
                core.store.record_reading("test", &item, &reading, seconds).unwrap();
            }
        };
        let start = |year: i64, month: i64| days_from_date(year, month, 1);
        read("a", start(2022, 3), 31, 60);
        read("b", start(2023, 5), 29, 60);
        read("a", start(2024, 7), 20, 60);
        read("b", start(2024, 12), 25, 90);
        let review = |year| core.year_in_review("test".into(), year, vec![]).unwrap().unwrap();
        let last = review(None);
        assert_eq!((last.year, last.earlier_year, last.later_year), (2024, Some(2022), None), "2023 has too little");
        assert_eq!((last.seconds, last.chapter_count, last.series_count, last.active_day_count, last.longest_streak), (20 * 60 + 25 * 90, 45, 2, 45, 25));
        assert_eq!((last.busiest_month, last.time_of_day.as_deref(), last.genres), (Some(start(2024, 12) * DAY_SECONDS), Some("Evening"), vec!["Drama".to_owned()]));
        assert_eq!(last.most_read.iter().map(|r| r.item.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!((review(Some(2022)).year, review(Some(2022)).later_year), (2022, Some(2024)));
        assert!(core.reading_statistics("test".into(), StatisticsPeriod::Week, vec![]).unwrap().has_year_in_review);
        assert_eq!(core.year_in_review("other".into(), None, vec![]).unwrap(), None);
    }

    #[test]
    fn statistics_exclude_locked_series() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        for (id, seconds) in [("open", 60), ("secret", 600)] {
            let reading = ChapterProgress { chapter: "1".into(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 0 };
            core.record_reading(t(), SeriesItem { id: id.into(), title: id.into(), ..Default::default() }, reading, seconds).unwrap();
        }
        core.add_category(t(), "Mine".into()).unwrap();
        core.set_category_membership(t(), "Mine".into(), vec!["secret".into()], true).unwrap();
        let all = || {
            let (found, month, sum) = (core.reading_statistics(t(), StatisticsPeriod::All, vec![]).unwrap(), core.reading_month(t(), 0, 0, vec![]).unwrap(), core.reading_totals(t()).unwrap());
            [(found.series_count, found.seconds), (month.read_series.len() as u32, month.seconds), (sum.series_count, sum.seconds)]
        };
        assert_eq!(all(), [(2, 660); 3]);
        core.set_category_rule(t(), "Mine".into(), crate::CategoryRule::Locked).unwrap();
        assert_eq!(all(), [(1, 60); 3]);
        let today = core.series_reading_statistics(t(), "secret".into(), vec![]).unwrap().unwrap();
        assert_eq!(today.statistics.seconds, 600, "the page of the series still has it");
        assert_eq!(core.series_read_on_day(t(), today.first_read_day, vec![]).unwrap().len(), 1);
    }

    #[test]
    fn reading_times_are_added_up() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        let read = |id: &str, finished, seconds| {
            let reading = ChapterProgress { chapter: "1".into(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: finished, read_at: 0 };
            core.record_reading("test".into(), item(id), reading, seconds).unwrap();
        };
        read("a", false, 20);
        read("a", true, 20);
        // Reading a chapter again adds time, but no chapter.
        read("a", true, 5);
        read("b", false, 100);
        let of = || core.reading_statistics("test".into(), StatisticsPeriod::Week, vec![]).unwrap();
        let found = of();
        assert_eq!((found.seconds, found.chapter_count, found.series_count, found.streak), (145, 1, 2, 1));
        assert_eq!(found.most_read.iter().map(|s| (s.item.id.as_str(), s.seconds)).collect::<Vec<_>>(), [("b", 100), ("a", 45)]);
        let a = core.series_reading_statistics("test".into(), "a".into(), vec![]).unwrap().unwrap();
        assert_eq!((a.statistics.seconds, a.statistics.active_day_count, a.seconds_per_chapter, a.first_read_day), (45, 1, Some(45), a.last_read_day));
        assert!(core.series_reading_statistics("test".into(), "c".into(), vec![]).unwrap().is_none());
        let month = core.reading_month("test".into(), 0, 0, vec![]).unwrap();
        assert_eq!((month.seconds, month.chapter_count, month.read_series.len(), month.has_earlier_months), (145, 1, 2, false));
        let today: Vec<_> = month.days.iter().filter(|d| d.intensity > 0).collect();
        assert_eq!((today.len(), today[0].intensity, today[0].starts_at), (1, 4, a.first_read_day));
        assert_eq!(core.series_read_on_day("test".into(), a.first_read_day, vec![]).unwrap().len(), 2);
        assert!(core.series_read_on_day("test".into(), a.first_read_day - DAY_SECONDS, vec![]).unwrap().is_empty());
        let before = core.reading_month("test".into(), 1, 0, vec![]).unwrap();
        assert!(before.read_series.is_empty() && before.days.iter().all(|d| d.intensity == 0) && (28..32).contains(&before.days.len()));
        // The first weekday of a month follows the last one of the month before.
        assert_eq!((usize::from(before.leading_blank_count) + before.days.len()) % 7, usize::from(month.leading_blank_count));
        // 1 January 1970 was a Thursday, the fourth place of a week that begins on a Monday and the fifth of one from Sunday.
        let long_ago = (month_now() - 1970 * 12) as u32;
        assert_eq!([0, 6].map(|start| core.reading_month("test".into(), long_ago, start, vec![]).unwrap().leading_blank_count), [3, 4]);
        core.clear_history("test".into(), None, vec![]).unwrap();
        assert!(core.history("test".into(), String::new(), Default::default(), 0, 10).unwrap().is_empty() && of() == found, "statistics don't depend on the history");
        // Backups have the reading times, and restoring one twice doesn't add them twice.
        let tables = core.store.export_tables().unwrap();
        let other = Fixture::new();
        let other = other.open();
        for _ in 0..2 {
            other.store.import_tables(&tables, |_| true).unwrap();
        }
        assert_eq!(other.reading_statistics("test".into(), StatisticsPeriod::Week, vec![]).unwrap(), found);
    }
}
