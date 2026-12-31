//! The view of the library: its shelves, filters, order and groups.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_id};
use crate::library::filters::*;
use crate::library::history::ChapterProgress;
use crate::library::order::ShelfOrder;
use crate::library::organization::CategoryRule;
use crate::library::shelf_list::shelves_in_order;
use crate::library::text_search::*;
use crate::library::undo::Undo;
use crate::library::volumes::VolumeProgress;
use crate::model::{Filter, FilterValue, LibraryRailKind, SeriesItem};
use crate::series::chapter_list::last_opened;
use crate::series::chapter_numbers::{CHAPTER_NUMBER_LIMIT, is_date_number};
use crate::series::chapter_tiles::number_as_date;
use crate::series::chapters::Chapter;
use crate::settings::options::choices;
use crate::series::options::SeriesOptions;
use crate::store::{begin_action, now};
use crate::t;
use crate::{LibraryEntry, Result, Tracking, TrackingStatus, Vendetta};

choices! {
    /// Which series come first, whatever the library is sorted by.
    LibraryPriority { #[default] Off = t::library_first::OFF, Unread = t::library_first::UNREAD, #[serde(rename = "news")] NewChapters = t::library_first::NEWS }
    LibrarySort {
        #[default] Updated = t::library_sort::UPDATED,
        Read = t::library_sort::READ,
        Added = t::library_sort::ADDED,
        Released = t::library_sort::RELEASED,
        Unread = t::library_sort::UNREAD,
        Title = t::library_sort::TITLE,
        Score = t::library_sort::SCORE,
        /// The average score on the tracker.
        AverageScore = t::library_sort::AVERAGE_SCORE,
        /// By the number of released chapters.
        ChapterCount = t::library_sort::CHAPTER_COUNT,
        /// By the share of the released chapters that the user has read.
        ReadFraction = t::library_sort::READ_FRACTION,
        /// In another order each day.
        Random = t::library_sort::RANDOM,
        /// In the user's manual order.
        #[serde(rename = "own")]
        Manual = t::library_sort::OWN,
    }
}

/// What to read after the last chapter of a series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NextSeries {
    pub item: SeriesItem,
    /// For the button that opens it.
    pub label: String,
}

#[uniffi::export]
pub fn library_sorts() -> Vec<LibrarySort> {
    LibrarySort::ALL.to_vec()
}

// Library

