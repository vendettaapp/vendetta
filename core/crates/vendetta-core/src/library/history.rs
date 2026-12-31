//! The reading history of this device, which doesn't depend on any tracker.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::library::days::{UtcOffsetChange, DAY_SECONDS};
use crate::library::text_search::parse_number;
use crate::library::undo::Undo;
use crate::library::volumes::{VolumeChapter, VolumeProgress, counts_on};
use crate::model::SeriesItem;
use crate::series::chapter_numbers::is_date_number;
use crate::series::chapters::{Chapter, NamedChapter, normalize_number};
use crate::settings::options::choices;
use crate::sources::progress::RemoteProgress;
use crate::store::{begin_action, now};
use crate::t;
use crate::{CoreError, Result, Tracking, Vendetta};

choices! {
    /// How much of the history to clear.
    HistoryPeriod { Hour = t::history_period::HOUR, Day = t::history_period::DAY, Week = t::history_period::WEEK, #[default] All = t::history_period::ALL }
}

/// The reading progress of one chapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ChapterProgress {
    /// The chapter's id on the tracker.
    pub chapter: String,
    pub name: String,
    /// The page index, from 0.
    pub page: u32,
    /// The scroll position on the page, from 0 to 1.
    #[serde(rename = "offset")]
    pub page_offset: f64,
    /// 0 if the chapter was marked as read without being opened.
    #[serde(rename = "pages")]
    pub page_count: u32,
    /// Stays `true` when the chapter is opened again.
    #[serde(rename = "finished")]
    pub is_finished: bool,
    /// Seconds since 1970, set by the core when the progress is recorded.
    pub read_at: i64,
}

