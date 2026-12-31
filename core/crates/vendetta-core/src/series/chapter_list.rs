//! Builds the chapter list of a series and finds the chapter to continue with.

use std::collections::{HashMap, HashSet};

use crate::all_sources::BUILT_IN;
use crate::library::history::ChapterProgress;
use crate::library::text_search::*;
use crate::library::organization::{GroupChoice, GroupRule};
use crate::series::chapter_numbers::CHAPTER_NUMBER_LIMIT;
use crate::series::chapters::{Chapter, ReleaseGroup, Upload};
use crate::reader::status_line::median;
use crate::series::chapter_filters::{ChapterListOptions, ChapterProperties, ChapterSort, VolumeHeading, extra_ids, has_volumes, sorted_by_number, volume_headings};
use crate::series::chapter_tiles::tile_labels;
use crate::settings::options::ChapterSwipe;
use crate::store::now;
use crate::t;
use crate::{Result, Tracking, TrackingStatus, Vendetta};

/// What a swipe does to the chapter below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChapterSwipeAction {
    Read,
    Unread,
    Bookmark,
    RemoveBookmark,
    Download,
    RemoveDownload,
}

/// Every swipe undoes what the same swipe did before. `is_downloaded_or_queued` is true if the chapter is downloaded or in the queue, `has_source` if it can
/// be downloaded.
#[uniffi::export]
pub fn chapter_swipe_action(swipe: ChapterSwipe, is_read: bool, is_bookmarked: bool, is_downloaded_or_queued: bool, has_source: bool) -> Option<ChapterSwipeAction> {
    Some(match swipe {
        ChapterSwipe::Off => return None,
        ChapterSwipe::Read => if is_read { ChapterSwipeAction::Unread } else { ChapterSwipeAction::Read },
        ChapterSwipe::Bookmark => if is_bookmarked { ChapterSwipeAction::RemoveBookmark } else { ChapterSwipeAction::Bookmark },
        ChapterSwipe::Download if is_downloaded_or_queued => ChapterSwipeAction::RemoveDownload,
        ChapterSwipe::Download => return has_source.then_some(ChapterSwipeAction::Download),
    })
}

impl Upload {
    /// Whether all groups of this upload are hidden. An upload without groups is never hidden.
    pub(crate) fn is_hidden(&self, rules: &[GroupRule]) -> bool {
        !self.groups.is_empty() && self.groups.iter().all(|group| rules.iter().any(|rule| rule.group == group.name && rule.choice == GroupChoice::Hide))
    }
}

#[uniffi::export]
impl Chapter {
    /// Trackers only store the number of the last chapter read. All chapters up to that number count as read.
    pub fn is_read(&self, tracking: Option<Tracking>) -> bool {
        self.is_read_with(tracking.as_ref())
    }
    /// The progress on the tracker after this chapter was read.
    pub fn progress(&self, tracking: Option<Tracking>) -> Tracking {
        let current = tracking.unwrap_or_default();
        let status = if matches!(current.status, TrackingStatus::Planned | TrackingStatus::OnHold) { TrackingStatus::Reading } else { current.status };
        Tracking { status, chapter: self.number.as_deref().map(|label| range(label).map_or(label.to_owned(), |(_, last)| last.to_string())), volume: self.volume.clone(), ..current }
    }
    /// The groups of this chapter that have a page, without duplicates.
    pub fn groups_with_page(&self) -> Vec<ReleaseGroup> {
        let mut groups: Vec<ReleaseGroup> = vec![];
        for group in self.uploads.iter().flat_map(|u| &u.groups).filter(|g| g.page.is_some()) {
            if !groups.iter().any(|existing| existing.name == group.name) {
                groups.push(group.clone());
            }
        }
        groups
    }
}

impl Chapter {
    /// How many whole numbers are missing between this chapter and a later one.
    pub(crate) fn missing_until(&self, later: &Chapter) -> u32 {
        let whole = |n: f64| (0.0..CHAPTER_NUMBER_LIMIT).contains(&n).then_some(n.floor() as i64);
        let last = parse_number(self.number.as_deref()).and_then(whole);
        let next = later.number.as_deref().and_then(|label| range(label).map(|(first, _)| first).or_else(|| parse_number(Some(label)))).and_then(whole);
        match (last, next) {
            _ if later.follows_ignored_gap => 0,
            (Some(first), Some(second)) if self.volume == later.volume => (second - first - 1).max(0) as u32,
            _ => 0,
        }
    }
    /// What identifies the chapter in the log. Its name could give away the series.
    pub(crate) fn log_number(&self) -> &str {
        self.number.as_deref().unwrap_or("without a number")
    }
    pub(crate) fn is_read_with(&self, tracking: Option<&Tracking>) -> bool {
        let Some((chapter, tracking)) = self.number.as_deref().zip(tracking) else { return false };
        let Some(last_read) = tracking.chapter.as_deref() else { return false };
        // Chapters only have a volume if the numbers restart in every volume. If the progress has no volume, the user is in the first one.
        if let (Some(a), Some(b)) = (parse_number(self.volume.as_deref()), parse_number(tracking.volume.as_deref()).or(Some(1.0)))
            && a != b
        {
            return a < b;
        }
        match (parse_number(Some(chapter)), parse_number(Some(last_read))) {
            (Some(a), Some(b)) => a <= b,
            _ => chapter == last_read,
        }
    }
}

