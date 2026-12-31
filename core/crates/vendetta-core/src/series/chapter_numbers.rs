//! Chapter numbers that a source has wrong, and numbers that no chapter has although nothing is missing.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::all_sources::{BUILT_IN, to_uploads};
use crate::dates::format_iso;
use crate::library::text_search::parse_number;
use crate::library::undo::Undo;
use crate::library::volumes::{Released, released_volumes};
use crate::series::chapter_offset::add_offset;
use crate::series::chapters::{Chapter, group_uploads, normalize_number};
use crate::sources::chapter_lists::{SourceChapters, insertion_index, latest_chapter_in};
use crate::sources::chapter_matching::SourceChapter;
use crate::store::{RowChange, begin_action};
use crate::t;
use crate::{Result, SeriesOptions, SourceLink, Tracking, Vendetta};

/// The user's number for a chapter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct CorrectedNumber {
    /// The id of the chapter.
    pub chapter: String,
    /// The number as the source counts, or nothing if it doesn't count as a chapter.
    pub number: Option<String>,
}

/// Two chapters without a missing one between them, whatever their numbers say.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct IgnoredGap {
    /// The ids of the chapters.
    pub older: String,
    pub newer: String,
}

/// A number this much higher than all others, and this many times as high, is probably a date or an id.
const IMPLAUSIBLE_DISTANCE: f64 = 300.0;
const IMPLAUSIBLE_FACTOR: f64 = 3.0;
/// With fewer chapters, nothing is known about the usual numbers.
const MIN_CHAPTERS_TO_JUDGE: usize = 4;

/// No series has this many chapters. Higher numbers are dates such as 20240131 or 240131, which aren't progress on a tracker.
pub(crate) const CHAPTER_NUMBER_LIMIT: f64 = 1e5;

/// Whether the number of a chapter is a date.
pub(crate) fn is_date_number(label: Option<&str>) -> bool {
    parse_number(label).is_some_and(|n| n >= CHAPTER_NUMBER_LIMIT)
}

impl Tracking {
    /// With the progress of `existing` if this one is a date.
    pub(crate) fn without_date_number(self, existing: Option<&Tracking>) -> Self {
        if !is_date_number(self.chapter.as_deref()) {
            return self;
        }
        let (chapter, volume) = existing.map(|e| (e.chapter.clone(), e.volume.clone())).unwrap_or_default();
        Self { chapter, volume, ..self }
    }
}

/// Without the error of numbers that others keep with less precision: 12.1, not 12.100000381.
pub(crate) fn round_chapter_number(number: f64) -> f64 {
    (number * 1000.0).round() / 1000.0
}

pub(crate) fn is_implausible_after(before: f64, number: f64) -> bool {
    number > before * IMPLAUSIBLE_FACTOR && number - before > IMPLAUSIBLE_DISTANCE
}

/// Finds a highest number that can't be right. A number that two sources have is right.
pub(crate) fn implausible_number(lists: &[SourceChapters]) -> Option<f64> {
    let mut numbers: Vec<f64> = lists.iter().flat_map(|(_, list)| {
        let mut numbers: Vec<_> = list.iter().filter_map(|c| parse_number(c.number.as_deref())).collect();
        numbers.sort_by(f64::total_cmp);
        numbers.dedup();
        numbers
    }).collect();
    numbers.sort_by(f64::total_cmp);
    match numbers[..] {
        [.., before, highest] if numbers.len() >= MIN_CHAPTERS_TO_JUDGE && is_implausible_after(before, highest) => Some(highest),
        _ => None,
    }
}

impl SeriesOptions {
    fn corrected_number(&self, chapter: &str) -> Option<&CorrectedNumber> {
        self.corrected_numbers.iter().find(|corrected| corrected.chapter == chapter)
    }
    /// The number with which a source's chapter counts, if it does. `id` is that of the chapter in the list of the series.
    pub(crate) fn correct_label(&self, id: &str, label: Option<&str>, is_implausible: impl Fn(f64) -> bool) -> Option<String> {
        match self.corrected_number(id) {
            Some(corrected) => corrected.number.clone(),
            None => label.filter(|label| !parse_number(Some(label)).is_some_and(is_implausible)).map(str::to_owned),
        }
    }
}

