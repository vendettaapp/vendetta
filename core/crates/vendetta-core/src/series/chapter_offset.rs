//! Converts chapter numbers between a source and a tracker. A source can restart at 1 with every season while the tracker counts on, and the
//! user may have started in the middle.

use std::collections::HashMap;

use crate::all_sources::BUILT_IN;
use crate::library::text_search::{parse_number, range};
use crate::series::chapter_numbers::round_chapter_number;
use crate::series::chapters::Chapter;
use crate::sources::chapter_lists::SourceChapters;
use crate::store::begin_action;
use crate::t;
use crate::{Result, SeriesOptions, Tracking, Vendetta};

/// Converts a source's number to the tracker's. Returns `None` for chapters before the tracker's first one. Labels without a number stay the
/// same.
pub(crate) fn offset_label(label: &str, offset: i32) -> Option<String> {
    let result = add_offset(label, offset);
    (offset == 0 || parse_number(Some(&result)).is_none_or(|number| number > 0.0)).then_some(result)
}
/// The same without a lower limit.
pub(crate) fn add_offset(label: &str, offset: i32) -> String {
    // Rounds the result, because 0.1 + 0.2 isn't exactly 0.3 in floating point.
    let add = |number: f64| round_chapter_number(number + f64::from(offset)).to_string();
    match (range(label), parse_number(Some(label))) {
        _ if offset == 0 => label.to_owned(),
        (Some((first, last)), _) => format!("{}-{}", add(first), add(last)),
        (None, Some(number)) => add(number),
        (None, None) => label.to_owned(),
    }
}

impl Tracking {
    /// The progress on a tracker whose numbers are higher by `offset`. `None` if the user hasn't reached that tracker's first chapter.
    pub(crate) fn with_offset(self, offset: i32) -> Option<Self> {
        let Some(chapter) = self.chapter.clone().filter(|_| offset != 0) else { return Some(self) };
        // Volumes restart with every season as well.
        offset_label(&chapter, offset).map(|chapter| Self { chapter: Some(chapter), volume: None, ..self })
    }
}

impl Chapter {
    /// Changes the number by the offset. The id stays the same, and so does all data stored under it.
    pub(crate) fn apply_offset(&mut self, offset: i32) {
        if offset == 0 {
            return;
        }
        self.original_number = self.original_number.take().map(|label| add_offset(&label, offset));
        let Some(label) = self.number.clone() else {
            // The name has the number.
            if let Some(original) = &self.original_number {
                (self.name, self.title) = (t::chapters::chapter(original), Some(t::chapters::chapter(original)));
            }
            return;
        };
        self.number = offset_label(&label, offset);
        if self.number.is_none() {
            // The tracker doesn't have this chapter, but it can be read.
            return self.remove_number();
        }
        self.set_name();
    }
    /// The source's number of a chapter that the tracker doesn't have. Only the id still contains it.
    pub(crate) fn source_number(&self) -> Option<&str> {
        let label = if self.id.starts_with('v') { self.id.split_once(" c")?.1 } else { self.id.strip_prefix('c')? };
        Some(label).filter(|label| self.number.is_none() && parse_number(Some(label)).is_some())
    }
}

/// Explains a chapter offset with an example.
pub(crate) fn chapter_offset_text(ahead: i32) -> String {
    let source_number = 1.max(1 - ahead);
    if ahead == 0 { t::library::ADD_TO_NUMBERS_TEXT.get().to_owned() } else { t::library::counts_as(source_number, source_number + ahead) }
}

#[uniffi::export]
impl Vendetta {
    /// `first` is the chapter that the user started with, or 0. The source's chapter 1 is the tracker's chapter 1 + `ahead`.
    pub fn set_chapter_offset(&self, tracker: String, series: String, first: u32, ahead: i32) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let previous_offset = self.chapter_offset(&tracker, &series)?;
        let _action = begin_action()?;
        self.update_series_options(&tracker, &series, |o| SeriesOptions { first_chapter: first, chapter_offset: ahead, ..o })?;
        // The source's latest chapter is stored with the tracker's number, so it is outdated.
        if previous_offset != ahead { self.store.clear_latest_source_chapter(&tracker, &series) } else { Ok(()) }
    }
}

