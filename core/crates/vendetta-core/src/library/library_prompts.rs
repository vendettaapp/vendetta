//! Changes to the library that follow from reading: adding a series, resuming, completing or rereading it. Depending on the
//! settings, the user is asked first.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::jobs::lock;
use crate::library::text_search::parse_number;
use crate::library::undo::Undo;
use crate::model::{Publication, SeriesItem};
use crate::reader::notices::ReaderNotice;
use crate::series::chapter_numbers::is_date_number;
use crate::series::chapters::Chapter;
use crate::settings::options::choices;
use crate::store::begin_action;
use crate::t;
use crate::{LibraryEntry, Result, SeriesOptions, Tracking, TrackingStatus, Vendetta};
use TrackingStatus::*;

choices! {
    /// Whether reading changes something in the library.
    UpdatePolicy { #[default] Ask = t::follow::ASK, Always = t::follow::ALWAYS, Never = t::follow::NEVER }
}

impl UpdatePolicy {
    /// From the stored setting, where `None` means that the user is asked.
    pub(crate) fn from_setting(setting: Option<bool>) -> Self {
        match setting {
            None => Self::Ask,
            Some(true) => Self::Always,
            Some(false) => Self::Never,
        }
    }
    pub(crate) fn to_setting(self) -> Option<bool> {
        match self {
            Self::Ask => None,
            Self::Always => Some(true),
            Self::Never => Some(false),
        }
    }
}

/// A change that is suggested at the end of a chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum LibraryPrompt {
    /// Add the series to the library.
    Add,
    /// Resume a series that was on hold or dropped.
    Resume,
    /// Start to reread a completed series.
    Reread,
    /// Mark the series as completed.
    Complete,
    /// Progress to a chapter far ahead, which may have been opened only to look something up.
    Jump,
}

/// What happened at the end of a chapter.
#[derive(Clone, Default, uniffi::Record)]
pub struct ChapterCompletion {
    /// Whether the progress was saved to a library.
    pub is_saved: bool,
    /// Only set for unusual changes, because a message after every chapter would disturb.
    pub undo: Option<Arc<Undo>>,
    /// A question to show over the pages.
    pub prompt: Option<ReaderNotice>,
    /// Whether this was the last chapter of a finished series. The card after it has a button that completes the series.
    pub can_complete: bool,
}

/// Progress by more chapters than this at once is probably a mistake, so undo is offered.
const LARGE_CHAPTER_JUMP: f64 = 10.0;

/// Where the numbers restart in every volume, the first chapter of the next volume is no jump, but the one after it is.
const LARGE_VOLUME_JUMP: f64 = 1.0;

/// A chapter far ahead of the progress that wasn't saved.
#[derive(Clone, Copy)]
pub(crate) struct HeldJump {
    chapter: f64,
    /// Only known where the numbers restart in every volume.
    volume: Option<f64>,
    /// Whether the user said that it isn't their progress.
    is_declined: bool,
}

impl HeldJump {
    fn to(chapter: &Chapter, is_declined: bool) -> Self {
        let progress = chapter.progress(None);
        Self { chapter: chapter_number(&progress), volume: parse_number(progress.volume.as_deref()), is_declined }
    }
    /// How far another chapter is from this one: the volumes if they differ, and otherwise the chapters.
    fn distance_to(&self, other: &Self) -> (f64, f64) {
        let volumes = other.volume.zip(self.volume).map_or(0.0, |(a, b)| a - b);
        (volumes, if volumes == 0.0 { other.chapter - self.chapter } else { 0.0 })
    }
    fn is_near(&self, other: &Self) -> bool {
        let (volumes, chapters) = self.distance_to(other);
        volumes.abs() <= LARGE_VOLUME_JUMP && chapters.abs() <= LARGE_CHAPTER_JUMP
    }
}

impl LibraryPrompt {
    /// The text of the question, or of the button.
    pub(crate) fn text(self, chapter: &Chapter) -> String {
        match self {
            Self::Add => t::follow::ADD_QUESTION,
            Self::Resume => t::follow::GO_ON_QUESTION,
            Self::Reread => t::follow::REREAD_QUESTION,
            Self::Complete => t::follow::COMPLETE,
            Self::Jump => return t::follow::jump_question(chapter.number.as_deref().unwrap_or_default()),
        }
        .get()
        .into()
    }
}

impl Chapter {
    fn is_first_chapter(&self) -> bool {
        let is_below_two = |label: Option<&str>| parse_number(label).is_none_or(|n| n < 2.0);
        self.number.is_some() && is_below_two(self.number.as_deref()) && is_below_two(self.volume.as_deref())
    }
}

