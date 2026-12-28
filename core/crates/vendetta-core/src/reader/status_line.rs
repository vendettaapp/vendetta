//! The status line at the bottom of the reader.

use crate::settings::reader::ReaderOptions;
use crate::t;
use crate::{Result, Vendetta};

/// The current values for the status line.
#[derive(Debug, Clone, uniffi::Record)]
pub struct StatusLineInfo {
    /// From 0.
    pub page: u32,
    /// Another page than `page` if two are side by side.
    pub last_page: u32,
    /// 0 between chapters and while a chapter loads.
    pub page_count: u32,
    pub chapter: String,
    /// The average reading time of a page. None until enough chapters were read.
    pub seconds_per_page: Option<f64>,
    /// The time in the format of the device.
    pub time: String,
    /// From 0 to 100. None if the device doesn't report it.
    pub battery_percent: Option<u32>,
}

/// The page number for the status line and the slider, such as 6 / 7, or 6–7 / 7 for two pages side by side. The parameters count from 0.
#[uniffi::export]
pub fn page_number_text(page: u32, last_page: u32, page_count: u32) -> String {
    let (first, last) = ((page + 1).min(page_count), (last_page + 1).min(page_count));
    if last > first { format!("{first}–{last} / {page_count}") } else { format!("{first} / {page_count}") }
}

#[uniffi::export]
impl ReaderOptions {
    /// Whether any part of the status line is enabled.
    pub fn has_status_line(&self) -> bool {
        self.shows_page_number || self.shows_percent || self.shows_chapter || self.shows_time_left || self.shows_clock
    }
    /// The text of the status line, which may be empty.
    pub fn status_line(&self, info: StatusLineInfo) -> String {
        let (number, is_reading) = ((info.page.max(info.last_page) + 1).min(info.page_count), info.page_count > 0);
        let remaining_minutes = info.seconds_per_page.map(|pace| (f64::from(info.page_count - number) * pace / 60.0).ceil() as u64);
        let parts = [
            (self.shows_page_number && is_reading).then(|| page_number_text(info.page, info.last_page, info.page_count)),
            (self.shows_percent && is_reading).then(|| format!("{}%", number * 100 / info.page_count)),
            (self.shows_chapter && is_reading).then_some(info.chapter),
            remaining_minutes.filter(|m| self.shows_time_left && is_reading && *m > 0).map(t::reader::minutes_left),
            self.shows_clock.then_some(info.time),
            info.battery_percent.filter(|_| self.shows_clock).map(|b| format!("{b}%")),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join("  ·  ")
    }
}

#[uniffi::export]
impl Vendetta {
    /// The median reading time per page of the finished chapters of this series.
    pub fn average_seconds_per_page(&self, tracker: String, series: String) -> Result<Option<f64>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        Ok(median(self.store.recent_seconds_per_page(&tracker, &series)?))
    }
}

/// The median, so that single chapters that were skimmed or left open have no influence. None for less than three chapters.
pub(crate) fn median(mut times: Vec<f64>) -> Option<f64> {
    times.sort_unstable_by(f64::total_cmp);
    (times.len() > 2).then(|| times[times.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{ChapterProgress, SeriesItem};

    #[test]
    fn only_enabled_parts_are_shown() {
        let now = StatusLineInfo { page: 4, last_page: 4, page_count: 20, chapter: "Chapter 12".into(), seconds_per_page: Some(10.0), time: "21:45".into(), battery_percent: Some(80) };
        let all = ReaderOptions { shows_percent: true, shows_chapter: true, shows_time_left: true, shows_clock: true, ..Default::default() };
        assert_eq!(all.status_line(now.clone()), "5 / 20  ·  25%  ·  Chapter 12  ·  3 min left  ·  21:45  ·  80%");
        assert_eq!(ReaderOptions::default().status_line(now.clone()), "5 / 20");
        assert_eq!(all.status_line(StatusLineInfo { page_count: 0, page: 0, last_page: 0, ..now.clone() }), "21:45  ·  80%", "between chapters");
        assert_eq!(all.status_line(StatusLineInfo { page: 19, last_page: 19, battery_percent: None, ..now.clone() }), "20 / 20  ·  100%  ·  Chapter 12  ·  21:45", "no remaining time on the last page");
        assert_eq!(all.status_line(StatusLineInfo { page: 18, last_page: 19, ..now.clone() }), "19–20 / 20  ·  100%  ·  Chapter 12  ·  21:45  ·  80%", "two pages side by side");
        let none = ReaderOptions { shows_page_number: false, ..Default::default() };
        assert!(!none.has_status_line() && none.status_line(now).is_empty());
    }

    #[test]
    fn only_finished_chapters_determine_the_reading_time() {
        let core = Fixture::new().open();
        let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        let read = |chapter: &str, pages, finished, seconds| {
            let reading = ChapterProgress { chapter: chapter.into(), name: chapter.into(), page: 0, page_offset: 0.0, page_count: pages, is_finished: finished, read_at: 0 };
            core.record_reading("test".into(), item.clone(), reading, seconds).unwrap();
        };
        let seconds_per_page = || core.average_seconds_per_page("test".into(), "a".into()).unwrap();
        read("1", 20, true, 200);
        read("2", 10, true, 90);
        read("3", 10, false, 1);
        assert_eq!(seconds_per_page(), None, "one of the three chapters isn't finished");
        read("4", 10, true, 5000);
        assert_eq!(seconds_per_page(), Some(10.0));
    }
}