/// The part of the library that is shown.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum LibraryShelf {
    All,
    Status { status: TrackingStatus },
    Category { name: String },
    /// Filters that the user saved under a name.
    SavedFilter { name: String },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ShelfCount {
    pub shelf: LibraryShelf,
    pub title: String,
    pub count: u32,
    /// Whether the app has to authenticate the user before it opens the shelf.
    pub is_locked: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LibraryView {
    /// The ids of the series on the shelf, in order.
    pub series_ids: Vec<String>,
    /// The series outside collapsed groups, which are the ones that "select all" selects.
    pub visible_ids: Vec<String>,
    /// The series by group when the library is grouped. A series can be in several groups.
    pub groups: Vec<LibraryGroup>,
    /// "All", then the user's categories and saved filters, then the statuses of the tracker. Hidden shelves are missing.
    pub shelves: Vec<ShelfCount>,
    /// The number of further series that the search finds without the shelf and the filters.
    pub other_match_count: u32,
    /// The available filters.
    pub filters: Vec<Filter>,
    pub order: ShelfOrder,
    /// The pinned series of `series_ids`, which come first.
    pub pinned_ids: Vec<String>,
    /// The series in progress, with the position as the subtitle. Empty unless the whole library is shown and the user wants this row.
    pub continue_reading: Vec<SeriesItem>,
    /// Covers every series that matches the filters.
    pub statistics: LibraryStatistics,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LibraryGroup {
    pub title: String,
    pub series_ids: Vec<String>,
    /// Whether the user collapsed the group. A search expands it.
    pub is_collapsed: bool,
}

impl LibraryEntry {
    /// The last chapter that was read according to the tracker or, if the chapters have dates as numbers, to this device.
    pub(crate) fn last_read_chapter(&self) -> Option<&String> {
        self.last_read_date.as_ref().or(self.tracking.chapter.as_ref())
    }
    /// Its number, or its `position` in volumes. `None` if nothing was read or the label isn't a number.
    pub(crate) fn last_read_number(&self) -> Option<f64> {
        if let Some(volumes) = &self.volumes {
            return volumes.last_read.map(|at| volumes.position(at).into());
        }
        parse_number(self.last_read_chapter().map(String::as_str))
    }
    /// The number of released chapters after the last read one. `None` if one of the labels isn't a number. `dates` are those that are dates, or
    /// none if nobody has listed them yet.
    pub(crate) fn count_unread(&self, dates: &[f64]) -> Option<u32> {
        if let Some(volumes) = &self.volumes {
            return Some(volumes.chapter_count() - volumes.last_read.map_or(0, |at| volumes.position(at)));
        }
        let latest = self.item.chapter.as_deref();
        let last_read = parse_number(Some(self.last_read_chapter().map_or("0", String::as_str)))?;
        let count = (parse_number(latest)? - last_read).ceil().max(0.0) as u32;
        match (is_date_number(latest), last_read) {
            (false, _) => Some(count),
            // The latest date only says that there is something new. Dates say nothing at all about progress that is a number.
            (true, read) if read > 0.0 && read < CHAPTER_NUMBER_LIMIT => None,
            (true, _) if dates.is_empty() => Some(count.min(1)),
            (true, read) => Some(dates.iter().filter(|date| **date > read).count() as u32),
        }
    }
}
impl Tracking {
    pub(crate) fn read_fraction(&self, latest: Option<&str>) -> Option<f64> {
        let (last_read, latest) = (parse_number(self.chapter.as_deref())?, parse_number(latest)?);
        (last_read > 0.0 && latest > 0.0 && latest < CHAPTER_NUMBER_LIMIT).then(|| (last_read / latest).min(1.0))
    }
}
impl TrackingStatus {
    pub(crate) fn is_active(self) -> bool {
        matches!(self, Self::Reading | Self::Rereading)
    }
}

/// How far a series was read, for a row of the library. Only takes what it needs, because rows ask for it while the user scrolls.
#[uniffi::export]
pub fn library_progress_text(last_read: Option<String>, volumes: Option<VolumeProgress>, latest: Option<String>, unread_count: Option<u32>) -> String {
    let not_started = || t::library::NOT_STARTED.get().to_owned();
    let text = match (volumes, last_read, latest) {
        (Some(volumes), ..) => volumes.last_read_text().unwrap_or_else(not_started),
        (None, Some(read), _) if let Some(date) = number_as_date(&read) => t::library::read_up_to(date),
        (None, Some(read), Some(latest)) if is_date_number(Some(&latest)) => t::library::chapter(read),
        (None, Some(read), Some(latest)) => t::library::chapter_of(read, latest),
        // The number of unread chapters is all of them, or unknown.
        (None, None, Some(latest)) => return number_as_date(&latest).map_or_else(|| t::library::not_started_latest(&latest), t::library::not_started_latest_date),
        (None, Some(read), None) => return t::library::chapter(read),
        (None, None, None) => return not_started(),
    };
    match unread_count {
        None | Some(0) => text,
        Some(count) => format!("{text} · {}", t::library::unread(count.into())),
    }
}
/// The last read chapter, for a cover of the library. `None` if nothing was read.
#[uniffi::export]
pub fn library_caption(last_read: Option<String>, volumes: Option<VolumeProgress>) -> Option<String> {
    volumes.map_or_else(|| last_read.map(|read| number_as_date(&read).unwrap_or_else(|| t::library::chapter_short(read))), |volumes| volumes.last_read_text())
}

/// A chapter without the word for it, for a place that says what it is.
#[uniffi::export]
pub fn chapter_number_text(number: Option<String>, volumes: Option<VolumeProgress>) -> String {
    let text = volumes.map_or_else(|| number.map(|number| number_as_date(&number).unwrap_or(number)), |volumes| volumes.last_read_text());
    text.unwrap_or_else(|| "–".into())
}
/// How many chapters there are, to stand beside the last read one. `None` if the number of the latest one doesn't say it.
#[uniffi::export]
pub fn chapter_total(latest: Option<String>, volumes: Option<VolumeProgress>) -> Option<String> {
    latest.filter(|latest| volumes.is_none() && !is_date_number(Some(latest)))
}

/// The tracking with every released chapter read. Returns `None` if nothing is left to read, or if the number of chapters is unknown.
#[uniffi::export]
pub fn caught_up_tracking(entry: LibraryEntry) -> Option<Tracking> {
    let newest = entry.latest_position()?;
    let has_unread = newest > entry.last_read_number().unwrap_or(0.0);
    match &entry.volumes {
        _ if !has_unread => None,
        // A tracker that counts on gets its own number, unless the user counts in volumes there.
        Some(volumes) if entry.tracking.volume.is_none() && volumes.is_below(entry.item.chapter.as_deref()) => Some(Tracking { chapter: entry.item.chapter, ..entry.tracking }),
        Some(volumes) => volumes.caught_up(entry.tracking),
        None => Some(Tracking { chapter: entry.item.chapter, ..entry.tracking }),
    }
}

#[uniffi::export]
impl Vendetta {
    /// The number of series that match these filters.
    pub fn library_count(&self, tracker: String, shelf: LibraryShelf, text: String, filter: HashMap<String, FilterValue>) -> Result<u32> {
        Ok(self.build_view(tracker, shelf, text, filter, &[])?.series_ids.len() as u32)
    }

    /// The library in the order of the settings. `text` is a search text.
    /// `visit` changes each time the user opens the library, and `edits` increases with every change they make there. Edited series
    /// keep their position until the next visit. On a `SavedFilter`, `filter` takes the place of the saved ones unless it is empty.
    pub fn library_view(&self, tracker: String, shelf: LibraryShelf, text: String, filter: HashMap<String, FilterValue>, visit: u32, edits: u32) -> Result<LibraryView> {
        let options = self.app_options()?;
        let key = LibraryViewKey { tracker: tracker.clone(), shelf: shelf.clone(), text: text.clone(), filter: filter.clone(), order: options.shelf_order(&tracker, &shelf), priority: options.library_priority, visit };
        let order = self.library_order.lock().unwrap().order_during_edits(key.clone(), edits);
        self.remember_shelf(&tracker, &shelf)?;
        let view = self.build_view(tracker, shelf, text, filter, &order)?;
        let mut stable_order = self.library_order.lock().unwrap();
        // Another view may have been requested in the meantime.
        if stable_order.key.as_ref() == Some(&key) {
            stable_order.series_ids.clone_from(&view.series_ids);
        }
        Ok(view)
    }

    /// Call this when the page of a series opens. Its current chapters no longer count as new.
    pub fn mark_series_visited(&self, tracker: String, series: String) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        match self.store.entry(&tracker, &series)?.and_then(|e| e.latest_known()) {
            Some(newest) => self.store.save_last_seen_chapter(&tracker, &series, newest),
            None => Ok(()),
        }
    }

    /// The covers of all libraries, which stay on the device when the image cache is cleaned up.
    pub fn library_cover_urls(&self) -> Result<Vec<String>> {
        let mut urls = vec![];
        for tracker in self.library_tracker_ids()? {
            urls.extend(self.library(tracker)?.into_iter().filter_map(|e| e.item.cover));
        }
        urls.sort();
        urls.dedup();
        Ok(urls)
    }

    /// The series of a `libraryRail`, with their progress as the subtitle.
    pub fn library_rail(&self, tracker: String, kind: LibraryRailKind) -> Result<Vec<SeriesItem>> {
        let mut entries = self.unrestricted_library(&tracker)?;
        match kind {
            LibraryRailKind::NewChapters => {
                entries.retain(has_unread_chapters);
                entries.sort_by_key(|e| std::cmp::Reverse((e.item.updated_at.clone(), e.item.id.clone())));
            }
            LibraryRailKind::History => {
                entries.retain(|e| e.read_at.is_some());
                entries.sort_by_key(|e| std::cmp::Reverse((e.read_at.clone(), e.item.id.clone())));
            }
            LibraryRailKind::Inactive => {
                let last_activities = self.last_activities(&tracker, &entries)?;
                let last_activity = |e: &LibraryEntry| last_activities.get(&e.item.id).copied();
                let limit = now() - INACTIVE_AFTER_SECONDS;
                entries.retain(|e| has_unread_chapters(e) && e.last_read_chapter().is_some() && last_activity(e).is_some_and(|at| at < limit));
                entries.sort_by_key(|e| std::cmp::Reverse((last_activity(e), e.item.id.clone())));
            }
        }
        Ok(entries.into_iter().take(30).map(|e| {
            let subtitle = match kind {
                LibraryRailKind::NewChapters | LibraryRailKind::Inactive => {
                    let (latest, count) = (e.item.chapter.clone().unwrap_or_default(), e.unread_count.unwrap_or_default().into());
                    let in_volume = e.volumes.as_ref().and_then(VolumeProgress::latest).map(|at| t::chapters::volume_chapter(at.chapter, at.volume));
                    let name = in_volume.or_else(|| number_as_date(&latest));
                    Some(name.map_or_else(|| t::library::with_new(&latest, count), |name| format!("{name} · {}", t::library::unread(count))))
                }
                LibraryRailKind::History => library_caption(e.last_read_chapter().cloned(), e.volumes.clone()),
            };
            SeriesItem { subtitle, ..e.item }.with_caption()
        }).collect())
    }

    /// Removes a series from `LibraryView::continue_reading` until it is read again.
    pub fn set_series_aside(&self, tracker: String, series: String) -> Result<Arc<Undo>> {
        let action = begin_action()?;
        let entry = self.library(tracker.clone())?.into_iter().find(|e| e.item.id == series);
        for id in entry.map(|e| e.other_ids).unwrap_or_default().into_iter().chain([series]) {
            let (tracker, id) = self.resolve_series(tracker.clone(), id);
            self.update_series_options(&tracker, &id, |o| SeriesOptions { set_aside_at: now(), ..o })?;
        }
        Ok(Undo::for_action(&action, t::undo::SET_ASIDE.get()))
    }

    /// The series offered when `series` has no chapters left: its sequel, or else the readable series in the library with the newest chapter.
    pub fn suggest_next_series(&self, tracker: String, series: String) -> Result<Option<NextSeries>> {
        if let Some(item) = self.cached_sequel(&tracker, &series)? {
            return Ok(Some(NextSeries { label: t::reader::sequel_title(&item.title), item }));
        }
        let (mut entries, restricted) = (self.library(tracker.clone())?, self.restricted_series()?);
        let linked = self.source_names_of(&tracker, &entries)?;
        entries.retain(|e| !self.is_restricted(&restricted, &tracker, e));
        Ok(entries.into_iter()
            .filter(|e| has_unread_chapters(e) && e.item.id != series && !e.other_ids.contains(&series) && is_readable(&tracker, e, &linked))
            .max_by_key(|e| (e.item.updated_at.clone(), e.item.id.clone())).map(|e| NextSeries { label: t::reader::continue_with(&e.item.title), item: e.item }))
    }
}

/// The arguments that an order of the library belongs to.
#[derive(Clone, PartialEq)]
struct LibraryViewKey {
    tracker: String,
    shelf: LibraryShelf,
    text: String,
    filter: HashMap<String, FilterValue>,
    order: ShelfOrder,
    priority: LibraryPriority,
    visit: u32,
}
/// Keeps the position of series while the user edits them, whatever the library is sorted by.
#[derive(Default)]
pub(crate) struct StableLibraryOrder {
    key: Option<LibraryViewKey>,
    edits: u32,
    /// The series of the last view, in order.
    series_ids: Vec<String>,
}
impl StableLibraryOrder {
    /// The order to keep. Empty until the user edits something, so that series added by a sync are sorted as usual.
    fn order_during_edits(&mut self, key: LibraryViewKey, edits: u32) -> Vec<String> {
        if self.key.as_ref() == Some(&key) {
            return if edits == self.edits { vec![] } else { self.series_ids.clone() };
        }
        *self = Self { key: Some(key), edits, series_ids: vec![] };
        vec![]
    }
}

impl Vendetta {
    /// `previous_order` has the series of the previous view, which keep their position.
    fn build_view(&self, tracker: String, shelf: LibraryShelf, text: String, filter: HashMap<String, FilterValue>, previous_order: &[String]) -> Result<LibraryView> {
        let (options, categories, entries) = (self.app_options()?, self.categories(tracker.clone())?, self.library(tracker.clone())?);
        let tracking = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking);
        let saved_filters = options.saved_library_filters.get(&tracker).cloned().unwrap_or_default();
        let uses_read_times = std::iter::once(&filter).chain(saved_filters.iter().map(|v| &v.filters)).any(|f| f.contains_key("read"));
        let mut context = FilterContext {
            categories: categories.iter().map(|c| (c.name.as_str(), c.series.iter().map(String::as_str).collect())).collect(),
            linked: self.source_names_of(&tracker, &entries)?,
            saved_filters: HashMap::new(),
            last_read_times: if uses_read_times { self.last_read_times(&tracker)? } else { HashMap::new() },
            downloaded: self.store.series_with_downloads()?.into_iter().filter_map(|(t, series)| self.listed_series_id(tracker.clone(), t, series)).collect(),
        };
        let filters = available_filters(&entries, &categories, context.linked.values().flatten().collect(), tracking.as_ref().and_then(|t| t.score.as_ref()).map(|s| (s.max, s.step)));
        // These filters stay as they are: one for a removed category must match nothing instead of the whole library.
        context.saved_filters = saved_filters.iter().map(|v| (v.name.clone(), v.filters.clone())).collect();
        let filter = match &shelf {
            // The user is trying other filters on this shelf.
            LibraryShelf::SavedFilter { name } => {
                if !filter.is_empty() && let Some(saved) = context.saved_filters.get_mut(name) {
                    *saved = filter;
                }
                HashMap::new()
            }
            // A remembered filter can refer to a category or facet that no longer exists.
            LibraryShelf::All | LibraryShelf::Status { .. } | LibraryShelf::Category { .. } => without_unavailable_filters(filter, &filters),
        };
        let total = entries.len();
        let restricted = self.restricted_series()?;
        let is_searching = !text.trim().is_empty();
        let texts = if is_searching { searchable_texts(&entries, &self.user_notes(&tracker)?) } else { HashMap::new() };
        let matches = |mut entries: Vec<_>| {
            if is_searching {
                retain_matches(&mut entries, &text, &texts);
            }
            entries
        };
        let filtered: Vec<_> = entries.iter().filter(|e| context.matches(e, &filter)).collect();
        let counted: Vec<_> = filtered.iter().copied().filter(|e| !self.is_restricted(&restricted, &tracker, e)).collect();
        let found = matches(filtered.clone());
        let all_matches = if !is_searching {
            vec![]
        } else if counted.len() == total {
            found.clone()
        } else {
            matches(entries.iter().filter(|e| !self.is_restricted(&restricted, &tracker, e)).collect())
        };
        // Series of hidden and locked categories are only on the shelf of that category.
        let rule = |name: &str| categories.iter().find(|c| c.name == name).map_or(CategoryRule::Shown, |c| c.rule);
        let is_on_shelf = |e: &LibraryEntry, shelf: &LibraryShelf| {
            let shows_restricted = matches!(shelf, LibraryShelf::Category { name } if rule(name) != CategoryRule::Shown);
            context.is_on_shelf(e, shelf) && (shows_restricted || !self.is_restricted(&restricted, &tracker, e))
        };

        // The open shelf is there even if it's hidden, because the statistics can open it.
        let is_visible = |other: &LibraryShelf| *other == shelf || options.shows_shelf(&tracker, other);
        let statuses = tracking.as_ref().map_or(&[][..], |t| &t.statuses);
        let shelves = shelves_in_order(&categories, &saved_filters, statuses).into_iter().filter(|(other, _)| is_visible(other));
        let shelves = std::iter::once((LibraryShelf::All, t::library::ALL.get().to_owned())).chain(shelves);
        let found_by_id: HashMap<&str, usize> = found.iter().enumerate().flat_map(|(index, e)| e.all_ids().map(move |id| (id.as_str(), index))).collect();
        let limit = |shelf: &LibraryShelf| match shelf {
            LibraryShelf::SavedFilter { name } => context.saved_filters.get(name).map_or(usize::MAX, limit_of),
            LibraryShelf::All | LibraryShelf::Status { .. } | LibraryShelf::Category { .. } => limit_of(&filter),
        };
        let count = |shelf: &LibraryShelf| match shelf {
            // Looking up the series of each category is faster than looking for the whole library in each of them.
            LibraryShelf::Category { name } => {
                let members: HashSet<_> = context.categories.get(name.as_str()).into_iter().flatten().filter_map(|id| found_by_id.get(id)).collect();
                members.into_iter().filter(|index| is_on_shelf(found[**index], shelf)).count() as u32
            }
            _ => found.iter().filter(|e| is_on_shelf(e, shelf)).count() as u32,
        };
        let shelves = shelves.map(|(shelf, title)| {
            let is_locked = matches!(&shelf, LibraryShelf::Category { name } if rule(name) == CategoryRule::Locked);
            ShelfCount { count: count(&shelf).min(limit(&shelf) as u32), shelf, title, is_locked }
        }).collect();

        let (order, positions) = (options.shelf_order(&tracker, &shelf), self.library_positions(&tracker)?);
        let mut shown: Vec<_> = found.iter().copied().filter(|e| is_on_shelf(e, &shelf)).collect();
        sort_entries(&mut shown, &order, &positions);
        // The manual order isn't changed by the priority.
        if options.library_priority != LibraryPriority::Off && order.sort != LibrarySort::Manual {
            let last_seen_chapters = self.store.last_seen_chapters()?;
            let has_priority = |e: &LibraryEntry| match options.library_priority {
                LibraryPriority::Off => false,
                LibraryPriority::Unread => e.unread_count.is_some_and(|n| n > 0),
                LibraryPriority::NewChapters => {
                    let last_seen = last_seen_chapters.get(&self.resolve_series(tracker.clone(), e.item.id.clone())).copied();
                    e.unread_count.is_some_and(|n| n > 0) && last_seen.is_none_or(|last_seen| e.latest_position() > Some(e.position(last_seen)))
                }
            };
            shown.sort_by_key(|e| !has_priority(e));
        }
        preserve_order(&mut shown, previous_order);
        // Pinning takes effect during edits, too.
        shown.sort_by_key(|e| !positions.is_pinned(e));
        shown.truncate(limit(&shelf));
        let shown_ids: HashSet<_> = shown.iter().map(|e| &e.item.id).collect();
        let other_match_count = all_matches.iter().filter(|e| !shown_ids.contains(&e.item.id)).count() as u32;
        let is_whole_library = shelf == LibraryShelf::All && !is_searching && filter.is_empty();
        let continue_reading = if options.shows_continue_reading && is_whole_library { self.series_in_progress(&tracker, &shown, &context.linked)? } else { vec![] };
        let mut groups = context.group_entries(&shown, options.library_grouping, &categories, tracking.as_ref().map_or(&[], |t| &t.statuses));
        for group in &mut groups {
            group.is_collapsed = !is_searching && options.collapsed_groups.contains(&group.title);
        }
        // A single group is the whole list and has no header to collapse it with.
        let groups = if groups.len() > 1 { groups } else { vec![] };
        let expanded_ids: HashSet<_> = groups.iter().filter(|g| !g.is_collapsed).flat_map(|g| &g.series_ids).collect();
        let pinned_ids = shown.iter().filter(|e| positions.is_pinned(e)).map(|e| e.item.id.clone()).collect();
        let series_ids: Vec<_> = shown.into_iter().map(|e| e.item.id.clone()).collect();
        let max_score = tracking.as_ref().and_then(|t| t.score.as_ref()).map(|s| s.max);
        Ok(LibraryView {
            visible_ids: if groups.is_empty() { series_ids.clone() } else { series_ids.iter().filter(|id| expanded_ids.contains(id)).cloned().collect() },
            groups,
            order,
            pinned_ids,
            continue_reading,
            series_ids,
            shelves,
            other_match_count,
            filters,
            statistics: library_statistics(&counted, &context.linked, &self.skipped_chapter_counts(&tracker)?, max_score, &filter, filtered.len() < total),
        })
    }
}

