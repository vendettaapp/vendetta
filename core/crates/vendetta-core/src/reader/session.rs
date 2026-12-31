//! A reading session: the current position, which progress is saved, when a chapter counts as read, and what to load.
//! The apps report what happened on the screen and carry out the returned update. Times are in seconds, from any fixed start.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::ReaderMode;
use crate::library::Tracking;
use crate::log::{LogArea, LogOption, write_log_detail};
use crate::library::history::ChapterProgress;
use crate::model::ReadingDirection;
use crate::reader::opening::matching_position;
use crate::reader::page_rebuilder::PageRebuilder;
use crate::reader::spreads::{default_mode, is_long_strip};
use crate::reader::notices::ReaderNotice;
use crate::series::chapters::Chapter;
use crate::settings::options::ReadThreshold;
use crate::settings::reader::ReaderOptions;

/// Longer pauses on a page don't count as reading time, because the device was probably put down.
const MAX_SECONDS_PER_PAGE: f64 = 180.0;
/// The next chapter is opened at least this many pages before the end of the current one.
const PRELOAD_DISTANCE: usize = 5;
/// Moving by this many pages at once is a jump, which says nothing about the direction of reading.
const MIN_JUMP: i64 = 4;
/// After this many page turns, a chapter from before the user's place counts as read again and not only as looked at.
const TURNS_TO_GO_BACK: usize = 3;

/// The options and the state of the device that decide what is saved and loaded.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SessionConditions {
    pub options: ReaderOptions,
    /// No progress is saved or sent to a tracker.
    pub is_private: bool,
    /// The connection is metered, such as mobile data.
    pub is_metered: bool,
    /// The following chapters are downloaded while one is read.
    pub downloads_next_chapters: bool,
    /// The app lock covers the pages.
    pub is_locked: bool,
    /// The state of the series on the tracker.
    pub tracking: Option<Tracking>,
}
impl ReadThreshold {
    /// Whether a chapter counts as read at `page`, from 0. Reaching the end of the chapter always counts.
    fn is_read_at(self, page: usize, page_count: usize) -> bool {
        match self {
            Self::LastPage => false,
            Self::ThreePagesBeforeEnd => page > 0 && page + 4 >= page_count,
            Self::MostPages => (page + 1) * 5 >= page_count * 4 && page_count > 1,
        }
    }
}

impl Default for SessionConditions {
    /// Saves nothing, as nobody knows yet whether the user reads in private.
    fn default() -> Self {
        Self { options: ReaderOptions::default(), is_private: true, is_metered: false, downloads_next_chapters: false, is_locked: false, tracking: None }
    }
}
impl SessionConditions {
    fn saves_data(&self) -> bool {
        self.is_metered && !self.options.preloads_on_mobile_data
    }
}

/// The pages of an open chapter.
#[derive(Clone, uniffi::Record)]
pub struct SessionChapter {
    pub id: String,
    /// The visible pages, as indices among all pages from the source.
    pub visible_pages: Vec<u32>,
    /// The number of all pages, including hidden ones. 0 while more of them may be found, see `PageRebuilder`.
    pub page_count: u32,
    /// The user came back into the chapter through its last page, so seeing its end doesn't mean it was read.
    pub was_entered_from_end: bool,
    /// What the pages come from. Until all are found, progress is saved as a place in the images, whose number is known.
    pub rebuilder: Option<Arc<PageRebuilder>>,
}

/// A position in a chapter.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ReadingPosition {
    /// From 0. A saved position counts all pages from the source, any other only the visible ones.
    pub page: u32,
    /// 0 when unknown, as in backups of other apps.
    pub page_count: u32,
    /// The middle of the screen on the page, from 0 (top) to 1 (bottom).
    pub page_offset: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProgressUpdate {
    pub progress: ChapterProgress,
    /// Reading time since the last update.
    pub seconds: u32,
}

/// What the app has to do after a change of the position.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SessionUpdate {
    /// Progress to save in the database.
    pub progress_updates: Vec<ProgressUpdate>,
    /// A chapter that was just finished, for the tracker.
    pub finished_chapter: Option<String>,
    /// Whether nothing follows `finished_chapter` in the chapter list, apart from chapters that the settings skip.
    pub has_finished_newest: bool,
    /// Whether the user read on into another chapter. Whoever does that after a jump has stayed there, so there is no way back anymore.
    pub ends_way_back: bool,
    /// The end of the current chapter is near, so the next one should be opened.
    pub should_open_next: bool,
    /// The chapters after the current one should be downloaded.
    pub should_download_next: bool,
    /// The current chapter counts as begun, so movements within a page no longer have to be reported.
    pub has_counted_progress: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SessionStart {
    pub position: ReadingPosition,
    pub update: SessionUpdate,
}

/// A visible page of an open chapter, from 0.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageLocation {
    pub chapter: String,
    pub page: u32,
}

/// The pages to load, the most urgent first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LoadPlan {
    pub pages: Vec<PageLocation>,
    /// The pages among them that should be decoded before they are visible.
    pub pages_to_decode: Vec<PageLocation>,
}

/// What automatic reading does next.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum AutomaticStep {
    /// Turns after this many seconds, unless the user does something before.
    TurnAfter { seconds: f64 },
    /// The page is still loading. Its time starts once it is visible.
    WaitForPage,
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) enum Navigation {
    /// The chapter was only opened, which isn't reading.
    #[default]
    None,
    Reading,
    /// With the slider or the page grid, which isn't reading either.
    Scrubbing,
}

struct LoadedChapter {
    chapter: SessionChapter,
    is_finished: bool,
    /// The user is reading the chapter and didn't only open it. No progress is saved before that.
    has_progress: bool,
    /// The page in the middle of the screen when the end was visible or reading continued with the next chapter. A short last page never gets to the middle.
    end_seen_at: Option<usize>,
}
impl LoadedChapter {
    fn new(chapter: SessionChapter) -> Self {
        Self { chapter, is_finished: false, has_progress: false, end_seen_at: None }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) conditions: SessionConditions,
    /// Newest first.
    pub(super) chapters: Vec<Chapter>,
    history: HashMap<String, ChapterProgress>,
    unread: HashSet<String>,
    /// The chapters that the filter of the chapter list leaves out.
    filtered: HashSet<String>,
    open_chapters: HashMap<String, LoadedChapter>,
    pub(super) current: String,
    pub(super) page: usize,
    page_offset: f64,
    /// The offset in the page at which the user began to scroll.
    scroll_start: f64,
    is_at_transition: bool,
    pub(super) navigation: Navigation,
    /// The pages turned since the user began to read.
    turn_count: usize,
    last_update: f64,
    /// The chapter for which the downloads of the next ones were requested.
    downloads_requested_for: Option<String>,
    /// The distance in pages and the time of the last few movements.
    recent_moves: VecDeque<(i64, f64)>,
    /// The chapter and the page that were first on the screen in the last load plan.
    last_first_page: Option<(String, usize)>,
    direction: Option<ReadingDirection>,
    /// Height divided by width of the pages of `measured_chapter`.
    height_ratios: HashMap<u32, f64>,
    measured_chapter: Option<String>,
    is_long_strip: bool,
    /// The user began to read, so the mode doesn't change anymore.
    has_moved: bool,
    /// A chapter whose end was visible only behind the app lock.
    finished_while_locked: Option<String>,
}

#[derive(uniffi::Object)]
pub struct ReadingSession {
    state: Mutex<State>,
}

/// The first entry counts when a chapter has several.
fn by_chapter(history: Vec<ChapterProgress>) -> HashMap<String, ChapterProgress> {
    history.into_iter().rev().map(|r| (r.chapter.clone(), r)).collect()
}

