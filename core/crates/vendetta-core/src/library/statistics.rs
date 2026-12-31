//! Reading statistics by day, month and year.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::dates::{date_from_days, days_from_date};
use crate::library::days::{DAY_SECONDS, LocalDays, UtcOffsetChange};
use crate::library::text_search::NameKey;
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
    /// The first and the last day of the period, in the format of `ReadingBar::starts_at`.
    pub starts_at: i64,
    pub ends_at: i64,
    /// Whether the user read anything before the period.
    pub has_earlier: bool,
    /// The difference to the reading time in the period before, if there was any.
    pub change_seconds: Option<i64>,
}

/// The reading time by time of day, by genre or by author.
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

/// `back` is the number of periods before the current one.
fn calculate_statistics(rows: &[DatedReading], today: i64, period: StatisticsPeriod, back: i64) -> ReadingStatistics {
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
        StatisticsPeriod::Week => (BarSpan::Day, today - 7 * back - 6, today - 7 * back),
        StatisticsPeriod::Month => (BarSpan::Day, today - 30 * back - 29, today - 30 * back),
        StatisticsPeriod::Year => (BarSpan::Month, month_index(today) - 12 * back - 11, month_index(today) - 12 * back),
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
    let start = bar_start(from) / DAY_SECONDS;
    let end = (bar_start(to + 1) / DAY_SECONDS - 1).min(today);
    // The current year isn't over, so it is compared with the same part of the one before.
    let (earlier_start, earlier_end) = match period {
        StatisticsPeriod::Week => (start - 7, end - 7),
        StatisticsPeriod::Month => (start - 30, end - 30),
        StatisticsPeriod::Year => (first_day_of_month(from - 12), (end - 365).min(start - 1)),
        StatisticsPeriod::All => (start, start - 1),
    };
    let earlier: Vec<_> = rows.iter().filter(|(day, _)| (earlier_start..=earlier_end).contains(day)).collect();
    let change_seconds = (!earlier.is_empty()).then(|| seconds - earlier.iter().map(|(_, r)| r.seconds).sum::<i64>());
    ReadingStatistics { seconds, chapter_count, series_count: 0, active_day_count: active_days.len() as u32, streak, longest_streak, span,
        bars: bars.into_values().collect(), most_read: vec![], breakdowns: vec![], has_year_in_review: false,
        starts_at: start * DAY_SECONDS, ends_at: end * DAY_SECONDS, has_earlier: first < start, change_seconds }
}