/// The ids that the chapters of a source have in the list of the series, by their ids at the source.
pub(crate) fn listed_chapter_ids(chapters: &[SourceChapter]) -> HashMap<String, String> {
    group_uploads(to_uploads(chapters)).into_iter().flat_map(|chapter| chapter.uploads.into_iter().map(move |upload| (upload.id, chapter.id.clone()))).collect()
}

impl Chapter {
    /// Keeps the name, so that the chapter can still be found and read.
    pub(crate) fn remove_number(&mut self) {
        (self.number, self.volume, self.title) = (None, None, Some(self.name.clone()));
        self.set_name();
    }
}

/// Applies the user's corrections and leaves out the implausible number. `chapters` are the newest first and move to where they belong,
/// unless the numbers restart in every volume.
pub(crate) fn correct_numbers(chapters: &mut Vec<Chapter>, options: &SeriesOptions, implausible: Option<f64>, restarts: bool) {
    let mut moved = vec![];
    for (index, chapter) in chapters.iter_mut().enumerate() {
        let corrected = match options.corrected_number(&chapter.id) {
            Some(corrected) => corrected.number.clone(),
            None if implausible.is_some() && parse_number(chapter.number.as_deref()) == implausible => None,
            None => continue,
        };
        if corrected == chapter.number {
            continue;
        }
        chapter.original_number = chapter.number.take();
        match corrected {
            Some(corrected) => {
                chapter.number = Some(corrected);
                chapter.set_name();
                moved.push(index);
            }
            None => chapter.remove_number(),
        }
    }
    if !restarts {
        // From the last one, so that the other positions stay valid.
        let moved: Vec<_> = moved.into_iter().rev().map(|index| chapters.remove(index)).collect();
        for chapter in moved {
            let position = insertion_index(chapter.number.as_deref(), &chapters[..], |c| c.number.as_deref());
            chapters.insert(position, chapter);
        }
    }
}

/// Marks the chapters above gaps that the user ignores.
pub(crate) fn mark_ignored_gaps(chapters: &mut [Chapter], options: &SeriesOptions) {
    for index in 1..chapters.len() {
        chapters[index - 1].follows_ignored_gap = options.ignored_gaps.iter().any(|gap| gap.newer == chapters[index - 1].id && gap.older == chapters[index].id);
    }
}

#[uniffi::export]
impl Vendetta {
    /// Gives the chapter another number, or none if it doesn't count as a chapter.
    pub fn set_chapter_number(&self, tracker: String, series: String, chapter: Chapter, number: Option<String>) -> Result<Arc<Undo>> {
        let links = self.source_links(tracker.clone(), series.clone())?;
        let (tracker, series) = self.resolve_series(tracker, series);
        // Phones offer a comma in many languages.
        let number = number.map(|n| normalize_number(&n.replace(',', "."))).filter(|n| !n.is_empty());
        let is_from_source = self.store.source_check_times(&tracker)?.contains_key(&series);
        let offset = if is_from_source { self.chapter_offset(&tracker, &series)? } else { 0 };
        let action = begin_action()?;
        self.update_series_options(&tracker, &series, |mut options| {
            options.corrected_numbers.retain(|corrected| corrected.chapter != chapter.id);
            options.corrected_numbers.push(CorrectedNumber { chapter: chapter.id, number: number.as_deref().map(|n| add_offset(n, -offset)) });
            options
        })?;
        self.update_latest_chapter(&tracker, &series, &links)?;
        Ok(Undo::for_action(&action, t::undo::NUMBER_CORRECTED.get()))
    }
    /// Stops showing the chapters between two as missing. `chapters` is the whole list, `ids` are those of the two.
    pub fn ignore_gap(&self, tracker: String, series: String, chapters: Vec<Chapter>, ids: Vec<String>) -> Result<Arc<Undo>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let positions = || chapters.iter().enumerate().filter(|(_, c)| ids.contains(&c.id)).map(|(position, _)| position);
        // A hidden chapter can be between the two, with a gap on both sides.
        let between = positions().min().zip(positions().max()).map(|(first, last)| &chapters[first..=last]).unwrap_or_default();
        let gaps: Vec<_> = between.windows(2).filter(|pair| pair[1].missing_until(&pair[0]) > 0).map(|pair| IgnoredGap { older: pair[1].id.clone(), newer: pair[0].id.clone() }).collect();
        let action = begin_action()?;
        self.update_series_options(&tracker, &series, |mut options| {
            options.ignored_gaps.extend(gaps);
            options
        })?;
        Ok(Undo::for_action(&action, t::undo::GAP_IGNORED.get()))
    }
    pub fn reset_ignored_gaps(&self, tracker: String, series: String) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let _action = begin_action()?;
        self.update_series_options(&tracker, &series, |options| SeriesOptions { ignored_gaps: vec![], ..options })
    }
}