impl State {
    pub(super) fn chapter_index(&self, chapter: &str) -> Option<usize> {
        self.chapters.iter().position(|c| c.id == chapter)
    }
    /// Like `chapter_index`, but looks at the chapters from `near` on in reading order first. A list can have thousands.
    pub(super) fn chapter_index_near(&self, chapter: &str, near: Option<usize>) -> Option<usize> {
        near.and_then(|near| self.chapters[..=near].iter().rposition(|c| c.id == chapter)).or_else(|| self.chapter_index(chapter))
    }
    fn is_read(&self, chapter: &Chapter, tracking: Option<&Tracking>) -> bool {
        self.history.get(&chapter.id).is_some_and(|r| r.is_finished) || !self.unread.contains(&chapter.id) && chapter.is_read_with(tracking)
    }
    /// Whether the chapter at `index` is passed over on the way from the one at `from`.
    fn is_skipped(&self, index: usize, from: usize, skips_read: bool, skips_filtered: bool, tracking: Option<&Tracking>) -> bool {
        let is_filtered = |index: usize| self.filtered.contains(&self.chapters[index].id);
        let is_locked = |index: usize| self.chapters[index].is_locked;
        skips_read && self.is_read(&self.chapters[index], tracking) || skips_filtered && is_filtered(index) && !is_filtered(from) || is_locked(index) && !is_locked(from)
    }
    /// The chapter that follows the one at `from`, or that comes before it. Newer chapters have a lower index.
    pub(super) fn neighbor(&self, from: usize, is_next: bool, skips_read: bool, skips_filtered: bool, tracking: Option<&Tracking>) -> Option<usize> {
        let is_open = |index: &usize| !self.is_skipped(*index, from, skips_read, skips_filtered, tracking);
        if is_next { (0..from).rev().find(is_open) } else { (from + 1..self.chapters.len()).find(is_open) }
    }
    /// The number of whole chapters that are missing between two in the chapter list, by their indexes.
    pub(super) fn missing_count(&self, from: Option<usize>, to: Option<usize>) -> u32 {
        let (Some(first), Some(last)) = (from, to) else { return 0 };
        (last..first).map(|i| self.chapters[i + 1].missing_until(&self.chapters[i])).sum()
    }
    /// Whether saving the progress of a chapter would move the user's place back, because it or a later one was read before.
    fn is_before_place(&self, chapter: &str) -> bool {
        let Some(index) = self.chapter_index(chapter) else { return false };
        match self.history.get(chapter) {
            Some(progress) => progress.is_finished,
            None => self.is_read(&self.chapters[index], self.conditions.tracking.as_ref()) || self.chapters[..index].iter().any(|c| self.history.contains_key(&c.id)),
        }
    }
    /// Whether the user has turned enough pages for the chapter to count. Looking something up doesn't move the place.
    fn has_turned_enough(&self, chapter: &str) -> bool {
        let page_count = self.open_chapters.get(chapter).map_or(0, |o| o.chapter.visible_pages.len());
        self.turn_count >= TURNS_TO_GO_BACK.min(page_count.saturating_sub(1)) || !self.is_before_place(chapter)
    }
    fn starting_position(&self, chapter: &str, visible_pages: &[u32], total: u32, requested: Option<ReadingPosition>, rebuilder: Option<&PageRebuilder>) -> ReadingPosition {
        let count = visible_pages.len();
        let start = ReadingPosition { page: 0, page_count: count as u32, page_offset: 0.0 };
        let saved = self.history.get(chapter);
        let position = requested.or(saved.map(|r| ReadingPosition { page: r.page, page_count: r.page_count, page_offset: r.page_offset }));
        let Some(position) = position.filter(|l| (l.page_count > 0 || l.page > 0) && count > 0) else { return start };
        let was_at_end = position.page_count > 0 && position.page + 1 >= position.page_count;
        let position = rebuilder.and_then(|rebuilder| rebuilder.from_images(&position)).unwrap_or(position);
        // Another source may have other pages.
        let ReadingPosition { page, page_offset, .. } = matching_position(&position, total.max(count as u32));
        // A finished chapter starts from its first page.
        if requested.is_none() && (was_at_end || total > 0 && page + 1 >= total) && saved.is_some_and(|r| r.is_finished) {
            return start;
        }
        let is_hidden_end = visible_pages.last().is_some_and(|last| *last < page);
        ReadingPosition { page: visible_index(visible_pages, page) as u32, page_offset: if is_hidden_end { 0.0 } else { page_offset }, ..start }
    }
    fn add_progress(&mut self, id: &str, is_finished: bool, now: f64, update: &mut SessionUpdate) {
        let seconds = if self.conditions.is_locked { 0 } else { (now - self.last_update).clamp(0.0, MAX_SECONDS_PER_PAGE) as u32 };
        self.last_update = now;
        let is_current = id == self.current;
        let Some(opened) = self.open_chapters.get(id).filter(|o| (o.has_progress || is_finished) && !self.conditions.is_private) else { return };
        let Some(chapter) = self.chapters.iter().find(|c| c.id == id) else { return };
        // The chapter may count as read long before its end, see `ReadThreshold`.
        let has_reached_end = !is_current || opened.end_seen_at.is_some_and(|end| self.page >= end);
        let page_offset = if is_current { self.page_offset } else { 0.0 };
        let page = opened.chapter.visible_pages.get(self.page).filter(|_| is_current).copied().unwrap_or_default();
        let mut position = ReadingPosition { page, page_count: opened.chapter.page_count, page_offset };
        if position.page_count == 0 && let Some(rebuilder) = &opened.chapter.rebuilder {
            position = rebuilder.in_images(position);
        }
        if has_reached_end {
            position.page = position.page_count.saturating_sub(1);
        }
        let progress = ChapterProgress {
            chapter: id.to_owned(),
            name: chapter.name.clone(),
            page: position.page,
            page_offset: position.page_offset,
            page_count: position.page_count,
            is_finished: is_finished || self.history.get(id).is_some_and(|r| r.is_finished),
            read_at: 0,
        };
        self.history.insert(id.to_owned(), progress.clone());
        update.progress_updates.push(ProgressUpdate { progress, seconds });
    }
    /// Records the page at which the end of a chapter was visible.
    fn record_end(&mut self, id: &str) {
        let page = self.page;
        if let Some(opened) = self.open_chapters.get_mut(id).filter(|_| id == self.current) {
            opened.end_seen_at = Some(opened.end_seen_at.map_or(page, |end| end.min(page)));
        }
    }
    /// Reports the chapter as read, once.
    fn finish_chapter(&mut self, id: &str, now: f64, update: &mut SessionUpdate) {
        let is_reading = self.navigation == Navigation::Reading && self.has_turned_enough(id);
        let Some(opened) = self.open_chapters.get_mut(id).filter(|o| is_reading && !o.is_finished && !o.chapter.was_entered_from_end) else { return };
        if self.conditions.is_locked {
            self.finished_while_locked = Some(id.to_owned());
            return;
        }
        (opened.is_finished, opened.has_progress) = (true, true);
        if !self.conditions.is_private {
            self.add_progress(id, true, now, update);
            update.finished_chapter = Some(id.to_owned());
            let (options, tracking) = (&self.conditions.options, self.conditions.tracking.as_ref());
            update.has_finished_newest = self.chapter_index(id).is_none_or(|index| self.neighbor(index, true, options.skips_read, options.skips_filtered, tracking).is_none());
        }
    }
    /// Asks for the next chapter near the end of the current one.
    fn request_next_chapter(&mut self, update: &mut SessionUpdate) {
        let Some(opened) = self.open_chapters.get(&self.current) else { return };
        update.has_counted_progress = opened.has_progress;
        let remaining_pages = opened.chapter.visible_pages.len().saturating_sub(self.page);
        let conditions = &self.conditions;
        update.should_open_next = opened.chapter.page_count > 0 && !conditions.saves_data() && remaining_pages <= PRELOAD_DISTANCE.max(conditions.options.preload_page_count as usize);
        update.should_download_next = conditions.downloads_next_chapters && !conditions.is_private && opened.has_progress && self.downloads_requested_for.as_ref() != Some(&self.current);
        if update.should_download_next {
            self.downloads_requested_for = Some(self.current.clone());
        }
    }
    /// The visible pages of all open chapters, in reading order.
    fn open_pages(&self) -> Vec<(&str, usize)> {
        let mut chapters: Vec<_> = self.open_chapters.values().map(|o| &o.chapter).collect();
        chapters.sort_by_cached_key(|c| Reverse(self.chapter_index(&c.id)));
        chapters.into_iter().flat_map(|c| (0..c.visible_pages.len()).map(|page| (c.id.as_str(), page))).collect()
    }
}