#[uniffi::export]
impl Vendetta {
    /// `back` is the number of periods before the current one, which ends today. `clock` has the user's offsets from UTC, oldest first.
    pub fn reading_statistics(&self, tracker: String, period: StatisticsPeriod, back: u32, clock: Vec<UtcOffsetChange>) -> Result<ReadingStatistics> {
        let days = self.local_days(clock)?;
        let rows = self.reading_times_by_day(&tracker, &days)?;
        let mut statistics = calculate_statistics(&rows, days.today(), period, back.into());
        statistics.has_year_in_review = !years_to_review(&rows).is_empty();
        let (first, last) = (statistics.starts_at / DAY_SECONDS, statistics.ends_at / DAY_SECONDS);
        let rows: Vec<_> = rows.into_iter().filter(|(day, _)| (first..=last).contains(day)).collect();
        let items = self.items_of_readings(&tracker, &rows)?;
        statistics.series_count = rows.iter().map(|(_, r)| r.series).collect::<HashSet<_>>().len() as u32;
        statistics.most_read = series_by_time(&rows, &items);
        statistics.breakdowns = vec![by_time_of_day(&rows, &items, &days), by_genre(&statistics.most_read), by_author(&statistics.most_read)];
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
        let all = calculate_statistics(&rows, first_day_of_month(year * 12 + 11), StatisticsPeriod::All, 0);
        let items = self.items_of_readings(&tracker, &rows)?;
        let read = series_by_time(&rows, &items);
        let time_of_day = by_time_of_day(&rows, &items, &days).shares.into_iter().max_by_key(|share| share.seconds);
        Ok(Some(YearInReview {
            year: year as i32,
            earlier_year: years.range(..year).next_back().map(|y| *y as i32),
            later_year: years.range(year + 1..).next().map(|y| *y as i32),
            seconds: all.seconds,
            chapter_count: all.chapter_count,
            series_count: rows.iter().map(|(_, r)| r.series).collect::<HashSet<_>>().len() as u32,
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
        let statistics = calculate_statistics(&rows, today, if today - first < 30 { StatisticsPeriod::Month } else { StatisticsPeriod::All }, 0);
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
            read_series: series_by_time(&rows, &self.items_of_readings(&tracker, &rows)?),
        })
    }
    /// The series that were read on a day of a `ReadingMonth`, longest reading time first.
    pub fn series_read_on_day(&self, tracker: String, starts_at: i64, clock: Vec<UtcOffsetChange>) -> Result<Vec<SeriesReadingTime>> {
        let mut rows = self.reading_times_by_day(&tracker, &self.local_days(clock)?)?;
        rows.retain(|(day, _)| *day == starts_at.div_euclid(DAY_SECONDS));
        Ok(series_by_time(&rows, &self.items_of_readings(&tracker, &rows)?))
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

fn by_genre(read: &[SeriesReadingTime]) -> ReadingBreakdown {
    ReadingBreakdown { title: t::library::GENRES.get().to_owned(), shares: longest_read(read, |item| &item.genres) }
}
fn by_author(read: &[SeriesReadingTime]) -> ReadingBreakdown {
    ReadingBreakdown { title: t::series_page::AUTHORS.get().to_owned(), shares: longest_read(read, |item| &item.authors) }
}
/// The five names with the most reading time. A series counts for each of its names.
fn longest_read(read: &[SeriesReadingTime], names: impl Fn(&SeriesItem) -> &Vec<String>) -> Vec<ReadingShare> {
    let mut by_name: HashMap<&str, Vec<&SeriesReadingTime>> = HashMap::new();
    for one in read.iter().filter(|one| one.seconds > 0) {
        names(&one.item).iter().for_each(|name| by_name.entry(name).or_default().push(one));
    }
    let all: i64 = read.iter().map(|one| one.seconds).sum();
    let mut sorted: Vec<_> = by_name.into_iter().map(|(name, series)| (std::cmp::Reverse(series.iter().map(|one| one.seconds).sum::<i64>()), name, series)).collect();
    sorted.sort_by_cached_key(|(seconds, name, _)| (*seconds, NameKey::new(name)));
    sorted.into_iter().take(5).map(|(std::cmp::Reverse(seconds), name, series)| {
        ReadingShare { name: name.to_owned(), seconds, share: seconds as f64 / all as f64, series: series.into_iter().cloned().collect() }
    }).collect()
}

fn by_time_of_day(rows: &[DatedReading], items: &HashMap<i64, SeriesItem>, days: &LocalDays) -> ReadingBreakdown {
    let parts = [(5..12, t::statistics::MORNING), (12..18, t::statistics::AFTERNOON), (18..23, t::statistics::EVENING), (0..0, t::statistics::NIGHT)];
    let place = |at: i64| parts.iter().position(|(hours, _)| hours.contains(&days.hour_of(at))).unwrap_or(parts.len() - 1);
    let all: i64 = rows.iter().map(|(_, r)| r.seconds).sum();
    let mut shares = vec![];
    for (index, (_, name)) in parts.iter().enumerate() {
        let rows: Vec<_> = rows.iter().filter(|(_, r)| r.seconds > 0 && place(r.at) == index).cloned().collect();
        let seconds: i64 = rows.iter().map(|(_, r)| r.seconds).sum();
        if seconds > 0 {
            shares.push(ReadingShare { name: name.get().to_owned(), seconds, share: seconds as f64 / all as f64, series: series_by_time(&rows, items) });
        }
    }
    ReadingBreakdown { title: t::statistics::TIME_OF_DAY.get().to_owned(), shares }
}
/// The series with the longest reading time first. Leaves out those without a title, which aren't in `items`.
fn series_by_time(rows: &[DatedReading], items: &HashMap<i64, SeriesItem>) -> Vec<SeriesReadingTime> {
    let mut by_series: HashMap<i64, (i64, u32)> = HashMap::new();
    for (_, r) in rows {
        let total = by_series.entry(r.series).or_default();
        *total = (total.0 + r.seconds, total.1 + r.chapters);
    }
    let mut sorted: Vec<_> = by_series.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted.into_iter().filter_map(|(series, (seconds, chapter_count))| Some(SeriesReadingTime { item: items.get(&series)?.clone(), seconds, chapter_count })).collect()
}

impl Vendetta {
    /// Leaves out restricted series, so that the statistics don't reveal them.
    fn reading_times_by_day(&self, tracker: &str, days: &LocalDays) -> Result<Vec<DatedReading>> {
        let (rows, locked) = (self.store.reading_times(&self.trackers_in(tracker.to_owned())?)?, self.restricted_series()?.locked_series_numbers);
        Ok(rows.into_iter().filter(|r| !locked.contains(&r.series)).map(|r| (days.day_of(r.at), r)).collect())
    }
    /// The items of all series in `rows` by our number, without those that have no title.
    fn items_of_readings(&self, tracker: &str, rows: &[DatedReading]) -> Result<HashMap<i64, SeriesItem>> {
        let series: Vec<_> = rows.iter().map(|(_, r)| r.series).collect::<HashSet<_>>().into_iter().collect();
        let mut items = self.store.items_by_series(&series, &self.trackers_in(tracker.to_owned())?)?;
        items.retain(|_, (_, item)| !item.title.is_empty());
        let (numbers, items): (Vec<_>, Vec<_>) = items.into_iter().unzip();
        let items = self.with_display_details_for_all(items)?.into_iter().map(|(owner, item)| if tracker == BUILT_IN { listed_item(&owner, item) } else { item });
        Ok(numbers.into_iter().zip(items).collect())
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
        let of = |offset, today| calculate_statistics(&on(offset), today, StatisticsPeriod::Week, 0);
        assert_eq!((of(0, 103).streak, of(2 * HOUR, 103).streak), (2, 3));
        assert_eq!((of(0, 104).streak, of(0, 105).streak), (2, 0));
        let week = of(0, 103);
        assert_eq!((week.seconds, week.chapter_count, week.active_day_count, week.bars.len()), (100, 3, 3, 7));
        assert_eq!(week.bars.iter().map(|b| b.seconds).collect::<Vec<_>>(), [0, 0, 0, 60, 0, 30, 10]);
        assert_eq!(calculate_statistics(&on(0), 200, StatisticsPeriod::Week, 0).seconds, 0);
        let all = calculate_statistics(&on(0), 103, StatisticsPeriod::All, 0);
        assert_eq!((all.seconds, all.bars.len()), (100, 6));
        assert_eq!((of(0, 200).longest_streak, of(2 * HOUR, 200).longest_streak), (2, 3));
        assert!(matches!(calculate_statistics(&on(0), 2000, StatisticsPeriod::All, 0).span, BarSpan::Year));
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
        let found = core.reading_statistics("test".into(), StatisticsPeriod::Week, 0, vec![]).unwrap().breakdowns;
        let shares = |b: &ReadingBreakdown| b.shares.iter().map(|s| (s.name.clone(), s.seconds, s.series.len())).collect::<Vec<_>>();
        assert_eq!(shares(&found[0]), [("Morning".to_owned(), 60, 1), ("Night".to_owned(), 40, 2)]);
        assert_eq!(shares(&found[1]), [("Drama".to_owned(), 100, 2), ("Action".to_owned(), 90, 1)]);
        assert_eq!(found[1].shares[1].share, 0.9);
    }

    #[test]
    fn earlier_periods_have_their_own_statistics() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let today = now().div_euclid(DAY_SECONDS);
        for (id, ago, seconds) in [("a", 0, 60), ("a", 6, 40), ("b", 7, 500), ("b", 13, 20), ("a", 21, 5)] {
            let reading = ChapterProgress { chapter: ago.to_string(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: (today - ago) * DAY_SECONDS };
            let item = SeriesItem { id: id.into(), title: id.into(), authors: vec![format!("Author {id}")], ..Default::default() };
            core.store.record_reading("test", &item, &reading, seconds).unwrap();
        }
        let of = |period, back| core.reading_statistics("test".into(), period, back, vec![]).unwrap();
        let weeks = [0, 1, 2, 3, 4].map(|back| of(StatisticsPeriod::Week, back));
        assert_eq!(weeks.each_ref().map(|w| (w.seconds, w.chapter_count, w.series_count, w.change_seconds, w.has_earlier)),
            [(100, 2, 1, Some(-420), true), (520, 2, 1, None, true), (0, 0, 0, Some(-5), true), (5, 1, 1, None, false), (0, 0, 0, None, false)]);
        assert_eq!((weeks[1].starts_at / DAY_SECONDS, weeks[1].ends_at / DAY_SECONDS), (today - 13, today - 7));
        assert_eq!((weeks[1].bars.len(), weeks[1].most_read.len(), weeks[1].most_read[0].item.id.as_str()), (7, 1, "b"));
        let authors = weeks[1].breakdowns.iter().find(|b| b.title == "Authors").unwrap();
        assert_eq!(authors.shares.iter().map(|s| (s.name.as_str(), s.seconds)).collect::<Vec<_>>(), [("Author b", 520)]);
        let (year, before, all) = (of(StatisticsPeriod::Year, 0), of(StatisticsPeriod::Year, 1), of(StatisticsPeriod::All, 0));
        assert_eq!((year.seconds, year.ends_at / DAY_SECONDS, before.bars.len(), before.ends_at + DAY_SECONDS), (625, today, 12, year.starts_at));
        assert_eq!((all.change_seconds, all.has_earlier), (None, false));
    }

    #[test]
    fn periods_end_on_the_local_day_in_every_time_zone() {
        let day = |year, month, day| days_from_date(year, month, day);
        let days = |(hours, minutes): (i32, i32), change: Option<(i64, i32)>| {
            let offset_seconds = hours * 3600 + minutes * 60;
            LocalDays::new([UtcOffsetChange { starts_at: 0, offset_seconds }].into_iter()
                .chain(change.map(|(starts_at, hours)| UtcOffsetChange { starts_at, offset_seconds: offset_seconds + hours * 3600 })).collect())
        };
        let check = |days: &LocalDays, at: i64, today: i64| {
            assert_eq!(days.day_of(at), today, "{at}");
            // Read long ago, so that all time has bars of years.
            let rows = [(day(2020, 5, 5), ReadingTime { series: 1, at: 0, seconds: 60, chapters: 1 })];
            let of = |period, back| {
                let found = calculate_statistics(&rows, days.day_of(at), period, back);
                assert_eq!(found.bars[0].starts_at, found.starts_at, "the first bar is the first day");
                (found.starts_at / DAY_SECONDS, found.ends_at / DAY_SECONDS, found.bars.last().unwrap().starts_at / DAY_SECONDS)
            };
            assert_eq!([0, 1].map(|back| of(StatisticsPeriod::Week, back)), [(today - 6, today, today), (today - 13, today - 7, today - 7)]);
            assert_eq!([0, 1].map(|back| of(StatisticsPeriod::Month, back)), [(today - 29, today, today), (today - 59, today - 30, today - 30)]);
            let month = month_index(today);
            assert_eq!([0, 1].map(|back| of(StatisticsPeriod::Year, back)), [
                (first_day_of_month(month - 11), today, first_day_of_month(month)),
                (first_day_of_month(month - 23), first_day_of_month(month - 11) - 1, first_day_of_month(month - 12)),
            ]);
            assert_eq!(of(StatisticsPeriod::All, 0), (day(2020, 1, 1), today, day(date_from_days(today).0, 1, 1)));
        };
        let times = [0, 1, 12 * 3600, DAY_SECONDS - 1];
        // The last days of a month and of a year, and a leap day.
        for today in [day(2026, 12, 29), day(2026, 12, 31), day(2027, 1, 1), day(2028, 2, 29), day(2028, 3, 1)] {
            for (hours, minutes) in [(-11, 0), (-4, 0), (-3, -30), (0, 0), (5, 45), (14, 0)] {
                let midnight = today * DAY_SECONDS - i64::from(hours * 3600 + minutes * 60);
                for time in times {
                    check(&days((hours, minutes), None), midnight + time, today);
                }
            }
        }
        // Clocks change by an hour at two at night, forwards and backwards, west and east of UTC.
        for (hours, change) in [(-4, -1), (-5, 1), (10, 1), (11, -1)] {
            let today = day(2027, 3, 14);
            let midnight = today * DAY_SECONDS - i64::from(hours) * 3600;
            let days = days((hours, 0), Some((midnight + 2 * 3600, change)));
            let end = midnight + DAY_SECONDS - i64::from(change) * 3600;
            for (at, today) in [(midnight - 1, today - 1), (midnight, today), (midnight + 2 * 3600, today), (end - 1, today), (end, today + 1)] {
                check(&days, at, today);
            }
        }
    }

    #[test]
    fn a_year_is_compared_with_the_same_part_of_the_one_before() {
        let day = |year, month, day| days_from_date(year, month, day);
        let row = |day: i64, seconds| (day, ReadingTime { series: 1, at: day * DAY_SECONDS, seconds, chapters: 1 });
        let rows = [row(day(2023, 7, 1), 10), row(day(2024, 6, 10), 20), row(day(2024, 6, 20), 400), row(day(2025, 6, 1), 100)];
        let of = |back| calculate_statistics(&rows, day(2025, 6, 15), StatisticsPeriod::Year, back);
        assert_eq!((of(0).seconds, of(0).change_seconds), (100, Some(70)), "20 June wasn't yet this year");
        assert_eq!((of(1).seconds, of(1).change_seconds, of(1).ends_at), (430, None, (day(2024, 7, 1) - 1) * DAY_SECONDS));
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
        assert!(core.reading_statistics("test".into(), StatisticsPeriod::Week, 0, vec![]).unwrap().has_year_in_review);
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
            let (found, month, sum) = (core.reading_statistics(t(), StatisticsPeriod::All, 0, vec![]).unwrap(), core.reading_month(t(), 0, 0, vec![]).unwrap(), core.reading_totals(t()).unwrap());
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
        let of = || core.reading_statistics("test".into(), StatisticsPeriod::Week, 0, vec![]).unwrap();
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
        assert_eq!(other.reading_statistics("test".into(), StatisticsPeriod::Week, 0, vec![]).unwrap(), found);
    }
}