impl Vendetta {
    /// Finds the latest chapter in the library again after the corrected numbers changed. It may have been a wrong one.
    fn update_latest_chapter(&self, tracker: &str, series: &str, links: &[SourceLink]) -> Result<()> {
        let lists = self.cached_chapter_lists(links)?;
        if tracker == BUILT_IN {
            self.save_latest_chapter(series, &lists)?;
        } else if lists.iter().all(|(_, chapters)| chapters.is_empty()) {
            self.store.clear_latest_source_chapter(tracker, series)?;
        } else if self.store.source_check_times(tracker)?.contains_key(series) {
            self.save_latest_source_chapter(tracker, series, &lists)?;
        }
        self.mark_series_notified(tracker, series)
    }
    /// Does the same after an undone change of the options of a series, which its entries on all trackers share.
    pub(crate) fn update_latest_after_undo(&self, change: &RowChange) -> Result<()> {
        let corrected_numbers = |row: &Option<Value>| -> Vec<CorrectedNumber> {
            let options = row.as_ref().and_then(|r| serde_json::from_str::<SeriesOptions>(r["options"].as_str()?).ok());
            options.unwrap_or_default().corrected_numbers
        };
        if corrected_numbers(&change.before) == corrected_numbers(&change.after) {
            return Ok(());
        }
        for ((tracker, series), _) in self.store.series_numbers()?.into_iter().filter(|(_, number)| change.row()["series"] == *number) {
            let Ok(links) = self.source_links(tracker.clone(), series.clone()) else { continue };
            self.update_latest_chapter(&tracker, &series, &links)?;
        }
        Ok(())
    }
    /// The highest number in the lists of the sources with its date, as the sources count, without wrong ones.
    pub(crate) fn latest_corrected_chapter(&self, tracker: &str, series: &str, lists: &[SourceChapters]) -> Result<Option<(String, String)>> {
        Ok(latest_chapter_in(&self.corrected_lists(tracker, series, lists)?))
    }
    /// The same for what can be read already, and what is needed to count it. If the numbers start again in every volume, the date is that of the
    /// last one. Chapters that every source keeps locked are no news until they open.
    pub(crate) fn released_chapters(&self, tracker: &str, series: &str, lists: &[SourceChapters]) -> Result<(Option<(String, String)>, Released)> {
        let open = self.open_lists(tracker, series, lists)?;
        // As in `fill_gaps`: other sources add nothing to such a list. With an offset, the tracker counts on.
        let list = open.iter().map(|(_, list)| list).find(|list| !list.is_empty()).filter(|_| self.chapter_offset(tracker, series).is_ok_and(|offset| offset == 0));
        let volumes = list.map(|list| released_volumes(list)).unwrap_or_default();
        let is_latest = |c: &&SourceChapter| volumes.last().is_some_and(|v| parse_number(c.volume.as_deref()) == Some(v.volume) && parse_number(c.number.as_deref()) == Some(v.last_chapter));
        let released_at = list.and_then(|list| list.iter().find(is_latest)?.released_at);
        let numbers = open.iter().flat_map(|(_, list)| list).filter_map(|c| parse_number(c.number.as_deref()));
        let mut dates: Vec<f64> = numbers.filter(|n| *n >= CHAPTER_NUMBER_LIMIT).collect();
        dates.sort_unstable_by(f64::total_cmp);
        dates.dedup();
        Ok((latest_chapter_in(&open).map(|(number, date)| (number, released_at.map_or(date, format_iso))), Released { volumes, dates }))
    }
    /// The lists of the sources without wrong numbers and without locked chapters, unless those are on this device.
    fn open_lists<'a>(&self, tracker: &str, series: &str, lists: &'a [SourceChapters]) -> Result<Cow<'a, [SourceChapters]>> {
        let mut open = self.corrected_lists(tracker, series, lists)?;
        if lists.iter().any(|(_, list)| list.iter().any(SourceChapter::is_locked)) {
            let downloaded: HashSet<String> = self.store.downloads(Some((tracker, series)))?.into_iter().map(|download| download.chapter.id).collect();
            for ((_, open), (_, list)) in open.to_mut().iter_mut().zip(lists) {
                let ids = listed_chapter_ids(list);
                open.retain(|c| !c.is_locked() || ids.get(&c.id).is_some_and(|id| downloaded.contains(id)));
            }
        }
        Ok(open)
    }
    /// The lists of the sources without wrong numbers.
    fn corrected_lists<'a>(&self, tracker: &str, series: &str, lists: &'a [SourceChapters]) -> Result<Cow<'a, [SourceChapters]>> {
        let options = self.store.series_options(tracker, series)?;
        let implausible = implausible_number(lists);
        if implausible.is_none() && options.corrected_numbers.is_empty() {
            return Ok(lists.into());
        }
        let correct = |(link, list): &SourceChapters| {
            let ids = listed_chapter_ids(list);
            let correct = |chapter: &SourceChapter| {
                let number = options.correct_label(ids.get(&chapter.id)?, chapter.number.as_deref(), |number| implausible == Some(number))?;
                Some(SourceChapter { number: Some(number), ..chapter.clone() })
            };
            (link.clone(), list.iter().filter_map(correct).collect())
        };
        Ok(lists.iter().map(correct).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapters::Uploads;
    use crate::sources::chapter_matching::{ChapterMatch, match_chapter};
    use crate::tests::Fixture;
    use crate::ChapterListOptions;
    use futures::executor::block_on;
    use serde_json::json;

    const ENGLISH: &str = "en";
    fn source_chapters(numbers: &[&str]) -> Vec<SourceChapter> {
        numbers.iter().map(|n| SourceChapter { id: format!("x{n}"), name: String::new(), number: Some((*n).into()), volume: None, group: None, released_at: Some(5), detail: None }).collect()
    }
    fn link(source: &str) -> SourceLink {
        serde_json::from_value(json!({ "source": source, "source_name": source, "manga": "m", "title": "A" })).unwrap()
    }
    #[test]
    fn numbers_of_less_precision_are_rounded() {
        assert_eq!(round_chapter_number(123.1_f32.into()).to_string(), "123.1");
        assert_eq!(round_chapter_number(12.0).to_string(), "12");
    }
    /// The tracker has no chapter lists, so the chapters are those of the source.
    fn core_with(numbers: &[&str]) -> Arc<Vendetta> {
        let core = Fixture::new().open();
        let list: Uploads = Uploads { of_source: true, ..crate::all_sources::to_uploads(&source_chapters(numbers)) };
        core.cache_response("one", "chapters", ("a", ENGLISH), &list).unwrap();
        core.link_source("one".into(), "a".into(), link("s")).unwrap();
        core.store.cache_chapter_list(&crate::store::ChapterListKey::from(&link("s")), &source_chapters(numbers)).unwrap();
        core.save_latest_source_chapter("one", "a", &core.cached_chapter_lists(&[link("s")]).unwrap()).unwrap();
        core
    }
    fn chapters(core: &Vendetta) -> Vec<Chapter> {
        core.cached_chapters("one".into(), "a".into(), ENGLISH.into()).unwrap().value
    }
    fn names(core: &Vendetta) -> Vec<String> {
        chapters(core).into_iter().map(|c| c.name).collect()
    }

    #[test]
    fn a_single_number_far_above_the_others_is_implausible() {
        let find = |lists: &[&[&str]]| implausible_number(&lists.iter().map(|numbers| (link("s"), source_chapters(numbers))).collect::<Vec<_>>());
        assert_eq!(find(&[&["20261226", "57", "56", "55"]]), Some(20261226.0));
        assert_eq!(find(&[&["575", "57", "56", "55"], &["57", "56"]]), Some(575.0));
        assert_eq!(find(&[&["575", "57", "56", "55"], &["575"]]), None, "two sources have it");
        assert_eq!(find(&[&["1160", "1159", "3", "2", "1"]]), None, "some sources only have the first and the last chapters");
        assert_eq!(find(&[&["150", "57", "56", "55"]]), None);
        assert_eq!(find(&[&["700", "1"]]), None);
    }

    #[test]
    fn reading_up_to_a_date_marks_the_chapters_here() {
        let core = core_with(&["20240207", "20240131", "20240124"]);
        let item = || crate::SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.mark_read_up_to("one".into(), item(), chapters(&core).remove(1)).unwrap();
        let read: Vec<_> = core.series_history("one".into(), "a".into()).unwrap().into_iter().filter(|r| r.is_finished).map(|r| r.chapter).collect();
        assert_eq!((read.len(), read.contains(&chapters(&core)[0].id)), (2, false));
        assert_eq!(core.tracking_of("one", "a").unwrap().unwrap().chapter, None);
        let unread = |read: &str, latest: &str| {
            let entry: crate::LibraryEntry = serde_json::from_value(serde_json::json!({ "item": { "id": "a", "title": "A", "chapter": latest }, "tracking": { "status": "reading", "chapter": read } })).unwrap();
            entry.count_unread(&[])
        };
        assert_eq!([("12", "15"), ("12", "20240131"), ("20240131", "20240207"), ("20240207", "20240207"), ("0", "20240131")].map(|(read, latest)| unread(read, latest)), [Some(3), None, Some(1), Some(0), Some(1)]);
    }

    #[test]
    fn locked_chapters_are_news_when_they_open() {
        let core = core_with(&["2", "1"]);
        let item = || crate::SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.set_tracking("one".into(), item(), Some(Tracking { status: crate::TrackingStatus::Reading, chapter: Some("2".into()), ..Default::default() })).unwrap();
        core.mark_library_notified("one").unwrap();
        let check = |numbers: &[&str], locked: &[&str]| {
            let list: Vec<_> = source_chapters(numbers).into_iter().map(|c| if locked.contains(&&c.id[1..]) { SourceChapter { name: "🔒".into(), ..c } } else { c }).collect();
            core.save_latest_source_chapter("one", "a", &[(link("s"), list)]).unwrap();
            let news = futures::executor::block_on(core.fetch_new_chapters("one".into(), vec![])).unwrap();
            let entry = core.library("one".into()).unwrap().remove(0);
            (entry.item.chapter.unwrap(), entry.unread_count, news.chapters.into_iter().map(|c| c.text).collect::<Vec<_>>().join(", "))
        };
        assert_eq!(check(&["4", "3", "2", "1"], &["4", "3"]), ("2".into(), Some(0), String::new()));
        assert_eq!(check(&["4", "3", "2", "1"], &["4"]), ("3".into(), Some(1), "Chapter 3 is out".into()));
        core.mark_new_chapters_notified("one".into()).unwrap();
        assert_eq!(check(&["5", "4", "3", "2", "1"], &["5"]), ("4".into(), Some(2), "Chapter 4 is out".into()));
        let chapter = Chapter { id: "c5".into(), number: Some("5".into()), ..Default::default() };
        let download = json!({ "tracker": "one", "item": item(), "chapter": chapter }).to_string();
        core.store.db().execute("INSERT INTO downloads (tracker, series, chapter, download) VALUES ('one', 'a', 'c5', ?1)", [download]).unwrap();
        assert_eq!(check(&["5", "4", "3", "2", "1"], &["5"]).0, "5", "it is on this device");
    }

    #[test]
    fn dates_that_were_read_here_count_everywhere() {
        let core = core_with(&["20240207", "20240131", "20240124"]);
        let one = || "one".to_owned();
        let item = || crate::SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        let reading = || Some(crate::Tracking { status: crate::TrackingStatus::Reading, ..Default::default() });
        core.set_tracking(one(), item(), reading()).unwrap();
        let entry = || core.library(one()).unwrap().remove(0);
        let state = || (entry().last_read_date, entry().unread_count);
        assert_eq!(state(), (None, Some(3)));
        let in_sheet = || core.tracking_details(one(), "a".into()).unwrap().last_read_date;
        assert_eq!(in_sheet().as_deref(), Some("None"));
        core.mark_read_up_to(one(), item(), chapters(&core).remove(1)).unwrap();
        assert_eq!(state(), (Some("20240131".into()), Some(1)));
        assert!(entry().read_at.is_some());
        assert_eq!(in_sheet().as_deref(), Some("2024-01-31"));
        core.set_app_options(crate::AppOptions { notifies_only_caught_up: true, shows_badge: true, ..Default::default() }).unwrap();
        let is_silent = || !core.silent_series(one()).unwrap().is_empty();
        assert_eq!((is_silent(), core.unread_series_count(one()).unwrap()), (true, 1));
        // "Mark All as Read" in the library.
        core.set_tracking(one(), item(), crate::caught_up_tracking(entry())).unwrap();
        assert_eq!((state(), is_silent()), ((Some("20240207".into()), Some(0)), false));
        assert_eq!((crate::caught_up_tracking(entry()), core.unread_series_count(one()).unwrap()), (None, 0));
        assert_eq!(core.tracking_of("one", "a").unwrap(), reading(), "the tracker never gets a date");

        core.mark_chapters_unread(one(), "a".into(), vec![chapters(&core).remove(0).id]).unwrap();
        assert_eq!(state(), (Some("20240131".into()), Some(1)));
        // From a notification, also when its chapter isn't in the list yet.
        let _no_tracker_to_send_to = block_on(core.mark_notified_chapters_read(one(), "a".into(), "20240214".into()));
        assert_eq!(state(), (Some("20240214".into()), Some(0)));
        core.set_tracking(one(), item(), reading().map(|t| Tracking { chapter: Some("31".into()), ..t })).unwrap();
        assert_eq!(in_sheet(), None, "the tracker has its own number, which can be changed");
    }

    #[test]
    fn dates_are_counted_and_not_subtracted() {
        let core = core_with(&["20240207", "20240131", "20240124", "20240117"]);
        let item = crate::SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.set_tracking("one".into(), item.clone(), Some(Tracking { status: crate::TrackingStatus::Reading, ..Default::default() })).unwrap();
        let check = || core.save_latest_source_chapter("one", "a", &core.cached_chapter_lists(&[link("s")]).unwrap()).unwrap();
        let state = || {
            let e = core.library("one".into()).unwrap().remove(0);
            let text = crate::library::view::library_progress_text(e.last_read_chapter().cloned(), None, e.item.chapter.clone(), e.unread_count);
            (text, e.unread_count, e.progress)
        };
        check();
        assert_eq!(state(), ("Not started · latest is from 2024-02-07".into(), Some(4), None));
        core.mark_read_up_to("one".into(), item.clone(), chapters(&core).remove(3)).unwrap();
        assert_eq!(state(), ("Read up to 2024-01-17 · 3 unread".into(), Some(3), Some(0.25)));
        // Progress that the tracker counts in another way can't be compared with them.
        core.store.save_edit("one", item, Some(Tracking { chapter: Some("9".into()), ..Default::default() })).unwrap();
        core.mark_chapters_unread("one".into(), "a".into(), vec!["c20240117".into()]).unwrap();
        assert_eq!(state(), ("Chapter 9".into(), None, None));
        let shown = |read: Option<&str>, latest: &str| {
            let (read, latest) = (read.map(str::to_owned), Some(latest.to_owned()));
            (crate::library::view::chapter_number_text(read, None), crate::library::view::chapter_total(latest, None))
        };
        assert_eq!([shown(None, "20240207"), shown(Some("20240131"), "20240207"), shown(Some("9"), "12")],
            [("–".into(), None), ("2024-01-31".into(), None), ("9".into(), Some("12".into()))]);
    }

    #[test]
    fn a_wrong_number_can_be_corrected() {
        let core = core_with(&["100", "4", "3", "1"]);
        core.set_chapter_offset("one".into(), "a".into(), 0, 10).unwrap();
        let item = crate::SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.store.save_edit("one", item, Some(crate::Tracking::default())).unwrap();
        assert_eq!(names(&core), ["Chapter 110", "Chapter 14", "Chapter 13", "Chapter 11"]);
        let wrong = chapters(&core).remove(0);
        let undo = core.set_chapter_number("one".into(), "a".into(), wrong.clone(), Some("12,0".into())).unwrap();
        assert_eq!(names(&core), ["Chapter 14", "Chapter 13", "Chapter 12", "Chapter 11"]);
        let corrected = chapters(&core).remove(2);
        assert_eq!((corrected.id.as_str(), corrected.original_number.as_deref()), ("c100", Some("110")), "the id and with it the history stay the same");
        assert_eq!(match_chapter(&corrected, &source_chapters(&["100", "4", "3", "1"]), &[], &[], None, 10), ChapterMatch::Found { index: 0 });
        let newest = || core.latest_corrected_chapter("one", "a", &core.cached_chapter_lists(&[link("s")]).unwrap()).unwrap().unwrap().0;
        assert_eq!(newest(), "4");

        let latest_in_library = || core.library("one".into()).unwrap()[0].item.chapter.clone();
        assert_eq!(latest_in_library().as_deref(), Some("14"));

        core.undo(undo).unwrap();
        assert_eq!((names(&core)[0].as_str(), newest().as_str()), ("Chapter 110", "100"));
        assert_eq!(latest_in_library().as_deref(), Some("110"), "the library doesn't keep the undone number either");
        core.set_chapter_number("one".into(), "a".into(), wrong, None).unwrap();
        let ignored = chapters(&core).remove(0);
        assert_eq!((ignored.name.as_str(), ignored.number, newest().as_str()), ("Chapter 110", None, "4"));
        assert_eq!(match_chapter(&chapters(&core)[0], &source_chapters(&["100", "4", "3", "1"]), &[], &[], None, 10), ChapterMatch::Found { index: 0 });
        core.set_chapter_number("one".into(), "a".into(), chapters(&core).remove(0), Some("110".into())).unwrap();
        assert_eq!((chapters(&core).remove(0).original_number, newest().as_str()), (None, "100"), "the number of the source is right again");
    }

    #[test]
    fn an_implausible_number_doesnt_count_until_the_user_says_so() {
        let core = core_with(&[]);
        let numbers = ["2026", "4", "3", "2", "1"];
        core.store.cache_chapter_list(&crate::store::ChapterListKey::from(&link("s")), &source_chapters(&numbers)).unwrap();
        let lists = core.cached_chapter_lists(&[link("s")]).unwrap();
        core.cache_response("one", "chapters", ("a", ENGLISH), &core.merge_chapter_lists("one", "a", &lists).unwrap()).unwrap();
        assert_eq!(core.latest_corrected_chapter("one", "a", &lists).unwrap().unwrap().0, "4");
        let first = chapters(&core).remove(0);
        assert_eq!((first.name.as_str(), first.number.as_deref()), ("Chapter 2026", None));
        core.set_chapter_number("one".into(), "a".into(), first.clone(), first.original_number).unwrap();
        assert_eq!(chapters(&core)[0].number.as_deref(), Some("2026"));
        assert_eq!(core.latest_corrected_chapter("one", "a", &lists).unwrap().unwrap().0, "2026");
    }

    #[test]
    fn corrections_count_for_restarting_volumes_and_chapters_without_numbers() {
        let core = core_with(&[]);
        let chapter = |volume: Option<&str>, number: Option<&str>, name: &str| SourceChapter {
            id: format!("{volume:?} {number:?} {name}"), name: name.into(), number: number.map(Into::into), volume: volume.map(Into::into), group: None, released_at: Some(5), detail: None,
        };
        let newest_after = |list: Vec<SourceChapter>, id: &str, number: Option<&str>| {
            let lists = [(link("s"), list)];
            core.cache_response("one", "chapters", ("a", ENGLISH), &core.merge_chapter_lists("one", "a", &lists).unwrap()).unwrap();
            let wrong = chapters(&core).into_iter().find(|c| c.id == id).unwrap();
            core.set_chapter_number("one".into(), "a".into(), wrong, number.map(Into::into)).unwrap();
            core.latest_corrected_chapter("one", "a", &lists).unwrap().unwrap().0
        };
        let restarting = [("2", "99"), ("2", "2"), ("2", "1"), ("1", "3"), ("1", "2"), ("1", "1")].map(|(volume, number)| chapter(Some(volume), Some(number), ""));
        assert_eq!(newest_after(restarting.to_vec(), "c99", None), "3");
        let mut restarting = restarting.to_vec();
        restarting[0].number = Some("3".into());
        restarting[3].number = Some("2.5".into());
        restarting.insert(0, chapter(Some("2"), Some("2.5"), ""));
        assert_eq!(newest_after(restarting, "v2 c2.5", Some("7")), "7");
        let unnumbered = vec![chapter(None, None, "Special"), chapter(None, Some("14"), "")];
        assert_eq!(newest_after(unnumbered, "tSpecial", Some("15")), "15");
    }

    #[test]
    fn gaps_can_be_ignored() {
        let core = core_with(&["44", "40-42", "39", "30"]);
        let missing = || {
            let list = chapters(&core);
            let content = core.chapter_list("one".into(), "a".into(), list, ChapterListOptions::default()).unwrap();
            (content.items.iter().map(|c| c.missing_above_count).collect::<Vec<_>>(), content.has_ignored_gaps)
        };
        assert_eq!(missing(), (vec![0, 1, 0, 8], false), "one release can have several chapters");
        core.ignore_gap("one".into(), "a".into(), chapters(&core), vec!["c30".into(), "c39".into()]).unwrap();
        assert_eq!(missing(), (vec![0, 1, 0, 0], true));
        core.reset_ignored_gaps("one".into(), "a".into()).unwrap();
        assert_eq!(missing().0, [0, 1, 0, 8]);
    }

    #[test]
    fn trackers_get_the_last_number_of_several_chapters() {
        let several = Chapter { number: Some("41-43".into()), ..Default::default() };
        assert_eq!(several.progress(None).chapter.as_deref(), Some("43"));
    }
}
