//! Series whose chapter numbers start again in every volume. There, a number alone doesn't say which chapter is newer, or how many are unread.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::all_sources::restarts_in_volumes;
use crate::library::text_search::{parse_number, range};
use crate::series::chapter_numbers::CHAPTER_NUMBER_LIMIT;
use crate::series::chapter_tiles::number_as_date;
use crate::series::chapters::normalize_number;
use crate::sources::chapter_matching::SourceChapter;
use crate::{LibraryEntry, Result, Tracking, Vendetta, t};

/// What is out of a volume.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ReleasedVolume {
    pub volume: f64,
    /// The highest number in it.
    pub last_chapter: f64,
    pub chapter_count: u32,
}

/// What is out of a series whose latest number doesn't say how many chapters there are.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Released {
    /// Empty unless the numbers start again in every volume.
    pub volumes: Vec<ReleasedVolume>,
    /// The numbers that are dates, in order.
    pub dates: Vec<f64>,
}

/// A chapter of a series whose numbers start again in every volume.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, uniffi::Record)]
pub struct VolumeChapter {
    pub volume: f64,
    pub chapter: f64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct VolumeProgress {
    /// The first volume first. Never empty.
    pub released: Vec<ReleasedVolume>,
    /// The last chapter that was read according to the tracker or to this device, whichever is further. Many trackers have no volumes.
    pub last_read: Option<VolumeChapter>,
}

/// A chapter that the user saw or was notified about. Only series whose numbers start again have the volume.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum KnownChapter {
    Number(f64),
    /// The volume and the number in it.
    InVolume(f64, f64),
}

impl KnownChapter {
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Number(number) => number_as_date(&number.to_string()).unwrap_or_else(|| t::chapters::chapter(number)),
            Self::InVolume(volume, number) => t::chapters::volume_chapter(number, volume),
        }
    }
}

/// The volumes of a source's list. Empty unless the numbers start again in them.
pub(crate) fn released_volumes(chapters: &[SourceChapter]) -> Vec<ReleasedVolume> {
    if restarts_in_volumes(chapters) { volumes_of(chapters.iter().map(|c| (c.volume.as_deref(), c.number.as_deref()))) } else { vec![] }
}

/// `chapters` are the volume and the number of each.
fn volumes_of<'a>(chapters: impl Iterator<Item = (Option<&'a str>, Option<&'a str>)>) -> Vec<ReleasedVolume> {
    let mut volumes: BTreeMap<i64, (f64, HashMap<String, (f64, u32)>)> = BTreeMap::new();
    for (volume, number) in chapters {
        let numbers = parse_number(volume).zip(number.and_then(|label| Some((label, parse_number(Some(label))?))));
        let Some((volume, (label, last))) = numbers.filter(|(_, (_, last))| (0.0..CHAPTER_NUMBER_LIMIT).contains(last)) else { continue };
        // One release can have several chapters.
        let count = range(label).map_or(1, |(first, last)| (last - first) as u32 + 1);
        volumes.entry((volume * 1000.0) as i64).or_insert((volume, HashMap::new())).1.insert(normalize_number(label), (last, count));
    }
    volumes.into_values().map(|(volume, chapters)| ReleasedVolume {
        volume,
        last_chapter: chapters.values().map(|(last, _)| *last).fold(0.0, f64::max),
        chapter_count: chapters.values().map(|(_, count)| count).sum(),
    }).collect()
}

/// Whether the user counts on from one volume to the next, at least on the tracker: the volume doesn't have the chapter. The numbers of a
/// source that starts again would lower such progress.
pub(crate) fn counts_on(released: &[ReleasedVolume], tracking: &Tracking) -> bool {
    // As in the list of chapters: without a volume, the user is in the first one.
    let volume = parse_number(tracking.volume.as_deref()).unwrap_or(1.0);
    let highest = released.iter().map(|v| v.last_chapter).reduce(f64::max);
    let last = released.iter().find(|v| v.volume == volume).map(|v| v.last_chapter).or(highest);
    parse_number(tracking.chapter.as_deref()).zip(last).is_some_and(|(chapter, last)| chapter > last)
}

impl VolumeProgress {
    /// The last read chapter with its volume. The numbers alone say little.
    pub(crate) fn last_read_text(&self) -> Option<String> {
        self.last_read.map(|at| t::chapters::volume_chapter(at.chapter, at.volume))
    }
    pub(crate) fn chapter_count(&self) -> u32 {
        self.released.iter().map(|v| v.chapter_count).sum()
    }
    pub(crate) fn latest(&self) -> Option<VolumeChapter> {
        self.released.last().map(|v| VolumeChapter { volume: v.volume, chapter: v.last_chapter })
    }
    /// The chapter after the last read one. `None` if that isn't certain: only the numbers of a volume without gaps and extras are known.
    pub(crate) fn next_chapter(&self) -> Option<VolumeChapter> {
        let at = self.last_read.unwrap_or(VolumeChapter { volume: 1.0, chapter: 0.0 });
        let index = self.released.iter().position(|v| v.volume == at.volume)?;
        let is_finished = at.chapter >= self.released[index].last_chapter;
        let volume = self.released.get(index + usize::from(is_finished)).filter(|v| v.last_chapter == f64::from(v.chapter_count))?;
        Some(VolumeChapter { volume: volume.volume, chapter: if is_finished { 1.0 } else { at.chapter.floor() + 1.0 } })
    }
    /// Whether a number is higher than in any volume.
    pub(crate) fn is_below(&self, number: Option<&str>) -> bool {
        parse_number(number).is_some_and(|number| self.released.iter().all(|v| v.last_chapter < number))
    }
    /// How many chapters were released up to this one.
    pub(crate) fn position(&self, at: VolumeChapter) -> u32 {
        self.released.iter().map(|v| match v.volume.total_cmp(&at.volume) {
            std::cmp::Ordering::Less => v.chapter_count,
            std::cmp::Ordering::Equal => v.chapter_count.saturating_sub((v.last_chapter - at.chapter).ceil().max(0.0) as u32),
            std::cmp::Ordering::Greater => 0,
        }).sum()
    }
    /// The first volume that has the number, as in the ids of chapters.
    pub(crate) fn find(&self, number: f64) -> Option<VolumeChapter> {
        self.released.iter().find(|v| v.last_chapter >= number).map(|v| VolumeChapter { volume: v.volume, chapter: number })
    }
    /// The chapter with an id such as "v2 c1.5" or "c3".
    pub(crate) fn find_by_id(&self, id: &str) -> Option<VolumeChapter> {
        match id.strip_prefix('v') {
            Some(rest) => {
                let (volume, chapter) = rest.split_once(" c")?;
                Some(VolumeChapter { volume: parse_number(Some(volume))?, chapter: parse_number(Some(chapter))? })
            }
            None => self.find(parse_number(id.strip_prefix('c'))?),
        }
    }
    /// `current` with every chapter read. The tracker's chapter is never lowered.
    pub(crate) fn caught_up(&self, current: Tracking) -> Option<Tracking> {
        let latest = self.latest()?;
        let kept = current.chapter.clone().filter(|label| parse_number(Some(label)) > Some(latest.chapter) && counts_on(&self.released, &current));
        Some(Tracking { chapter: kept.or(Some(latest.chapter.to_string())), volume: Some(latest.volume.to_string()), ..current })
    }
    /// The last read chapter of a tracker.
    pub(crate) fn find_progress(&self, tracking: &Tracking) -> Option<VolumeChapter> {
        let chapter = parse_number(tracking.chapter.as_deref()).filter(|n| *n > 0.0)?;
        match parse_number(tracking.volume.as_deref()) {
            Some(volume) => Some(VolumeChapter { volume, chapter }),
            // As in the list of chapters: without a volume, the user is in the first one.
            None => Some(VolumeChapter { volume: 1.0, chapter }),
        }
    }
}