#[uniffi::export]
impl Tracking {
    /// The tracking with another status. Completing a finished series marks all chapters as read, and rereading one starts at the
    /// first chapter.
    pub fn with_status(&self, status: TrackingStatus, item: SeriesItem) -> Tracking {
        let last_chapter = item.chapter.filter(|last| parse_number(Some(last)) > parse_number(self.chapter.as_deref()));
        match status {
            Completed if item.status == Some(Publication::Completed) && last_chapter.is_some() => Tracking { status, chapter: last_chapter, ..self.clone() },
            Rereading if self.status == Completed => Tracking { status, chapter: None, volume: None, ..self.clone() },
            _ => Tracking { status, ..self.clone() },
        }
    }
}

/// The library entry that gets the progress of a chapter.
struct ProgressTarget {
    tracker: String,
    item: SeriesItem,
    /// `None` if the series is in no library yet.
    tracking: Option<Tracking>,
}

#[uniffi::export]
impl Vendetta {
    /// Saves the progress when the user reaches the end of a chapter. `is_newest` says that the list has no later chapter.
    pub fn finish_chapter(&self, tracker: String, item: SeriesItem, chapter: Chapter, is_newest: bool) -> Result<ChapterCompletion> {
        let (shown_tracker, shown_id) = (tracker.clone(), item.id.clone());
        // The prompt carries the chapter with the number of the shown tracker, because the answer comes with that tracker, too.
        let shown_chapter = chapter.clone();
        let Some((target, chapter)) = self.progress_target(tracker, item, chapter)? else { return Ok(ChapterCompletion::default()) };
        let options = self.app_options()?.for_tracker(&target.tracker);
        let status_policy = options.changes_status();
        let _action = begin_action()?;
        let suggest = |kind: LibraryPrompt| {
            let was_declined = self.declined_prompts.lock().unwrap().contains(&(target.tracker.clone(), target.item.id.clone(), kind));
            let prompt = Some(ReaderNotice::Prompt { kind, chapter: shown_chapter.clone() }).filter(|_| !was_declined && kind != LibraryPrompt::Complete);
            ChapterCompletion { can_complete: kind == LibraryPrompt::Complete, prompt, ..Default::default() }
        };
        let Some(tracking) = target.tracking.clone() else {
            return match options.adds_when_reading() {
                UpdatePolicy::Never => Ok(ChapterCompletion::default()),
                UpdatePolicy::Ask if self.series_options(target.tracker.clone(), target.item.id.clone())?.is_library_declined => Ok(ChapterCompletion::default()),
                UpdatePolicy::Ask => Ok(suggest(LibraryPrompt::Add)),
                UpdatePolicy::Always => {
                    let undo = self.save_with_undo(t::undo::ADDED.get(), &target, chapter.progress(None))?;
                    self.apply_new_series_placement(&shown_tracker, &shown_id)?;
                    Ok(ChapterCompletion { is_saved: true, undo: Some(undo), ..Default::default() })
                }
            };
        };
        if tracking.status == Completed && chapter.is_first_chapter() {
            return Ok(match status_policy {
                UpdatePolicy::Ask => suggest(LibraryPrompt::Reread),
                UpdatePolicy::Always => ChapterCompletion { is_saved: true, undo: Some(self.start_reread(&target, &chapter)?), ..Default::default() },
                UpdatePolicy::Never => ChapterCompletion::default(),
            });
        }
        if chapter.is_read_with(Some(&tracking)) {
            return Ok(ChapterCompletion::default());
        }
        let is_completed = is_newest && tracking.status != Completed && self.completes_series(&target, &chapter)?;
        let kind = if is_completed { Some(LibraryPrompt::Complete) } else { Some(LibraryPrompt::Resume).filter(|_| matches!(tracking.status, OnHold | Dropped)) };
        let status = match kind {
            Some(LibraryPrompt::Complete) if status_policy == UpdatePolicy::Always => Completed,
            Some(_) if status_policy == UpdatePolicy::Always => Reading,
            _ if tracking.status == Planned => Reading,
            _ => tracking.status,
        };
        let updated = Tracking { status, ..chapter.progress(Some(tracking.clone())) };
        let (before, after) = (chapter_number(&tracking), chapter_number(&updated));
        let volumes = parse_number(tracking.volume.as_deref()).zip(parse_number(chapter.volume.as_deref()));
        let skips_volumes = volumes.is_some_and(|(before, after)| after - before > LARGE_VOLUME_JUMP);
        let is_large_jump = skips_volumes || after - before > LARGE_CHAPTER_JUMP && (before > 0.0 || updated.volume == tracking.volume);
        // The distance to a date says nothing. Trackers don't get it, and the library on this device needs a date to start from.
        let is_date = is_date_number(updated.chapter.as_deref()) && (target.tracker != BUILT_IN || is_date_number(tracking.chapter.as_deref()));
        let is_large_jump = is_large_jump && !is_date;
        // Without any progress, the series was probably read elsewhere up to here.
        if is_large_jump && (before > 0.0 || skips_volumes) && !self.continues_jump(&target, HeldJump::to(&chapter, false)) {
            let is_declined = lock(&self.held_jumps).get(&target.key()).is_some_and(|held| held.is_declined);
            return Ok(if is_declined { ChapterCompletion::default() } else { suggest(LibraryPrompt::Jump) });
        }
        let label = if status != tracking.status && status != Reading { status_changed_text(status) } else { t::undo::saved_chapter(chapter.number.as_deref().unwrap_or_default()) };
        let undo = self.save_with_undo(&label, &target, updated)?;
        // The user reads on where they were, so a later chapter near the one that wasn't saved is another jump.
        lock(&self.held_jumps).retain(|key, held| held.is_declined || *key != target.key());
        let is_unusual = is_large_jump || status != tracking.status && tracking.status != Planned;
        let completion = kind.filter(|_| status_policy == UpdatePolicy::Ask).map(suggest).unwrap_or_default();
        Ok(ChapterCompletion { is_saved: true, undo: Some(undo).filter(|_| is_unusual), ..completion })
    }

