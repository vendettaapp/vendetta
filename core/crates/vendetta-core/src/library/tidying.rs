//! What could be cleaned up in the library: series that are in it twice, and series whose status is probably out of date.

use std::collections::{HashMap, HashSet};

use crate::all_sources::BUILT_IN;
use crate::backup::import::merge_tracking;
use crate::backup::local_backups::WayBack;
use crate::dates::format_iso;
use crate::error::CoreError;
use crate::library::text_search::parse_number;
use crate::library::undo::TrackingChange;
use crate::model::{Publication, SeriesItem};
use crate::sources::chapter_matching::comparison_key;
use crate::store::{JoinPlan, JoinedEntry, now};
use crate::t;
use crate::texts::Text;
use crate::trackers::linked_trackers::TrackerSeries;
use crate::{LibraryEntry, Result, Tracking, TrackingStatus, Vendetta};

const YEAR: i64 = 365 * 86_400;

/// Pairs of series that the user said are different, by their ids in the library.
pub(crate) fn distinct_key(tracker: &str) -> String {
    format!("distinct:{tracker}")
}

/// Two entries that are probably the same series. The subtitle of each says where it is saved and how far the user has read.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LikelyDuplicate {
    /// The one that the user has read further.
    pub first: SeriesItem,
    pub second: SeriesItem,
}

/// Series for which the same change is suggested.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TidyingGroup {
    pub title: String,
    pub text: String,
    /// What the change does, such as "Mark as Completed".
    pub button: String,
    pub button_for_all: String,
    /// The changes for `change_tracking`, one for each series.
    pub changes: Vec<TrackingChange>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TidyingSuggestions {
    pub duplicates: Vec<LikelyDuplicate>,
    /// Without empty groups.
    pub groups: Vec<TidyingGroup>,
}

#[uniffi::export]
impl Vendetta {
    /// Leaves out series in hidden and locked categories. Only the built-in library can have duplicates, because it includes all trackers.
    pub fn tidying_suggestions(&self, tracker: String) -> Result<TidyingSuggestions> {
        let entries = self.unrestricted_library(&tracker)?;
        let duplicates = if tracker == BUILT_IN { self.likely_duplicates(&entries)? } else { vec![] };
        let statuses = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking).map(|t| t.statuses).unwrap_or_default();
        let read = self.last_read_times(&tracker)?;
        let is_unread_for_long = |e: &LibraryEntry| {
            let here = std::iter::once(&e.item.id).chain(&e.other_ids).filter_map(|id| read.get(id)).max().map(|at| format_iso(*at));
            here.max(e.read_at.clone()).or_else(|| e.updated_at.clone()).is_some_and(|date| date < format_iso(now() - YEAR))
        };
        let group = |status: TrackingStatus, [title, text, button, button_for_all]: [Text; 4], fits: &dyn Fn(&LibraryEntry) -> bool| {
            let change = |e: &LibraryEntry| TrackingChange {
                item: SeriesItem { subtitle: Some(e.tracking.summary()), ..e.item.clone() },
                tracking: Some(e.tracking.with_status(status, e.item.clone())),
            };
            let changes = if statuses.contains(&status) { entries.iter().filter(|e| fits(e)).map(change).collect() } else { vec![] };
            let [title, text, button, button_for_all] = [title, text, button, button_for_all].map(|text| text.get().to_owned());
            TidyingGroup { title, text, button, button_for_all, changes }
        };
        let is_read_to_the_end = |e: &LibraryEntry| e.tracking.status.is_active() && e.item.status == Some(Publication::Completed) && e.unread_count == Some(0);
        let mut groups = vec![
            group(TrackingStatus::Completed, [t::tidying::READ_TO_THE_END, t::tidying::READ_TO_THE_END_TEXT, t::follow::COMPLETE, t::tidying::COMPLETE_ALL], &is_read_to_the_end),
            group(TrackingStatus::OnHold, [t::tidying::UNREAD_FOR_A_YEAR, t::tidying::UNREAD_FOR_A_YEAR_TEXT, t::tidying::PUT_ON_HOLD, t::tidying::PUT_ALL_ON_HOLD], &|e| {
                e.tracking.status == TrackingStatus::Reading && e.unread_count != Some(0) && is_unread_for_long(e)
            }),
        ];
        groups.retain(|g| !g.changes.is_empty());
        Ok(TidyingSuggestions { duplicates, groups })
    }

    /// Makes one series of two in the built-in library, on all trackers that have them. The progress of the more advanced one counts, and
    /// history, categories and sources of both are kept. Fails if a tracker has both as different series. This can't be undone, so
    /// `creates_backup` creates a backup first. The page asks for one per visit.
    pub fn join_duplicates(&self, first: String, second: String, creates_backup: bool) -> Result<()> {
        let mut ids = vec![];
        {
            let library = self.library(BUILT_IN.to_owned())?;
            for id in [&first, &second] {
                let entry = library.iter().find(|e| e.item.id == *id).ok_or_else(|| CoreError::internal("not in the library"))?;
                ids.extend(self.resolved_ids(entry));
            }
        }
        let mut plan = self.join_plan(&ids)?;
        if creates_backup {
            self.create_way_back(WayBack::Joining)?;
        }
        // Another thread can sync or save progress meanwhile.
        for _ in 0..5 {
            if let Some(moved) = self.store.join_series(&plan)? {
                self.move_download_folders(moved);
                return Ok(());
            }
            plan = self.join_plan(&ids)?;
        }
        Err(CoreError::internal("the series kept changing"))
    }

    /// Doesn't suggest to join these two again.
    pub fn dismiss_duplicate(&self, first: String, second: String) -> Result<()> {
        let mut all: Vec<[String; 2]> = self.load_json(&distinct_key(BUILT_IN))?;
        all.push([first, second]);
        self.store_json(&distinct_key(BUILT_IN), &all)
    }
}