impl Vendetta {
    pub(crate) fn chapter_offset(&self, tracker: &str, series: &str) -> Result<i32> {
        Ok(self.store.series_options(tracker, series)?.chapter_offset)
    }
    /// Stores the latest chapter of the sources, with the tracker's number.
    pub(crate) fn save_latest_source_chapter(&self, tracker: &str, series: &str, lists: &[SourceChapters]) -> Result<()> {
        let offset = self.chapter_offset(tracker, series)?;
        let (latest, released) = self.released_chapters(tracker, series, lists)?;
        self.save_released(tracker, series, &released)?;
        self.store.save_latest_source_chapter(tracker, series, latest.and_then(|(label, date)| Some((offset_label(&label, offset)?, date))))
    }
    /// Converts the progress on one series to the numbers of another tracker.
    pub(crate) fn with_offset(&self, source: (&str, &str), target: (&str, &str), tracking: Tracking) -> Result<Option<Tracking>> {
        Ok(tracking.with_offset(self.chapter_offset(target.0, target.1)? - self.chapter_offset(source.0, source.1)?))
    }
    /// How many chapters the user skipped at the beginning of each series, by the id that the series has in the library of
    /// `requested_tracker`.
    pub(crate) fn skipped_chapter_counts(&self, requested_tracker: &str) -> Result<HashMap<String, f64>> {
        let trackers = if requested_tracker == BUILT_IN { self.library_tracker_ids()? } else { vec![requested_tracker.to_owned()] };
        let mut counts = HashMap::new();
        for tracker in trackers {
            let with_skipped_chapters = self.store.all_series_options(&tracker)?.into_iter().filter(|(_, options)| options.first_chapter > 1);
            counts.extend(with_skipped_chapters.filter_map(|(series, options)| Some((self.listed_series_id(requested_tracker.to_owned(), tracker.clone(), series)?, f64::from(options.first_chapter - 1)))));
        }
        Ok(counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapters::Uploads;
    use crate::library::library_prompts::LibraryPrompt;
    use crate::reader::notices::ReaderNotice;
    use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, match_chapter};
    use crate::tests::Fixture;
    use crate::{Account, ChapterListOptions, LibraryShelf, SeriesItem, TrackingStatus};
    use serde_json::json;

    const ENGLISH: &str = "en";
    fn item() -> SeriesItem {
        SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }
    }
    fn tracking_at(chapter: &str) -> Tracking {
        Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() }
    }
    /// Two trackers with accounts that both have the series. A source with three chapters is linked on the first one.
    fn core_with_two_trackers() -> std::sync::Arc<Vendetta> {
        let core = Fixture::new().open();
        for tracker in ["one", "two"] {
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
            core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        let list: Uploads = serde_json::from_value(json!({ "ofSource": true, "uploads": [{ "id": "x3", "number": "3" }, { "id": "x2", "number": "2" }, { "id": "x1", "number": "1" }] })).unwrap();
        core.cache_response("one", "chapters", ("a", ENGLISH), &list).unwrap();
        core
    }
    fn chapters(core: &Vendetta) -> Vec<Chapter> {
        core.cached_chapters("one".into(), "a".into(), ENGLISH.into()).unwrap().value
    }

    #[test]
    fn the_text_explains_the_offset_with_an_example() {
        assert_eq!(chapter_offset_text(100), "Chapter 1 of the source counts as chapter 101.");
        assert_eq!(chapter_offset_text(-100), "Chapter 101 of the source counts as chapter 1.");
    }

    #[test]
    fn only_numbers_are_offset() {
        let labels = [("1", 100), ("10.1", 20), ("4-6", 10), ("105", -100), ("100", -100), ("Extra", 5), ("7", 0)].map(|(label, offset)| offset_label(label, offset));
        assert_eq!(labels.map(|label| label.unwrap_or_default()), ["101", "30.1", "14-16", "5", "", "Extra", "7"]);
    }

    #[test]
    fn a_source_can_restart_at_one_while_the_tracker_counts_on() {
        let core = core_with_two_trackers();
        let before = chapters(&core);
        core.set_chapter_offset("one".into(), "a".into(), 0, 100).unwrap();
        let shifted = chapters(&core);
        assert_eq!(shifted.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Chapter 103", "Chapter 102", "Chapter 101"]);
        assert!(shifted.iter().zip(&before).all(|(a, b)| a.id == b.id), "the ids and with them the history stay the same");

        // Matching converts the number back to the source's.
        let source: Vec<_> = ["3", "2", "1"].map(|n| SourceChapter { id: n.into(), name: String::new(), number: Some(n.into()), volume: None, group: None, released_at: None, detail: None }).into();
        assert_eq!(match_chapter(&shifted[1], &source, &[], &[], None, 100), ChapterMatch::Found { index: 1 });

        // The tracker starts with a later season. The chapters before it have no number there but can be read.
        core.set_chapter_offset("one".into(), "a".into(), 0, -2).unwrap();
        let later_season = chapters(&core);
        assert_eq!(later_season.iter().map(|c| c.number.as_deref()).collect::<Vec<_>>(), [Some("1"), None, None]);
        let with_titles: Vec<_> = source.iter().map(|chapter| SourceChapter { name: format!("Ch. {} - A battle", chapter.id), ..chapter.clone() }).collect();
        assert_eq!([0, 1, 2].map(|i| match_chapter(&later_season[i], &with_titles, &[], &[], None, -2)), [0, 1, 2].map(|index| ChapterMatch::Found { index }));
        core.set_chapter_offset("one".into(), "a".into(), 0, 100).unwrap();

        // The other tracker has an entry for this season only.
        core.store.link_series(("one", &item()), ("two", &item())).unwrap();
        core.set_tracking("one".into(), item(), Some(tracking_at("100"))).unwrap();
        assert_eq!(core.tracking_of("two", "a").unwrap(), None, "the user hasn't reached this season");
        core.store.save_edit("two", item(), Some(Tracking { chapter: None, ..tracking_at("") })).unwrap();
        assert!(core.finish_chapter("one".into(), item(), shifted[1].clone(), false).unwrap().is_saved);
        let chapter_on = |tracker: &str| core.tracking_of(tracker, "a").unwrap().unwrap().chapter;
        assert_eq!((chapter_on("one").as_deref(), chapter_on("two").as_deref()), (Some("102"), Some("2")));
        core.set_tracking("two".into(), item(), Some(tracking_at("3"))).unwrap();
        assert_eq!(chapter_on("one").as_deref(), Some("103"));
        // Now only the other tracker has the series in its library.
        core.store.save_edit("one", item(), None).unwrap();
        core.store.save_edit("two", item(), Some(Tracking { status: TrackingStatus::OnHold, ..tracking_at("1") })).unwrap();
        let result = core.finish_chapter("one".into(), item(), shifted[0].clone(), false).unwrap();
        assert_eq!(result.prompt, Some(ReaderNotice::Prompt { kind: LibraryPrompt::Resume, chapter: shifted[0].clone() }), "the prompt uses the numbers of this tracker");
        assert_eq!(chapter_on("two").as_deref(), Some("3"));
    }

    #[test]
    fn skipped_chapters_dont_count_as_read() {
        let core = core_with_two_trackers();
        core.set_tracking("one".into(), item(), Some(Tracking { status: TrackingStatus::Planned, chapter: None, ..tracking_at("") })).unwrap();
        core.set_chapter_offset("one".into(), "a".into(), 3, 0).unwrap();
        let chapter_list = || core.chapter_list("one".into(), "a".into(), chapters(&core), ChapterListOptions::default()).unwrap();
        assert_eq!((chapter_list().unread_ids, chapter_list().resume.unwrap().id), (vec!["c3".to_owned()], "c3".to_owned()));
        core.set_tracking("one".into(), item(), Some(tracking_at("3"))).unwrap();
        let read_count_on = |tracker: &str| core.library_view(tracker.into(), LibraryShelf::All, String::new(), HashMap::new(), 0, 0).unwrap().statistics.read_chapter_count;
        assert_eq!((read_count_on("one"), read_count_on(BUILT_IN)), (1, 1));
        // Options saved by a page that was opened before must not reset the first chapter.
        core.set_series_options("one".into(), "a".into(), SeriesOptions { is_muted: true, ..Default::default() }).unwrap();
        assert_eq!(core.series_options("one".into(), "a".into()).unwrap().first_chapter, 3);
    }
}