    /// Applies the user's answer to a prompt. A declined prompt isn't shown again until the app restarts, and the prompt to add a
    /// series is never shown again.
    pub fn answer_library_prompt(&self, tracker: String, item: SeriesItem, chapter: Chapter, kind: LibraryPrompt, yes: bool) -> Result<Option<Arc<Undo>>> {
        let (shown_tracker, shown_id) = (tracker.clone(), item.id.clone());
        let Some((target, chapter)) = self.progress_target(tracker, item, chapter)? else { return Ok(None) };
        if !yes {
            let (tracker, series) = (target.tracker, target.item.id);
            if kind == LibraryPrompt::Add {
                self.update_series_options(&tracker, &series, |o| SeriesOptions { is_library_declined: true, ..o })?;
            } else if kind == LibraryPrompt::Jump {
                lock(&self.held_jumps).insert((tracker, series), HeldJump::to(&chapter, true));
            } else {
                self.declined_prompts.lock().unwrap().insert((tracker, series, kind));
            }
            return Ok(None);
        }
        let tracking = target.tracking.clone();
        let _action = begin_action()?;
        Ok(Some(match (kind, tracking) {
            (LibraryPrompt::Add, None) => {
                let undo = self.save_with_undo(t::undo::ADDED.get(), &target, chapter.progress(None))?;
                self.apply_new_series_placement(&shown_tracker, &shown_id)?;
                undo
            }
            (LibraryPrompt::Resume, Some(tracking)) => self.save_with_undo(&status_changed_text(Reading), &target, Tracking { status: Reading, ..tracking })?,
            (LibraryPrompt::Complete, Some(tracking)) => self.save_with_undo(&status_changed_text(Completed), &target, Tracking { status: Completed, ..tracking })?,
            (LibraryPrompt::Reread, Some(_)) => self.start_reread(&target, &chapter)?,
            (LibraryPrompt::Jump, Some(tracking)) if !chapter.is_read_with(Some(&tracking)) => {
                lock(&self.held_jumps).remove(&target.key());
                let status = if tracking.status == Planned { Reading } else { tracking.status };
                self.save_with_undo(&t::undo::saved_chapter(chapter.number.as_deref().unwrap_or_default()), &target, Tracking { status, ..chapter.progress(Some(tracking)) })?
            }
            // The library changed since the prompt.
            (LibraryPrompt::Add | LibraryPrompt::Jump, Some(_)) | (_, None) => return Ok(None),
        }))
    }

    /// Restores the tracking from before the reread. Call `sync` afterwards.
    pub fn stop_rereading(&self, tracker: String, series: String) -> Result<Option<Arc<Undo>>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let action = begin_action()?;
        let linked = self.store.linked_series(&tracker, &series)?.into_iter().map(|t| (t.tracker, t.item.id));
        let mut did_stop = false;
        for (tracker, id) in std::iter::once((tracker.clone(), series.clone())).chain(linked) {
            let Some(LibraryEntry { item, previous_tracking: Some(previous), .. }) = self.store.entry(&tracker, &id)? else { continue };
            if tracker == BUILT_IN { self.save_local_tracking(item, Some(previous))? } else { self.store.save_edit(&tracker, item, Some(previous))? }
            did_stop = true;
        }
        if did_stop {
            self.store.clear_unread_marks(&tracker, &series, true)?;
        }
        Ok(did_stop.then(|| Undo::for_action(&action, t::undo::REREADING_STOPPED.get())))
    }
}