impl ChapterProgress {
    fn text(&self) -> String {
        match (self.is_finished, self.page + 1, self.page_count) {
            (true, ..) => self.name.clone(),
            (false, page, 0) => t::history::at_page(&self.name, page),
            (false, page, count) => t::history::at_page_of(&self.name, page, count),
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryEntry {
    /// A chapter that was read twice has two entries with different ids.
    pub id: i64,
    pub item: SeriesItem,
    pub progress: ChapterProgress,
    /// The chapter, and the page if it wasn't finished.
    pub text: String,
}

choices! {
    /// Which chapters the history shows.
    HistoryFilter { #[default] All = t::history_filter::ALL, Unfinished = t::history_filter::UNFINISHED, NotInLibrary = t::history_filter::NOT_IN_LIBRARY }
}

/// Selects the entries of the history to load.
#[derive(Default)]
pub struct HistoryQuery<'a> {
    /// A part of the title, or empty for all series.
    pub title: &'a str,
    /// Only the last chapter of each series.
    pub latest_only: bool,
    pub unfinished_only: bool,
    /// The numbers of series to leave out.
    pub excluded_series: HashSet<i64>,
}

/// The history of one day.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryDay {
    /// Seconds since 1970, with the user's local time read as UTC.
    pub starts_at: i64,
    /// "Today" or "Yesterday". `None` for other days, which the apps show by date.
    pub name: Option<String>,
    pub groups: Vec<HistoryGroup>,
}

/// The chapters of one series that were read on one day.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HistoryGroup {
    /// The last chapter, and how many more there were.
    pub text: String,
    /// The entry that was read last.
    pub latest: HistoryEntry,
    /// The other entries, newest first.
    pub earlier: Vec<HistoryEntry>,
    /// Whether nothing of the series was read later, so that the user continues reading from here.
    pub is_latest: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadingTotals {
    pub chapter_count: u32,
    pub series_count: u32,
    pub seconds: i64,
}

#[uniffi::export]
impl Vendetta {
    /// Saves the progress of a chapter. `seconds` is the reading time since the last call for this chapter.
    pub fn record_reading(&self, tracker: String, item: SeriesItem, reading: ChapterProgress, seconds: u32) -> Result<()> {
        let (tracker, item) = self.resolve_item(tracker, item);
        let reading = ChapterProgress { read_at: now(), ..reading };
        self.queue_progress_report(&tracker, &item.id, &reading)?;
        self.store.record_reading(&tracker, &self.with_original_details(&tracker, item)?, &reading, seconds)
    }
    /// Marks chapters as read that were read elsewhere, also on the user's server.
    pub fn mark_chapters_read(&self, tracker: String, item: SeriesItem, chapters: Vec<NamedChapter>) -> Result<Arc<Undo>> {
        self.queue_marks(&tracker, &item.id, &marks(chapters.iter().map(|c| &c.id), true))?;
        let (tracker, item) = self.resolve_item(tracker, item);
        let chapters: Vec<_> = chapters.into_iter().map(|c| ChapterProgress { chapter: c.id, name: c.name, page: 0, page_offset: 0.0, page_count: 0, is_finished: true, read_at: now() }).collect();
        let action = begin_action()?;
        self.store.mark_chapters_read(&tracker, &self.with_original_details(&tracker, item)?, &chapters)?;
        Ok(Undo::for_action(&action, t::undo::marked_read(chapters.len() as u64)))
    }
    /// Marks chapters as unread on this device and on the user's server. A tracker stores a single chapter number, which doesn't change.
    pub fn mark_chapters_unread(&self, tracker: String, series: String, chapters: Vec<String>) -> Result<Arc<Undo>> {
        self.queue_marks(&tracker, &series, &marks(&chapters, false))?;
        let (tracker, series) = self.resolve_series(tracker, series);
        let action = begin_action()?;
        self.store.mark_chapters_unread(&tracker, &series, &chapters)?;
        Ok(Undo::for_action(&action, t::undo::marked_unread(chapters.len() as u64)))
    }
    /// Sets the progress to `chapter` and clears the unread marks of the chapters up to it.
    pub fn mark_read_up_to(&self, tracker: String, item: SeriesItem, chapter: Chapter) -> Result<()> {
        let (requested_tracker, requested_id) = (tracker.clone(), item.id.clone());
        let (tracker, item) = self.resolve_item(tracker, item);
        let _action = begin_action()?;
        let entry = self.store.entry(&tracker, &item.id)?;
        let finished: HashSet<_> = self.store.chapter_marks(&tracker, &item.id)?.0.into_iter().filter(|r| r.is_finished).map(|r| r.chapter).collect();
        let trackings: Vec<_> = entry.iter().flat_map(|e| [Some(e.tracking.clone()), e.previous_tracking.clone()]).flatten().collect();
        let was_read = |c: &Chapter| finished.contains(&c.id) || trackings.iter().any(|t| c.is_read_with(Some(t)));
        // During a reread, the chapters after this one stay unread.
        self.store.clear_unread_marks(&tracker, &item.id, entry.as_ref().is_none_or(|e| e.previous_tracking.is_none()))?;
        let current = entry.map(|e| e.tracking);
        let is_new = current.is_none();
        let progress = chapter.progress(current.clone());
        // The server has a mark for each chapter.
        let list = self.cached_chapters(requested_tracker.clone(), requested_id.clone(), chapter.language.clone()).map(|c| c.value).unwrap_or_default();
        let read: Vec<_> = list.iter().filter(|c| c.id == chapter.id || c.is_read_with(Some(&progress))).collect();
        self.queue_marks(&requested_tracker, &requested_id, &marks(read.iter().map(|c| &c.id), true))?;
        let newly_read: Vec<_> = read.into_iter().filter(|c| !was_read(c)).map(|c| c.id.clone()).collect();
        let is_in_volume = chapter.volume.is_some() && chapter.number.is_some();
        let keeps_higher = |t: &Tracking| Ok::<_, CoreError>(t.has_higher_chapter(&progress) && self.counts_on(&tracker, &item.id, t)?);
        let is_unsupported = is_in_volume && (!self.has_volumes(&tracker) || current.as_ref().map(keeps_higher).transpose()?.unwrap_or(false));
        if is_date_number(chapter.number.as_deref()) || is_unsupported {
            self.mark_read_on_device(&requested_tracker, SeriesItem { id: requested_id.clone(), ..item.clone() }, chapter)?;
        }
        let id = item.id.clone();
        self.save_tracking(tracker.clone(), item, Some(progress), false, |_| true)?;
        self.store.log_server_marks(&tracker, &id, &newly_read)?;
        if is_new { self.apply_new_series_placement(&requested_tracker, &requested_id) } else { Ok(()) }
    }
    /// The history of one series, newest first, without the progress of chapters that were marked as unread since.
    pub fn series_history(&self, tracker: String, series: String) -> Result<Vec<ChapterProgress>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        Ok(self.store.chapter_marks(&tracker, &series)?.0)
    }
    /// Chapters that the user marked as unread, whatever number the tracker has.
    pub fn chapters_marked_unread(&self, tracker: String, series: String) -> Result<Vec<String>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        Ok(self.store.chapter_marks(&tracker, &series)?.1.into_iter().collect())
    }
    /// Newest first, with only the last entry of each series if the user chose that. `title` can be a part of the title, or empty for all series.
    pub fn history(&self, tracker: String, title: String, filter: HistoryFilter, skip: u32, limit: u32) -> Result<Vec<HistoryEntry>> {
        let mut excluded_series = self.restricted_series()?.locked_series_numbers;
        if filter == HistoryFilter::NotInLibrary {
            let (series_numbers, library) = (self.store.series_numbers()?, self.library(tracker.clone())?);
            let ids = library.into_iter().flat_map(|e| e.other_ids.into_iter().chain([e.item.id]));
            excluded_series.extend(ids.filter_map(|id| series_numbers.get(&self.resolve_series(tracker.clone(), id))));
        }
        self.load_history(&tracker, &HistoryQuery { title: title.trim(), latest_only: self.app_options()?.groups_history, unfinished_only: filter == HistoryFilter::Unfinished, excluded_series }, skip, limit)
    }
    /// Groups entries of `history` by day, and those of one day by series.
    pub fn history_days(&self, entries: Vec<HistoryEntry>, clock: Vec<UtcOffsetChange>) -> Result<Vec<HistoryDay>> {
        let local_days = self.local_days(clock)?;
        let today = local_days.today();
        let (mut days, mut seen_series) = (Vec::<HistoryDay>::new(), HashSet::new());
        for entry in entries {
            let day = local_days.day_of(entry.progress.read_at);
            let starts_at = day * DAY_SECONDS;
            let is_latest = seen_series.insert(entry.item.id.clone());
            // When the clock is set back past the end of a day, the entries of that day aren't consecutive.
            let index = days.iter().rposition(|d| d.starts_at == starts_at).unwrap_or_else(|| {
                let name = match today - day {
                    // The time of an entry can be slightly in the future, because clocks differ.
                    ..=0 => Some(t::lists::TODAY.get().to_owned()),
                    1 => Some(t::lists::YESTERDAY.get().to_owned()),
                    _ => None,
                };
                days.push(HistoryDay { starts_at, name, groups: vec![] });
                days.len() - 1
            });
            let groups = &mut days[index].groups;
            match groups.iter_mut().find(|g| g.latest.item.id == entry.item.id) {
                Some(group) => group.earlier.push(entry),
                None => groups.push(HistoryGroup { text: entry.text.clone(), latest: entry, earlier: vec![], is_latest }),
            }
        }
        for group in days.iter_mut().flat_map(|d| &mut d.groups).filter(|g| !g.earlier.is_empty()) {
            group.text = t::history::and_more(&group.latest.text, group.earlier.len() as u64);
        }
        Ok(days)
    }
    /// Clears all entries of a series if `chapters` is empty, and the whole history without a series. Chapters stay marked as read, and
    /// reading times stay in the statistics.
    pub fn clear_history(&self, tracker: String, series: Option<String>, chapters: Vec<String>) -> Result<Arc<Undo>> {
        self.clear_history_since(tracker, series, &chapters, 0)
    }
    /// Clears the entries of the last hour, day or week, or all of them.
    pub fn clear_recent_history(&self, tracker: String, period: HistoryPeriod) -> Result<()> {
        let since = match period {
            HistoryPeriod::Hour => now() - 3600,
            HistoryPeriod::Day => now() - 24 * 3600,
            HistoryPeriod::Week => now() - 7 * 24 * 3600,
            HistoryPeriod::All => 0,
        };
        self.clear_history_since(tracker, None, &[], since).map(drop)
    }
    pub fn reading_totals(&self, tracker: String) -> Result<ReadingTotals> {
        self.store.reading_totals(&self.trackers_in(tracker)?, &self.restricted_series()?.locked_series_numbers)
    }
}