/// A row in the chapter list of a series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterListItem {
    pub id: String,
    pub is_read: bool,
    /// Whether this is the next chapter to read.
    pub is_next: bool,
    pub is_bookmarked: bool,
    /// Whether this device has a reading history of the chapter.
    pub has_history: bool,
    /// Every linked source wants money for it, or opens it later.
    pub is_locked: bool,
    /// What its tile says in a grid: "12", "2-12" where the numbers restart in each volume and no title says which one it is, or "31 Jan" for a date.
    pub tile_label: String,
    /// "Page 3 of 20" for a chapter that is partly read.
    pub progress_text: Option<String>,
    /// The groups that released it, with the user's preferred groups first.
    pub groups: Option<String>,
    /// The title, if the user's settings show it.
    pub subtitle: Option<String>,
    /// How many whole numbers are missing between the row above and this one.
    pub missing_above_count: u32,
    /// How many earlier chapters are unread. These are the last ones in `unread_ids`.
    pub older_unread_count: u32,
    /// The volume that starts with this row.
    pub volume_heading: Option<VolumeHeading>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterListContent {
    /// The rows in display order, without the chapters that the filter leaves out.
    pub items: Vec<ChapterListItem>,
    /// All chapters except those of hidden groups, newest first. The reader moves through these.
    pub readable_ids: Vec<String>,
    /// The chapters in `readable_ids` that are unread and not locked.
    pub unread_ids: Vec<String>,
    pub resume: Option<ResumeChapter>,
    /// The last read chapter before `resume`, offered after a long break to get back into the story.
    pub recap: Option<ResumeChapter>,
    /// How long the unread chapters take. None until enough chapters of the series were read.
    pub time_left: Option<String>,
    /// Jump targets in a long list, in display order. Empty for a short list.
    pub jumps: Vec<ChapterJump>,
    /// Whether the user ignores missing chapters somewhere.
    pub has_ignored_gaps: bool,
    /// Whether the chapters can be grouped by volume.
    pub has_volumes: bool,
    /// Whether the labels of the tiles are too long for small ones.
    pub needs_wide_tiles: bool,
    /// Why there are no rows, for a series that has chapters.
    pub empty_text: String,
}

/// `chapter_seconds` is what the last finished chapters took.
fn time_left(unread_count: usize, chapter_seconds: Vec<f64>) -> Option<String> {
    let minutes = median(chapter_seconds)? * unread_count as f64 / 60.0;
    let time = match minutes {
        0.0 => return None,
        // Nobody reads at the same pace all the time, so more precision would be wrong.
        ..57.5 => t::statistics::minutes_short(((minutes / 5.0).round() * 5.0).max(5.0)),
        _ => t::statistics::hours_short((minutes / 60.0).round()),
    };
    Some(t::chapters::reading_time_left(time))
}

/// The first row of a volume or a range of numbers.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChapterJump {
    /// "51–100" or "Volume 3".
    pub label: String,
    /// The id of the chapter to scroll to.
    pub id: String,
}

/// A list with more chapters than this gets jump targets.
const MIN_CHAPTERS_FOR_JUMPS: usize = 50;
/// With more jump targets than this, choosing one is no faster than scrolling.
const MAX_JUMPS: usize = 14;