impl ProgressTarget {
    fn key(&self) -> (String, String) {
        (self.tracker.clone(), self.item.id.clone())
    }
}

fn chapter_number(tracking: &Tracking) -> f64 {
    parse_number(tracking.chapter.as_deref()).unwrap_or(0.0)
}

fn status_changed_text(status: TrackingStatus) -> String {
    t::undo::now_status(status.label())
}

impl Vendetta {
    /// The entry that gets the progress, with the chapter as its tracker counts it. `None` if no library should be updated.
    fn progress_target(&self, tracker: String, item: SeriesItem, chapter: Chapter) -> Result<Option<(ProgressTarget, Chapter)>> {
        let (tracker, item) = self.resolve_item(tracker, item);
        let options = self.app_options()?;
        if !options.updates_tracker(&tracker) || parse_number(chapter.number.as_deref()).is_none() {
            return Ok(None);
        }
        // If the series isn't in this library, the library of a linked tracker is used.
        let linked = self.store.linked_series(&tracker, &item.id)?.into_iter().map(|t| (t.tracker, t.item)).filter(|(t, _)| options.updates_tracker(t));
        let own_offset = self.chapter_offset(&tracker, &item.id)?;
        for (tracker, item) in std::iter::once((tracker.clone(), item.clone())).chain(linked) {
            if let Some(tracking) = self.tracking_of(&tracker, &item.id)? {
                let mut chapter = chapter;
                chapter.apply_offset(self.chapter_offset(&tracker, &item.id)? - own_offset);
                return Ok(Some((ProgressTarget { tracker, item, tracking: Some(tracking) }, chapter)).filter(|(_, c)| c.number.is_some()));
            }
        }
        // A tracker without an account has no library to add the series to.
        let has_library = tracker == BUILT_IN || self.store.account(&tracker)?.is_some();
        Ok(Some((ProgressTarget { tracker, item, tracking: None }, chapter)).filter(|_| has_library))
    }

    /// Whether the user reads on from a chapter far ahead that wasn't saved. Otherwise this one is held back.
    fn continues_jump(&self, target: &ProgressTarget, jump: HeldJump) -> bool {
        let mut jumps = lock(&self.held_jumps);
        match jumps.get(&target.key()) {
            // They still look around there.
            Some(held) if held.is_declined && held.is_near(&jump) => false,
            Some(held) if !held.is_declined && held.is_near(&jump) && held.distance_to(&jump) > (0.0, 0.0) => true,
            _ => {
                jumps.insert(target.key(), jump);
                false
            }
        }
    }

    /// Whether this is the last chapter of a finished series.
    fn completes_series(&self, target: &ProgressTarget, chapter: &Chapter) -> Result<bool> {
        let Some(library_item) = self.store.entry(&target.tracker, &target.item.id)?.map(|e| e.item) else { return Ok(false) };
        let is_finished = [&library_item, &target.item].iter().any(|i| i.status == Some(Publication::Completed));
        // The chapter count has to come from the tracker, because a source can lack the last chapters. Only the item in the library is
        // sure to have it: `target.item` can have the latest chapter of a source instead.
        let Some(last) = parse_number(library_item.chapter.as_deref()) else { return Ok(false) };
        let last = parse_number(target.item.chapter.as_deref()).map_or(last, |n| n.max(last));
        Ok(is_finished && parse_number(chapter.number.as_deref()).is_some_and(|n| n.floor() >= last.floor()))
    }

    /// Changes the entry and its linked entries on the trackers that are updated while reading.
    fn save_with_undo(&self, label: &str, target: &ProgressTarget, tracking: Tracking) -> Result<Arc<Undo>> {
        let options = self.app_options()?;
        let action = begin_action()?;
        self.save_tracking(target.tracker.clone(), target.item.clone(), Some(tracking), false, |t| options.updates_tracker(t))?;
        Ok(Undo::for_action(&action, label))
    }