/// A series with unread chapters counts as inactive after this time without reading.
const INACTIVE_AFTER_SECONDS: i64 = 90 * 24 * 60 * 60;
/// "Continue reading" leaves out series that weren't read for more days than this.
const CONTINUE_READING_MAX_AGE_DAYS: i64 = 30;

/// Whether the user is reading the series and has unread chapters.
fn has_unread_chapters(e: &LibraryEntry) -> bool {
    e.tracking.status.is_active() && e.unread_count.is_some_and(|n| n > 0)
}
/// Whether there is a source to read the series with. The built-in tracker lists series of sources, other series need a linked one.
fn is_readable(tracker: &str, e: &LibraryEntry, linked: &HashMap<String, HashSet<String>>) -> bool {
    linked.contains_key(&e.item.id) || tracker == BUILT_IN && !e.item.id.starts_with('@')
}
impl Vendetta {
    /// The library without the series of hidden and locked categories.
    pub(crate) fn unrestricted_library(&self, tracker: &str) -> Result<Vec<LibraryEntry>> {
        let (mut entries, restricted) = (self.library(tracker.to_owned())?, self.restricted_series()?);
        entries.retain(|e| !self.is_restricted(&restricted, tracker, e));
        Ok(entries)
    }
    pub(crate) fn series_with_unread(&self, tracker: &str) -> Result<Vec<LibraryEntry>> {
        Ok(self.unrestricted_library(tracker)?.into_iter().filter(has_unread_chapters).collect())
    }
    /// The last time each series was read, in seconds since 1970, by its id in the tracker's library.
    pub(crate) fn last_read_times(&self, tracker: &str) -> Result<HashMap<String, i64>> {
        let mut times = HashMap::new();
        for owner in self.trackers_in(tracker.to_owned())? {
            times.extend(self.store.last_read_times(&owner)?.into_iter().map(|(id, at)| (if owner == tracker { id } else { listed_id(&owner, &id) }, at)));
        }
        Ok(times)
    }
    /// The series of the library that were read recently and have something left to read, last read first.
    fn series_in_progress(&self, tracker: &str, library: &[&LibraryEntry], linked: &HashMap<String, HashSet<String>>) -> Result<Vec<SeriesItem>> {
        let entries: HashMap<&String, &LibraryEntry> = library.iter().flat_map(|e| std::iter::once(&e.item.id).chain(&e.other_ids).map(move |id| (id, *e))).collect();
        let (mut in_progress, mut seen, trackers) = (vec![], HashSet::new(), self.trackers_in(tracker.to_owned())?);
        let last_readings = self.store.last_opened_chapters(&trackers, now() - CONTINUE_READING_MAX_AGE_DAYS * 86_400)?;
        let mut set_aside = HashMap::new();
        for owner in &trackers {
            let options = self.store.all_series_options(owner)?.into_iter().filter(|(_, o)| o.set_aside_at > 0);
            set_aside.extend(options.map(|(id, o)| ((owner.clone(), id), o.set_aside_at)));
        }
        let mut items = self.store.items_by_series(&last_readings.iter().map(|(series, _)| *series).collect::<Vec<_>>(), &trackers)?;
        for (series, reading) in last_readings {
            let Some((owner, item)) = items.remove(&series) else { continue };
            if set_aside.get(&(owner.clone(), item.id.clone())).is_some_and(|at| *at >= reading.read_at) {
                continue;
            }
            let series_id = item.id;
            let id = if owner == tracker { series_id.clone() } else { listed_id(&owner, &series_id) };
            let Some(e) = entries.get(&id).filter(|e| is_readable(tracker, e, linked) && e.tracking.status != TrackingStatus::Dropped) else { continue };
            // The built-in library can merge series that aren't linked. The one that was read last counts.
            if !seen.insert(&e.item.id) {
                continue;
            }
            let position = Tracking { chapter: e.last_read_chapter().cloned(), ..e.tracking.clone() };
            let counts_as_read = |progress: &ChapterProgress| {
                if let Some(volumes) = &e.volumes {
                    let at = volumes.find_by_id(&progress.chapter);
                    return at.is_some_and(|at| Some(f64::from(volumes.position(at))) <= e.last_read_number());
                }
                let number = progress.chapter.strip_prefix('c').map(str::to_owned);
                Chapter { number, ..Default::default() }.is_read_with(Some(&position))
            };
            let reading = if e.unread_count.is_some_and(|n| n > 0) && !reading.is_finished && counts_as_read(&reading) {
                // As on the page of the series: an old chapter that the user only looked into doesn't take over.
                let (history, unread) = self.store.chapter_marks(&owner, &series_id)?;
                last_opened(&history, |progress| !unread.contains(&progress.chapter) && counts_as_read(progress)).cloned()
            } else {
                Some(reading)
            };
            let subtitle = match e.unread_count {
                _ if let Some(reading) = reading.filter(|r| !r.is_finished) => t::history::at_page(&reading.name, reading.page + 1),
                Some(n) if n > 0 => t::library::unread(n.into()),
                _ => continue,
            };
            in_progress.push(SeriesItem { subtitle: Some(subtitle), ..e.item.clone() }.with_caption());
        }
        Ok(in_progress)
    }
}