/// Creates the jump targets. `chapters` are the visible ones in display order.
fn make_jumps(chapters: &[&Chapter]) -> Vec<ChapterJump> {
    if chapters.len() <= MIN_CHAPTERS_FOR_JUMPS {
        return vec![];
    }
    let highest = chapters.iter().filter_map(|chapter| parse_number(chapter.number.as_deref())).filter(|n| (0.0..CHAPTER_NUMBER_LIMIT).contains(n)).fold(0.0, f64::max).floor() as u32;
    let make_ranges = |step: u32| {
        let mut jumps: Vec<ChapterJump> = vec![];
        for chapter in chapters {
            // Chapters only have a volume if the numbers restart in every volume.
            let label = match (&chapter.volume, parse_number(chapter.number.as_deref()).filter(|n| (0.0..CHAPTER_NUMBER_LIMIT).contains(n))) {
                (Some(volume), _) => t::chapters::volume(volume),
                (None, Some(n)) => {
                    // 50.5 belongs to the range that ends with 50.
                    let first = (n.floor() as u32).saturating_sub(1) / step * step + 1;
                    let last = (first + step - 1).min(highest);
                    if last > first { format!("{first}–{last}") } else { first.to_string() }
                }
                _ => continue,
            };
            // Only the first chapter of a range is a jump target, even if a chapter from another range is in between.
            if !jumps.iter().any(|jump| jump.label == label) {
                jumps.push(ChapterJump { label, id: chapter.id.clone() });
            }
        }
        jumps
    };
    let jumps = [50, 100, 200].into_iter().map(make_ranges).find(|jumps| jumps.len() <= MAX_JUMPS).unwrap_or_else(|| make_ranges(500));
    if jumps.len() > 1 { jumps } else { vec![] }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ResumeChapter {
    pub id: String,
    /// The label of the button.
    pub label: String,
}

pub(crate) fn group_names(chapter: &Chapter, rules: &[GroupRule]) -> Option<String> {
    let mut names: Vec<&str> = vec![];
    for group in chapter.uploads.iter().filter(|upload| !upload.is_hidden(rules)).flat_map(|upload| &upload.groups) {
        if !names.contains(&group.name.as_str()) {
            names.push(&group.name);
        }
    }
    // The upload of the group that the user prefers most is the one that opens, so its group comes first.
    names.sort_by_key(|name| rules.iter().position(|rule| rule.group == *name && rule.choice == GroupChoice::Prefer).unwrap_or(usize::MAX));
    let remaining = if names.len() > 2 { format!(" +{}", names.len() - 2) } else { String::new() };
    (!names.is_empty()).then(|| names[..names.len().min(2)].join(", ") + &remaining)
}

/// The last opened chapter, without those that the user already read according to the tracker and only looked into again. `history` is
/// newest first.
pub(crate) fn last_opened(history: &[ChapterProgress], is_read: impl Fn(&ChapterProgress) -> bool) -> Option<&ChapterProgress> {
    history.iter().find(|progress| progress.is_finished || !is_read(progress))
}

/// The source of a chapter, if it isn't the usual one.
fn source_label(chapter: &Chapter) -> Option<String> {
    if chapter.is_unavailable {
        return Some(t::chapters::ONLY_HERE.into());
    }
    let first = chapter.uploads.first()?;
    let source = first.source.clone().filter(|_| chapter.uploads.iter().all(|u| u.source.is_some()))?;
    // Some sources use their own name as the group.
    let group = first.groups.first().filter(|group| group.name != source);
    Some(group.map_or(source.clone(), |group| format!("{source} · {}", group.name)))
}

#[uniffi::export]
impl Vendetta {
    /// Builds the list. `chapters` are the chapters of the tracker, newest first.
    pub fn chapter_list(&self, tracker: String, series: String, chapters: Vec<Chapter>, options: ChapterListOptions) -> Result<ChapterListContent> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let app_options = self.app_options()?;
        // In the built-in library, an entry can be linked to the series of a tracker.
        let tracking = if tracker == BUILT_IN {
            self.merged_library()?.into_iter().find(|e| e.item.id == series || e.other_ids.contains(&series)).map(|e| e.tracking)
        } else {
            self.tracking_of(&tracker, &series)?
        };
        let (history, unread) = self.store.chapter_marks(&tracker, &series)?;
        let bookmarks: HashSet<_> = self.bookmarks(tracker.clone(), Some(series.clone()))?.into_iter().map(|b| b.chapter).collect();
        let downloaded: HashSet<_> = if options.depends_on_downloads() { self.downloaded_chapters(&tracker, &series)?.into_iter().map(|c| c.id).collect() } else { HashSet::new() };
        let extras = extra_ids(&chapters);
        let chapter_seconds = self.store.chapter_times(&tracker, &series)?;
        let first_chapter = self.store.series_options(&tracker, &series)?.first_chapter;
        let rules = self.group_rules(tracker, Some(series))?;
        let history_by_chapter: HashMap<_, _> = history.iter().map(|r| (r.chapter.as_str(), r)).collect();

        // Chapters before the user's first chapter don't count as unread.
        let is_skipped = |c: &Chapter| parse_number(c.number.as_deref()).is_some_and(|n| n < f64::from(first_chapter));
        let is_read = |c: &Chapter| !unread.contains(&c.id) && (is_skipped(c) || c.is_read_with(tracking.as_ref())) || history_by_chapter.get(c.id.as_str()).is_some_and(|r| r.is_finished);
        // What can't be read yet doesn't count either.
        let is_unread = |c: &Chapter| !c.is_locked && !is_read(c);
        // Reading also continues without the extras if the list hides them.
        let is_hidden = |c: &Chapter| !c.is_unavailable && c.uploads.iter().all(|u| u.is_hidden(&rules)) || options.hides_extras() && extras.contains(c.id.as_str());
        let readable: Vec<&Chapter> = chapters.iter().filter(|c| !is_hidden(c)).collect();
        let next = readable.iter().rfind(|c| c.number.is_some() && is_unread(c)).filter(|_| tracking.is_some() || !history.is_empty()).copied();

        let find = |id: &String| readable.iter().find(|c| &c.id == id).copied();
        let last_opened = match next {
            Some(_) => last_opened(&history, |r| find(&r.chapter).is_some_and(is_read)),
            None => history.first(),
        };
        let partly_read = last_opened.filter(|r| !r.is_finished && r.page_count > 0).and_then(|r| Some((find(&r.chapter)?, r.page + 1)));
        let nothing_read = history.is_empty() && !readable.iter().any(|c| is_read(c) && !is_skipped(c));
        let resume = match (partly_read, next) {
            (Some((c, page)), _) => Some((c, t::library::continue_page(&c.name, page))),
            // The series is in the library, but nothing was read yet.
            (None, Some(c)) if nothing_read => Some((c, t::library::START_READING.get().to_owned())),
            (None, Some(c)) => Some((c, t::library::continue_chapter(&c.name))),
            (None, None) if nothing_read => readable.last().map(|c| (*c, t::library::START_READING.get().to_owned())),
            _ => None,
        };
        let min_break_seconds = i64::from(app_options.recap_after_days) * 24 * 3600;
        let had_long_break = min_break_seconds > 0 && history.first().is_some_and(|r| now() - r.read_at >= min_break_seconds);
        let recap = resume.as_ref().filter(|_| had_long_break).and_then(|(next, _)| {
            readable.iter().skip_while(|c| c.id != next.id).skip(1).find(|c| c.number.is_some() && is_read(c)).copied()
        });

        let unread_ids: Vec<_> = readable.iter().filter(|c| is_unread(c)).map(|c| c.id.clone()).collect();
        let older_unread_counts = readable.iter().scan(unread_ids.len() as u32, |remaining, c| {
            *remaining -= u32::from(is_unread(c));
            Some(*remaining)
        });

        let mut items: Vec<ChapterListItem> = readable.iter().zip(older_unread_counts).filter(|(c, _)| {
            let properties = ChapterProperties { is_unread: is_unread(c), is_downloaded: downloaded.contains(&c.id), is_bookmarked: bookmarks.contains(&c.id), is_extra: extras.contains(c.id.as_str()) };
            properties.match_filter(&options)
        }).map(|(c, older_unread_count)| {
            let progress = history_by_chapter.get(c.id.as_str());
            ChapterListItem {
                id: c.id.clone(),
                is_read: is_read(c),
                is_next: next.is_some_and(|n| n.id == c.id),
                is_bookmarked: bookmarks.contains(&c.id),
                is_locked: c.is_locked,
                tile_label: String::new(),
                has_history: progress.is_some(),
                progress_text: progress.filter(|r| !r.is_finished && r.page_count > 0).map(|r| t::library::page_of(r.page + 1, r.page_count)),
                groups: source_label(c).or_else(|| group_names(c, &rules).filter(|_| app_options.shows_groups)),
                subtitle: c.subtitle.clone().filter(|_| app_options.chapter_titles.shows_title(is_read(c))),
                missing_above_count: 0,
                older_unread_count,
                volume_heading: None,
            }
        }).collect();
        let mut listed: Vec<&Chapter> = chapters.iter().collect();
        if options.chapter_sort == ChapterSort::Number {
            listed = sorted_by_number(&listed);
            let places: HashMap<_, _> = listed.iter().enumerate().map(|(place, c)| (c.id.as_str(), place)).collect();
            items.sort_by_key(|item| places.get(item.id.as_str()).copied());
        }
        // The numbers in a grid show the gaps themselves.
        if app_options.shows_missing_chapters && options.is_complete() && !options.is_grid() {
            // Chapters of hidden groups are part of the tracker's list, so they don't count as missing.
            let (mut position, mut missing_count) = (0, 0);
            for (index, chapter) in listed.iter().enumerate() {
                if index > 0 {
                    missing_count += chapter.missing_until(listed[index - 1]);
                }
                if is_hidden(chapter) {
                    continue;
                }
                if position > 0 {
                    // The gap is stored in the row that is below it on the screen.
                    items[if options.is_oldest_first { position - 1 } else { position }].missing_above_count = missing_count;
                }
                (position, missing_count) = (position + 1, 0);
            }
        }
        let by_id: HashMap<_, _> = readable.iter().map(|c| (c.id.as_str(), *c)).collect();
        if options.is_sorted_by_date() {
            // Chapters without a date come last.
            items.sort_by_key(|item| std::cmp::Reverse(by_id.get(item.id.as_str()).and_then(|c| c.released_at.as_deref())));
        }
        if options.is_oldest_first {
            items.reverse();
        }
        let visible: Vec<_> = items.iter().filter_map(|c| by_id.get(c.id.as_str()).copied()).collect();
        let has_volumes = has_volumes(&visible);
        // A tile has no room for the volume.
        let needs_volumes = options.is_grid() && visible.iter().any(|c| c.number.is_some() && c.volume.is_some());
        let headings = if (options.groups_by_volume && has_volumes || needs_volumes) && !options.is_sorted_by_date() { volume_headings(&visible) } else { vec![] };
        let mut needs_wide_tiles = false;
        if options.is_grid() {
            let (labels, is_wide) = tile_labels(&visible, headings.is_empty());
            items.iter_mut().zip(labels).for_each(|(item, label)| item.tile_label = label);
            needs_wide_tiles = is_wide;
        }
        let jumps = if options.is_sorted_by_date() {
            vec![]
        } else if headings.is_empty() || visible.len() <= MIN_CHAPTERS_FOR_JUMPS {
            make_jumps(&visible)
        } else {
            headings.iter().map(|(position, heading)| ChapterJump { label: heading.title.clone(), id: visible[*position].id.clone() }).collect()
        };
        for (position, heading) in headings {
            items[position].volume_heading = Some(heading);
        }
        Ok(ChapterListContent {
            jumps,
            has_ignored_gaps: chapters.iter().any(|c| c.follows_ignored_gap),
            has_volumes,
            needs_wide_tiles,
            empty_text: options.empty_text(),
            items,
            time_left: time_left(unread_ids.len(), chapter_seconds),
            unread_ids,
            readable_ids: readable.into_iter().map(|c| c.id.clone()).collect(),
            resume: resume.map(|(c, label)| ResumeChapter { id: c.id.clone(), label }),
            recap: recap.map(|c| ResumeChapter { id: c.id.clone(), label: t::library::a_chapter_earlier(&c.name) }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::chapter_filters::ChapterLayout;
    use crate::model::{FilterValue, SeriesItem};
    use crate::series::chapters::group_uploads;
    use crate::tests::Fixture;
    use serde_json::json;

    fn item(value: serde_json::Value) -> SeriesItem {
        serde_json::from_value(value).unwrap()
    }
    fn oldest_first() -> ChapterListOptions {
        ChapterListOptions { is_oldest_first: true, ..Default::default() }
    }
    fn only_unread() -> ChapterListOptions {
        let chapter_filter = Some(FilterValue::MultiSelect { include: vec!["unread".into()], exclude: vec![] });
        ChapterListOptions { chapter_filter, ..Default::default() }
    }
    fn tracked(status: TrackingStatus, chapter: Option<&str>, score: Option<f64>) -> Option<Tracking> {
        Some(Tracking { status, chapter: chapter.map(str::to_owned), score, ..Default::default() })
    }

    #[test]
    fn the_time_left_needs_three_chapters() {
        assert_eq!((time_left(9, vec![300.0, 300.0]), time_left(0, vec![300.0; 3])), (None, None));
        let text = |unread, seconds| time_left(unread, vec![seconds, 9999.0, seconds]).unwrap();
        assert_eq!([text(1, 60.0), text(4, 330.0), text(11, 312.0), text(12, 310.0), text(200, 300.0)].join(" "),
            "About 5 min left to read About 20 min left to read About 55 min left to read About 1 h left to read About 17 h left to read");
    }

    #[test]
    fn the_list_shows_progress_groups_and_gaps() {
        let (fixture, tracker, series) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let upload = |n: &str, groups: &[&str]| json!({ "id": n, "number": n, "groups": groups });
        let list = json!({ "uploads": [upload("9", &["X", "Y", "Z"]), upload("6", &["X"]), upload("5", &["Bad"]), upload("4", &["X"]), upload("3.5", &[]), upload("3", &["X"])] });
        let chapters = group_uploads(serde_json::from_value(list).unwrap());
        let view = |filter| core.chapter_list(tracker(), series(), chapters.clone(), filter).unwrap();
        let ids = |view: &ChapterListContent| view.items.iter().map(|c| c.id.clone()).collect::<Vec<_>>();
        let gaps = |view: &ChapterListContent| view.items.iter().filter(|c| c.missing_above_count > 0).map(|c| (c.id.clone(), c.missing_above_count)).collect::<Vec<_>>();

        let unread_view = view(ChapterListOptions::default());
        assert!(unread_view.items.iter().all(|c| !c.is_next && !c.is_read));
        assert_eq!(unread_view.resume, Some(ResumeChapter { id: "c3".into(), label: "Start Reading".into() }));
        assert_eq!((unread_view.items[0].groups.as_deref(), gaps(&unread_view)), (Some("X, Y +1"), vec![("c6".to_owned(), 2)]));

        core.set_group_rule(tracker(), Some(series()), "Bad".into(), Some(GroupChoice::Hide)).unwrap();
        core.set_group_rule(tracker(), None, "Z".into(), Some(GroupChoice::Prefer)).unwrap();
        core.set_tracking(tracker(), item(json!({ "id": "a", "title": "A" })), tracked(TrackingStatus::Reading, Some("3.5"), None)).unwrap();
        let partly_read_view = view(ChapterListOptions::default());
        assert_eq!(ids(&partly_read_view), ["c9", "c6", "c4", "c3.5", "c3"]);
        assert_eq!((partly_read_view.items[0].groups.as_deref(), gaps(&partly_read_view)), (Some("Z, X +1"), vec![("c6".to_owned(), 2)]), "chapters of hidden groups aren't missing");
        assert!(partly_read_view.items[2].is_next && partly_read_view.items[3].is_read);
        assert_eq!(partly_read_view.resume.unwrap().label, "Continue: Chapter 4");
        assert_eq!(ids(&view(only_unread())), ["c9", "c6", "c4"]);

        let progress = ChapterProgress { chapter: "c6".into(), name: String::new(), page: 4, page_offset: 0.0, page_count: 9, is_finished: false, read_at: 0 };
        core.record_reading(tracker(), item(json!({ "id": "a", "title": "A" })), progress, 1).unwrap();
        let oldest_first_view = view(oldest_first());
        assert_eq!((ids(&oldest_first_view)[0].as_str(), gaps(&oldest_first_view)), ("c3", vec![("c9".to_owned(), 2)]));
        assert_eq!(oldest_first_view.items[3].progress_text.as_deref(), Some("Page 5 of 9"));
        assert_eq!(oldest_first_view.resume.unwrap().label, "Continue: Chapter 6, page 5");
        assert_eq!(chapters[0].progress(tracked(TrackingStatus::OnHold, Some("2"), Some(5.0))), tracked(TrackingStatus::Reading, Some("9"), Some(5.0)).unwrap());

        let old_chapter = ChapterProgress { chapter: "c3".into(), name: String::new(), page: 1, page_offset: 0.0, page_count: 9, is_finished: false, read_at: 0 };
        core.record_reading(tracker(), item(json!({ "id": "a", "title": "A" })), old_chapter, 1).unwrap();
        assert_eq!(view(ChapterListOptions::default()).resume.unwrap().label, "Continue: Chapter 6, page 5", "looking into an old chapter doesn't change where reading continues");

        let is_read = |id: &str| view(ChapterListOptions::default()).items.into_iter().find(|c| c.id == id).unwrap().is_read;
        let record_chapter_3 = |finished| {
            let progress = ChapterProgress { chapter: "c3".into(), name: String::new(), page: 1, page_offset: 0.0, page_count: 9, is_finished: finished, read_at: 0 };
            core.record_reading(tracker(), item(json!({ "id": "a", "title": "A" })), progress, 1).unwrap();
        };
        record_chapter_3(true);
        core.mark_chapters_unread(tracker(), series(), vec!["c3".into()]).unwrap();
        assert!(!is_read("c3") && is_read("c3.5"), "marking a chapter as unread overrides the progress and the history");
        assert!(core.series_history(tracker(), series()).unwrap().iter().all(|r| r.chapter != "c3"));
        record_chapter_3(false);
        assert!(!is_read("c3"), "opening a chapter doesn't mark it as read");
        let list = view(ChapterListOptions::default());
        let older_unread_ids = |id: &str| {
            let row = list.items.iter().find(|c| c.id == id).unwrap();
            list.unread_ids[list.unread_ids.len() - row.older_unread_count as usize..].join(" ")
        };
        assert_eq!(["c9", "c6", "c4", "c3.5", "c3"].map(older_unread_ids), ["c6 c4 c3", "c4 c3", "c3", "c3", ""]);
        record_chapter_3(true);
        assert!(is_read("c3"));
        core.mark_chapters_unread(tracker(), series(), vec!["c3".into()]).unwrap();
        let chapter_6 = chapters.iter().find(|c| c.id == "c6").unwrap().clone();
        core.mark_read_up_to(tracker(), item(json!({ "id": "a", "title": "A" })), chapter_6).unwrap();
        assert!(is_read("c3") && is_read("c6") && !is_read("c9"));
    }

    #[test]
    fn a_grid_only_needs_the_numbers() {
        let core = Fixture::new().open();
        let uploads = |list: serde_json::Value| group_uploads(serde_json::from_value(list).unwrap());
        let labels = |chapters: &[Chapter], chapter_sort| {
            let options = ChapterListOptions { layout: ChapterLayout::Grid, chapter_sort, ..Default::default() };
            let items = core.chapter_list("test".into(), "a".into(), chapters.to_vec(), options).unwrap().items;
            assert!(items.iter().all(|item| item.missing_above_count == 0));
            items.into_iter().map(|item| format!("{}{}", item.volume_heading.map(|v| format!("{}: ", v.title)).unwrap_or_default(), item.tile_label)).collect::<Vec<_>>().join(", ")
        };
        let plain = uploads(json!({ "uploads": [{ "id": "9", "number": "9", "volume": "2" }, { "id": "5.5", "number": "5.5", "volume": "1" }, { "id": "x", "title": "Afterword" }] }));
        assert_eq!(labels(&plain, ChapterSort::Source), "9, 5.5, Afterword");
        let restarting = uploads(json!({ "volumesRestart": true, "uploads": ([("2", "1"), ("1", "2"), ("1", "1")].map(|(v, n)| json!({ "id": format!("{v}-{n}"), "volume": v, "number": n }))) }));
        assert_eq!(labels(&restarting, ChapterSort::Source), "Volume 2: 1, Volume 1: 2, 1");
        assert_eq!(labels(&restarting, ChapterSort::Date), "2-1, 1-2, 1-1");
    }

    #[test]
    fn reading_goes_past_locked_chapters() {
        let core = Fixture::new().open();
        let mut chapters = group_uploads(serde_json::from_value(json!({ "uploads": (["5", "4", "3", "2"].map(|n| json!({ "id": n, "number": n }))) })).unwrap());
        chapters[0].is_locked = true;
        chapters[2].is_locked = true;
        core.set_tracking("test".into(), item(json!({ "id": "a", "title": "A" })), tracked(TrackingStatus::Reading, Some("2"), None)).unwrap();
        let content = || core.chapter_list("test".into(), "a".into(), chapters.clone(), ChapterListOptions::default()).unwrap();
        assert_eq!((content().resume.unwrap().id, content().unread_ids.len()), ("c4".to_owned(), 1), "locked ones don't count");
        let only = core.chapter_list("test".into(), "a".into(), chapters.clone(), only_unread()).unwrap().items;
        assert_eq!(only.iter().map(|c| (c.id.as_str(), c.older_unread_count)).collect::<Vec<_>>(), [("c4", 0)]);
        core.set_tracking("test".into(), item(json!({ "id": "a", "title": "A" })), tracked(TrackingStatus::Reading, Some("4"), None)).unwrap();
        assert_eq!(content().resume, None, "the newest one can't be read yet");
    }

    #[test]
    fn long_lists_have_jump_targets() {
        let (fixture, tracker, series) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let list = |numbers: &mut dyn Iterator<Item = String>| {
            let mut uploads: Vec<_> = numbers.map(|n| json!({ "id": n, "number": n })).collect();
            uploads.reverse();
            group_uploads(serde_json::from_value(json!({ "uploads": uploads })).unwrap())
        };
        let jumps_of = |chapters: &[Chapter], options: ChapterListOptions| core.chapter_list(tracker(), series(), chapters.to_vec(), options).unwrap().jumps.into_iter().map(|jump| (jump.label, jump.id)).collect::<Vec<_>>();
        assert_eq!(jumps_of(&list(&mut (1..=50).map(|n| n.to_string())), oldest_first()), []);
        let extra_chapter = list(&mut (0..=101).map(|n| if n == 51 { "50.5".to_owned() } else { n.to_string() }));
        let jump = |label: &str, id: &str| (label.to_owned(), id.to_owned());
        assert_eq!(jumps_of(&extra_chapter, ChapterListOptions::default()), [jump("101", "c101"), jump("51–100", "c100"), jump("1–50", "c50.5")]);
        assert_eq!(jumps_of(&extra_chapter, oldest_first()), [jump("1–50", "c0"), jump("51–100", "c52"), jump("101", "c101")]);
        assert_eq!(jumps_of(&list(&mut (1..=1200).map(|n| n.to_string())), oldest_first())[1], jump("101–200", "c101"), "the ranges get wider if there would be too many");

        let volumes: Vec<_> = (1..=3).rev().flat_map(|v| (1..=20).rev().map(move |n| json!({ "id": format!("{v}-{n}"), "volume": v.to_string(), "number": n.to_string() }))).collect();
        let volumes = group_uploads(serde_json::from_value(json!({ "volumesRestart": true, "uploads": volumes })).unwrap());
        assert_eq!(jumps_of(&volumes, oldest_first()).into_iter().map(|jump| jump.0).collect::<Vec<_>>(), ["Volume 1", "Volume 2", "Volume 3"]);
    }

    #[test]
    fn the_last_chapter_is_offered_after_a_long_break() {
        let (fixture, tracker, series) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let uploads: Vec<_> = (1..=4).rev().map(|n| json!({ "id": n.to_string(), "number": n.to_string() })).collect();
        let chapters = group_uploads(serde_json::from_value(json!({ "uploads": uploads })).unwrap());
        let days_ago = |n: i64| now() - n * 24 * 3600;
        let record_chapter = |chapter: &str, finished, read_at| {
            let progress = ChapterProgress { chapter: chapter.into(), name: String::new(), page: 1, page_offset: 0.0, page_count: 9, is_finished: finished, read_at };
            core.store.record_reading("test", &item(json!({ "id": "a", "title": "A" })), &progress, 0).unwrap();
        };
        let recap = || core.chapter_list(tracker(), series(), chapters.clone(), ChapterListOptions::default()).unwrap().recap.map(|c| c.id);
        record_chapter("c1", true, days_ago(71));
        record_chapter("c2", true, days_ago(70));
        assert_eq!(recap().as_deref(), Some("c2"));
        // A partly read chapter is resumed itself.
        record_chapter("c3", false, days_ago(61));
        assert_eq!(recap().as_deref(), Some("c2"));
        core.set_app_options(crate::AppOptions { recap_after_days: 0, ..core.app_options().unwrap() }).unwrap();
        assert_eq!(recap(), None);
        core.set_app_options(crate::AppOptions { recap_after_days: 60, ..core.app_options().unwrap() }).unwrap();
        record_chapter("c3", false, days_ago(59));
        assert_eq!(recap(), None);
    }

    #[test]
    fn a_second_swipe_undoes_the_first() {
        let actions = |swipe| [false, true].map(|is_done| chapter_swipe_action(swipe, is_done, is_done, is_done, true));
        assert_eq!(actions(ChapterSwipe::Off), [None, None]);
        assert_eq!(actions(ChapterSwipe::Read), [Some(ChapterSwipeAction::Read), Some(ChapterSwipeAction::Unread)]);
        assert_eq!(actions(ChapterSwipe::Bookmark), [Some(ChapterSwipeAction::Bookmark), Some(ChapterSwipeAction::RemoveBookmark)]);
        assert_eq!(actions(ChapterSwipe::Download), [Some(ChapterSwipeAction::Download), Some(ChapterSwipeAction::RemoveDownload)]);
        assert_eq!(chapter_swipe_action(ChapterSwipe::Download, false, false, false, false), None, "there is no source to download it from");
    }

    #[test]
    fn preferred_groups_come_first_in_the_users_order() {
        let (fixture, tracker, series) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let upload = |n: &str, groups: &[&str]| json!({ "id": n, "number": n, "groups": groups });
        let chapters = group_uploads(serde_json::from_value(json!({ "uploads": [upload("2", &["C", "B"]), upload("1", &["C", "B", "A"])] })).unwrap());
        let group_texts = || core.chapter_list(tracker(), series(), chapters.clone(), ChapterListOptions::default()).unwrap().items.into_iter().map(|c| c.groups.unwrap()).collect::<Vec<_>>();
        for group in ["A", "B"] {
            core.set_group_rule(tracker(), None, group.into(), Some(GroupChoice::Prefer)).unwrap();
        }
        assert_eq!(group_texts(), ["B, C", "A, B +1"], "in the order in which they were preferred");
        core.reorder_preferred_groups(vec!["B".into(), "A".into()]).unwrap();
        assert_eq!(group_texts(), ["B, C", "B, A +1"]);
        core.set_group_rule(tracker(), Some(series()), "C".into(), Some(GroupChoice::Prefer)).unwrap();
        assert_eq!(group_texts(), ["C, B", "C, B +1"], "the rules of the series come before the general ones");
    }

    #[test]
    fn a_finished_series_without_history_offers_nothing_to_resume() {
        let (fixture, tracker, series) = (Fixture::new(), || "test".to_owned(), || "a".to_owned());
        let core = fixture.open();
        let upload = |n: &str| json!({ "id": n, "number": n });
        let list = json!({ "uploads": [upload("3"), upload("2"), upload("1")] });
        let chapters = group_uploads(serde_json::from_value(list).unwrap());
        // The user has finished the series on the tracker, but this device has no history.
        core.set_tracking(tracker(), item(json!({ "id": "a", "title": "A" })), tracked(TrackingStatus::Completed, Some("3"), None)).unwrap();
        let view = core.chapter_list(tracker(), series(), chapters, ChapterListOptions::default()).unwrap();
        assert!(view.items.iter().all(|c| c.is_read));
        assert_eq!(view.resume, None, "a finished series must not offer to start at chapter 1");
    }

    #[test]
    fn progress_without_a_volume_belongs_to_the_first_volume() {
        let list = json!({ "volumesRestart": true, "uploads": [
            { "id": "v2c2", "volume": "2", "number": "2" },
            { "id": "v2c1", "volume": "2", "number": "1" },
            { "id": "v1c2", "volume": "1", "number": "2" },
            { "id": "v1c1", "volume": "1", "number": "1" },
        ] });
        let chapters = group_uploads(serde_json::from_value(list).unwrap());
        // The tracker or an imported backup stored chapter 1 without a volume.
        let tracking = tracked(TrackingStatus::Reading, Some("1"), None);
        assert!(chapters[3].is_read(tracking.clone())); // Vol. 1 Ch. 1
        assert!(!chapters[1].is_read(tracking), "Vol. 2 Ch. 1 must not be marked read when only chapter 1 without volume is tracked");
    }
}