#[uniffi::export]
impl ReadingSession {
    /// `chapters` are newest first, `history` and `unread` belong to the series, `filtered` are the chapters that the filter of the chapter
    /// list leaves out, and `direction` comes from the tracker.
    /// `was_long_strip` is whether the last chapter was a long strip.
    #[uniffi::constructor]
    pub fn new(chapters: Vec<Chapter>, history: Vec<ChapterProgress>, unread: Vec<String>, filtered: Vec<String>, direction: Option<ReadingDirection>, was_long_strip: bool) -> Self {
        let (history, unread, filtered) = (by_chapter(history), unread.into_iter().collect(), filtered.into_iter().collect());
        Self { state: Mutex::new(State { chapters, history, unread, filtered, direction, is_long_strip: was_long_strip, ..Default::default() }) }
    }
    /// Replaces the chapter list after an update of the series.
    pub fn update_chapters(&self, chapters: Vec<Chapter>) {
        self.state().chapters = chapters;
    }
    /// Replaces what counts as read after a change outside of the reader, such as restarting the series.
    pub fn update_history(&self, history: Vec<ChapterProgress>, unread: Vec<String>) {
        let mut state = self.state();
        state.history = by_chapter(history);
        state.unread = unread.into_iter().collect();
    }
    /// Has to be called before the first chapter starts and whenever one of them changes. They count from the next call on.
    pub fn set_conditions(&self, conditions: SessionConditions) {
        self.state().conditions = conditions;
    }
    /// Takes over the progress of another device in a chapter that is about to open.
    pub fn set_remote_progress(&self, progress: ChapterProgress) {
        self.state().history.insert(progress.chapter.clone(), progress);
    }

    // Mode

    /// The mode that "Automatic" stands for.
    pub fn default_mode(&self) -> ReaderMode {
        let state = self.state();
        default_mode(state.direction, state.is_long_strip)
    }
    /// Records the height ratio of a page of a chapter with `page_count` pages. Returns whether `default_mode` changed.
    pub fn record_page_size(&self, chapter: String, page: u32, page_count: u32, height_ratio: f64) -> bool {
        let mut state = self.state();
        if *state.measured_chapter.get_or_insert_with(|| chapter.clone()) != chapter || state.has_moved && state.height_ratios.len() > 2 {
            return false;
        }
        state.height_ratios.insert(page, height_ratio);
        let before = default_mode(state.direction, state.is_long_strip);
        // The first page can be a cover. After a long strip, two pages aren't enough to leave that mode.
        if state.height_ratios.len() > if state.is_long_strip { 2 } else { 1 } || page_count <= 2 {
            state.is_long_strip = is_long_strip(&state.height_ratios.values().copied().collect::<Vec<_>>(), page_count as usize);
        }
        before != default_mode(state.direction, state.is_long_strip)
    }
    /// Has to be called when the pages become others, so that their shapes choose the mode anew.
    pub fn forget_page_shapes(&self) {
        let mut state = self.state();
        state.height_ratios.clear();
        (state.measured_chapter, state.is_long_strip, state.has_moved) = (None, false, false);
    }
    /// Whether only the shapes of the first pages can tell if the chapter is a long strip.
    pub fn needs_page_shapes(&self) -> bool {
        let state = self.state();
        state.direction.is_none() && state.history.is_empty() && !state.is_long_strip && state.height_ratios.is_empty()
    }
    /// The notice about a detected long strip, the first time a series is read and the tracker expects another mode.
    pub fn mode_notice(&self) -> Option<ReaderNotice> {
        let state = self.state();
        let expected = default_mode(state.direction, false);
        (state.is_long_strip && expected != ReaderMode::LongStrip && state.direction.is_some() && state.history.is_empty()).then_some(ReaderNotice::LongStripDetected { alternative_mode: expected })
    }

    // Chapters

    pub fn is_read(&self, chapter: String, tracking: Option<Tracking>) -> bool {
        let state = self.state();
        state.chapter_index(&chapter).is_some_and(|i| state.is_read(&state.chapters[i], tracking.as_ref()))
    }
    /// The index in the chapter list. `skips_read` ignores chapters that were read, and `skips_filtered` those that the filter leaves out,
    /// unless `chapter` is one of them. The same goes for locked chapters.
    pub fn next_chapter(&self, chapter: String, skips_read: bool, skips_filtered: bool, tracking: Option<Tracking>) -> Option<u32> {
        let state = self.state();
        state.neighbor(state.chapter_index(&chapter)?, true, skips_read, skips_filtered, tracking.as_ref()).map(|i| i as u32)
    }
    pub fn previous_chapter(&self, chapter: String, skips_read: bool, skips_filtered: bool, tracking: Option<Tracking>) -> Option<u32> {
        let state = self.state();
        state.neighbor(state.chapter_index(&chapter)?, false, skips_read, skips_filtered, tracking.as_ref()).map(|i| i as u32)
    }
    /// How many whole chapters between the two are missing in the chapter list.
    pub fn missing_chapter_count(&self, from: String, to: String) -> u32 {
        let state = self.state();
        state.missing_count(state.chapter_index(&from), state.chapter_index(&to))
    }

    // Pages

    /// The page that a chapter with `page_count` pages will show first, from 0. `position` overrides the saved one.
    /// `is_entered_from_end` is true if the user scrolls back into the chapter.
    pub fn first_page(&self, chapter: String, page_count: u32, position: Option<ReadingPosition>, is_entered_from_end: bool) -> u32 {
        if is_entered_from_end {
            return page_count.saturating_sub(1);
        }
        self.state().starting_position(&chapter, &(0..page_count).collect::<Vec<_>>(), page_count, position, None).page
    }
    /// Whether a chapter will show another page than its first, for when the number of its pages isn't known yet.
    pub fn starts_elsewhere(&self, chapter: String, position: Option<ReadingPosition>, is_entered_from_end: bool) -> bool {
        // With this many pages, even the second page of a long chapter is another one.
        self.first_page(chapter, 10_000, position, is_entered_from_end) > 0
    }
    /// Opens a chapter and closes all others.
    pub fn start(&self, chapter: SessionChapter, position: Option<ReadingPosition>, now: f64) -> SessionStart {
        let mut state = self.state();
        write_log_detail(LogOption::Reader, LogArea::Reader, format!("Chapter opened with {} pages", chapter.page_count), None);
        let position = state.starting_position(&chapter.id, &chapter.visible_pages, chapter.page_count, position, chapter.rebuilder.as_deref());
        (state.page, state.page_offset, state.scroll_start) = (position.page as usize, position.page_offset, position.page_offset);
        (state.is_at_transition, state.navigation, state.last_update) = (false, Navigation::None, now);
        state.current = chapter.id.clone();
        state.open_chapters = HashMap::from([(chapter.id.clone(), LoadedChapter::new(chapter))]);
        state.recent_moves.clear();
        (state.last_first_page, state.finished_while_locked) = (None, None);
        let mut update = SessionUpdate::default();
        state.request_next_chapter(&mut update);
        SessionStart { position, update }
    }
    /// Adds an open chapter, or updates its visible pages. Returns the new number of the current page, from 0, if it is in this chapter.
    pub fn add_chapter(&self, chapter: SessionChapter) -> Option<u32> {
        let mut state = self.state();
        let mut page = None;
        if let Some(old_pages) = state.open_chapters.get(&chapter.id).map(|o| o.chapter.visible_pages.clone())
            && state.current == chapter.id
        {
            // Pages were hidden or shown again, and the current page stays the same.
            let source_index = old_pages.get(state.page).copied().unwrap_or_default();
            state.page = visible_index(&chapter.visible_pages, source_index);
            page = Some(state.page as u32);
        }
        match state.open_chapters.get_mut(&chapter.id) {
            Some(opened) => opened.chapter = SessionChapter { was_entered_from_end: opened.chapter.was_entered_from_end, ..chapter },
            None => drop(state.open_chapters.insert(chapter.id.clone(), LoadedChapter::new(chapter))),
        }
        page
    }
    /// Goes to an open chapter from the chapter list or with a button.
    pub fn return_to_chapter(&self, chapter: String) {
        let mut state = self.state();
        (state.navigation, state.scroll_start) = (Navigation::None, 0.0);
        // Closing the chapter right away must not change its progress.
        if let Some(opened) = state.open_chapters.get_mut(&chapter) {
            opened.has_progress = false;
        }
    }
    /// The user or automatic reading moves the pages from now on.
    pub fn stop_skimming(&self) {
        let mut state = self.state();
        state.has_moved = true;
        if state.navigation != Navigation::Reading {
            (state.navigation, state.scroll_start, state.turn_count) = (Navigation::Reading, state.page_offset, 0);
        }
    }
    /// The slider moves the pages from now on, which isn't reading.
    pub fn start_skimming(&self) {
        self.state().navigation = Navigation::Scrubbing;
    }