impl Vendetta {
    /// The trackers of a merged entry with their ids, the one with the most progress first.
    fn resolved_ids(&self, entry: &LibraryEntry) -> Vec<(String, String)> {
        std::iter::once(&entry.item.id).chain(&entry.other_ids).map(|id| self.resolve_series(BUILT_IN.to_owned(), id.clone())).collect()
    }
    /// Plans to make one series of these and all series that are linked to them.
    fn join_plan(&self, ids: &[(String, String)]) -> Result<JoinPlan> {
        let mut members: Vec<TrackerSeries> = vec![];
        for (tracker, id) in ids {
            let item = self.store.entry(tracker, id)?.map(|e| e.item).unwrap_or_else(|| SeriesItem { id: id.clone(), ..Default::default() });
            for member in std::iter::once(TrackerSeries { tracker: tracker.clone(), item }).chain(self.store.linked_series(tracker, id)?) {
                if !members.iter().any(|m| m.tracker == member.tracker && m.item.id == member.item.id) {
                    members.push(member);
                }
            }
        }
        if let Some(tracker) = tracker_with_two_series(members.iter().map(|m| (&m.tracker, &m.item.id))) {
            return Err(CoreError::plugin(t::tidying::two_on_tracker(self.site_name(tracker))));
        }
        let mut entries = vec![];
        for TrackerSeries { tracker, item } in &members {
            entries.extend(self.store.entry(tracker, &item.id)?.map(|e| (tracker.clone(), e)));
        }
        // The first series on this device stays, so it should be one that is in the library.
        members.sort_by_key(|m| m.tracker == BUILT_IN && !entries.iter().any(|(tracker, e)| *tracker == m.tracker && e.item.id == m.item.id));
        let mut links = vec![];
        for TrackerSeries { item, .. } in members.iter().filter(|m| m.tracker == BUILT_IN) {
            if self.store.source_links(BUILT_IN, &item.id)?.is_empty() {
                links.push((item.id.clone(), self.original_link(&item.id)?));
            }
        }
        let updated = entries.iter().map(|(tracker, e)| self.joined_tracking(tracker, e, &entries)).collect::<Result<Vec<_>>>()?;
        let entries = entries.into_iter().zip(updated).map(|((tracker, e), updated)| JoinedEntry { tracker, item: e.item, previous: e.tracking, updated }).collect();
        Ok(JoinPlan { members, entries, links })
    }
    /// The tracking of `entry` with the highest progress of all `entries` of the same series, with the chapter numbers of its tracker.
    fn joined_tracking(&self, tracker: &str, entry: &LibraryEntry, entries: &[(String, LibraryEntry)]) -> Result<Tracking> {
        // Nothing can be sent there now.
        if tracker != BUILT_IN && self.store.account(tracker)?.is_none() {
            return Ok(entry.tracking.clone());
        }
        let mut joined = entry.tracking.clone();
        for (other, e) in entries.iter().filter(|(other, e)| !(other == tracker && e.item.id == entry.item.id)) {
            let mut tracking = e.tracking.clone();
            if other != tracker {
                // Notes and lists belong to one tracker.
                tracking = self.convert_tracking(tracker, Tracking { note: None, lists: vec![], ..self.with_score_on_ten(other, tracking)? })?;
            }
            // A tracker whose entry starts with a later season has no progress yet.
            let without_progress = Tracking { chapter: None, volume: None, ..tracking.clone() };
            let tracking = self.with_offset((other, &e.item.id), (tracker, &entry.item.id), tracking)?.unwrap_or(without_progress);
            let progress = [tracking.chapter.clone(), tracking.volume.clone()];
            joined = merge_tracking(Some(&joined), tracking);
            if other == tracker {
                // Only one of the two entries stays, so the higher chapter and the higher volume are kept even if they are from different ones.
                let [chapter, volume] = progress;
                joined.chapter = higher(joined.chapter, chapter);
                joined.volume = higher(joined.volume, volume);
            }
        }
        Ok(joined)
    }
    fn likely_duplicates(&self, entries: &[LibraryEntry]) -> Result<Vec<LikelyDuplicate>> {
        let distinct: Vec<[String; 2]> = self.load_json(&distinct_key(BUILT_IN))?;
        let ids = |e: &LibraryEntry| std::iter::once(e.item.id.clone()).chain(e.other_ids.clone()).collect::<Vec<_>>();
        let mut linked: HashMap<i64, Vec<TrackerSeries>> = HashMap::new();
        for (number, member) in self.store.all_linked_series()? {
            linked.entry(number).or_default().push(member);
        }
        let series_numbers = self.store.series_numbers()?;
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            let mut names: HashSet<_> = entry.item.other_titles.iter().map(|title| bare_name(title)).filter(|name| name.chars().count() > 3).collect();
            names.insert(bare_name(&entry.item.title));
            names.into_iter().filter(|name| !name.is_empty()).for_each(|name| by_name.entry(name).or_default().push(index));
        }
        let mut pairs = vec![];
        for same in by_name.values() {
            pairs.extend(same.iter().enumerate().flat_map(|(i, a)| same[i + 1..].iter().map(move |b| (*a, *b))));
        }
        pairs.sort_unstable();
        pairs.dedup();
        let mut seen = HashSet::new();
        let mut found = vec![];
        for (a, b) in pairs {
            let (a, b) = (&entries[a], &entries[b]);
            let (ours, theirs) = (ids(a), ids(b));
            let is_distinct = distinct.iter().any(|[x, y]| ours.contains(x) && theirs.contains(y) || ours.contains(y) && theirs.contains(x));
            // A tracker that has both means two series, also if one of them is only linked. Sources often have the same one.
            let resolved: Vec<_> = self.resolved_ids(a).into_iter().chain(self.resolved_ids(b)).collect();
            let also_linked = resolved.iter().filter_map(|id| linked.get(series_numbers.get(id)?)).flatten().map(|m| (&m.tracker, &m.item.id));
            if is_distinct || tracker_with_two_series(resolved.iter().map(|(tracker, id)| (tracker, id)).chain(also_linked)).is_some() {
                continue;
            }
            // Each is in one pair at a time. Joining it can bring up the next one.
            if seen.contains(&a.item.id) || seen.contains(&b.item.id) {
                continue;
            }
            seen.extend([a.item.id.clone(), b.item.id.clone()]);
            let read = |e: &LibraryEntry| e.tracking.chapter.as_deref().and_then(|c| c.parse::<f64>().ok()).unwrap_or(0.0);
            let (first, second) = if read(b) > read(a) { (b, a) } else { (a, b) };
            let described = |e: &LibraryEntry| SeriesItem { subtitle: Some(self.whereabouts(e)), ..e.item.clone() };
            found.push(LikelyDuplicate { first: described(first), second: described(second) });
        }
        Ok(found)
    }
    /// Such as "This Device · Reading · Chapter 12". Names the source of a series that is only saved here.
    fn whereabouts(&self, entry: &LibraryEntry) -> String {
        let id = &entry.item.id;
        let link = self.store.source_links(BUILT_IN, id).ok().and_then(|links| links.into_iter().next()).or_else(|| self.original_link(id).ok());
        let source = link.map(|link| link.source_name).filter(|name| !name.is_empty() && !id.starts_with('@'));
        let place = source.unwrap_or_else(|| entry.tracker_names.join(", "));
        [place, entry.tracking.summary()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

fn higher(a: Option<String>, b: Option<String>) -> Option<String> {
    if parse_number(b.as_deref()) > parse_number(a.as_deref()) { b } else { a }
}

/// The first tracker that has several of these series. The built-in one can join its own.
fn tracker_with_two_series<'a>(series: impl Iterator<Item = (&'a String, &'a String)>) -> Option<&'a String> {
    let mut ids = HashMap::new();
    series.filter(|(tracker, _)| *tracker != BUILT_IN).find(|(tracker, id)| *ids.entry(*tracker).or_insert(*id) != *id).map(|(tracker, _)| tracker)
}

/// A title without spaces, punctuation and what stands in brackets, such as "(Official)".
fn bare_name(title: &str) -> String {
    let mut depth = 0;
    let mut outside = String::new();
    for c in title.chars() {
        match c {
            '(' | '[' | '【' | '（' => depth += 1,
            ')' | ']' | '】' | '）' => depth = (depth - 1).max(0),
            _ if depth == 0 => outside.push(c),
            _ => {}
        }
    }
    Some(comparison_key(&outside)).filter(|name| !name.is_empty()).unwrap_or_else(|| comparison_key(title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::series_id;
    use crate::library::history::ChapterProgress;
    use crate::sources::SourceBackend;
    use crate::tests::Fixture;
    use std::sync::Arc;

    fn here() -> String {
        BUILT_IN.to_owned()
    }
    fn from_source(source: &str, title: &str) -> SeriesItem {
        SeriesItem { id: series_id(SourceBackend::Device, source, "/series"), title: title.to_owned(), ..Default::default() }
    }
    fn at(chapter: &str) -> Tracking {
        Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.to_owned()), ..Default::default() }
    }
    fn with_tracker(device: &Fixture) -> Arc<Vendetta> {
        let core = device.open();
        futures::executor::block_on(core.install_tracker("test".into(), None)).unwrap();
        core
    }
    fn pairs(core: &Vendetta) -> Vec<(String, String)> {
        core.tidying_suggestions(here()).unwrap().duplicates.into_iter().map(|d| (d.first.id, d.second.id)).collect()
    }

    #[test]
    fn two_from_sources_become_one_with_all_that_belongs_to_them() {
        let device = Fixture::new();
        let core = device.open();
        let (a, b, other) = (from_source("1", "The Series"), from_source("2", "The Series"), from_source("3", "The Series 2"));
        core.set_tracking(here(), a.clone(), Some(Tracking { score: Some(8.0), ..at("3") })).unwrap();
        core.set_tracking(here(), SeriesItem { title: "The series (Official)".into(), ..b.clone() }, Some(at("12"))).unwrap();
        core.set_tracking(here(), other, Some(at("1"))).unwrap();
        let reading = ChapterProgress { chapter: "c3".into(), name: "3".into(), page: 8, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 1_700_000_000 };
        core.record_reading(here(), a.clone(), reading, 5).unwrap();
        core.add_category(here(), "Best".into()).unwrap();
        core.set_category_membership(here(), "Best".into(), vec![a.id.clone()], true).unwrap();

        assert_eq!(pairs(&core), [(b.id.clone(), a.id.clone())], "the one that was read further comes first");
        core.join_duplicates(b.id.clone(), a.id.clone(), false).unwrap();
        assert!(pairs(&core).is_empty());
        let library = core.library(here()).unwrap();
        let one = library.iter().find(|e| e.item.id == b.id).unwrap();
        assert_eq!((library.len(), one.tracking.chapter.as_deref(), one.tracking.score), (2, Some("12"), Some(8.0)));
        assert_eq!(core.store.source_links(BUILT_IN, &b.id).unwrap().len(), 2);
        assert_eq!(core.store.chapter_marks(BUILT_IN, &b.id).unwrap().0.len(), 1);
        assert_eq!(core.store.categories(BUILT_IN).unwrap()[0].series, [b.id]);
        assert!(core.removed_series(here()).unwrap().is_empty(), "nobody asks whether to add it again");
    }

    #[test]
    fn the_backup_before_joining_has_both_series() {
        let device = Fixture::new();
        let core = device.open();
        let (a, b, c) = (from_source("1", "The Series"), from_source("2", "The Series"), from_source("3", "The Series"));
        [(&a, "3"), (&b, "12"), (&c, "1")].into_iter().for_each(|(item, chapter)| core.set_tracking(here(), item.clone(), Some(at(chapter))).unwrap());
        assert!(core.join_duplicates(b.id.clone(), "gone".into(), true).is_err());
        assert!(core.local_backups().is_empty(), "nothing was joined");
        core.join_duplicates(b.id.clone(), a.id.clone(), true).unwrap();
        core.join_duplicates(b.id.clone(), c.id.clone(), false).unwrap();
        let backups = core.local_backups();
        assert_eq!(backups.iter().map(|b| b.label.as_deref()).collect::<Vec<_>>(), [Some("Before Joining Series")]);
        assert_eq!(core.library(here()).unwrap().len(), 1);
        futures::executor::block_on(core.restore_backup(core.read_local_backup(backups[0].created_at).unwrap(), None)).unwrap();
        let mut chapters: Vec<_> = core.library(here()).unwrap().into_iter().map(|e| (e.item.id, e.tracking.chapter.unwrap())).collect();
        chapters.sort();
        let mut before = [(a.id, "3".to_owned()), (b.id, "12".to_owned()), (c.id, "1".to_owned())];
        before.sort();
        assert_eq!(chapters, before);
    }

    #[test]
    fn one_on_a_tracker_is_joined_with_the_one_from_a_source() {
        let device = Fixture::new();
        let core = with_tracker(&device);
        let own = from_source("1", "The Series");
        core.set_tracking(here(), own.clone(), Some(at("3"))).unwrap();
        core.set_tracking("test".into(), SeriesItem { id: "s".into(), title: "The Series (Official)".into(), ..Default::default() }, Some(at("5"))).unwrap();
        assert_eq!(pairs(&core), [("@test/s".to_owned(), own.id.clone())]);
        core.join_duplicates("@test/s".into(), own.id, false).unwrap();
        assert!(pairs(&core).is_empty());
        assert_eq!(core.library(here()).unwrap().len(), 1);
    }

    #[test]
    fn different_series_are_not_suggested() {
        let device = Fixture::new();
        let core = with_tracker(&device);
        for id in ["manga", "novel"] {
            core.set_tracking("test".into(), SeriesItem { id: id.into(), title: "The Series".into(), ..Default::default() }, Some(at("5"))).unwrap();
        }
        assert!(pairs(&core).is_empty(), "the tracker says that these are two");
        let (a, b) = (from_source("1", "Another"), from_source("2", "Another"));
        [&a, &b].into_iter().for_each(|item| core.set_tracking(here(), item.clone(), Some(at("1"))).unwrap());
        assert_eq!(pairs(&core).len(), 1);
        core.dismiss_duplicate(b.id, a.id).unwrap();
        assert!(pairs(&core).is_empty());
    }

    #[test]
    fn a_status_that_is_out_of_date_is_suggested_again() {
        let device = Fixture::new();
        let core = device.open();
        let series = |source: &str, title: &str, newest: &str, status| SeriesItem { chapter: Some(newest.into()), status: Some(status), ..from_source(source, title) };
        for (item, chapter) in [
            (series("1", "Ended", "9", Publication::Completed), "9"),
            (series("2", "Ended, with some left", "9", Publication::Completed), "3"),
            (series("3", "Caught up", "9", Publication::Releasing), "9"),
        ] {
            core.set_tracking(here(), item, Some(at(chapter))).unwrap();
        }
        let old = series("4", "Forgotten", "20", Publication::Releasing);
        core.set_tracking(here(), old.clone(), Some(at("2"))).unwrap();
        let long_ago = Some(format_iso(now() - 2 * YEAR));
        core.store.restore_entry(BUILT_IN, &LibraryEntry { read_at: long_ago.clone(), updated_at: long_ago, ..core.store.entry(BUILT_IN, &old.id).unwrap().unwrap() }).unwrap();

        let groups = core.tidying_suggestions(here()).unwrap().groups;
        let found: Vec<_> = groups.iter().map(|g| (g.changes.iter().map(|c| c.item.title.as_str()).collect::<Vec<_>>(), g.changes[0].tracking.as_ref().unwrap().status)).collect();
        assert_eq!(found, [(vec!["Ended"], TrackingStatus::Completed), (vec!["Forgotten"], TrackingStatus::OnHold)]);
        core.change_tracking(here(), groups.into_iter().flat_map(|g| g.changes).collect()).unwrap();
        assert!(core.tidying_suggestions(here()).unwrap().groups.is_empty());
    }
}