impl LibraryEntry {
    /// The latest chapter for comparisons with other results of `position`.
    pub(crate) fn latest_position(&self) -> Option<f64> {
        self.latest_known().map(|latest| self.position(latest))
    }
    /// Where a chapter is among all released ones: its number, or how many chapters are out up to it if the numbers start again in every volume.
    pub(crate) fn position(&self, chapter: KnownChapter) -> f64 {
        let Some(volumes) = &self.volumes else {
            return match chapter {
                KnownChapter::Number(number) | KnownChapter::InVolume(_, number) => number,
            };
        };
        let at = match chapter {
            KnownChapter::Number(number) => volumes.find(number),
            KnownChapter::InVolume(volume, chapter) => Some(VolumeChapter { volume, chapter }),
        };
        at.map_or(volumes.chapter_count(), |at| volumes.position(at)).into()
    }
    pub(crate) fn latest_known(&self) -> Option<KnownChapter> {
        match &self.volumes {
            Some(volumes) => volumes.latest().map(|at| KnownChapter::InVolume(at.volume, at.chapter)),
            None => parse_number(self.item.chapter.as_deref()).map(KnownChapter::Number),
        }
    }
}

impl Vendetta {
    /// See `counts_on`. `false` if no list of the series is known.
    pub(crate) fn counts_on(&self, tracker: &str, series: &str, tracking: &Tracking) -> Result<bool> {
        let linked = self.store.linked_series(tracker, series)?.into_iter().map(|t| (t.tracker, t.item.id));
        for (tracker, series) in std::iter::once((tracker.to_owned(), series.to_owned())).chain(linked) {
            let mut released = self.store.released_volumes(&tracker, &series)?;
            if released.is_empty() {
                // Only the sources of some series are checked in the background, and trackers can have such lists as well.
                let language = self.chapter_language(tracker.clone(), series.clone(), vec![])?;
                let chapters = self.cached_chapters(tracker, series, language).map(|c| c.value).unwrap_or_default();
                // Chapters with a number only have a volume if the numbers start again.
                released = volumes_of(chapters.iter().map(|c| (c.volume.as_deref(), c.number.as_deref())));
            }
            if !released.is_empty() {
                return Ok(counts_on(&released, tracking));
            }
        }
        Ok(false)
    }
    /// Saves what is out before the check of the series is noted. Returns whether it changed.
    pub(crate) fn save_released(&self, tracker: &str, series: &str, released: &Released) -> Result<bool> {
        let is_known = !self.store.released_volumes(tracker, series)?.is_empty();
        let has_changed = self.store.save_released(tracker, series, released)?;
        let Some(latest) = released.volumes.last().filter(|_| !is_known) else { return Ok(has_changed) };
        let checks = self.latest_checks(tracker)?;
        let since: i64 = self.store.setting("volumes-since")?.and_then(|at| at.parse().ok()).unwrap_or(0);
        if checks.get(series).is_none_or(|at| *at < since) {
            // An earlier version only knew the highest number of all volumes. The user heard of what was out then, so only chapters after the
            // same number in the latest volume can be new.
            let in_latest = |chapter: &KnownChapter| match chapter {
                KnownChapter::Number(number) => KnownChapter::InVolume(latest.volume, number.min(latest.last_chapter)),
                KnownChapter::InVolume(..) => *chapter,
            };
            let mut notified = self.notified_chapters(tracker)?;
            if let Some(chapter) = notified.get_mut(series) {
                *chapter = in_latest(chapter);
                self.save_notified_chapters(tracker, &notified)?;
            }
            if let Some(seen) = self.store.last_seen_chapters()?.get(&(tracker.to_owned(), series.to_owned())) {
                self.store.save_last_seen_chapter(tracker, series, in_latest(seen))?;
            }
        }
        Ok(has_changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::BUILT_IN;
    use crate::sources::SourceLink;
    use crate::store::ChapterListKey;
    use crate::tests::Fixture;
    use crate::trackers::differences::tests::install_tracker_with;
    use crate::{AppOptions, ChapterListOptions, SeriesItem, TrackingStatus, caught_up_tracking};
    use futures::executor::block_on;
    use serde_json::json;
    use std::sync::Arc;

    /// Volumes with this many chapters each, newest first.
    fn chapters(volumes: &[u32]) -> Vec<SourceChapter> {
        let numbers = volumes.iter().enumerate().rev().flat_map(|(index, count)| (1..=*count).rev().map(move |n| (index + 1, n)));
        numbers.map(|(volume, n)| SourceChapter {
            id: format!("{volume}-{n}"), name: String::new(), number: Some(n.to_string()), volume: Some(volume.to_string()), group: None, released_at: Some(1000), detail: None,
        }).collect()
    }
    fn link() -> SourceLink {
        serde_json::from_value(json!({ "source": "s", "source_name": "Some Source", "manga": "m", "title": "A" })).unwrap()
    }
    fn item() -> SeriesItem {
        SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }
    }
    fn at(volume: Option<&str>, chapter: &str) -> Tracking {
        Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), volume: volume.map(Into::into), ..Default::default() }
    }
    fn core_reading(has_volumes: bool, progress: Tracking) -> Arc<Vendetta> {
        let core = Fixture::new().open();
        install_tracker_with(&core, "one", json!({ "statuses": ["reading"], "volumes": has_volumes }));
        core.set_app_options(AppOptions { shows_badge: true, notifies_new_chapters: true, ..Default::default() }).unwrap();
        core.link_source("one".into(), "a".into(), link()).unwrap();
        core.set_tracking("one".into(), item(), Some(progress)).unwrap();
        core
    }
    fn check(core: &Vendetta, list: &[SourceChapter]) {
        core.store.cache_chapter_list(&ChapterListKey::from(&link()), list).unwrap();
        core.save_latest_source_chapter("one", "a", &[(link(), list.to_vec())]).unwrap();
    }
    impl Vendetta {
        fn remove_from_library(&self, tracker: &str, series: &str) {
            self.change_tracking(tracker.into(), vec![crate::TrackingChange { item: SeriesItem { id: series.into(), ..item() }, tracking: None }]).unwrap();
        }
    }
    fn entry(core: &Vendetta) -> LibraryEntry {
        core.library("one".into()).unwrap().remove(0)
    }
    fn news(core: &Vendetta) -> Vec<(String, Option<String>)> {
        block_on(core.fetch_new_chapters("one".into(), vec![])).unwrap().chapters.into_iter().map(|c| (c.text, c.latest_chapter)).collect()
    }
    fn unread(core: &Vendetta) -> (Option<u32>, u32) {
        (entry(core).unread_count, core.unread_series_count("one".into()).unwrap())
    }

    /// Closes the app and opens it again.
    fn restarted(fixture: &Fixture, core: Arc<Vendetta>) -> Arc<Vendetta> {
        drop(core);
        let core = fixture.open();
        for tracker in ["one", "two"] {
            install_tracker_with(&core, tracker, json!({ "statuses": ["reading"], "volumes": false }));
        }
        core
    }
    /// Chapters of volumes, with dates as numbers, or with ordinary numbers, and how many of them are read.
    fn kinds_of_lists() -> [(Vec<SourceChapter>, usize); 3] {
        let numbered = |numbers: &[&str]| numbers.iter().map(|n| SourceChapter { id: (*n).into(), number: Some((*n).into()), volume: None, ..chapters(&[1]).remove(0) }).collect();
        [(chapters(&[3, 4, 5]), 5), (numbered(&["20240207", "20240131", "20240124", "20240117"]), 1), (numbered(&["4", "3", "2", "1"]), 2)]
    }

    /// A series that the user reads, on two linked trackers which know the progress.
    fn read_on_two_trackers(fixture: &Fixture, list: &[SourceChapter], read_count: usize) -> Arc<Vendetta> {
        let core = restarted(fixture, fixture.open());
        for tracker in ["one", "two"] {
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
            core.store.save_account(tracker, &crate::Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        let linked = SeriesItem { id: "b".into(), ..item() };
        core.link_source("one".into(), "a".into(), link()).unwrap();
        core.store.link_series(("one", &item()), ("two", &linked)).unwrap();
        core.store.cache_chapter_list(&ChapterListKey::from(&link()), list).unwrap();
        for (tracker, item) in [("one", item()), ("two", linked)] {
            let series = item.id.clone();
            core.store.save_edit(tracker, item, Some(Tracking { status: TrackingStatus::Reading, ..Default::default() })).unwrap();
            core.save_latest_source_chapter(tracker, &series, &[(link(), list.to_vec())]).unwrap();
        }
        let shown = core.cached_chapters("one".into(), "a".into(), "en".into()).unwrap().value;
        if read_count > 0 {
            core.mark_read_up_to("one".into(), item(), shown[shown.len() - read_count].clone()).unwrap();
        }
        send(&core);
        core
    }
    /// Sends what is waiting for each tracker, and returns it.
    fn send(core: &Vendetta) -> [Vec<Option<Tracking>>; 2] {
        ["one", "two"].map(|tracker| {
            let edits = core.store.pending_edits(tracker).unwrap();
            edits.iter().for_each(|edit| core.store.complete_edit(tracker, edit, edit.desired.as_ref()).unwrap());
            edits.into_iter().map(|edit| edit.desired).collect()
        })
    }
    /// What the libraries of both trackers and the merged one show.
    #[allow(clippy::type_complexity)]
    fn state(core: &Vendetta) -> [Vec<(Tracking, Option<u32>, Option<f64>, Option<String>, String)>; 3] {
        ["one", "two", BUILT_IN].map(|tracker| {
            let library = core.library(tracker.into()).unwrap().into_iter();
            library.map(|e| (e.tracking, e.unread_count, e.progress, e.last_read_date, format!("{:?} {:?}", e.volumes, e.item.chapter))).collect()
        })
    }

    #[test]
    fn a_removed_series_comes_back_as_it_was() {
        for (list, read_count) in kinds_of_lists() {
            let fixture = Fixture::new();
            let core = read_on_two_trackers(&fixture, &list, read_count);
            let before = state(&core);
            assert_eq!(before[0][0].1, Some((list.len() - read_count) as u32));
            let trackings = || [0, 1].map(|index| vec![Some(before[index][0].0.clone())]);

            // Undone in the list of recent changes, after other changes and restarts, with and without the removal having been sent.
            for is_sent in [false, true] {
                let core = restarted(&fixture, fixture.open());
                core.remove_from_library("one", "a");
                assert_eq!(state(&core)[..2], [vec![], before[1].clone()], "it stays on the other tracker");
                if is_sent {
                    assert_eq!(send(&core), [vec![None], vec![]]);
                }
                let removal = core.recent_changes().unwrap()[0].id;
                for id in 0..30 {
                    let other = SeriesItem { id: format!("other {id}"), ..item() };
                    core.change_tracking("one".into(), vec![crate::TrackingChange { item: other.clone(), tracking: Some(at(None, "3")) }]).unwrap();
                    core.remove_from_library("one", &other.id);
                }
                let core = restarted(&fixture, restarted(&fixture, core));
                core.store.db().execute("DELETE FROM outbox WHERE series LIKE 'other%'", []).unwrap();
                core.undo_change(removal).unwrap();
                assert_eq!(state(&core), before, "{is_sent}");
                assert_eq!(send(&core), [if is_sent { trackings()[0].clone() } else { vec![] }, vec![]], "exactly what the trackers had");
            }

            // The trackers lost it, and the user brings it back.
            let core = restarted(&fixture, core);
            for tracker in ["one", "two"] {
                core.store.replace_library(tracker, &[]).unwrap();
            }
            let core = restarted(&fixture, core);
            for (tracker, series) in [("one", "a"), ("two", "b")] {
                assert_eq!(core.removed_series(tracker.into()).unwrap().len(), 1);
                core.resolve_removed_series(tracker.into(), vec![series.into()], true).unwrap();
            }
            assert_eq!((state(&core), send(&core)), (before.clone(), trackings()));

            // Added again by hand after the removal can't be undone anymore.
            core.remove_from_library("one", "a");
            send(&core);
            core.store.db().execute_batch("UPDATE actions SET at = 0").unwrap();
            let core = restarted(&fixture, core);
            assert_eq!(core.recent_changes().unwrap(), []);
            core.set_tracking("one".into(), item(), Some(before[0][0].0.clone())).unwrap();
            let (again, first) = (state(&core)[0].remove(0), &before[0][0]);
            assert_eq!((again.1, &again.4), (first.1, &first.4));
        }
    }

    #[test]
    fn moving_and_unlinking_keep_what_is_read() {
        for (list, read_count) in kinds_of_lists() {
            let fixture = Fixture::new();
            let mut core = read_on_two_trackers(&fixture, &list, read_count);
            let (before, links) = (state(&core), core.source_links("one".into(), "a".into()).unwrap());
            let new = SourceLink { source: "new".into(), ..link() };
            for step in ["move", "unlink the source", "unlink the tracker"] {
                match step {
                    "move" => core.migrate_series("one".into(), link().backend, link().source, vec![crate::SeriesMigration { series: "a".into(), link: new.clone() }], false).map(|_| ()),
                    "unlink the source" => core.unlink_source("one".into(), "a".into(), link()),
                    _ => core.unlink_tracker_series("one".into(), "a".into(), "two".into()),
                }.unwrap();
                core = restarted(&fixture, core);
                assert_eq!(state(&core)[..2], before[..2], "{step}");
                if step != "unlink the tracker" {
                    assert_ne!(core.source_links("one".into(), "a".into()).unwrap(), links);
                    core.undo_change(core.recent_changes().unwrap()[0].id).unwrap();
                    core = restarted(&fixture, core);
                    assert_eq!((state(&core), core.source_links("one".into(), "a".into()).unwrap()), (before.clone(), links.clone()), "{step}");
                }
                assert_eq!(send(&core), [vec![], vec![]], "{step}: trackers learn nothing about it");
            }
            // Each is a series of its own now, and comes back without the other.
            for (index, tracker, series) in [(0, "one", "a"), (1, "two", "b")] {
                core.remove_from_library(tracker, series);
                send(&core);
                core = restarted(&fixture, core);
                assert_eq!(state(&core)[index], []);
                assert_eq!(state(&core)[1 - index], before[1 - index]);
                core.undo_change(core.recent_changes().unwrap()[0].id).unwrap();
                assert_eq!(state(&core)[..2], before[..2]);
                assert_eq!(send(&core)[index], [Some(before[index][0].0.clone())]);
            }
        }
    }

    #[test]
    fn the_next_chapter_of_the_menu_never_goes_back() {
        for tapped in ["one", "two"] {
            let fixture = Fixture::new();
            let core = read_on_two_trackers(&fixture, &chapters(&[3, 3, 2]), 0);
            install_tracker_with(&core, "two", json!({ "statuses": ["reading"], "volumes": true }));
            let shown = || core.library(tapped.into()).unwrap().remove(0);
            let position = |t: &Tracking| (parse_number(t.volume.as_deref()), parse_number(t.chapter.as_deref()));
            let mut last_sent = [(None, None); 2];
            for (volume, chapter) in [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2), (2, 3), (3, 1), (3, 2)] {
                let before = shown();
                let next = before.next_chapter_step().unwrap();
                assert_eq!(next.label, format!("Mark Vol. {volume}, Chapter {chapter} as Read"));
                core.change_tracking(tapped.into(), vec![crate::TrackingChange { item: before.item.clone(), tracking: Some(next.tracking) }]).unwrap();
                let (after, at) = (shown(), VolumeChapter { volume: volume.into(), chapter: chapter.into() });
                assert_eq!((after.volumes.unwrap().last_read, after.unread_count), (Some(at), before.unread_count.map(|n| n - 1)), "{tapped}");
                for (index, edits) in send(&core).into_iter().enumerate() {
                    for edit in edits.into_iter().flatten().map(|t| position(&t)) {
                        assert!(edit > last_sent[index], "{tapped}, {volume}, {chapter}: {edit:?} after {last_sent:?}");
                        last_sent[index] = edit;
                    }
                }
            }
            assert_eq!(last_sent, [(None, Some(3.0)), (Some(3.0), Some(2.0))], "only one has volumes, and the other keeps the highest number");
            assert_eq!((shown().next_chapter_step(), shown().unread_count), (None, Some(0)));
        }
    }

    #[test]
    fn marks_and_the_progress_of_the_tracker_belong_together() {
        let list = chapters(&[3, 3, 3]);
        let place = |volume: u32, chapter: u32| Some(VolumeChapter { volume: volume.into(), chapter: chapter.into() });
        let ids = |ids: &[&str]| ids.iter().map(|id| crate::NamedChapter { id: (*id).into(), name: (*id).into() }).collect::<Vec<_>>();
        for has_volumes in [true, false] {
            for is_sent in [true, false] {
                let fixture = Fixture::new();
                let core = read_on_two_trackers(&fixture, &list, 0);
                install_tracker_with(&core, "one", json!({ "statuses": ["reading"], "volumes": has_volumes }));
                let send = || if is_sent { drop(send(&core)) };
                let mark = |chapters: &[&str]| core.mark_chapters_read("one".into(), item(), ids(chapters)).unwrap();
                let tap_menu = || {
                    let next = entry(&core).next_chapter_step().unwrap();
                    let undo = core.change_tracking("one".into(), vec![crate::TrackingChange { item: item(), tracking: Some(next.tracking) }]).unwrap().unwrap();
                    send();
                    (next.label, undo)
                };
                let shown = || { let e = entry(&core); (e.volumes.unwrap().last_read, e.unread_count.unwrap()) };
                let case = format!("{has_volumes} {is_sent}");

                mark(&["c1", "c2", "c3"]);
                assert_eq!(shown(), (place(1, 3), 6), "{case}");
                assert_eq!(tap_menu().0, "Mark Vol. 2, Chapter 1 as Read");
                assert_eq!(shown(), (place(2, 1), 5), "{case}");
                let undo = mark(&["v2 c2"]);
                assert_eq!(shown(), (place(2, 2), 4), "{case}: in the list after the menu");
                core.undo(undo).unwrap();
                assert_eq!(shown(), (place(2, 1), 5), "{case}: undone");
                mark(&["v2 c2"]);
                let (label, undo) = tap_menu();
                assert_eq!((label.as_str(), shown()), ("Mark Vol. 2, Chapter 3 as Read", (place(2, 3), 3)), "{case}: the menu after the list");
                core.undo(undo).unwrap();
                assert_eq!(shown(), (place(2, 2), 4), "{case}: undone");
                core.mark_chapters_unread("one".into(), "a".into(), vec!["v2 c2".into()]).unwrap();
                assert_eq!(shown(), (place(2, 1), 5), "{case}: marked as unread");
                mark(&["v2 c2"]);

                // Read in the reader, first an earlier one again.
                for (volume, number, expected) in [("1", "2", (place(2, 2), 4)), ("2", "3", (place(2, 3), 3))] {
                    let id = if volume == "1" { format!("c{number}") } else { format!("v{volume} c{number}") };
                    let reading = crate::ChapterProgress { chapter: id.clone(), name: id.clone(), page: 9, page_offset: 0.0, page_count: 10, is_finished: true, read_at: 0 };
                    core.record_reading("one".into(), item(), reading, 60).unwrap();
                    core.finish_chapter("one".into(), item(), crate::Chapter { id, ..chapter(volume, number) }, false).unwrap();
                    send();
                    assert_eq!(shown(), expected, "{case}: read {volume} {number}");
                }
                assert_eq!(tap_menu().0, "Mark Vol. 3, Chapter 1 as Read");
                let seen = shown();
                drop(send);
                let core = restarted(&fixture, core);
                assert_eq!((entry(&core).volumes.unwrap().last_read, entry(&core).unread_count.unwrap()), seen, "{case}: after a restart");
            }
        }
    }

    #[test]
    fn going_back_by_hand_or_rereading_ignores_what_was_read_later() {
        let core = core_reading(true, Tracking { chapter: None, ..at(None, "0") });
        check(&core, &chapters(&[3, 3, 3]));
        let ids = ["c1", "c2", "c3", "v2 c1", "v2 c2"].map(|id| crate::NamedChapter { id: id.into(), name: id.into() });
        core.mark_chapters_read("one".into(), item(), ids.to_vec()).unwrap();
        let shown = || entry(&core).volumes.unwrap().last_read.map(|at| (at.volume, at.chapter));
        assert_eq!(shown(), Some((2.0, 2.0)));
        let set = |tracking| core.change_tracking("one".into(), vec![crate::TrackingChange { item: item(), tracking: Some(tracking) }]).unwrap().unwrap();
        let undo = set(at(Some("1"), "2"));
        assert_eq!(shown(), Some((1.0, 2.0)));
        let list = core.cached_chapters("one".into(), "a".into(), "en".into()).unwrap().value;
        assert_eq!(core.chapter_list("one".into(), "a".into(), list, ChapterListOptions::default()).unwrap().unread_ids.len(), 7, "the list says the same");
        core.undo(undo).unwrap();
        assert_eq!(shown(), Some((2.0, 2.0)));
        // Begun again on the site of the tracker.
        core.store.save_edit("one", item(), Some(Tracking { status: TrackingStatus::Rereading, ..at(Some("1"), "1") })).unwrap();
        assert_eq!(shown(), Some((1.0, 1.0)));
    }

    #[test]
    fn the_menu_only_names_a_next_chapter_that_is_known() {
        let next = |released: &[(f64, f64, u32)], last_read: Option<(f64, f64)>, tracking: Tracking| {
            let released = released.iter().map(|(volume, last_chapter, chapter_count)| ReleasedVolume { volume: *volume, last_chapter: *last_chapter, chapter_count: *chapter_count }).collect();
            let volumes = Some(VolumeProgress { released, last_read: last_read.map(|(volume, chapter)| VolumeChapter { volume, chapter }) });
            let entry: LibraryEntry = serde_json::from_value(json!({ "item": item(), "tracking": tracking })).unwrap();
            LibraryEntry { volumes, ..entry }.next_chapter_step().map(|n| n.label)
        };
        let (whole, none) = ([(1.0, 8.0, 8), (2.0, 8.0, 8), (4.0, 5.0, 5)], || at(None, "0"));
        let label = |volume, chapter| Some(format!("Mark Vol. {volume}, Chapter {chapter} as Read"));
        assert_eq!(next(&whole, Some((2.0, 6.0)), none()), label(2, 7));
        assert_eq!(next(&whole, Some((2.0, 6.5)), none()), label(2, 7));
        assert_eq!(next(&whole, Some((2.0, 8.0)), none()), label(4, 1), "the next one that is out");
        assert_eq!(next(&whole, None, none()), label(1, 1));
        assert_eq!(next(&whole, Some((4.0, 5.0)), none()), None, "everything is read");
        assert_eq!(next(&whole, Some((3.0, 2.0)), none()), None, "a volume that no source has");
        assert_eq!(next(&whole[1..], None, none()), None, "the first volume isn't out");
        assert_eq!(next(&whole, Some((2.0, 12.0)), at(Some("2"), "12")), None, "the tracker counts on");
        assert_eq!(next(&whole, Some((2.0, 6.0)), Tracking { status: TrackingStatus::Dropped, ..none() }), None);
        assert_eq!(next(&[(1.0, 8.0, 9)], Some((1.0, 3.0)), none()), None, "with an extra chapter somewhere");
        assert_eq!(next(&[(1.0, 8.0, 8), (2.0, 8.0, 9)], Some((1.0, 8.0)), none()), None, "the next volume may start with chapter 0");
    }

    #[test]
    fn chapters_are_counted_across_volumes() {
        assert_eq!(released_volumes(&chapters(&[5])), [], "one volume doesn't start again");
        let mut list = chapters(&[3, 2]);
        list[0].number = Some("2-3".into());
        list.insert(0, SourceChapter { volume: None, number: Some("90".into()), ..list[0].clone() });
        let volumes = VolumeProgress { released: released_volumes(&list), last_read: None };
        assert_eq!(volumes.released.iter().map(|v| (v.volume, v.last_chapter, v.chapter_count)).collect::<Vec<_>>(), [(1.0, 3.0, 3), (2.0, 3.0, 3)]);
        assert_eq!(["c1", "c3", "v2 c1", "v2 c3", "v9 c1"].map(|id| volumes.position(volumes.find_by_id(id).unwrap())), [1, 3, 4, 6, 6]);
        let stored = [KnownChapter::Number(12.5), KnownChapter::InVolume(2.0, 1.0)];
        assert_eq!(serde_json::from_str::<Vec<KnownChapter>>(&serde_json::to_string(&stored).unwrap()).unwrap(), stored);
        assert_eq!(serde_json::from_str::<KnownChapter>("12").unwrap(), KnownChapter::Number(12.0), "from earlier versions");
    }

    #[test]
    fn a_new_volume_is_news() {
        for has_volumes in [true, false] {
            let core = core_reading(has_volumes, at(None, "3"));
            // An earlier version stored only the highest number.
            core.store.set_setting("latest:one", Some(r#"{"a":3.0}"#)).unwrap();
            check(&core, &chapters(&[3, 2]));
            assert_eq!((news(&core), unread(&core)), (vec![], (Some(2), 1)), "nothing is new right after the update");
            let list = core.cached_chapters("one".into(), "a".into(), "en".into()).unwrap().value;
            assert_eq!((list[0].id.as_str(), list.len()), ("v2 c2", 5));
            core.mark_read_up_to("one".into(), item(), list[0].clone()).unwrap();
            assert_eq!(unread(&core), (Some(0), 0));
            assert_eq!(entry(&core).volumes.unwrap().last_read_text().unwrap(), "Vol. 2, Chapter 2");
            assert_eq!((entry(&core).progress, caught_up_tracking(entry(&core))), (Some(1.0), None));

            check(&core, &chapters(&[3, 2, 1]));
            assert_eq!(news(&core), [("Vol. 3, Chapter 1 is out".to_owned(), Some("v3 c1".to_owned()))]);
            assert_eq!(unread(&core), (Some(1), 1));
            core.mark_new_chapters_notified("one".into()).unwrap();
            assert_eq!(news(&core), []);
            let _no_tracker_to_send_to = block_on(core.mark_notified_chapters_read("one".into(), "a".into(), "v3 c1".into()));
            assert_eq!(unread(&core), (Some(0), 0));
            let tracking = entry(&core).tracking;
            assert_eq!((tracking.volume.as_deref(), tracking.chapter.as_deref()), if has_volumes { (Some("3"), Some("1")) } else { (None, Some("3")) }, "progress never goes down");
            let list = core.cached_chapters("one".into(), "a".into(), "en".into()).unwrap().value;
            assert_eq!(core.chapter_list("one".into(), "a".into(), list, ChapterListOptions::default()).unwrap().unread_ids, [] as [String; 0]);

            check(&core, &chapters(&[3, 2, 3]));
            assert_eq!(news(&core), [("2 new chapters up to Vol. 3, Chapter 3".to_owned(), Some("v3 c3".to_owned()))]);
            core.set_tracking("one".into(), item(), caught_up_tracking(entry(&core))).unwrap();
            assert_eq!((news(&core), unread(&core)), (vec![], (Some(0), 0)));
        }
    }

    #[test]
    fn a_tracker_that_counts_on_does_not_change_the_count() {
        let core = core_reading(true, Tracking { chapter: None, ..at(None, "0") });
        core.store.update_item("one", SeriesItem { chapter: Some("21".into()), ..item() }).unwrap();
        check(&core, &chapters(&[8, 8, 5]));
        assert_eq!(unread(&core), (Some(21), 1));
        let list = core.cached_chapters("one".into(), "a".into(), "en".into()).unwrap().value;
        let unread_in_list = || core.chapter_list("one".into(), "a".into(), list.clone(), ChapterListOptions::default()).unwrap().unread_ids.len() as u32;
        core.mark_read_up_to("one".into(), item(), chapter("2", "3")).unwrap();
        assert_eq!((entry(&core).unread_count, unread_in_list()), (Some(10), 10));
        assert_eq!(caught_up_tracking(entry(&core)).unwrap(), at(Some("3"), "5"));
        // Without a volume, the tracker's own count is what its users expect.
        core.set_tracking("one".into(), item(), Some(at(None, "3"))).unwrap();
        assert_eq!(caught_up_tracking(entry(&core)).unwrap(), at(None, "21"));
        core.set_tracking("one".into(), item(), caught_up_tracking(entry(&core))).unwrap();
        assert_eq!(unread(&core), (Some(0), 0));

        // The first volume has no chapter 9, so this user counts like the tracker.
        let core = core_reading(false, at(None, "9"));
        core.store.update_item("one", SeriesItem { chapter: Some("21".into()), ..item() }).unwrap();
        check(&core, &chapters(&[8, 9, 4]));
        assert_eq!((entry(&core).volumes, unread(&core)), (None, (Some(12), 1)));
    }

    #[test]
    fn downloads_of_read_volumes_are_not_the_next_chapters() {
        let core = core_reading(true, at(Some("2"), "1"));
        check(&core, &chapters(&[3, 3]));
        core.set_series_options("one".into(), "a".into(), crate::SeriesOptions { auto_download: crate::AutoDownload::Next3, ..Default::default() }).unwrap();
        let looks_for_chapters = |downloaded: [&str; 2]| {
            core.store.db().execute("DELETE FROM downloads", []).unwrap();
            for id in downloaded {
                let download = json!({ "tracker": "one", "item": item(), "chapter": crate::Chapter { id: id.into(), number: Some(id[4..].into()), ..Default::default() } }).to_string();
                core.store.db().execute("INSERT INTO downloads (tracker, series, chapter, download) VALUES ('one', 'a', ?1, ?2)", [id, download.as_str()]).unwrap();
            }
            core.queue_auto_downloads("one".into()).unwrap();
            let jobs = core.store.jobs(None).unwrap();
            core.store.remove_jobs(jobs.iter().map(|job| job.id)).unwrap();
            jobs.iter().any(|job| job.series == "a")
        };
        assert_eq!((looks_for_chapters(["v1 c2", "v1 c3"]), looks_for_chapters(["v2 c2", "v2 c3"])), (true, false));
    }

    #[test]
    fn the_first_restart_is_news_and_continuous_progress_stays() {
        let core = core_reading(true, at(Some("1"), "3"));
        check(&core, &chapters(&[3]));
        core.mark_library_notified("one").unwrap();
        assert_eq!((news(&core), unread(&core)), (vec![], (Some(0), 0)));
        check(&core, &chapters(&[3, 1]));
        assert_eq!((news(&core).len(), unread(&core)), (1, (Some(1), 1)));
        // Someone who counts on from one volume to the next keeps the plain numbers.
        core.set_tracking("one".into(), item(), Some(at(None, "4"))).unwrap();
        assert_eq!((entry(&core).volumes, unread(&core)), (None, (Some(0), 0)));
    }

    #[test]
    fn locked_chapters_of_a_new_volume_wait() {
        let core = core_reading(true, at(Some("2"), "2"));
        check(&core, &chapters(&[3, 2]));
        core.mark_library_notified("one").unwrap();
        let mut list = chapters(&[3, 2, 1]);
        list[0].name = "🔒".into();
        check(&core, &list);
        assert_eq!((news(&core), unread(&core)), (vec![], (Some(0), 0)));
        check(&core, &chapters(&[3, 2, 1]));
        assert_eq!((news(&core).len(), unread(&core)), (1, (Some(1), 1)));
        let days = core.new_releases("one".into(), None, 0).unwrap();
        let row = &days[0].rows[0];
        assert_eq!((row.text.as_str(), row.is_read), ("Vol. 3, Chapter 1", false));
        assert_eq!(row.chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["v3 c1"]);
    }

    fn position(core: &Vendetta) -> (Option<String>, Option<String>) {
        let tracking = entry(core).tracking;
        (tracking.volume, tracking.chapter)
    }
    fn chapter(volume: &str, number: &str) -> crate::Chapter {
        crate::Chapter { id: format!("v{volume} c{number}"), volume: Some(volume.into()), number: Some(number.into()), ..Default::default() }
    }

    #[test]
    fn marking_as_read_never_lowers_a_chapter_that_counts_on() {
        // Higher than in any volume: only the plain numbers are compared.
        let core = core_reading(true, at(Some("4"), "45"));
        check(&core, &chapters(&[12, 12, 12, 12]));
        core.mark_library_notified("one").unwrap();
        check(&core, &chapters(&[12, 12, 12, 12, 1]));
        assert_eq!((news(&core), unread(&core), caught_up_tracking(entry(&core))), (vec![], (Some(0), 0), None));
        let _no_tracker_to_send_to = block_on(core.mark_notified_chapters_read("one".into(), "a".into(), "v5 c1".into()));
        assert_eq!(position(&core), (Some("4".into()), Some("45".into())));

        // The second volume could have chapter 15, but the user can't be there in the first one.
        for volume in [None, Some("1")] {
            let open = || {
                let core = core_reading(true, at(volume, "15"));
                check(&core, &chapters(&[10, 20, 3]));
                assert_eq!(unread(&core), (Some(23), 1));
                core
            };
            let core = open();
            let _no_tracker_to_send_to = block_on(core.mark_notified_chapters_read("one".into(), "a".into(), "v3 c3".into()));
            assert_eq!((position(&core), unread(&core)), ((volume.map(Into::into), Some("15".into())), (Some(0), 0)), "notification");
            let core = open();
            core.set_tracking("one".into(), item(), caught_up_tracking(entry(&core))).unwrap();
            assert_eq!((position(&core), unread(&core)), ((Some("3".into()), Some("15".into())), (Some(0), 0)), "selected series");
        }
    }

    #[test]
    fn reading_a_later_volume_never_lowers_a_chapter_that_counts_on() {
        for knows_volumes in [true, false] {
            let core = core_reading(true, at(None, "15"));
            check(&core, &chapters(&[10, 20, 3]));
            if !knows_volumes {
                core.store.save_released("one", "a", &Released::default()).unwrap();
            }
            assert!(core.finish_chapter("one".into(), item(), chapter("3", "1"), false).unwrap().is_saved);
            assert_eq!(position(&core), (None, Some("15".into())));
            core.mark_read_up_to("one".into(), item(), chapter("3", "2")).unwrap();
            assert_eq!(position(&core), (None, Some("15".into())), "up to a chapter");
            let list = core.cached_chapters("one".into(), "a".into(), "en".into()).unwrap().value;
            assert_eq!(core.chapter_list("one".into(), "a".into(), list, ChapterListOptions::default()).unwrap().unread_ids, ["v3 c3"]);
            core.mark_read_up_to("one".into(), item(), chapter("2", "16")).unwrap();
            assert_eq!(position(&core), (Some("2".into()), Some("16".into())), "a higher number is progress");
            core.finish_chapter("one".into(), item(), chapter("3", "1"), false).unwrap();
            assert_eq!(position(&core), (Some("3".into()), Some("1".into())), "the tracker counts like the source now");
            core.set_tracking("one".into(), item(), Some(at(None, "2"))).unwrap();
            assert_eq!(position(&core), (None, Some("2".into())), "set by hand");
        }
    }

    #[test]
    fn linked_trackers_can_count_differently() {
        let core = core_reading(true, at(Some("2"), "20"));
        install_tracker_with(&core, "two", json!({ "statuses": ["reading"], "volumes": true }));
        for tracker in ["one", "two"] {
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
            core.store.save_account(tracker, &crate::Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        check(&core, &chapters(&[10, 20, 3]));
        core.store.save_edit("two", item(), Some(at(Some("2"), "30"))).unwrap();
        core.store.link_series(("one", &item()), ("two", &item())).unwrap();
        core.finish_chapter("one".into(), item(), chapter("3", "1"), false).unwrap();
        let tracking = |tracker: &str| core.tracking_of(tracker, "a").unwrap().unwrap();
        assert_eq!((tracking("one"), tracking("two")), (at(Some("3"), "1"), at(Some("2"), "30")));
        for main in [None, Some("one"), Some("two")] {
            assert_eq!(core.tracker_differences(main.map(Into::into)).unwrap(), [], "{main:?}");
        }
        // One that counts like the source gets the progress as before.
        core.store.save_edit("two", item(), Some(at(Some("2"), "20"))).unwrap();
        assert_eq!(core.tracker_differences(None).unwrap().len(), 1);
        core.finish_chapter("one".into(), item(), chapter("3", "2"), false).unwrap();
        assert_eq!(tracking("two"), at(Some("3"), "2"));
    }

    #[test]
    fn the_first_chapter_that_opens_is_news() {
        let locked = |count: u32| chapters(&[count]).into_iter().map(|c| SourceChapter { name: "🔒".into(), ..c }).collect::<Vec<_>>();
        let unread_entry = || Tracking { status: TrackingStatus::Reading, ..Default::default() };
        let open_one = || { let mut list = locked(3); list[2].name.clear(); list };
        for opens_series in [false, true] {
            let core = core_reading(true, unread_entry());
            check(&core, &locked(3));
            if opens_series { core.mark_series_notified("one", "a").unwrap() } else { core.mark_library_notified("one").unwrap() }
            assert_eq!(news(&core), []);
            check(&core, &open_one());
            assert_eq!(news(&core), [("Chapter 1 is out".to_owned(), Some("1".to_owned()))]);
            core.mark_library_notified("one").unwrap();
            // If all are locked again for a while, the first one isn't new again.
            check(&core, &locked(3));
            core.mark_library_notified("one").unwrap();
            check(&core, &open_one());
            assert_eq!(news(&core), []);
        }
        let core = core_reading(true, unread_entry());
        core.mark_library_notified("one").unwrap();
        check(&core, &chapters(&[3]));
        assert_eq!(news(&core), [], "the first check of a series");
    }

    #[test]
    fn series_on_this_device_notice_new_volumes() {
        let core = Fixture::new().open();
        let series = crate::all_sources::series_id(link().backend, "s", "m");
        let item = SeriesItem { id: series.clone(), title: "A".into(), ..Default::default() };
        core.store.cache_source_links(&[(series.clone(), link())]).unwrap();
        core.set_tracking(BUILT_IN.into(), item, Some(at(Some("2"), "2"))).unwrap();
        let save = |volumes: &[u32]| core.save_latest_chapter(&series, &[(link(), chapters(volumes))]).unwrap();
        assert!(save(&[3, 2]) && !save(&[3, 2]));
        core.mark_library_notified(BUILT_IN).unwrap();
        assert!(save(&[3, 2, 1]), "the highest number is still 3");
        let entry = || core.library(BUILT_IN.into()).unwrap().remove(0);
        assert_eq!((entry().unread_count, entry().item.chapter.as_deref()), (Some(1), Some("3")));
        assert_eq!(core.notified_chapters(BUILT_IN).unwrap()[&series], KnownChapter::InVolume(2.0, 2.0));

        core.mark_chapters_read(BUILT_IN.into(), entry().item, vec![crate::NamedChapter { id: "v3 c1".into(), name: String::new() }]).unwrap();
        assert_eq!(entry().unread_count, Some(0));
        core.change_tracking(BUILT_IN.into(), vec![crate::TrackingChange { item: entry().item, tracking: Some(at(Some("2"), "1")) }]).unwrap();
        assert_eq!(entry().unread_count, Some(2), "back by hand");
    }
}