#[cfg(test)]
mod tests {
    use crate::all_sources::BUILT_IN;
    use crate::settings::options::LibraryGrouping;
    use crate::library::volumes::VolumeChapter;
    use super::*;
    use crate::dates::format_iso;
    use crate::sources::SourceLink;
    use crate::tests::Fixture;
    use serde_json::json;

    fn item(value: serde_json::Value) -> SeriesItem {
        serde_json::from_value(value).unwrap()
    }
    fn tracked(status: TrackingStatus, chapter: Option<&str>, score: Option<f64>) -> Option<Tracking> {
        Some(Tracking { status, chapter: chapter.map(str::to_owned), score, ..Default::default() })
    }

    #[test]
    fn a_row_says_how_far_a_series_was_read() {
        let volumes = |last_read| VolumeProgress { released: vec![], last_read };
        let text = |read: Option<&str>, volumes, latest: Option<&str>, unread| library_progress_text(read.map(Into::into), volumes, latest.map(Into::into), unread);
        assert_eq!(text(None, None, None, None), "Not Started");
        assert_eq!(text(Some("5"), None, None, None), "Chapter 5");
        assert_eq!(text(None, None, Some("12"), Some(12)), "Not started · latest is 12");
        assert_eq!(text(Some("5"), None, Some("12"), Some(7)), "Chapter 5 of 12 · 7 unread");
        assert_eq!(text(Some("12"), None, Some("12"), Some(0)), "Chapter 12 of 12");
        assert_eq!(text(Some("5"), None, Some("12"), None), "Chapter 5 of 12");
        let last = Some(VolumeChapter { volume: 2.0, chapter: 5.0 });
        assert_eq!(text(Some("5"), Some(volumes(last)), Some("12"), Some(7)), "Vol. 2, Chapter 5 · 7 unread");
        assert_eq!(text(None, Some(volumes(None)), Some("12"), Some(12)), "Not Started · 12 unread");
        assert_eq!(library_caption(Some("5".into()), None).unwrap(), "Ch. 5");
        assert_eq!(library_caption(Some("5".into()), Some(volumes(last))).unwrap(), "Vol. 2, Chapter 5");
        assert_eq!(library_caption(None, None), None);
    }