    /// Has to be called when another page is in the middle of the screen, and for every movement until `has_counted_progress`.
    /// `height_ratio` is the height of the page divided by its width.
    pub fn page_reached(&self, location: PageLocation, offset: f64, height_ratio: Option<f64>, now: f64) -> SessionUpdate {
        let mut update = SessionUpdate::default();
        let mut state = self.state();
        let page = location.page as usize;
        if state.open_chapters.get(&location.chapter).is_none_or(|o| page >= o.chapter.visible_pages.len()) {
            return update;
        }
        let has_changed = location.chapter != state.current || page != state.page || state.is_at_transition;
        if state.navigation == Navigation::Reading && (location.chapter != state.current || page != state.page) {
            state.turn_count += 1;
        }
        if has_changed {
            write_log_detail(LogOption::Reader, LogArea::Reader, format!("Page {} is on the screen{}", page + 1, if location.chapter == state.current { "" } else { ", of another chapter" }), None);
        }
        // Coming from the previous chapter counts as reading, going back into the previous one doesn't yet.
        let mut has_read = page != state.page;
        if location.chapter != state.current {
            has_read = state.chapter_index(&location.chapter) < state.chapter_index(&state.current);
            if !has_read {
                state.scroll_start = offset;
            }
            let previous = state.current.clone();
            if has_read && state.navigation == Navigation::Reading {
                // The end may never have been visible, because its image was still loading or the chapter has only one page.
                state.record_end(&previous);
                state.finish_chapter(&previous, now, &mut update);
            }
            if update.progress_updates.is_empty() {
                state.add_progress(&previous, false, now, &mut update);
            }
            update.ends_way_back = state.navigation == Navigation::Reading;
            state.current = location.chapter.clone();
        }
        state.page_offset = offset;
        let is_reading = state.navigation == Navigation::Reading;
        // About one screen of a very long page counts like a page.
        let has_turned_enough = state.has_turned_enough(&location.chapter);
        let has_read = has_read || (offset - state.scroll_start).abs() >= (2.0 / height_ratio.unwrap_or(1.0).max(0.01)).min(0.5);
        let mut begins = false;
        if let Some(opened) = state.open_chapters.get_mut(&location.chapter) {
            if page <= opened.chapter.visible_pages.len() / 2 {
                opened.chapter.was_entered_from_end = false;
            }
            begins = is_reading && !opened.has_progress && has_read && has_turned_enough;
            opened.has_progress |= begins;
        }
        if has_changed {
            (state.page, state.is_at_transition) = (page, false);
            state.add_progress(&location.chapter, false, now, &mut update);
            let is_read = state.open_chapters.get(&location.chapter).is_some_and(|o| o.has_progress && o.chapter.page_count > 0 && state.conditions.options.read_threshold.is_read_at(page, o.chapter.visible_pages.len()));
            if is_read {
                state.finish_chapter(&location.chapter, now, &mut update);
            }
        }
        if has_changed || begins {
            state.request_next_chapter(&mut update);
        }
        update.has_counted_progress = state.open_chapters.get(&location.chapter).is_some_and(|o| o.has_progress);
        update
    }
    /// The transition between two chapters is in the middle of the screen.
    pub fn transition_reached(&self) {
        self.state().is_at_transition = true;
    }
    /// The end of the chapter was visible with its image loaded.
    pub fn mark_end_seen(&self, chapter: String, now: f64) -> SessionUpdate {
        let mut update = SessionUpdate::default();
        let mut state = self.state();
        state.record_end(&chapter);
        state.finish_chapter(&chapter, now, &mut update);
        update.has_counted_progress = state.open_chapters.get(&state.current).is_some_and(|o| o.has_progress);
        update
    }
    /// Whether the end of the chapter needs no further report.
    pub fn is_finished(&self, chapter: String) -> bool {
        self.state().open_chapters.get(&chapter).is_some_and(|o| o.is_finished && o.end_seen_at.is_some())
    }
    /// Has to be called when the reader closes or the app goes to the background. `offset` is the current one in the page.
    pub fn pause(&self, offset: f64, now: f64) -> SessionUpdate {
        let mut update = SessionUpdate::default();
        let mut state = self.state();
        state.page_offset = offset;
        let current = state.current.clone();
        state.add_progress(&current, false, now, &mut update);
        update.has_counted_progress = state.open_chapters.get(&current).is_some_and(|o| o.has_progress);
        update
    }
    /// The app is in the foreground again. The time in between doesn't count as reading time.
    pub fn resume(&self, now: f64) {
        self.state().last_update = now;
    }
    /// The app was unlocked, so the pages are visible again.
    pub fn unlock(&self, now: f64) -> SessionUpdate {
        let mut update = SessionUpdate::default();
        let mut state = self.state();
        state.last_update = now;
        if let Some(chapter) = state.finished_while_locked.take() {
            state.finish_chapter(&chapter, now, &mut update);
        }
        update.has_counted_progress = state.open_chapters.get(&state.current).is_some_and(|o| o.has_progress);
        update
    }

    /// The pages to load while `first` to `last` are on the screen: these, then more in the direction of reading, then a few on the other side.
    /// `is_strained` is true while the device is hot or saves power.
    pub fn load_plan(&self, first: PageLocation, last: PageLocation, now: f64, is_strained: bool) -> LoadPlan {
        let mut state = self.state();
        let (from, to, distance) = {
            let open_pages = state.open_pages();
            let index_of = |location: &PageLocation| open_pages.iter().position(|(chapter, page)| *chapter == location.chapter && *page == location.page as usize);
            let (Some(from), Some(to)) = (index_of(&first), index_of(&last)) else { return LoadPlan { pages: vec![], pages_to_decode: vec![] } };
            let before = state.last_first_page.as_ref().and_then(|(chapter, page)| open_pages.iter().position(|p| *p == (chapter.as_str(), *page)));
            (from, to.max(from), before.map(|b| from as i64 - b as i64))
        };
        if let Some(distance) = distance.filter(|s| *s != 0) {
            state.recent_moves.push_back((distance, now));
            if state.recent_moves.len() > 3 {
                state.recent_moves.pop_front();
            }
        }
        state.last_first_page = Some((first.chapter, first.page as usize));
        let moves: Vec<_> = state.recent_moves.iter().copied().collect();
        let has_jumped = moves.last().is_some_and(|s| s.0.abs() >= MIN_JUMP);
        let is_going_back = !has_jumped && moves.last().is_some_and(|s| s.0 < 0);
        let is_faster_than = |seconds: f64| moves.len() == 3 && moves.windows(2).all(|w| w[1].1 - w[0].1 < seconds && (w[1].0 < 0) == (w[0].0 < 0));
        let ahead = (state.conditions.options.preload_page_count as usize).min(if is_strained { 2 } else { usize::MAX });
        let (mut after, mut before, mut decode_count) = match () {
            () if state.navigation == Navigation::Scrubbing || is_faster_than(0.6) => (2, 1, 0),
            // The direction of reading is unknown after a jump.
            () if has_jumped => (ahead.div_ceil(2), ahead / 2, 1),
            // A fast reader needs more pages in advance.
            () if is_faster_than(4.0) && !is_strained => ((ahead + 3).min(ahead.max(12)), 2, 2),
            () => (ahead, 2, 2),
        };
        if state.conditions.saves_data() {
            (after, before, decode_count) = (1, 1, decode_count.min(1));
        }
        if is_going_back {
            std::mem::swap(&mut after, &mut before);
        }
        let open_pages = state.open_pages();
        let location = |i: usize| PageLocation { chapter: open_pages[i].0.to_owned(), page: open_pages[i].1 as u32 };
        let visible: Vec<_> = (from..=to).map(location).collect();
        let next: Vec<_> = (to + 1..open_pages.len()).take(after).map(location).collect();
        let previous: Vec<_> = (0..from).rev().take(before).map(location).collect();
        let (first, second) = if is_going_back { (previous, next) } else { (next, previous) };
        let pages_to_decode = first.iter().take(decode_count).cloned().collect();
        LoadPlan { pages: [visible, first, second].concat(), pages_to_decode }
    }
}