    /// Starts a reread of which `chapter` was just read.
    fn start_reread(&self, target: &ProgressTarget, chapter: &Chapter) -> Result<Arc<Undo>> {
        let tracking = Tracking { status: Rereading, ..chapter.progress(target.tracking.clone()) };
        let status = self.convert_tracking(&target.tracker, tracking.clone())?.status;
        let _action = begin_action()?;
        let undo = self.save_with_undo(&status_changed_text(status), target, tracking)?;
        self.store.start_reread(&target.tracker, &target.item.id, Some(&chapter.id))?;
        Ok(undo)
    }
    /// Marks every chapter as read when `tracking` completes a reread. Call it before the entry changes.
    pub(crate) fn clear_unread_if_completed(&self, tracker: &str, series: &str, tracking: Option<&Tracking>) -> Result<()> {
        if tracking.is_some_and(|t| t.status == Completed) && self.store.entry(tracker, series)?.is_some_and(|e| e.is_rereading()) {
            self.store.clear_unread_marks(tracker, series, true)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::trackers::differences::tests::install_tracker_with;
    use crate::{Account, FormValue, ChapterProgress as Read};
    use serde_json::json;

    fn item() -> SeriesItem {
        serde_json::from_value(json!({ "id": "a", "title": "A", "status": "completed", "chapter": "50" })).unwrap()
    }
    fn chapter(n: &str) -> Chapter {
        crate::series::chapters::group_uploads(serde_json::from_value(json!({ "uploads": [{ "id": n, "number": n }] })).unwrap()).remove(0)
    }
    fn at(status: TrackingStatus, chapter: &str) -> Tracking {
        Tracking { status, chapter: Some(chapter.into()).filter(|c: &String| !c.is_empty()), ..Default::default() }
    }

    fn question(end: ChapterCompletion) -> Option<LibraryPrompt> {
        match end.prompt {
            Some(ReaderNotice::Prompt { kind, .. }) => Some(kind),
            Some(_) => unreachable!(),
            None => end.can_complete.then_some(LibraryPrompt::Complete),
        }
    }

    struct Reader(Fixture, Arc<Vendetta>);
    impl Reader {
        /// Signed in on two trackers that have the series.
        fn new() -> Self {
            let fixture = Fixture::new();
            let core = fixture.open();
            for tracker in ["one", "two"] {
                core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
                core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
            }
            Self(fixture, core)
        }
        fn starts(status: TrackingStatus, chapter: &str) -> Self {
            let reader = Self::new();
            reader.1.set_tracking("one".into(), item(), Some(at(status, chapter))).unwrap();
            reader
        }
        fn read(&self, n: &str) -> ChapterCompletion {
            let reading = Read { chapter: chapter(n).id, name: n.into(), page: 9, page_offset: 0.0, page_count: 10, is_finished: true, read_at: 0 };
            self.1.record_reading("one".into(), item(), reading, 60).unwrap();
            self.1.finish_chapter("one".into(), item(), chapter(n), n == "50").unwrap()
        }
        fn asked(&self, n: &str) -> Option<LibraryPrompt> {
            question(self.read(n))
        }
        fn say(&self, n: &str, kind: LibraryPrompt, yes: bool) -> Option<Arc<Undo>> {
            self.1.answer_library_prompt("one".into(), item(), chapter(n), kind, yes).unwrap()
        }
        fn now(&self) -> Option<Tracking> {
            self.1.tracking_of("one", "a").unwrap()
        }
        fn can_stop(&self) -> bool {
            self.1.library("one".into()).unwrap()[0].previous_tracking.is_some()
        }
        fn known(&self) -> Vec<String> {
            let mut all: Vec<_> = self.1.series_history("one".into(), "a".into()).unwrap().into_iter().filter(|r| r.is_finished).map(|r| r.name).collect();
            all.sort();
            all
        }
        fn always(self) -> Self {
            for id in ["changesStatus", "addsWhenReading"] {
                self.1.change_setting(id.into(), FormValue::Text { text: "always".into() }, Some("one".into())).unwrap();
            }
            self
        }
    }

    #[test]
    fn prompt_to_add_is_shown_once() {
        let reader = Reader::new();
        assert_eq!((reader.asked("1"), reader.now()), (Some(LibraryPrompt::Add), None));
        assert_eq!(reader.asked("2"), Some(LibraryPrompt::Add), "nobody answered the first time");
        assert!(reader.say("2", LibraryPrompt::Add, false).is_none());
        assert_eq!(question(reader.0.open().finish_chapter("one".into(), item(), chapter("3"), false).unwrap()), None, "nor after a restart");
        let undo = reader.say("3", LibraryPrompt::Add, true).unwrap();
        assert_eq!((undo.label(), reader.now()), ("Added to your library".into(), Some(at(Reading, "3"))));
        reader.1.undo(undo).unwrap();
        assert_eq!(reader.now(), None);

        // With a category for new series.
        let choose_category = |reader: &Reader| {
            reader.1.add_category("one".into(), "New".into()).unwrap();
            reader.1.change_setting("newSeries".into(), FormValue::Text { text: "in:New".into() }, Some("one".into())).unwrap();
        };
        let series_in_category = |reader: &Reader| reader.1.categories("one".into()).unwrap()[0].series.clone();
        choose_category(&reader);
        let undo = reader.say("3", LibraryPrompt::Add, true).unwrap();
        assert_eq!(series_in_category(&reader), ["a"]);
        reader.1.undo(undo).unwrap();
        assert!(series_in_category(&reader).is_empty(), "undo removes it from the category, too");
        let reader = Reader::new().always();
        choose_category(&reader);
        reader.read("1");
        assert_eq!(series_in_category(&reader), ["a"]);

        let end = Reader::new().always().read("1");
        assert!(end.is_saved && end.prompt.is_none() && end.undo.is_some());
    }

    #[test]
    fn undo_is_offered_only_for_unusual_changes() {
        let reader = Reader::starts(Planned, "");
        let end = reader.read("1");
        assert!(end.is_saved && end.undo.is_none() && end.prompt.is_none());
        assert_eq!(reader.now(), Some(at(Reading, "1")));
        assert!(reader.read("11").undo.is_none());
        let jump = Reader::starts(Reading, "").read("30").undo.unwrap();
        assert_eq!(jump.label(), "Chapter 30 saved", "it was probably read elsewhere before");
    }

    #[test]
    fn a_chapter_far_ahead_is_only_saved_when_the_user_goes_on_from_there() {
        let reader = Reader::starts(Reading, "12");
        let end = reader.read("30");
        assert_eq!((end.is_saved, end.prompt.as_ref().unwrap().text().as_str()), (false, "Save chapter 30 as your progress?"));
        assert_eq!(reader.now(), Some(at(Reading, "12")));
        let undo = reader.say("30", LibraryPrompt::Jump, true).unwrap();
        assert_eq!((undo.label(), reader.now()), ("Chapter 30 saved".into(), Some(at(Reading, "30"))));
        reader.1.undo(undo).unwrap();
        assert_eq!(reader.now(), Some(at(Reading, "12")));

        assert_eq!(reader.asked("30"), Some(LibraryPrompt::Jump));
        let end = reader.read("31");
        assert!(end.is_saved && end.prompt.is_none() && end.undo.is_some(), "nobody answered, but reading went on");
        assert_eq!(reader.now(), Some(at(Reading, "31")));

        let reader = Reader::starts(Reading, "12");
        reader.read("25");
        assert!(reader.say("25", LibraryPrompt::Jump, false).is_none());
        assert_eq!((reader.asked("26"), reader.asked("24"), reader.now()), (None, None, Some(at(Reading, "12"))), "it was only looked up");
        assert!(reader.read("13").is_saved);
        assert_eq!(reader.asked("45"), Some(LibraryPrompt::Jump), "another place");
    }

    #[test]
    fn dates_are_no_progress_on_trackers() {
        let reader = Reader::starts(Planned, "12");
        for date in ["20240131", "240207"] {
            let end = reader.read(date);
            assert!(end.prompt.is_none() && end.undo.is_none());
            assert_eq!(reader.now(), Some(at(Reading, "12")), "{date}");
        }
        assert_eq!(reader.known(), ["20240131", "240207"], "it is still marked as read here");
        reader.1.set_tracking("one".into(), item(), Some(Tracking { score: Some(8.0), ..at(Reading, "20240131") })).unwrap();
        assert_eq!(reader.now(), Some(Tracking { score: Some(8.0), ..at(Reading, "12") }), "the rest of a change is kept");
        let reader = Reader::new().always();
        reader.read("20240131");
        assert_eq!(reader.now(), Some(at(Reading, "")), "it is added without a chapter");
    }

    #[test]
    fn dates_are_progress_on_this_device() {
        let reader = Reader::starts(Reading, "12");
        let on_device = || SeriesItem { id: "d:7:/m".into(), title: "A".into(), ..Default::default() };
        reader.1.store.link_series(("one", &item()), (BUILT_IN, &on_device())).unwrap();
        reader.1.store.save_edit(BUILT_IN, on_device(), Some(at(Reading, ""))).unwrap();
        let progress = || reader.1.store.entry(BUILT_IN, "d:7:/m").unwrap().unwrap().tracking.chapter;
        reader.read("20240131");
        assert_eq!((progress().as_deref(), reader.now()), (Some("20240131"), Some(at(Reading, "12"))));
        reader.1.store.unlink_series("one", "a", BUILT_IN).unwrap();
        assert!(reader.1.finish_chapter(BUILT_IN.into(), on_device(), chapter("20240930"), false).unwrap().is_saved, "it isn't a jump by 799 chapters");
        assert_eq!(progress().as_deref(), Some("20240930"));
    }

    #[test]
    fn a_chapter_far_ahead_is_forgotten_when_the_user_reads_on_before_it() {
        let reader = Reader::starts(Reading, "5");
        assert_eq!(reader.asked("30"), Some(LibraryPrompt::Jump));
        assert!(reader.read("6").is_saved);
        assert_eq!((reader.asked("31"), reader.now()), (Some(LibraryPrompt::Jump), Some(at(Reading, "6"))));
    }

    #[test]
    fn a_volume_far_ahead_is_only_saved_when_the_user_goes_on_from_there() {
        let reader = Reader::starts(Reading, "5");
        let position = |volume: &str, n: &str| Tracking { volume: Some(volume.into()), ..at(Reading, n) };
        let finish = |volume: &str, n: &str| {
            let end = reader.1.finish_chapter("one".into(), item(), Chapter { volume: Some(volume.into()), ..chapter(n) }, false).unwrap();
            (question(end), reader.now().unwrap())
        };
        reader.1.set_tracking("one".into(), item(), Some(position("1", "5"))).unwrap();
        assert_eq!(finish("2", "1"), (None, position("2", "1")), "the next volume");
        assert_eq!(finish("10", "1"), (Some(LibraryPrompt::Jump), position("2", "1")));
        assert_eq!(finish("5", "2"), (Some(LibraryPrompt::Jump), position("2", "1")), "another place");
        assert_eq!(finish("5", "3"), (None, position("5", "3")), "nobody answered, but reading went on");
    }

    #[test]
    fn paused_series_prompts_before_resuming() {
        for status in [OnHold, Dropped] {
            let reader = Reader::starts(status, "4");
            assert_eq!((reader.asked("5"), reader.now()), (Some(LibraryPrompt::Resume), Some(at(status, "5"))));
            reader.say("5", LibraryPrompt::Resume, false);
            assert_eq!((reader.asked("6"), reader.now()), (None, Some(at(status, "6"))));
            let undo = reader.say("6", LibraryPrompt::Resume, true).unwrap();
            assert_eq!((undo.label(), reader.now()), ("Status: Reading".into(), Some(at(Reading, "6"))));
            let reader = Reader::starts(status, "4").always();
            assert_eq!((reader.read("5").undo.is_some(), reader.now()), (true, Some(at(Reading, "5"))));
        }
    }

    #[test]
    fn last_chapter_offers_completion() {
        let reader = Reader::starts(Reading, "48");
        assert_eq!(reader.asked("49"), None);
        assert_eq!(reader.asked("50"), Some(LibraryPrompt::Complete));
        reader.say("50", LibraryPrompt::Complete, true);
        assert_eq!(reader.now(), Some(at(Completed, "50")));

        let ongoing = SeriesItem { status: Some(Publication::Releasing), ..item() };
        let core = Reader::new().1;
        core.set_tracking("one".into(), ongoing.clone(), Some(at(Reading, "49"))).unwrap();
        assert_eq!(question(core.finish_chapter("one".into(), ongoing, chapter("50"), true).unwrap()), None);
        let core = Reader::starts(Reading, "40").1;
        assert_eq!(question(core.finish_chapter("one".into(), item(), chapter("45"), true).unwrap()), None, "the source lacks the last chapters");
        let core = Reader::new().1;
        let unknown = SeriesItem { chapter: None, ..item() };
        core.set_tracking("one".into(), unknown, Some(at(Reading, "4"))).unwrap();
        // Without a chapter count from the tracker, the item has the latest chapter of a source.
        let shown = SeriesItem { chapter: Some("5".into()), ..item() };
        assert_eq!(question(core.finish_chapter("one".into(), shown, chapter("5"), true).unwrap()), None, "the number of chapters is unknown");

        assert_eq!(at(Reading, "3").with_status(Completed, item()), at(Completed, "50"));
        assert_eq!(at(Reading, "3").with_status(Completed, SeriesItem { status: None, ..item() }), at(Completed, "3"));
    }

    #[test]
    fn reread_works_without_rereading_status() {
        let linked_item = SeriesItem { id: "b".into(), ..item() };
        let reader = Reader::starts(Completed, "50");
        install_tracker_with(&reader.1, "one", json!({ "statuses": ["reading", "completed"], "keeps": ["rereads"] }));
        install_tracker_with(&reader.1, "two", json!({ "statuses": ["reading", "rereading", "completed"], "keeps": ["rereads"] }));
        reader.1.link_tracker_series("one".into(), item(), "two".into(), linked_item.clone()).unwrap();
        for n in ["1", "2", "50"] {
            reader.read(n);
            let reading = Read { chapter: chapter(n).id, name: n.into(), page: 9, page_offset: 0.0, page_count: 10, is_finished: true, read_at: 0 };
            reader.1.record_reading("two".into(), linked_item.clone(), reading, 60).unwrap();
        }
        let two = || reader.1.tracking_of("two", "b").unwrap().unwrap();
        let finished_on_two = || reader.1.series_history("two".into(), "b".into()).unwrap().len();
        reader.say("1", LibraryPrompt::Reread, true).unwrap();
        assert_eq!((reader.now(), two(), reader.known().len(), finished_on_two()), (Some(at(Reading, "1")), at(Rereading, "1"), 1, 1));

        // Stopping can be undone, and then the chapters are unread again.
        let stopped = reader.1.stop_rereading("one".into(), "a".into()).unwrap().unwrap();
        assert_eq!(reader.known().len(), 3);
        reader.1.undo(stopped).unwrap();
        assert_eq!((reader.known().len(), finished_on_two(), reader.can_stop()), (1, 1, true));

        reader.read("50");
        reader.say("50", LibraryPrompt::Jump, true).unwrap();
        let known = reader.known().len();
        let completed = reader.say("50", LibraryPrompt::Complete, true).unwrap();
        let again = Tracking { rereads: Some(1), ..at(Completed, "50") };
        assert_eq!((reader.now(), two(), reader.known().len(), finished_on_two()), (Some(again.clone()), again.clone(), 3, 3));
        reader.1.undo(completed).unwrap();
        assert_eq!((reader.known().len(), finished_on_two()), (known, known));
        reader.say("50", LibraryPrompt::Complete, true).unwrap();

        // A tracker that isn't updated keeps its progress.
        reader.1.change_setting("updatesTracker".into(), FormValue::Toggle { is_on: false }, Some("two".into())).unwrap();
        reader.say("1", LibraryPrompt::Reread, true).unwrap();
        assert_eq!((reader.known().len(), two(), finished_on_two()), (1, again, 1));
    }

    #[test]
    fn reread_resets_linked_trackers_and_can_be_stopped() {
        let linked_item = SeriesItem { id: "b".into(), ..item() };
        let reader = Reader::starts(Reading, "49");
        reader.1.link_tracker_series("one".into(), item(), "two".into(), linked_item).unwrap();
        reader.read("1");
        reader.read("2");
        reader.read("50");
        reader.say("50", LibraryPrompt::Complete, true);
        assert_eq!(reader.known(), ["1", "2", "50"]);
        assert_eq!(reader.asked("2"), None, "reading any other chapter doesn't start a reread");

        assert_eq!((reader.asked("1"), reader.now()), (Some(LibraryPrompt::Reread), Some(at(Completed, "50"))));
        let undo = reader.say("1", LibraryPrompt::Reread, true).unwrap();
        let two = || reader.1.tracking_of("two", "b").unwrap().unwrap();
        assert_eq!((reader.now(), two(), reader.known()), (Some(at(Rereading, "1")), at(Rereading, "1"), vec!["1".into()]));
        reader.1.undo(undo).unwrap();
        assert_eq!((reader.now(), two(), reader.known().len()), (Some(at(Completed, "50")), at(Completed, "50"), 3));
        assert!(!reader.can_stop());

        // Choosing the status by hand marks no chapter as read.
        let again = at(Completed, "50").with_status(Rereading, item());
        assert_eq!(again, at(Rereading, ""));
        reader.1.change_tracking("one".into(), vec![crate::TrackingChange { item: item(), tracking: Some(again) }]).unwrap();
        assert_eq!((reader.known().len(), two().chapter), (0, None));
        assert!(reader.read("1").is_saved && reader.now() == Some(at(Rereading, "1")));
        assert!(reader.can_stop());
        let stopped = reader.1.stop_rereading("one".into(), "a".into()).unwrap().unwrap();
        assert_eq!((stopped.label(), reader.now(), two(), reader.known().len()), ("Rereading stopped".into(), Some(at(Completed, "50")), at(Completed, "50"), 3));

        // "Read up to here" marks the earlier chapters as read, too.
        reader.1.change_tracking("one".into(), vec![crate::TrackingChange { item: item(), tracking: Some(at(Rereading, "")) }]).unwrap();
        reader.1.mark_read_up_to("one".into(), item(), chapter("2")).unwrap();
        let all = ["50", "2", "1"].map(chapter).to_vec();
        assert_eq!(reader.1.chapter_list("one".into(), "a".into(), all, crate::ChapterListOptions::default()).unwrap().unread_ids, [chapter("50").id]);
        reader.1.stop_rereading("one".into(), "a".into()).unwrap().unwrap();
        ["1", "2", "50"].map(|n| reader.read(n)).iter().for_each(drop);

        // Completing the reread marks everything as read.
        reader.1.change_tracking("one".into(), vec![crate::TrackingChange { item: item(), tracking: Some(at(Rereading, "")) }]).unwrap();
        reader.read("50");
        reader.say("50", LibraryPrompt::Complete, true);
        assert_eq!((reader.now().unwrap().status, reader.known().len()), (Completed, 3));
        assert!(!reader.can_stop());
    }
}