/// What the server is told about chapters that the user marks.
fn marks<'a>(chapters: impl IntoIterator<Item = &'a String>, is_read: bool) -> HashMap<String, RemoteProgress> {
    chapters.into_iter().map(|id| (id.clone(), RemoteProgress::of_mark(is_read, 0))).collect()
}

impl Vendetta {
    /// Marks chapters as read on this device if the tracker can't store the progress: a date, or a chapter of a volume where the numbers start
    /// again while the tracker has no volumes or counts on.
    pub(crate) fn mark_unsupported_progress(&self, tracker: &str, item: &SeriesItem, progress: &Tracking) -> Result<()> {
        let (owner, series) = self.resolve_series(tracker.to_owned(), item.id.clone());
        let Some(label) = progress.chapter.clone() else { return Ok(()) };
        let entry = self.store.entry(&owner, &series)?;
        // Something else of the entry is changed.
        if entry.as_ref().is_some_and(|e| e.tracking.has_same_position(progress)) {
            return Ok(());
        }
        if let Some(volumes) = entry.as_ref().and_then(|e| e.volumes.as_ref())
            && progress.volume.is_some() && (owner == BUILT_IN || self.has_volumes(&owner)) && !counts_on(&volumes.released, progress)
            && let Some(at) = volumes.find_progress(progress).filter(|at| volumes.last_read.is_some_and(|last_read| *at < last_read))
        {
            // The user went back. Otherwise the later chapters that were read here would still be the progress.
            self.store.clear_marks_after(&owner, &series, volumes, at)?;
        }
        let counts_on = |volumes: &VolumeProgress| entry.as_ref().is_some_and(|e| counts_on(&volumes.released, &e.tracking));
        let volumes = entry.as_ref().and_then(|e| e.volumes.as_ref()).filter(|v| progress.volume.is_some() && (!self.has_volumes(&owner) || counts_on(v)));
        let in_volume = volumes.and_then(|volumes| {
            let at = volumes.find_progress(progress)?;
            // The higher chapter that a tracker keeps isn't in the volume.
            let last = volumes.released.iter().find(|v| v.volume == at.volume).map_or(at.chapter, |v| v.last_chapter);
            Some((volumes, VolumeChapter { chapter: at.chapter.min(last), ..at }))
        });
        let label = in_volume.filter(|(_, at)| parse_number(Some(&label)) != Some(at.chapter)).map_or(label, |(_, at)| at.chapter.to_string());
        let number = normalize_number(&label);
        let (id, volume) = match in_volume {
            // As in `group_uploads`: only the first volume that has a number isn't named.
            Some((volumes, at)) if volumes.find(at.chapter).is_none_or(|first| first.volume != at.volume) => (format!("v{} c{number}", at.volume), progress.volume.clone()),
            Some(_) => (format!("c{number}"), progress.volume.clone()),
            None if is_date_number(Some(&label)) => (format!("c{number}"), None),
            None => return Ok(()),
        };
        let language = self.chapter_language(owner, series, vec![])?;
        let mut chapter = Chapter { id, number: Some(label), volume, language, ..Default::default() };
        chapter.set_name();
        self.mark_read_on_device(tracker, item.clone(), chapter)
    }
    /// Marks a chapter and those before it as read on this device, because the tracker can't store it. Those that the user marked as unread stay
    /// so, as with any other progress.
    fn mark_read_on_device(&self, tracker: &str, item: SeriesItem, chapter: Chapter) -> Result<()> {
        let id = item.id.clone();
        let (owner, item) = self.resolve_item(tracker.to_owned(), item);
        if owner == BUILT_IN && self.store.linked_series(&owner, &item.id)?.is_empty() {
            return Ok(());
        }
        let unread = self.store.chapter_marks(&owner, &item.id)?.1;
        let progress = chapter.progress(None);
        // The list can be missing, or older than a notification about the chapter.
        let list = self.cached_chapters(tracker.to_owned(), id, chapter.language.clone()).map(|c| c.value).unwrap_or_default();
        let earlier: Vec<_> = list.into_iter().filter(|c| c.id != chapter.id && !unread.contains(&c.id) && c.is_read_with(Some(&progress))).collect();
        let readings: Vec<_> = std::iter::once(chapter).chain(earlier).map(|c| ChapterProgress {
            chapter: c.id, name: c.name, page: 0, page_offset: 0.0, page_count: 0, is_finished: true, read_at: now(),
        }).collect();
        self.store.mark_chapters_read(&owner, &self.with_original_details(&owner, item)?, &readings)
    }
    /// The trackers whose series the lists of `tracker` contain: all of them for the built-in one.
    pub(crate) fn trackers_in(&self, tracker: String) -> Result<Vec<String>> {
        if tracker == BUILT_IN { self.library_tracker_ids() } else { Ok(vec![tracker]) }
    }
    fn clear_history_since(&self, tracker: String, series: Option<String>, chapters: &[String], since: i64) -> Result<Arc<Undo>> {
        let trackers = self.trackers_in(tracker.clone())?;
        let (tracker, series) = self.resolve_optional_series(tracker, series);
        let cleared = self.store.clear_history(&trackers, series.as_deref().map(|id| (tracker.as_str(), id)), chapters, since)?;
        Ok(Undo::for_removed_history(cleared))
    }
    /// Also the entries of restricted series.
    pub(crate) fn history_with_locked(&self, tracker: &str, title: &str, latest_only: bool, skip: u32, limit: u32) -> Result<Vec<HistoryEntry>> {
        self.load_history(tracker, &HistoryQuery { title, latest_only, ..Default::default() }, skip, limit)
    }
    fn load_history(&self, tracker: &str, query: &HistoryQuery, skip: u32, limit: u32) -> Result<Vec<HistoryEntry>> {
        let entries = self.store.history(&self.trackers_in(tracker.to_owned())?, query, skip, limit)?;
        let (items, readings): (Vec<_>, Vec<_>) = entries.into_iter().map(|r| ((r.tracker, r.item), (r.id, r.reading))).unzip();
        let items = self.with_display_details_for_all(items)?.into_iter().map(|(owner, item)| if tracker == BUILT_IN { listed_item(&owner, item) } else { item });
        Ok(items.zip(readings).map(|(item, (id, reading))| HistoryEntry { id, item, text: reading.text(), progress: reading }).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture as Device;

    #[test]
    fn history_groups_series_by_day() {
        let (device, t) = (Device::new(), || "t".to_owned());
        let core = device.open();
        let day = 86_400;
        for (id, chapter, read_at, finished) in [("a", "1", day, true), ("a", "2", 2 * day + 10, true), ("b", "1", 2 * day + 20, false), ("a", "3", 2 * day + 30, true), ("a", "4", 2 * day + 40, false)] {
            core.store.record_reading("t", &item(id), &ChapterProgress { is_finished: finished, ..reading(chapter, 1, 9, read_at) }, 0).unwrap();
        }
        let history = |filter| core.history(t(), String::new(), filter, 0, 10).unwrap();
        let summary = |days: &[HistoryDay]| days.iter().map(|d| (d.starts_at / day, d.groups.iter().map(|g| format!("{}{}+{}{}", g.latest.item.id, g.latest.progress.chapter, g.earlier.len(), if g.is_latest { "!" } else { "" })).collect::<Vec<_>>())).collect::<Vec<_>>();
        let by_day = |offset| core.history_days(history(HistoryFilter::All), vec![UtcOffsetChange { starts_at: 0, offset_seconds: offset }]).unwrap();
        let days = by_day(0);
        assert_eq!(summary(&days), [(2, vec!["a4+2!".to_owned(), "b1+0!".into()]), (1, vec!["a1+0".into()])]);
        assert_eq!(days[0].groups.iter().map(|g| g.text.as_str()).collect::<Vec<_>>(), ["Chapter 4, page 2 of 9 · 2 more", "Chapter 1, page 2 of 9"]);
        assert_eq!(days[0].groups[0].earlier[0].text, "Chapter 3", "read to the end");
        assert_eq!(summary(&by_day(-15)), [(2, vec!["a4+1!".to_owned(), "b1+0!".into()]), (1, vec!["a2+0".into()]), (0, vec!["a1+0".into()])]);
        let series_and_chapters = |filter| history(filter).iter().map(|e| e.item.id.clone() + &e.progress.chapter).collect::<Vec<_>>();
        assert_eq!(series_and_chapters(HistoryFilter::Unfinished), ["a4", "b1"]);
        let tracking = serde_json::from_value(serde_json::json!({ "status": "reading" })).unwrap();
        core.set_tracking(t(), item("a"), Some(tracking)).unwrap();
        assert_eq!(series_and_chapters(HistoryFilter::NotInLibrary), ["b1"]);
        // `skip` counts filtered entries only.
        assert_eq!(core.history(t(), String::new(), HistoryFilter::Unfinished, 1, 1).unwrap()[0].item.id, "b");
        core.add_category(t(), "Mine".into()).unwrap();
        core.set_category_membership(t(), "Mine".into(), vec!["b".into()], true).unwrap();
        core.set_category_rule(t(), "Mine".into(), crate::CategoryRule::Locked).unwrap();
        assert_eq!((series_and_chapters(HistoryFilter::NotInLibrary).len(), series_and_chapters(HistoryFilter::Unfinished)), (0, vec!["a4".to_owned()]));
    }

    #[test]
    fn history_days_use_the_offset_of_their_time() {
        let (device, t) = (Device::new(), || "t".to_owned());
        let core = device.open();
        let midnight = now().div_euclid(86_400) * 86_400;
        // Half past midnight in summer time and in winter time.
        let read_times = [midnight - 200 * 86_400 - 90 * 60, midnight - 86_400 - 30 * 60];
        for (n, at) in read_times.iter().enumerate() {
            core.store.record_reading("t", &item("a"), &reading(&n.to_string(), 1, 9, *at), 0).unwrap();
        }
        let days = |offsets: &[(i64, i32)]| {
            let offsets = offsets.iter().map(|&(since, offset)| UtcOffsetChange { starts_at: since, offset_seconds: offset }).collect();
            core.history_days(core.history(t(), String::new(), HistoryFilter::All, 0, 10).unwrap(), offsets).unwrap()
        };
        let two_offsets = days(&[(0, 7200), (midnight - 100 * 86_400, 3600)]);
        assert_eq!(two_offsets.iter().map(|d| d.starts_at - midnight).collect::<Vec<_>>(), [-86_400, -200 * 86_400]);
        assert_eq!(days(&[(0, 3600)])[1].starts_at - midnight, -201 * 86_400);
        // A chapter read just now belongs to today, whatever hour the day ends at.
        for (id, at) in [("b", now()), ("c", now() - 86_400)] {
            core.store.record_reading("t", &item(id), &reading("9", 1, 9, at), 0).unwrap();
        }
        for day_ends in [0, 4] {
            core.set_app_options(crate::AppOptions { day_end_hour: day_ends, ..core.app_options().unwrap() }).unwrap();
            for hour in 0..24 {
                let names: Vec<_> = days(&[(0, hour * 3600)]).into_iter().map(|d| d.name).collect();
                assert_eq!(names[..2], [Some("Today".to_owned()), Some("Yesterday".into())], "{day_ends} {hour}");
                assert_eq!(names.last(), Some(&None));
            }
        }
    }

    #[test]
    fn repeated_day_is_listed_once() {
        let (device, t) = (Device::new(), || "t".to_owned());
        let core = device.open();
        core.set_app_options(crate::AppOptions { day_end_hour: 3, ..core.app_options().unwrap() }).unwrap();
        // On the Chatham Islands clocks go from 3:45 back to 2:45, so the day ends twice at 3:00.
        let (clock_change, minute) = (100 * 86_400 - 9 * 3600, 60);
        let offsets = vec![UtcOffsetChange { starts_at: 0, offset_seconds: 12 * 3600 + 2700 }, UtcOffsetChange { starts_at: clock_change, offset_seconds: 11 * 3600 + 2700 }];
        assert_eq!((clock_change + 12 * 3600 + 2700) % 86_400, 3 * 3600 + 2700);
        for (n, minutes) in [-50, -20, 10, 20].iter().enumerate() {
            core.store.record_reading("t", &item("a"), &reading(&n.to_string(), 1, 9, clock_change + minutes * minute), 0).unwrap();
        }
        let days = core.history_days(core.history(t(), String::new(), HistoryFilter::All, 0, 10).unwrap(), offsets).unwrap();
        let chapters = |l: &HistoryGroup| std::iter::once(&l.latest).chain(&l.earlier).map(|e| e.progress.chapter.clone()).collect::<String>();
        assert_eq!(days.iter().map(|d| (d.starts_at / 86_400, d.groups.len(), chapters(&d.groups[0]))).collect::<Vec<_>>(), [(100, 1, "31".into()), (99, 1, "20".into())]);
    }
    use crate::store::Store;

    fn reading(chapter: &str, page: u32, pages: u32, read_at: i64) -> ChapterProgress {
        ChapterProgress { chapter: chapter.into(), name: format!("Chapter {chapter}"), page, page_offset: 0.25, page_count: pages, is_finished: false, read_at }
    }
    fn item(id: &str) -> SeriesItem {
        serde_json::from_str(&format!(r#"{{"id":"{id}","title":"Series {id}"}}"#)).unwrap()
    }

    #[test]
    fn history_excludes_chapters_marked_read() {
        let (store, trackers) = (Store::open(":memory:".as_ref()).unwrap(), ["t".to_owned()]);
        store.record_reading("t", &item("a"), &reading("c1", 4, 10, 100), 5).unwrap();
        store.record_reading("t", &item("b"), &reading("c1", 0, 10, 300), 5).unwrap();
        store.mark_chapters_read("t", &item("a"), &[reading("c1", 0, 0, 400), reading("c2", 0, 0, 400)]).unwrap();
        let query = |title, latest_only| HistoryQuery { title, latest_only, ..Default::default() };
        let names = |title, skip| store.history(&trackers, &query(title, false), skip, 10).unwrap().iter().map(|e| e.item.id.clone()).collect::<Vec<_>>();
        assert_eq!(names("", 0), ["b", "a"]);
        assert_eq!(names("", 1), ["a"]);
        assert_eq!(names("RIES A", 0), ["a"]);
        store.record_reading("t", &item("a"), &reading("c3", 0, 10, 500), 5).unwrap();
        let last = store.history(&trackers, &query("", true), 0, 10).unwrap();
        assert_eq!(last.iter().map(|e| (e.item.id.as_str(), e.reading.chapter.as_str())).collect::<Vec<_>>(), [("a", "c3"), ("b", "c1")]);
        store.clear_history(&trackers, None, &[], 500).unwrap();
        assert_eq!(names("", 0), ["b", "a"]);
        let marks = store.chapter_marks("t", "a").unwrap().0;
        assert_eq!(marks.iter().map(|r| (r.chapter.as_str(), r.is_finished, r.page)).collect::<Vec<_>>(), [("c3", false, 0), ("c1", true, 4), ("c2", true, 0)]);

        store.clear_history(&trackers, Some(("t", "a")), &["c1".into()], 0).unwrap();
        assert_eq!(names("", 0), ["b"]);
        store.clear_history(&trackers, None, &[], 0).unwrap();
        assert!(names("", 0).is_empty());
        assert_eq!(store.reading_totals(&trackers, &HashSet::new()).unwrap(), ReadingTotals { chapter_count: 2, series_count: 2, seconds: 15 });
    }

    #[test]
    fn reading_after_mark_unread_keeps_progress() {
        let fixture = crate::tests::Fixture::new();
        let core = fixture.open();
        let t = || "test".to_owned();
        let s = || "a".to_owned();
        core.record_reading(t(), item("a"), ChapterProgress { is_finished: true, ..reading("c3", 9, 10, 0) }, 60).unwrap();
        core.mark_chapters_unread(t(), s(), vec!["c3".into()]).unwrap();
        // The user opens chapter 3 within the same second and reads to page 5.
        core.record_reading(t(), item("a"), ChapterProgress { is_finished: false, ..reading("c3", 4, 10, 0) }, 10).unwrap();
        let history = core.series_history(t(), s()).unwrap();
        assert_eq!(history.len(), 1, "new in-progress reading after mark_unread was hidden");
        assert_eq!(history[0].page, 4);
    }
}