    #[test]
    fn library_view_filters_sorts_and_counts() {
        use TrackingStatus::*;
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let add = |value, tracking| core.set_tracking(t(), item(value), tracking).unwrap();
        add(json!({ "id": "a", "title": "Café 10", "chapter": "12", "otherTitles": ["Kohi Ten"], "facets": { "Type": "Manga" }, "updatedAt": "2026-02-01" }), tracked(Reading, Some("9.5"), Some(8.0)));
        add(json!({ "id": "b", "title": "Cafe 9", "chapter": "5", "facets": { "Type": "Other" }, "updatedAt": "2026-03-01" }), tracked(Reading, Some("5"), None));
        add(json!({ "id": "c", "title": "Zoo", "chapter": "3", "facets": { "Type": "Other" } }), tracked(Planned, None, Some(6.0)));
        core.add_category(t(), "Best".into()).unwrap();
        core.set_category_membership(t(), "Best".into(), vec!["a".into(), "c".into()], true).unwrap();
        core.set_app_options(crate::AppOptions { library_sort: LibrarySort::Title, ..core.app_options().unwrap() }).unwrap();

        let filter = |id: &str, include: &[&str], exclude: &[&str]| {
            let all = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect();
            HashMap::from([(id.to_owned(), FilterValue::MultiSelect { include: all(include), exclude: all(exclude) })])
        };
        let view = |shelf, text: &str, filter| core.library_view(t(), shelf, text.into(), filter, 0, 0).unwrap();
        let all = view(LibraryShelf::All, "", HashMap::new());
        assert_eq!(all.series_ids, ["b", "a", "c"]);
        let first = |by| {
            core.set_app_options(crate::AppOptions { library_priority: by, ..core.app_options().unwrap() }).unwrap();
            view(LibraryShelf::All, "", HashMap::new()).series_ids.concat()
        };
        assert_eq!(first(LibraryPriority::Unread), "acb");
        core.mark_series_visited(t(), "a".into()).unwrap();
        assert_eq!(first(LibraryPriority::NewChapters), "cba", "the user saw its chapters at the last visit");
        assert_eq!(first(LibraryPriority::Off), "bac");
        let by = |sort| core.set_library_order(t(), LibraryShelf::All, ShelfOrder { sort, ..Default::default() }).unwrap();
        by(LibrarySort::Manual);
        assert_eq!(first(LibraryPriority::Unread), "bac", "the manual order has precedence");
        // Not by the last change. Those here can be in the same second or not.
        by(LibrarySort::Title);
        first(LibraryPriority::Off);
        assert_eq!(all.shelves.iter().map(|s| (s.title.as_str(), s.count)).collect::<Vec<_>>(), [("All", 3), ("Best", 2)]);
        let s = &all.statistics;
        assert_eq!((s.series_count, s.read_chapter_count, s.unread_count, s.average_score, s.scored_count, s.is_filtered), (3, 14, 3, Some(7.0), 2, false));
        assert_eq!(s.breakdowns.iter().map(|b| (b.title.as_str(), b.counts[0].name.as_str(), b.counts[0].count)).collect::<Vec<_>>(), [("Status", "Reading", 2), ("Type", "Other", 2)]);
        for count in s.breakdowns.iter().flat_map(|b| &b.counts) {
            assert_eq!(view(count.shelf.clone(), "", count.filters.clone()).series_ids.len(), count.count as usize, "the filters of a count must show the same series: {count:?}");
        }
        let Filter::MultiSelect { options, .. } = &all.filters[3] else { panic!() };
        assert_eq!(options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["Manga", "Other"], "Other comes last, whatever its count");

        by(LibrarySort::ReadFraction);
        assert_eq!(view(LibraryShelf::All, "", HashMap::new()).series_ids, ["b", "a", "c"], "5 of 5, 9.5 of 12, none");
        by(LibrarySort::Updated);

        assert_eq!(view(LibraryShelf::All, "CAFE", HashMap::new()).series_ids, ["b", "a"]);
        assert_eq!(view(LibraryShelf::All, "kohi", HashMap::new()).series_ids, ["a"]);
        assert_eq!(core.library_count(t(), LibraryShelf::All, "cafe".into(), HashMap::new()).unwrap(), 2);
        for (text, found) in [("ten kohi", "a"), ("10 cafe", "a"), ("manga", "a"), ("cafe -10", "b"), ("caef", "ba"), ("zooo", "c"), ("caught", ""), ("zo", "c")] {
            assert_eq!(view(LibraryShelf::All, text, HashMap::new()).series_ids.concat(), found, "{text}");
        }
        core.set_series_options(t(), "c".into(), SeriesOptions { note: "Lent by Anna’s brother".into(), ..Default::default() }).unwrap();
        let lent = view(LibraryShelf::Status { status: Reading }, "anna's", HashMap::new());
        assert_eq!((lent.series_ids.len(), lent.other_match_count), (0, 1), "it is on another shelf");
        assert_eq!(lent.shelves.iter().map(|s| s.count).collect::<Vec<_>>(), [1, 1], "shelves count the matches");
        // Notes of the tracker are searched, too.
        let noted = Tracking { status: Reading, chapter: Some("5".into()), note: Some("Stopped at the lighthouse".into()), ..Default::default() };
        add(json!({ "id": "b", "title": "Cafe 9" }), Some(noted));
        assert_eq!(view(LibraryShelf::All, "lighthouse", HashMap::new()).series_ids, ["b"]);
        core.set_series_options(t(), "b".into(), SeriesOptions { note: "Read aloud".into(), ..Default::default() }).unwrap();
        assert_eq!(view(LibraryShelf::All, "aloud lighthouse", HashMap::new()).series_ids, ["b"], "both notes are searched");
        assert_eq!(view(LibraryShelf::All, "cafe", filter("facet Type", &["Manga"], &[])).other_match_count, 1);
        assert_eq!(view(LibraryShelf::All, "", filter("facet Type", &["Manga"], &[])).other_match_count, 0, "there is no search text");

        // Edited series keep their position, and new ones are sorted in.
        let ordered = |order: &[&str]| core.build_view(t(), LibraryShelf::All, String::new(), HashMap::new(), &order.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).unwrap().series_ids;
        assert_eq!(ordered(&["a", "gone", "c", "b"]), ["a", "c", "b"]);
        assert_eq!(ordered(&["c", "a"]), ["b", "c", "a"]);
        assert_eq!(ordered(&["c", "b"]), ["c", "b", "a"]);
        core.set_app_options(crate::AppOptions {
            library_grouping: LibraryGrouping::Category,
            collapsed_groups: vec!["Best".into()],
            saved_library_filters: HashMap::from([(t(), vec![crate::SavedLibraryFilter { name: "Scored".into(), filters: filter("more", &["score"], &[]) }])]),
            ..core.app_options().unwrap()
        }).unwrap();
        let divided = view(LibraryShelf::All, "", HashMap::new());
        assert_eq!(divided.groups.iter().map(|g| (g.title.as_str(), g.series_ids.concat())).collect::<Vec<_>>(), [("Best", "ac".to_owned()), ("No Category", "b".to_owned())]);
        assert_eq!(divided.groups.iter().map(|g| g.is_collapsed).collect::<Vec<_>>(), [true, false]);
        assert_eq!((divided.series_ids.concat(), divided.visible_ids.concat()), ("bac".to_owned(), "b".to_owned()));
        let found = view(LibraryShelf::All, "o", HashMap::new());
        assert!(found.groups.iter().all(|g| !g.is_collapsed), "a search expands them");
        assert_eq!(found.visible_ids, found.series_ids);
        let alone = view(LibraryShelf::Category { name: "Best".into() }, "", HashMap::new());
        assert_eq!((alone.groups.len(), alone.visible_ids), (0, alone.series_ids), "a single group can't be collapsed");
        assert_eq!(divided.shelves[2], ShelfCount { shelf: LibraryShelf::SavedFilter { name: "Scored".into() }, title: "Scored".into(), count: 2, is_locked: false });
        assert_eq!(view(LibraryShelf::SavedFilter { name: "Scored".into() }, "", HashMap::new()).series_ids, ["a", "c"]);
        let changed = view(LibraryShelf::SavedFilter { name: "Scored".into() }, "", filter("more", &[], &["score"]));
        assert_eq!(changed.series_ids, ["b"], "other filters take the place of the saved ones");
        assert_eq!(changed.shelves.iter().map(|s| s.count).collect::<Vec<_>>()[..3], [3, 2, 1], "the other shelves don't have these filters");
        core.change_library_filter(t(), "Scored".into(), filter("more", &[], &["score"])).unwrap();
        assert_eq!(view(LibraryShelf::SavedFilter { name: "Scored".into() }, "", HashMap::new()).series_ids, ["b"]);
        core.change_library_filter(t(), "Scored".into(), filter("more", &["score"], &[])).unwrap();
        assert_eq!(view(LibraryShelf::All, "", filter("category", &["Deleted"], &[])).series_ids.len(), 3, "a removed category doesn't filter");
        assert_eq!(view(LibraryShelf::Category { name: "Best".into() }, "", HashMap::new()).series_ids, ["a", "c"]);
        assert_eq!(view(LibraryShelf::Status { status: Planned }, "", HashMap::new()).series_ids, ["c"]);
        assert_eq!(view(LibraryShelf::All, "", filter("progress", &["new"], &[])).series_ids, ["a", "c"]);
        assert_eq!(view(LibraryShelf::All, "", filter("facet Type", &[], &["Other"])).series_ids, ["a"]);
        assert!(view(LibraryShelf::All, "", filter("more", &["score", "source"], &[])).series_ids.is_empty());

        let keep = |name: &str, filters| core.save_library_filter(t(), name.into(), filters, LibraryShelf::All).unwrap();
        keep("Good", filter("category", &["Best"], &[]));
        core.rename_category(t(), "Best".into(), "Top".into()).unwrap();
        assert_eq!(view(LibraryShelf::SavedFilter { name: "Good".into() }, "", HashMap::new()).series_ids, ["a", "c"]);
        core.remove_category(t(), "Top".into()).unwrap();
        assert!(view(LibraryShelf::SavedFilter { name: "Good".into() }, "", HashMap::new()).series_ids.is_empty(), "not the whole library");
        assert_eq!(without_unavailable_filters(filter("category", &["Top"], &[]), &all.filters), HashMap::new());

        // Dates are compared by day, and the history of this device counts.
        let since = |id: &str, value: &str| view(LibraryShelf::All, "", HashMap::from([(id.to_owned(), FilterValue::Select { value: value.into() })])).series_ids.concat();
        assert_eq!((since("added", "in 7"), since("added", "over 30")), ("bac".into(), String::new()));
        assert_eq!(since("newest", "over 30"), "ba", "c has no date");
        let read = |id: &str, chapter: &str, days: i64| {
            let reading = crate::ChapterProgress { chapter: chapter.into(), name: format!("Chapter {}", &chapter[1..]), page: 4, page_offset: 0.0, page_count: 9, is_finished: false, read_at: now() - days * 86_400 };
            core.store.record_reading("test", &SeriesItem { id: id.into(), title: id.into(), ..Default::default() }, &reading, 5).unwrap();
        };
        read("c", "c1", 60);
        for e in core.store.library("test").unwrap() {
            core.store.restore_entry("test", &LibraryEntry { read_at: e.read_at.map(|_| "2020-01-01T00:00:00Z".into()), ..e }).unwrap();
        }
        assert_eq!((since("read", "over 30"), since("read", "in 90")), ("bac".into(), "c".into()));

        // The "continue reading" row.
        let row = || view(LibraryShelf::All, "", HashMap::new()).continue_reading;
        read("a", "c10", 0);
        assert!(row().is_empty(), "it has no source");
        for id in ["a", "c"] {
            let link = SourceLink { source: "s".into(), source_name: "S".into(), manga: id.into(), title: id.into(), cover: None, detail: None, backend: Default::default() };
            core.link_source(t(), id.into(), link).unwrap();
        }
        assert_eq!(row().iter().map(|i| (i.id.as_str(), i.subtitle.as_deref())).collect::<Vec<_>>(), [("a", Some("Chapter 10, page 5"))], "c was read too long ago");
        read("a", "c1", 0);
        assert_eq!(row()[0].subtitle.as_deref(), Some("Chapter 10, page 5"), "looking into an old chapter doesn't change where reading continues");
        assert!(view(LibraryShelf::All, "a", HashMap::new()).continue_reading.is_empty());
        // Clearing the history keeps the progress of chapters.
        core.clear_history(t(), None, vec![]).unwrap();
        assert_eq!(row().len(), 1);
        let done = crate::NamedChapter { id: "c10".into(), name: "10".into() };
        core.mark_chapters_read(t(), item(json!({ "id": "a", "title": "a" })), vec![done]).unwrap();
        assert_eq!(row()[0].subtitle.as_deref(), Some("3 unread"), "the chapter is finished now");
        let step = core.set_series_aside(t(), "a".into()).unwrap();
        assert!(row().is_empty());
        core.undo(step).unwrap();
        assert_eq!(row().len(), 1);
        core.store.save_series_options("test", "a", &SeriesOptions { set_aside_at: now() - 5, ..Default::default() }).unwrap();
        read("a", "c10", 0);
        assert_eq!(row().len(), 1, "it was read again");
        core.set_app_options(crate::AppOptions { shows_continue_reading: false, ..core.app_options().unwrap() }).unwrap();
        assert!(row().is_empty());

        let rail = core.library_rail(t(), LibraryRailKind::NewChapters).unwrap();
        assert_eq!(rail.iter().map(|i| (i.id.as_str(), i.subtitle.as_deref())).collect::<Vec<_>>(), [("a", Some("Ch. 12 · 3 new"))]);
    }