/// The index of a page of the source among the visible ones. If it is hidden, the next one takes its place, or the last one.
pub(super) fn visible_index(visible_pages: &[u32], page: u32) -> usize {
    visible_pages.iter().position(|p| *p >= page).unwrap_or(visible_pages.len().saturating_sub(1))
}

impl ReadingSession {
    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Whether the end of a page or spread is on the screen. `left`, `right` and `bottom` are the edges of the visible part, from 0 to 1.
/// A wide page as tall as the screen ends at its far side.
#[uniffi::export]
pub fn is_end_visible(is_right_to_left: bool, left: f64, right: f64, bottom: f64) -> bool {
    bottom >= 1.0 && if is_right_to_left { left <= 0.0 } else { right >= 1.0 }
}

#[uniffi::export]
impl ReaderOptions {
    /// What automatic reading does at the current page. Has to be called again when the page has loaded or changed, and after a pause.
    /// `is_loaded` is also true for a page that is missing for good. `has_more` is true while the next chapter is still loading.
    pub fn next_automatic_step(&self, is_loaded: bool, is_last: bool, has_more: bool) -> AutomaticStep {
        match (is_last, is_loaded) {
            (true, _) if !has_more => AutomaticStep::Stop,
            (true, _) | (_, false) => AutomaticStep::WaitForPage,
            _ => AutomaticStep::TurnAfter { seconds: self.automatic_turn_seconds },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chapters 1 to 4 of 10 pages each, with the last one first.
    fn chapters() -> Vec<Chapter> {
        (1..=4).rev().map(|n| serde_json::from_value(serde_json::json!({ "id": format!("c{n}"), "number": n.to_string(), "name": format!("Chapter {n}"), "uploads": [] })).unwrap()).collect()
    }
    fn progress(chapter: &str, page: u32, finished: bool) -> ChapterProgress {
        ChapterProgress { chapter: chapter.into(), name: String::new(), page, page_offset: 0.4, page_count: 10, is_finished: finished, read_at: 1 }
    }
    fn pages(id: &str) -> SessionChapter {
        SessionChapter { id: id.into(), visible_pages: (0..10).collect(), page_count: 10, was_entered_from_end: false, rebuilder: None }
    }
    fn conditions() -> SessionConditions {
        SessionConditions { options: ReaderOptions::default(), is_private: false, is_metered: false, downloads_next_chapters: true, is_locked: false, tracking: None }
    }
    fn location(chapter: &str, page: u32) -> PageLocation {
        PageLocation { chapter: chapter.into(), page }
    }
    fn session(history: Vec<ChapterProgress>) -> ReadingSession {
        let session = ReadingSession::new(chapters(), history, vec![], vec![], None, false);
        session.set_conditions(conditions());
        session
    }
    /// The saved progress: chapter, page, whether it is finished, and the seconds.
    fn saved(update: &SessionUpdate) -> Vec<(&str, u32, bool, u32)> {
        update.progress_updates.iter().map(|n| (n.progress.chapter.as_str(), n.progress.page, n.progress.is_finished, n.seconds)).collect()
    }

    #[test]
    fn chapters_start_at_the_saved_position() {
        let place = |history: Vec<ChapterProgress>, pages: u32, at| {
            let p = session(history).state().starting_position("c1", &(0..pages).collect::<Vec<_>>(), pages, at, None);
            (p.page, p.page_offset)
        };
        assert_eq!(place(vec![], 10, None), (0, 0.0));
        assert_eq!(place(vec![progress("c1", 4, false)], 10, None), (4, 0.4));
        // Another source has other pages. Its strip is cut into smaller pieces, or it adds a page or two at the end.
        let (page, offset) = place(vec![progress("c1", 4, false)], 20, None);
        assert_eq!((page, (offset * 10.0).round()), (8, 8.0));
        assert_eq!(place(vec![progress("c1", 8, false)], 12, None), (8, 0.4), "the same page as before");
        assert_eq!(place(vec![progress("c1", 8, false)], 7, None).0, 6, "the last page there is");
        assert_eq!(place(vec![progress("c1", 9, true)], 12, None), (0, 0.0), "it was read to its end, wherever that is now");
        assert_eq!(place(vec![progress("c1", 9, true)], 10, None), (0, 0.0), "a finished chapter starts over");
        assert_eq!(place(vec![progress("c1", 3, true)], 10, None), (3, 0.4), "a chapter that is read again continues");
        assert_eq!(place(vec![progress("c1", 9, false)], 10, None), (9, 0.4));
        let at = ReadingPosition { page: 9, page_count: 10, page_offset: 0.2 };
        assert_eq!(place(vec![progress("c1", 9, true)], 10, Some(at)), (9, 0.2), "an explicit position counts even in a finished chapter");
        let imported = ChapterProgress { page_count: 0, ..progress("c1", 6, false) };
        assert_eq!(place(vec![imported], 10, None).0, 6);

        let s = session(vec![progress("c1", 4, false)]);
        s.set_remote_progress(progress("c1", 7, false));
        assert_eq!((s.first_page("c1".into(), 10, None, false), s.first_page("c2".into(), 10, None, false)), (7, 0), "from another device");
        assert_eq!((s.first_page("c1".into(), 10, None, true), s.first_page("c1".into(), 0, None, true)), (9, 0), "scrolling back into it");
        assert!(s.starts_elsewhere("c1".into(), None, false) && !s.starts_elsewhere("c2".into(), None, false) && s.starts_elsewhere("c2".into(), None, true));
    }

    #[test]
    fn updated_history_changes_what_is_read() {
        let s = session(vec![progress("c1", 9, true), progress("c2", 9, true)]);
        assert_eq!((s.is_read("c2".into(), None), s.next_chapter("c1".into(), true, false, None)), (true, Some(1)));
        s.update_history(vec![progress("c1", 9, true), progress("c2", 9, false)], vec!["c2".into()]);
        assert_eq!((s.is_read("c1".into(), None), s.is_read("c2".into(), None), s.next_chapter("c1".into(), true, false, None)), (true, false, Some(2)));
    }

    /// The modes that "Automatic" goes through while pages with these shapes load, and the notice about the last one.
    fn detected_modes(was_long_strip: bool, direction: Option<ReadingDirection>, pages: u32, shapes: &[f64]) -> (Vec<ReaderMode>, Option<ReaderNotice>) {
        let s = ReadingSession::new(chapters(), vec![], vec![], vec![], direction, was_long_strip);
        let mut all = vec![s.default_mode()];
        for (page, shape) in shapes.iter().enumerate() {
            let changed = s.record_page_size("c1".into(), page as u32, pages, *shape);
            assert_eq!(changed, s.default_mode() != *all.last().unwrap());
            if changed {
                all.push(s.default_mode());
            }
        }
        (all, s.mode_notice())
    }
    #[test]
    fn long_pages_are_detected_as_long_strip() {
        use ReaderMode::{LeftToRight, RightToLeft, LongStrip};
        let japanese = Some(ReadingDirection::RightToLeft);
        assert_eq!(detected_modes(false, None, 20, &[1.4, 1.5, 1.45]), (vec![RightToLeft], None));
        assert_eq!(detected_modes(false, None, 20, &[1.4, 6.0, 6.0]), (vec![RightToLeft, LongStrip], None), "after a cover of normal shape, without a notice as no mode was expected");
        assert_eq!(detected_modes(false, japanese, 20, &[2.0, 2.0]), (vec![RightToLeft, LongStrip], Some(ReaderNotice::LongStripDetected { alternative_mode: RightToLeft })), "even against the tracker");
        assert_eq!(detected_modes(false, japanese, 20, &[9.0]).0, [RightToLeft], "one page isn't enough");
        assert_eq!(detected_modes(false, japanese, 20, &[1.4, 9.0, 1.4, 1.4]).0, [RightToLeft], "a single long page isn't a long strip");
        assert_eq!(detected_modes(false, None, 1, &[30.0]).0, [RightToLeft, LongStrip], "the whole chapter in one image");
        assert_eq!(detected_modes(false, None, 2, &[1.4, 30.0]).0, [RightToLeft, LongStrip]);
        assert_eq!(detected_modes(false, Some(ReadingDirection::LeftToRight), 20, &[1.5, 1.5]).0, [LeftToRight]);
        assert_eq!(detected_modes(false, Some(ReadingDirection::Vertical), 20, &[1.5, 1.5]).0, [LongStrip]);
    }
    #[test]
    fn a_chapter_opens_in_the_mode_of_the_previous_one() {
        use ReaderMode::{RightToLeft, LongStrip};
        assert_eq!(detected_modes(true, None, 20, &[1.4, 6.0, 6.0]).0, [LongStrip], "a cover doesn't change the mode");
        assert_eq!(detected_modes(true, None, 20, &[1.4, 1.4, 1.4]).0, [LongStrip, RightToLeft], "three pages of normal shape");
        assert_eq!(detected_modes(true, None, 1, &[1.4]).0, [LongStrip, RightToLeft], "a chapter with one page");
        let needs_page_shapes = |history, direction, was_long_strip| ReadingSession::new(chapters(), history, vec![], vec![], direction, was_long_strip).needs_page_shapes();
        assert!(needs_page_shapes(vec![], None, false), "a new series without a direction");
        assert!(!needs_page_shapes(vec![progress("c1", 1, false)], None, false) && !needs_page_shapes(vec![], Some(ReadingDirection::RightToLeft), false) && !needs_page_shapes(vec![], None, true));
    }
    #[test]
    fn the_mode_does_not_change_while_reading() {
        let s = session(vec![]);
        let measured = |chapter: &str, page| s.record_page_size(chapter.into(), page, 20, 5.0);
        assert!(!measured("c1", 0));
        assert!(!measured("c2", 1), "only the first chapter counts");
        s.stop_skimming();
        assert!(measured("c1", 1), "at most two pages were visible so far");
        let s = session(vec![]);
        (0..3).for_each(|page| assert!(!s.record_page_size("c1".into(), page, 20, 1.4)));
        s.stop_skimming();
        (3..9).for_each(|page| assert!(!s.record_page_size("c1".into(), page, 20, 5.0)));
        assert_eq!(s.default_mode(), ReaderMode::RightToLeft);
        let known = session(vec![progress("c1", 4, false)]);
        for page in 0..3 {
            known.record_page_size("c1".into(), page, 20, 5.0);
        }
        assert_eq!(known.mode_notice(), None);
    }

    #[test]
    fn opening_and_scrubbing_save_no_progress() {
        let s = session(vec![progress("c1", 9, false)]);
        s.start(pages("c1"), None, 0.0);
        assert_eq!(saved(&s.pause(0.4, 60.0)), []);
        assert_eq!(saved(&s.mark_end_seen("c1".into(), 60.0)), []);
        s.start_skimming();
        assert_eq!(saved(&s.page_reached(location("c1", 4), 0.5, None, 1.0)), []);
        assert_eq!(saved(&s.page_reached(location("c1", 9), 0.5, None, 1.0)), []);
        assert_eq!(s.mark_end_seen("c1".into(), 60.0).finished_chapter, None, "with the slider");
        s.stop_skimming();
        assert_eq!(saved(&s.page_reached(location("c1", 8), 0.5, None, 70.0)), [("c1", 8, false, 69)]);
        assert_eq!(saved(&s.pause(0.5, 400.0)), [("c1", 8, false, 180)], "long pauses count for three minutes at most");
    }

    #[test]
    fn a_look_into_an_earlier_chapter_does_not_move_the_place() {
        let tracking: Tracking = serde_json::from_value(serde_json::json!({ "status": "reading", "chapter": "2" })).unwrap();
        // Opens a chapter at a page, turns pages, and returns after how many of them it was saved.
        let turns_until_saved = |history: Vec<ChapterProgress>, chapter: &str, first_page: u32| {
            let s = session(history);
            s.set_conditions(SessionConditions { tracking: Some(tracking.clone()), ..conditions() });
            s.start(pages(chapter), Some(ReadingPosition { page: first_page, page_count: 10, page_offset: 0.0 }), 0.0);
            s.stop_skimming();
            (1..=5).find(|turn| !s.page_reached(location(chapter, first_page + turn), 0.0, None, 1.0).progress_updates.is_empty())
        };
        assert_eq!(turns_until_saved(vec![progress("c4", 3, false)], "c3", 0), Some(3), "a later chapter was begun");
        assert_eq!(turns_until_saved(vec![progress("c3", 9, true)], "c3", 0), Some(3), "it was read");
        assert_eq!(turns_until_saved(vec![], "c1", 4), Some(3), "the tracker is ahead");
        assert_eq!(turns_until_saved(vec![progress("c4", 3, false), progress("c3", 2, false)], "c3", 2), Some(1), "it was begun, too");
        assert_eq!(turns_until_saved(vec![progress("c2", 9, true)], "c3", 0), Some(1), "the next chapter");

        // The last page of an earlier chapter, and on into the next one.
        let s = session(vec![progress("c4", 3, false)]);
        s.start(pages("c1"), Some(ReadingPosition { page: 9, page_count: 10, page_offset: 0.0 }), 0.0);
        s.add_chapter(pages("c2"));
        s.stop_skimming();
        assert_eq!(s.mark_end_seen("c1".into(), 1.0), SessionUpdate::default());
        assert_eq!([0, 1].map(|page| s.page_reached(location("c2", page), 0.0, None, 2.0).progress_updates.len()), [0, 0]);
        assert_eq!(saved(&s.page_reached(location("c2", 2), 0.0, None, 3.0)), [("c2", 2, false, 1)], "now it is being read");

        // A short chapter that is read to its end.
        let s = session(vec![progress("c4", 3, false)]);
        s.start(SessionChapter { visible_pages: vec![0, 1], page_count: 2, ..pages("c1") }, None, 0.0);
        s.stop_skimming();
        s.page_reached(location("c1", 1), 0.0, None, 1.0);
        assert_eq!(s.mark_end_seen("c1".into(), 1.0).finished_chapter.as_deref(), Some("c1"));
    }

    #[test]
    fn scrolling_one_screen_of_a_long_page_counts_as_reading() {
        let s = session(vec![]);
        s.start(pages("c1"), None, 0.0);
        s.stop_skimming();
        let at = |offset, shape| s.page_reached(location("c1", 0), offset, Some(shape), 1.0).has_counted_progress;
        assert!(!at(0.05, 20.0));
        assert!(at(0.11, 20.0));
        s.start(pages("c1"), None, 0.0);
        s.stop_skimming();
        assert!(!at(0.4, 1.4));
        assert!(at(0.5, 1.4));
    }

    #[test]
    fn chapters_are_finished_once() {
        let s = session(vec![]);
        s.start(pages("c1"), None, 0.0);
        s.add_chapter(pages("c2"));
        s.stop_skimming();
        s.page_reached(location("c1", 8), 0.5, None, 5.0);
        let end = s.mark_end_seen("c1".into(), 9.0);
        assert_eq!((saved(&end), end.finished_chapter.as_deref()), (vec![("c1", 9, true, 4)], Some("c1")), "the end counts even though the last page isn't in the middle");
        assert_eq!(s.mark_end_seen("c1".into(), 10.0), SessionUpdate { has_counted_progress: true, ..Default::default() });
        let on = s.page_reached(location("c2", 0), 0.1, None, 12.0);
        assert_eq!(saved(&on), [("c1", 9, true, 3), ("c2", 0, false, 0)], "continuing counts as reading");
        assert!(!end.has_finished_newest);
        assert!(on.should_download_next && !on.should_open_next);

        // Into the next chapter without ever seeing the end.
        let s = session(vec![]);
        s.start(SessionChapter { visible_pages: vec![0], page_count: 1, ..pages("c1") }, None, 0.0);
        s.add_chapter(pages("c2"));
        s.stop_skimming();
        let on = s.page_reached(location("c2", 0), 0.1, None, 5.0);
        assert_eq!((saved(&on), on.finished_chapter.as_deref()), (vec![("c1", 0, true, 5), ("c2", 0, false, 0)], Some("c1")));
        assert_eq!(s.page_reached(location("c1", 0), 0.9, None, 6.0).finished_chapter, None, "after going back");
        assert_eq!(s.page_reached(location("c2", 0), 0.1, None, 7.0).finished_chapter, None, "only once");
        s.add_chapter(pages("c3"));
        s.return_to_chapter("c3".into());
        let on = s.page_reached(location("c3", 0), 0.1, None, 8.0);
        assert_eq!((saved(&on), on.finished_chapter.as_deref()), (vec![("c2", 0, false, 1)], None), "from the list");

        // Back into the previous chapter through its end.
        let s = session(vec![]);
        s.start(pages("c2"), None, 0.0);
        s.add_chapter(SessionChapter { was_entered_from_end: true, ..pages("c1") });
        s.stop_skimming();
        assert_eq!(saved(&s.page_reached(location("c1", 9), 0.9, None, 5.0)), []);
        assert_eq!(s.mark_end_seen("c1".into(), 6.0).finished_chapter, None);
        s.page_reached(location("c1", 3), 0.5, None, 7.0);
        s.page_reached(location("c1", 9), 0.5, None, 8.0);
        assert_eq!(s.mark_end_seen("c1".into(), 9.0).finished_chapter.as_deref(), Some("c1"), "after going back to its middle");
    }

    #[test]
    fn the_newest_chapter_is_the_last_that_the_settings_do_not_skip() {
        let finishes_newest = |chapter: &str, options: ReaderOptions| {
            let s = ReadingSession::new(chapters(), vec![progress("c4", 9, true)], vec![], vec!["c4".into()], None, false);
            s.set_conditions(SessionConditions { options, ..conditions() });
            s.start(SessionChapter { visible_pages: vec![0], page_count: 1, ..pages(chapter) }, None, 0.0);
            s.stop_skimming();
            let update = s.mark_end_seen(chapter.into(), 1.0);
            (update.finished_chapter.is_some(), update.has_finished_newest)
        };
        assert_eq!(finishes_newest("c4", ReaderOptions::default()), (true, true));
        assert_eq!(finishes_newest("c3", ReaderOptions { skips_read: false, skips_filtered: false, ..Default::default() }), (true, false));
        assert_eq!(finishes_newest("c3", ReaderOptions { skips_filtered: true, ..Default::default() }), (true, true));
        assert_eq!(finishes_newest("c2", ReaderOptions { skips_read: true, ..Default::default() }), (true, false));
    }

    #[test]
    fn a_locked_app_records_no_progress() {
        let s = session(vec![]);
        s.start(pages("c1"), None, 0.0);
        s.stop_skimming();
        assert_eq!(saved(&s.page_reached(location("c1", 9), 0.5, None, 10.0)), [("c1", 9, false, 10)]);
        s.set_conditions(SessionConditions { is_locked: true, ..conditions() });
        let update = s.mark_end_seen("c1".into(), 20.0);
        assert_eq!((saved(&update), update.finished_chapter.as_deref(), s.is_finished("c1".into())), (vec![], None, false), "the image loaded behind the lock");
        assert_eq!(saved(&s.pause(0.5, 60.0)), [("c1", 9, false, 0)], "no reading time while locked");
        s.set_conditions(conditions());
        let update = s.unlock(100.0);
        assert_eq!((saved(&update), update.finished_chapter.as_deref()), (vec![("c1", 9, true, 0)], Some("c1")));
        assert_eq!(s.unlock(110.0).finished_chapter, None, "reported once");
    }

    #[test]
    fn read_thresholds_finish_chapters_before_the_end() {
        let read = |read_point, pages: u32| {
            let s = session(vec![]);
            s.set_conditions(SessionConditions { options: ReaderOptions { read_threshold: read_point, ..Default::default() }, ..conditions() });
            s.start(SessionChapter { visible_pages: (0..pages).collect(), page_count: pages, ..self::pages("c1") }, None, 0.0);
            s.stop_skimming();
            let ended: Vec<_> = (1..pages).filter(|page| s.page_reached(location("c1", *page), 0.5, None, f64::from(*page)).finished_chapter.is_some()).collect();
            let end = s.mark_end_seen("c1".into(), 99.0).finished_chapter;
            assert_eq!(end.is_some(), ended.is_empty(), "only once");
            ended
        };
        assert_eq!((read(ReadThreshold::LastPage, 10), read(ReadThreshold::ThreePagesBeforeEnd, 10), read(ReadThreshold::MostPages, 10)), (vec![], vec![6], vec![7]));
        assert_eq!((read(ReadThreshold::ThreePagesBeforeEnd, 3), read(ReadThreshold::MostPages, 1)), (vec![1], vec![]), "opening it isn't reading it");
        assert_eq!(read(ReadThreshold::MostPages, 20), [15]);

        let s = session(vec![]);
        s.set_conditions(SessionConditions { options: ReaderOptions { read_threshold: ReadThreshold::ThreePagesBeforeEnd, ..Default::default() }, ..conditions() });
        s.start(pages("c1"), None, 0.0);
        s.stop_skimming();
        assert_eq!(saved(&s.page_reached(location("c1", 7), 0.5, None, 1.0))[1..], [("c1", 7, true, 0)]);
        assert_eq!(saved(&s.pause(0.5, 2.0)), [("c1", 7, true, 1)], "the last pages can still be read");
        assert!(!s.is_finished("c1".into()), "its end wasn't visible yet");
        s.page_reached(location("c1", 8), 0.5, None, 3.0);
        assert_eq!(s.mark_end_seen("c1".into(), 4.0).finished_chapter, None);
        assert!(s.is_finished("c1".into()));
        assert_eq!(saved(&s.pause(0.5, 5.0))[0].1, 9);
        s.page_reached(location("c1", 7), 0.5, None, 6.0);
        assert_eq!(saved(&s.pause(0.5, 7.0))[0].1, 7, "after going back");
        s.page_reached(location("c1", 8), 0.5, None, 8.0);
        assert_eq!(saved(&s.pause(0.5, 9.0))[0].1, 9);
    }

    #[test]
    fn private_reading_saves_no_progress() {
        let s = session(vec![]);
        s.set_conditions(SessionConditions { is_private: true, ..conditions() });
        s.start(pages("c1"), None, 0.0);
        s.stop_skimming();
        let update = s.page_reached(location("c1", 9), 0.5, None, 5.0);
        assert_eq!((update.progress_updates.len(), update.should_download_next, update.should_open_next), (0, false, true));
        assert_eq!(s.mark_end_seen("c1".into(), 6.0).finished_chapter, None);
        assert!(s.pause(0.5, 9.0).progress_updates.is_empty());
    }

    #[test]
    fn changed_conditions_count_from_the_next_call_on() {
        let s = ReadingSession::new(chapters(), vec![], vec![], vec![], None, false);
        assert!(!s.start(pages("c1"), None, 0.0).update.should_download_next);
        s.stop_skimming();
        let page_reached = |page, now| s.page_reached(location("c1", page), 0.5, None, now);
        assert_eq!(saved(&page_reached(1, 1.0)), [], "nothing is saved before the conditions are known");
        s.set_conditions(conditions());
        let update = page_reached(2, 2.0);
        assert_eq!((saved(&update), update.should_download_next, update.finished_chapter.as_deref()), (vec![("c1", 2, false, 1)], true, None));
        s.set_conditions(SessionConditions { is_private: true, ..conditions() });
        assert_eq!((saved(&page_reached(3, 3.0)), saved(&s.pause(0.5, 4.0))), (vec![], vec![]));
        s.set_conditions(SessionConditions { options: ReaderOptions { read_threshold: ReadThreshold::ThreePagesBeforeEnd, ..Default::default() }, ..conditions() });
        assert_eq!(page_reached(6, 5.0).finished_chapter.as_deref(), Some("c1"));
        let loaded = || s.load_plan(location("c1", 4), location("c1", 4), 60.0, false).pages.len();
        let before = loaded();
        s.set_conditions(SessionConditions { options: ReaderOptions { preload_page_count: 1, ..Default::default() }, ..conditions() });
        assert_eq!((before, loaded()), (1 + 5 + 2, 1 + 1 + 2));
        s.set_conditions(SessionConditions { is_metered: true, options: ReaderOptions { preloads_on_mobile_data: false, ..Default::default() }, ..conditions() });
        assert_eq!(loaded(), 1 + 1 + 1);
    }

    #[test]
    fn hiding_pages_keeps_the_position() {
        let s = session(vec![progress("c1", 5, false)]);
        let shown = SessionChapter { visible_pages: vec![1, 2, 3, 6, 7, 8, 9], ..pages("c1") };
        assert_eq!(s.start(shown, None, 0.0).position, ReadingPosition { page: 3, page_count: 7, page_offset: 0.4 }, "the next visible page");
        s.stop_skimming();
        assert_eq!(s.add_chapter(pages("c1")), Some(6));
        assert_eq!(s.add_chapter(pages("c2")), None, "the current page is in another chapter");
        assert_eq!(saved(&s.page_reached(location("c1", 7), 0.5, None, 1.0)), [("c1", 7, false, 1)]);
        assert_eq!(s.add_chapter(SessionChapter { visible_pages: vec![0, 1, 7, 8, 9], ..pages("c1") }), Some(2));
        assert_eq!(saved(&s.pause(0.5, 2.0)), [("c1", 7, false, 1)]);
    }

    #[test]
    fn a_chapter_whose_pages_are_still_found_does_not_end() {
        let s = session(vec![]);
        s.set_conditions(SessionConditions { options: ReaderOptions { read_threshold: ReadThreshold::ThreePagesBeforeEnd, ..Default::default() }, ..conditions() });
        let found = |count, page_count| SessionChapter { visible_pages: (0..count).collect(), page_count, ..pages("c1") };
        assert!(!s.start(found(5, 0), None, 0.0).update.should_open_next);
        s.stop_skimming();
        let update = s.page_reached(location("c1", 4), 0.0, None, 1.0);
        assert_eq!((update.finished_chapter, update.should_open_next), (None, false), "it isn't the last page");
        // Ordinary images are the pages, so only their number is new.
        let ordinary = session(vec![]);
        ordinary.start(found(5, 0), None, 0.0);
        assert_eq!(ordinary.add_chapter(found(5, 5)), Some(0));
        assert!(ordinary.page_reached(location("c1", 3), 0.0, None, 1.0).should_open_next);
        assert_eq!(s.add_chapter(found(26, 26)), Some(4));
        (0..4).for_each(|page| _ = s.record_page_size("c1".into(), page, 7, 5.0));
        assert_eq!(s.default_mode(), ReaderMode::LongStrip);
        s.forget_page_shapes();
        (0..4).for_each(|page| _ = s.record_page_size("c1".into(), page, 26, 1.4));
        assert_ne!(s.default_mode(), ReaderMode::LongStrip, "the images were a strip, but not the pages");
        assert_eq!(s.page_reached(location("c1", 5), 0.0, None, 2.0).finished_chapter, None);
        assert_eq!(s.page_reached(location("c1", 22), 0.0, None, 3.0).finished_chapter.as_deref(), Some("c1"));
    }

    #[test]
    fn next_and_previous_chapters_skip_read_ones() {
        let s = ReadingSession::new(chapters(), vec![progress("c3", 9, true)], vec!["c2".into()], vec!["c2".into(), "c3".into()], None, false);
        let tracking: Tracking = serde_json::from_value(serde_json::json!({ "status": "reading", "chapter": "2" })).unwrap();
        assert_eq!((s.next_chapter("c1".into(), false, false, None), s.previous_chapter("c1".into(), false, false, None)), (Some(2), None));
        assert_eq!(s.next_chapter("c2".into(), true, false, None), Some(0), "without the read one");
        assert_eq!(s.previous_chapter("c4".into(), true, false, Some(tracking.clone())), Some(2), "marked as unread, even against the tracker");
        assert_eq!((s.next_chapter("c1".into(), false, true, None), s.previous_chapter("c4".into(), false, true, None)), (Some(0), Some(3)), "without the filtered ones");
        assert_eq!(s.next_chapter("c2".into(), false, true, None), Some(1), "opened although the filter leaves it out");
        assert!(s.is_read("c1".into(), Some(tracking)) && !s.is_read("c1".into(), None));
        assert_eq!(s.next_chapter("c4".into(), false, false, None), None);
        s.update_chapters([vec![serde_json::from_value(serde_json::json!({ "id": "c8", "number": "8", "name": "Chapter 8", "uploads": [] })).unwrap()], chapters()].concat());
        assert_eq!((s.next_chapter("c4".into(), false, false, None), s.missing_chapter_count("c4".into(), "c8".into())), (Some(0), 3));
        s.update_chapters(chapters().into_iter().map(|c| Chapter { is_locked: c.id == "c3" || c.id == "c4", ..c }).collect());
        assert_eq!((s.next_chapter("c2".into(), false, false, None), s.next_chapter("c3".into(), false, false, None)), (None, Some(0)), "locked chapters only follow locked ones");
    }

    #[test]
    fn pages_are_loaded_in_the_direction_of_reading() {
        let s = session(vec![]);
        s.start(pages("c2"), None, 0.0);
        s.add_chapter(pages("c1"));
        s.add_chapter(pages("c3"));
        let load = |chapter: &str, page, now| {
            let plan = s.load_plan(location(chapter, page), location(chapter, page), now, false);
            let all = plan.pages.iter().map(|p| format!("{}.{}", &p.chapter[1..], p.page)).collect::<Vec<_>>().join(" ");
            (all, plan.pages_to_decode.iter().map(|p| p.page).collect::<Vec<_>>())
        };
        assert_eq!(load("c2", 5, 0.0), ("2.5 2.6 2.7 2.8 2.9 3.0 3.1 2.4 2.3".into(), vec![6, 7]));
        assert_eq!(load("c2", 4, 9.0), ("2.4 2.3 2.2 2.1 2.0 1.9 1.8 2.5 2.6".into(), vec![3, 2]), "going back");
        assert_eq!(load("c2", 5, 18.0).0, "2.5 2.6 2.7 2.8 2.9 3.0 3.1 2.4 2.3");
        assert_eq!(load("c1", 2, 30.0).0, "1.2 1.3 1.4 1.5 1.1 1.0", "both sides after a jump");
        for (page, now) in [(3, 32.0), (4, 34.0)] {
            load("c1", page, now);
        }
        assert_eq!(load("c1", 5, 36.0).0.split(' ').count(), 1 + 9 + 2, "fast readers get more pages");
        for (page, now) in [(6, 36.2), (7, 36.4)] {
            load("c1", page, now);
        }
        assert_eq!(load("c1", 8, 36.6), ("1.8 1.9 2.0 1.7".into(), vec![]), "flipping through pages");
        s.set_conditions(SessionConditions { is_metered: true, options: ReaderOptions { preloads_on_mobile_data: false, ..Default::default() }, ..conditions() });
        assert_eq!(s.load_plan(location("c1", 9), location("c1", 9), 60.0, false).pages.len(), 3);
        s.set_conditions(conditions());
        assert_eq!(s.load_plan(location("c1", 9), location("c1", 9), 90.0, true).pages.len(), 1 + 2 + 2, "fewer pages on a hot device");
    }

    #[test]
    fn wide_pages_end_at_their_far_side() {
        assert!(!is_end_visible(false, 0.0, 0.4, 1.0), "only the left half is visible");
        assert!(is_end_visible(false, 0.6, 1.0, 1.0));
        assert!(is_end_visible(true, 0.0, 0.4, 1.0));
        assert!(!is_end_visible(true, 0.0, 1.0, 0.7));
    }

    #[test]
    fn automatic_reading_waits_for_pages_and_stops_at_the_end() {
        let options = ReaderOptions { automatic_turn_seconds: 7.0, ..Default::default() };
        assert_eq!(options.next_automatic_step(true, false, false), AutomaticStep::TurnAfter { seconds: 7.0 });
        assert_eq!(options.next_automatic_step(false, false, false), AutomaticStep::WaitForPage);
        assert_eq!(options.next_automatic_step(true, true, false), AutomaticStep::Stop);
        assert_eq!(options.next_automatic_step(true, true, true), AutomaticStep::WaitForPage, "the next chapter is loading");
    }
}