    #[test]
    fn order_is_stable_during_edits() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let score = |id: &str, score| core.set_tracking(t(), item(json!({ "id": id, "title": id })), tracked(TrackingStatus::Reading, None, Some(score))).unwrap();
        let view = |text: &str, visit, edits| core.library_view(t(), LibraryShelf::All, text.into(), HashMap::new(), visit, edits).unwrap().series_ids.concat();
        core.set_app_options(crate::AppOptions { library_sort: LibrarySort::Score, ..core.app_options().unwrap() }).unwrap();
        for (id, points) in [("a", 9.0), ("b", 8.0), ("c", 7.0)] {
            score(id, points);
        }
        assert_eq!(view("", 1, 4), "abc");
        score("c", 10.0);
        assert_eq!(view("", 1, 4), "cab", "changes from elsewhere are sorted in");
        score("b", 9.5);
        assert_eq!(view("", 1, 5), "cab");
        score("a", 1.0);
        assert_eq!(view("", 1, 5), "cab", "the order is kept from the first edit on");
        assert_eq!(view("", 2, 5), "cba", "the next visit sorts again");
        score("a", 10.0);
        assert_eq!(view("", 2, 6), "cba");
        assert_eq!(view("a", 2, 6), "a");
        score("b", 1.0);
        assert_eq!(view("", 2, 7), "acb", "a search is another view");
        score("c", 11.0);
        core.set_app_options(crate::AppOptions { library_priority: LibraryPriority::Unread, ..core.app_options().unwrap() }).unwrap();
        assert_eq!(view("", 2, 8), "cab", "another priority is another view");
    }

    #[test]
    fn search_includes_all_notes() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        futures::executor::block_on(core.install_tracker(t(), None)).unwrap();
        let noted = Tracking { status: TrackingStatus::Reading, chapter: Some("5".into()), note: Some("Stopped at the lighthouse".into()), ..Default::default() };
        core.set_tracking(t(), item(json!({ "id": "a", "title": "Tides" })), Some(noted)).unwrap();
        core.set_series_options(t(), "a".into(), SeriesOptions { note: "Read aloud".into(), ..Default::default() }).unwrap();
        let further: LibraryEntry = serde_json::from_value(json!({ "item": { "id": "x", "title": "Tides" }, "tracking": { "status": "reading", "chapter": "6" } })).unwrap();
        core.store.replace_library(BUILT_IN, &[further]).unwrap();
        for text in ["lighthouse", "aloud lighthouse"] {
            let found = core.library_view(BUILT_IN.into(), LibraryShelf::All, text.into(), HashMap::new(), 0, 0).unwrap();
            assert_eq!(found.series_ids, ["x"], "the entry with more progress represents both");
        }
    }

    #[test]
    fn suggests_next_series_with_unread_chapters() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let next = |after: &str| core.suggest_next_series(t(), after.into()).unwrap().map(|s| s.item.id);
        for (id, read, updated, status) in [("old", "3", "2026-01-01", TrackingStatus::Reading), ("new", "3", "2026-03-01", TrackingStatus::Reading), ("read", "9", "2026-04-01", TrackingStatus::Reading),
            ("held", "3", "2026-04-01", TrackingStatus::OnHold), ("nowhere", "3", "2026-05-01", TrackingStatus::Reading)] {
            core.set_tracking(t(), item(json!({ "id": id, "title": id, "chapter": "9", "updatedAt": updated })), tracked(status, Some(read), None)).unwrap();
            let link = crate::SourceLink { backend: crate::SourceBackend::Device, source: "1".into(), source_name: "Some Scans".into(), manga: id.into(), title: id.into(), cover: None, detail: None };
            if id != "nowhere" { core.link_source(t(), id.into(), link).unwrap(); }
        }
        assert_eq!((next("read"), next("new"), next("old")), (Some("new".into()), Some("old".into()), Some("new".into())));
    }

    #[test]
    fn inactive_series_are_listed() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let day = |ago: i64| Some(format_iso(now() - ago * 86_400));
        let entry = |id: &str, status, chapter: Option<&str>, updated: i64, read: Option<i64>| LibraryEntry {
            item: item(json!({ "id": id, "title": id, "chapter": "9" })),
            tracking: tracked(status, chapter, None).unwrap(),
            updated_at: day(updated), added_at: None, read_at: read.and_then(day),
            previous_tracking: None, is_pending: false, unread_count: None, progress: None, last_read_date: None, volumes: None, other_ids: vec![], tracker_names: vec![],
        };
        use TrackingStatus::*;
        core.store.replace_library("test", &[
            entry("long", Reading, Some("3"), 200, None),
            entry("longer", Reading, Some("3"), 5, Some(300)),
            entry("lately", Reading, Some("3"), 200, Some(10)),
            entry("here", Reading, Some("3"), 200, None),
            entry("hold", OnHold, Some("3"), 200, None),
            entry("new", Reading, None, 200, None),
            entry("finished", Reading, Some("9"), 200, None),
        ]).unwrap();
        let read = crate::ChapterProgress { chapter: "c1".into(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: false, read_at: now() };
        core.record_reading(t(), item(json!({ "id": "here", "title": "here" })), read, 5).unwrap();
        let rail = core.library_rail(t(), LibraryRailKind::Inactive).unwrap();
        assert_eq!(rail.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["long", "longer"]);
    }
}
