//! Compares linked series between trackers and copies the progress from one to the others.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::all_sources::BUILT_IN;
use crate::library::text_search::{NameKey, parse_number};
use crate::library::undo::Undo;
use crate::model::SeriesItem;
use crate::series::chapter_numbers::is_date_number;
use crate::store::begin_action;
use crate::t;
use crate::{CoreError, LibraryEntry, Result, Tracker, Tracking, TrackingOptions, Vendetta};

/// A series whose progress differs between its trackers.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackerDifference {
    /// The id of the group of linked series.
    pub id: String,
    pub title: String,
    pub cover: Option<String>,
    /// The changes that would make the trackers equal.
    pub changes: Vec<TrackerChange>,
}
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackerChange {
    /// The tracker's name.
    pub name: String,
    pub icon_path: Option<String>,
    /// Such as "Reading · Chapter 54".
    pub before: String,
    pub after: String,
}

struct TrackingChange {
    tracker: String,
    item: SeriesItem,
    before: Option<Tracking>,
    after: Tracking,
}

impl Tracking {
    /// Such as "Reading · Chapter 54 · ★ 8".
    pub(crate) fn summary(&self) -> String {
        let chapter = self.chapter.clone().map(t::chapters::chapter);
        [Some(self.status.label()), chapter, self.score.map(|s| format!("★\u{a0}{s}"))].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }
}

/// Whole chapters are equal to parts of them, because some trackers only store whole numbers.
pub(crate) fn is_same_chapter(a: &Option<String>, b: &Option<String>) -> bool {
    let [x, y] = [a, b].map(|label| label.as_deref().map_or(Some(0.0), |l| parse_number(Some(l))));
    match (x, y) {
        (Some(x), Some(y)) => x == y || x.floor() == y.floor() && (x.fract() == 0.0 || y.fract() == 0.0),
        _ => a == b,
    }
}

/// The tracking with its score on a scale up to 10.
fn with_score_on_ten(tracking: &Tracking, options: &TrackingOptions) -> Tracking {
    let max_score = options.score.as_ref().map_or(10.0, |s| s.max);
    Tracking { score: tracking.score.map(|s| s * 10.0 / max_score), ..tracking.clone() }
}

/// `current` with the progress of `source`, whose score goes up to 10. `source_options` and `score_options` belong to the trackers that the
/// progress and the score come from. Notes, lists and dates of `current` stay. Only the library on this device `accepts_dates` as chapters.
/// `counts_on` says whether the numbers of a tracking go on from one volume to the next although those of the sources start again.
fn with_progress_of(
    source: &Tracking, source_options: &TrackingOptions, score_options: &TrackingOptions, current: Option<&Tracking>, options: &TrackingOptions, accepts_dates: bool,
    counts_on: impl Fn(&Tracking) -> Result<bool>,
) -> Result<Tracking> {
    let target = source.clone().fitted_to(options);
    // Notes and lists of one tracker aren't copied to a new entry on another.
    let Some(existing) = current.cloned() else { return Ok(Tracking { note: None, lists: vec![], ..target.without_date_number(None) }) };
    // Values that a tracker can't store exactly aren't a difference.
    let has_same_status = existing.status == target.status || existing.clone().fitted_to(source_options).status == source.status;
    let has_same_score = target.score.is_none() || existing.score == target.score || existing.score.is_some() && with_score_on_ten(&existing, options).fitted_to(score_options).score == source.clone().fitted_to(score_options).score;
    // A tracker keeps its higher chapter where the numbers start again in a later volume, unless it counts like the sources.
    let is_kept = |t: &Tracking, options: &TrackingOptions, other: &Tracking| {
        let is_later = other.is_in_later_volume(Some(t).filter(|_| options.volumes)) && t.has_higher_chapter(other);
        Ok::<_, CoreError>(is_later && (!options.volumes || counts_on(t)?))
    };
    // A date can't be compared with a number, and isn't sent to trackers.
    let is_date = is_date_number(source.chapter.as_deref());
    let is_incomparable = is_date != is_date_number(existing.chapter.as_deref()) || is_date && !accepts_dates;
    let has_same_chapter = is_same_chapter(&source.chapter, &existing.chapter) || is_incomparable || is_kept(&existing, options, source)? || is_kept(source, source_options, &existing)?;
    if has_same_status && has_same_score && has_same_chapter {
        return Ok(existing);
    }
    let (chapter, volume) = if has_same_chapter { (existing.chapter, existing.volume) } else { (target.chapter, target.volume) };
    Ok(Tracking {
        status: if has_same_status { existing.status } else { target.status },
        score: if has_same_score { existing.score } else { target.score },
        chapter,
        volume,
        started_at: existing.started_at.or(target.started_at),
        finished_at: existing.finished_at.or(target.finished_at),
        rereads: existing.rereads.max(target.rereads),
        ..existing
    })
}

/// An entry and the chapter offset of its tracker.
type EntryWithOffset<'a> = (&'a LibraryEntry, i32);

/// The entry with the most progress, or of equal ones the one that changed last.
fn most_advanced<'a>(entries: impl Iterator<Item = EntryWithOffset<'a>>) -> Option<EntryWithOffset<'a>> {
    entries.reduce(|a, b| {
        let progress_there = a.0.tracking.clone().with_offset(b.1 - a.1);
        let is_same = progress_there.as_ref().is_some_and(|t| is_same_chapter(&t.chapter, &b.0.tracking.chapter));
        // A date says nothing about how far the user is in comparison with a number.
        let [is_date, is_date_there] = [a, b].map(|(e, _)| is_date_number(e.tracking.chapter.as_deref()));
        if is_date != is_date_there {
            let (date, other) = if is_date { (a, b) } else { (b, a) };
            return if parse_number(other.0.tracking.chapter.as_deref()).is_some_and(|n| n > 0.0) { other } else { date };
        }
        // There is no chapter if the entry hasn't reached the chapter where the other tracker starts.
        let is_more_advanced = progress_there.map_or(b.0.tracking.chapter.is_some(), |t| b.0.tracking.is_ahead_of(&t));
        if is_more_advanced || is_same && b.0.updated_at > a.0.updated_at { b } else { a }
    })
}

#[uniffi::export]
impl Vendetta {
    /// The trackers whose libraries can be compared: those with an account and the app's own.
    pub fn comparable_trackers(&self) -> Result<Vec<Tracker>> {
        Ok(self.trackers()?.into_iter().filter(|t| t.tracking.is_some() && (t.is_built_in || t.account.is_some())).collect())
    }
    /// Linked series with different progress. `main` is the tracker with the right progress; without it, the most advanced one counts.
    pub fn tracker_differences(&self, main: Option<String>) -> Result<Vec<TrackerDifference>> {
        let trackers: HashMap<_, _> = self.comparable_trackers()?.into_iter().map(|t| (t.id.clone(), t)).collect();
        let not_in_library = || t::trackers::NOT_IN_THE_LIBRARY.get().to_owned();
        let apart = self.restricted_series()?;
        let visible = self.find_differences(main.as_deref())?.into_iter().filter(|(_, changes)| !self.is_locked(&apart, &changes[0].tracker, &changes[0].item.id));
        let mut differences: Vec<_> = visible.filter_map(|(id, changes)| {
            let item = self.with_display_details(&changes[0].tracker, changes[0].item.clone()).ok()?;
            let changes = changes.into_iter().map(|c| TrackerChange {
                name: if c.tracker == BUILT_IN { t::everything::THIS_DEVICE.get().to_owned() } else { trackers[&c.tracker].name.clone() },
                icon_path: trackers[&c.tracker].icon_path.clone(),
                before: c.before.map_or_else(not_in_library, |t| t.summary()),
                after: c.after.summary(),
            }).collect();
            Some(TrackerDifference { id, title: item.title, cover: item.cover, changes })
        }).collect();
        differences.sort_by_cached_key(|d| NameKey::of_title(&d.title));
        Ok(differences)
    }
    /// Applies the changes from `tracker_differences` for the series with these ids. Call `sync` for every tracker afterwards.
    pub fn resolve_tracker_differences(&self, main: Option<String>, ids: Vec<String>) -> Result<Option<Arc<Undo>>> {
        let action = begin_action()?;
        let mut did_change = false;
        for (id, changes) in self.find_differences(main.as_deref())? {
            if !ids.contains(&id) {
                continue;
            }
            for TrackingChange { tracker, item, after, .. } in changes {
                // The new status must not set dates: the series wasn't finished today, only compared.
                self.clear_unread_if_completed(&tracker, &item.id, Some(&after))?;
                if tracker == BUILT_IN { self.save_local_tracking(item, Some(after))? } else { self.store.save_edit(&tracker, item, Some(after))? }
                did_change = true;
            }
        }
        Ok(did_change.then(|| Undo::for_action(&action, t::undo::changed_series(ids.len() as u64))))
    }
    /// Series on `tracker` that aren't linked to a series on `other`.
    pub fn unlinked_series(&self, tracker: String, other: String) -> Result<Vec<LibraryEntry>> {
        let apart = self.restricted_series()?;
        Ok(self.unlinked_entries(&tracker, &other)?.into_iter().filter(|e| !self.is_locked(&apart, &tracker, &e.item.id)).collect())
    }
}

impl Vendetta {
    pub(crate) fn unlinked_entries(&self, tracker: &str, other: &str) -> Result<Vec<LibraryEntry>> {
        let mut groups: HashMap<i64, Vec<(String, String)>> = HashMap::new();
        for (series, tracker, id) in self.store.all_linked_ids()? {
            groups.entry(series).or_default().push((tracker, id));
        }
        let linked: std::collections::HashSet<_> = groups.into_values().filter(|group| group.iter().any(|(t, _)| *t == other)).flatten().collect();
        let is_linked = |id: &String| linked.contains(&self.resolve_series(tracker.to_owned(), id.clone()));
        let is_from_other = |id: &String| self.resolve_series(tracker.to_owned(), id.clone()).0 == other;
        Ok(self.library(tracker.to_owned())?.into_iter().filter(|e| !std::iter::once(&e.item.id).chain(&e.other_ids).any(|id| is_linked(id) || is_from_other(id))).collect())
    }
    fn find_differences(&self, main: Option<&str>) -> Result<Vec<(String, Vec<TrackingChange>)>> {
        let mut trackers = self.comparable_trackers()?;
        // The library on this device has volumes, although they can't be edited there.
        trackers.iter_mut().filter(|t| t.is_built_in).filter_map(|t| t.tracking.as_mut()).for_each(|options| options.volumes = true);
        let options: HashMap<&str, &TrackingOptions> = trackers.iter().filter_map(|t| Some((t.id.as_str(), t.tracking.as_ref()?))).collect();
        let (mut entries, mut offsets, mut removed) = (HashMap::new(), HashMap::new(), HashSet::new());
        for tracker in options.keys() {
            for (series, o) in self.store.all_series_options(tracker)? {
                if o.removed_from.iter().any(|t| t == tracker) {
                    removed.insert((*tracker, series.clone()));
                }
                offsets.insert((*tracker, series), o.chapter_offset);
            }
            entries.extend(self.store.library(tracker)?.into_iter().map(|e| ((*tracker, e.item.id.clone()), e)));
        }
        let mut groups: BTreeMap<i64, Vec<(&str, SeriesItem)>> = BTreeMap::new();
        for (series, twin) in self.store.all_linked_series()? {
            if let Some((tracker, _)) = options.get_key_value(twin.tracker.as_str()) {
                groups.entry(series).or_default().push((*tracker, twin.item));
            }
        }
        let mut differences = vec![];
        for (series, linked) in groups {
            let entries_of_group: Vec<_> = linked.iter().filter_map(|(t, item)| Some((*t, entries.get(&(*t, item.id.clone()))?))).collect();
            let offsets = |tracker: &str, series: &str| offsets.get(&(tracker, series.to_owned())).copied().unwrap_or(0);
            let main_entry = main.and_then(|main| entries_of_group.iter().find(|(t, _)| *t == main)).map(|(t, e)| (*e, offsets(t, &e.item.id)));
            let Some((source, source_offset)) = main_entry.or_else(|| most_advanced(entries_of_group.iter().map(|(t, e)| (*e, offsets(t, &e.item.id))))) else { continue };
            let Some((source_tracker, _)) = entries_of_group.iter().find(|(_, e)| std::ptr::eq(*e, source)) else { continue };
            let (mut reference, mut score_tracker) = (with_score_on_ten(&source.tracking, options[source_tracker]), *source_tracker);
            if main_entry.is_none() || reference.score.is_none() {
                // The most advanced entry isn't necessarily the one with the right score.
                let last_scored = entries_of_group.iter().filter(|(_, e)| e.tracking.score.is_some()).max_by(|(_, a), (_, b)| a.updated_at.cmp(&b.updated_at));
                if let Some((t, e)) = last_scored {
                    (reference.score, score_tracker) = (with_score_on_ten(&e.tracking, options[t]).score, *t);
                }
            }
            let mut changes = vec![];
            for (tracker, item) in linked {
                let before = entries.get(&(tracker, item.id.clone())).map(|e| e.tracking.clone());
                let Some(reference) = reference.clone().with_offset(offsets(tracker, &item.id) - source_offset) else { continue };
                let after = with_progress_of(&reference, options[source_tracker], options[score_tracker], before.as_ref(), options[tracker], tracker == BUILT_IN, |t| self.counts_on(tracker, &item.id, t))?;
                // Series from sources can be linked without being in the library, and what the user removed from one tracker stays out of it.
                if before.is_none() && (tracker == BUILT_IN || removed.contains(&(tracker, item.id.clone()))) {
                    continue;
                }
                // A private series isn't added to a tracker that can't hide it.
                if before.as_ref() != Some(&after) && !(before.is_none() && reference.is_private && !after.is_private) {
                    changes.push(TrackingChange { tracker: tracker.to_owned(), item, before, after });
                }
            }
            if !changes.is_empty() {
                differences.push((series.to_string(), changes));
            }
        }
        Ok(differences)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::trackers::manifest::Manifest;
    use crate::{Account, CategoryRule, TrackingStatus};
    use TrackingStatus::*;
    use serde_json::json;

    /// Installs a tracker with these tracking options.
    pub(crate) fn install_tracker_with(core: &Vendetta, tracker: &str, tracking: serde_json::Value) {
        let manifest = json!({ "formatVersion": 1, "id": tracker, "name": tracker, "version": "1.0.0", "minAppVersion": "0.1.0", "hosts": [], "tracking": tracking,
            "theme": { "light": "a", "dark": "a", "variants": [{ "id": "a", "name": "A", "dark": true, "colors": {} }] } });
        core.manifests.lock().unwrap().insert(tracker.into(), Manifest::parse(&manifest.to_string()).unwrap());
    }
    /// `one` stores everything. `two` has scores up to 100 in steps of 10, whole chapters only, and no rereads.
    fn open_signed_in() -> Arc<Vendetta> {
        let core = Fixture::new().open();
        install_tracker_with(&core, "one", json!({ "statuses": ["reading", "completed", "planned", "rereading"], "score": { "min": 0, "max": 10, "step": 0.5 }, "keeps": ["private"] }));
        install_tracker_with(&core, "two", json!({ "statuses": ["reading", "completed", "planned"], "score": { "min": 0, "max": 100, "step": 10 } }));
        for tracker in ["one", "two"] {
            core.store.save_tracker(tracker, "1.0.0", "", "", "").unwrap();
            core.store.save_account(tracker, &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        core
    }
    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: format!("Series {id}"), ..Default::default() }
    }
    fn tracking(status: TrackingStatus, chapter: &str, score: Option<f64>) -> Tracking {
        Tracking { status, chapter: Some(chapter.to_owned()).filter(|c| !c.is_empty()), score, ..Default::default() }
    }
    /// As if both entries had been changed on the websites.
    fn link_with(core: &Vendetta, id: &str, one: Tracking, two: Option<Tracking>) {
        core.store.link_series(("one", &item(id)), ("two", &item(id))).unwrap();
        core.store.save_edit("one", item(id), Some(one)).unwrap();
        core.store.save_edit("two", item(id), two).unwrap();
    }
    fn listed_differences(core: &Vendetta, main: Option<&str>) -> Vec<(String, String, String, String)> {
        let all = core.tracker_differences(main.map(str::to_owned)).unwrap();
        all.into_iter().flat_map(|d| d.changes.into_iter().map(move |c| (d.title.clone(), c.name, c.before, c.after))).collect()
    }
    fn row(title: &str, name: &str, before: &str, after: &str) -> (String, String, String, String) {
        (title.into(), name.into(), before.into(), after.into())
    }

    #[test]
    fn values_a_tracker_cannot_store_are_no_difference() {
        let core = open_signed_in();
        link_with(&core, "a", tracking(Rereading, "10.5", Some(7.5)), Some(tracking(Reading, "10", Some(80.0))));
        link_with(&core, "b", tracking(Reading, "3", None), Some(tracking(Reading, "3", None)));
        for main in [None, Some("one"), Some("two")] {
            assert_eq!(listed_differences(&core, main), [], "{main:?}");
        }
        link_with(&core, "a", tracking(Rereading, "11.5", Some(7.5)), Some(tracking(Reading, "10", Some(80.0))));
        assert_eq!(listed_differences(&core, None), [row("Series a", "two", "Reading · Chapter 10 · ★\u{a0}80", "Reading · Chapter 11.5 · ★\u{a0}80")]);
    }

    #[test]
    fn dates_and_numbers_are_no_difference() {
        let core = open_signed_in();
        link_with(&core, "a", tracking(Reading, "20240131", None), Some(tracking(Reading, "10", None)));
        for main in [None, Some("one"), Some("two")] {
            assert_eq!(listed_differences(&core, main), [], "{main:?}");
        }
        link_with(&core, "a", tracking(Reading, "20240131", None), None);
        assert_eq!(listed_differences(&core, None), [row("Series a", "two", "Not in the library", "Reading")]);
    }

    #[test]
    fn a_date_hides_no_difference_between_other_trackers() {
        let core = open_signed_in();
        let set_here = |chapter: &str| {
            core.store.link_series((BUILT_IN, &item("a")), ("one", &item("a"))).unwrap();
            core.store.save_edit(BUILT_IN, item("a"), Some(tracking(Reading, chapter, None))).unwrap();
        };
        link_with(&core, "a", tracking(Reading, "10", None), Some(tracking(Reading, "15", None)));
        set_here("20240131");
        assert_eq!(listed_differences(&core, None), [row("Series a", "one", "Reading · Chapter 10", "Reading · Chapter 15")]);
        // A series that wasn't started there isn't ahead.
        link_with(&core, "a", tracking(Planned, "", None), Some(tracking(Planned, "0", None)));
        assert_eq!(listed_differences(&core, None), [row("Series a", "one", "Plan to Read", "Reading"), row("Series a", "two", "Plan to Read · Chapter 0", "Reading · Chapter 0")]);
    }

    #[test]
    fn different_dates_on_trackers_are_no_difference() {
        let core = open_signed_in();
        link_with(&core, "a", tracking(Reading, "20240131", None), Some(tracking(Reading, "20240207", None)));
        for main in [None, Some("one"), Some("two")] {
            assert_eq!(listed_differences(&core, main), [], "{main:?}");
        }
        // The library on this device stores them.
        core.store.link_series((BUILT_IN, &item("a")), ("one", &item("a"))).unwrap();
        core.store.save_edit(BUILT_IN, item("a"), Some(tracking(Reading, "20240131", None))).unwrap();
        assert_eq!(listed_differences(&core, None), [row("Series a", "This Device", "Reading · Chapter 20240131", "Reading · Chapter 20240207")]);
    }

    #[test]
    fn the_most_advanced_or_the_main_tracker_counts() {
        let core = open_signed_in();
        link_with(&core, "a", tracking(Reading, "5", Some(9.0)), Some(tracking(Completed, "20", None)));
        link_with(&core, "b", tracking(Planned, "0", None), None);
        let missing = row("Series b", "two", "Not in the library", "Plan to Read · Chapter 0");
        assert_eq!(listed_differences(&core, None), [
            row("Series a", "one", "Reading · Chapter 5 · ★\u{a0}9", "Completed · Chapter 20 · ★\u{a0}9"),
            row("Series a", "two", "Completed · Chapter 20", "Completed · Chapter 20 · ★\u{a0}90"),
            missing.clone(),
        ]);
        assert_eq!(listed_differences(&core, Some("one")), [row("Series a", "two", "Completed · Chapter 20", "Reading · Chapter 5 · ★\u{a0}90"), missing.clone()]);

        // Only the selected series change, and all changes can be undone.
        let id_of_a = core.tracker_differences(None).unwrap()[0].id.clone();
        let undo = core.resolve_tracker_differences(None, vec![id_of_a]).unwrap().unwrap();
        assert_eq!(listed_differences(&core, None), [missing]);
        let entry = core.tracking_of("two", "a").unwrap().unwrap();
        assert_eq!((entry.status, entry.score), (Completed, Some(90.0)));
        core.undo(undo).unwrap();
        assert_eq!(core.tracking_of("one", "a").unwrap(), Some(tracking(Reading, "5", Some(9.0))));
        assert_eq!(listed_differences(&core, None).len(), 3);
    }

    #[test]
    fn resolving_differences_adds_no_rereads_or_dates() {
        let core = open_signed_in();
        for tracker in ["one", "two"] {
            install_tracker_with(&core, tracker, json!({ "statuses": ["reading", "rereading", "completed"], "keeps": ["startedAt", "finishedAt", "rereads"] }));
        }
        let completed_once = |id: &str| Tracking { rereads: Some(1), ..tracking(Completed, id, None) };
        link_with(&core, "a", completed_once("50"), Some(Tracking { status: Rereading, ..completed_once("10") }));
        link_with(&core, "b", tracking(Completed, "50", None), Some(tracking(Reading, "10", None)));
        core.mark_chapters_unread("two".into(), "a".into(), vec!["c40".into()]).unwrap();
        let ids = core.tracker_differences(None).unwrap().into_iter().map(|d| d.id).collect();
        let undo = core.resolve_tracker_differences(None, ids).unwrap().unwrap();
        let tracking_on_two = |id: &str| core.tracking_of("two", id).unwrap().unwrap();
        assert_eq!((tracking_on_two("a"), tracking_on_two("b")), (completed_once("50"), tracking(Completed, "50", None)), "neither read once more nor finished today");
        let marked_unread = || core.chapters_marked_unread("two".into(), "a".into()).unwrap();
        assert_eq!(marked_unread(), Vec::<String>::new());
        core.undo(undo).unwrap();
        assert_eq!(marked_unread(), ["c40"]);
    }

    #[test]
    fn chapter_offsets_are_no_difference() {
        let core = open_signed_in();
        core.set_chapter_offset("two".into(), "a".into(), 0, 100).unwrap();
        link_with(&core, "a", tracking(Reading, "5", None), Some(tracking(Reading, "105", None)));
        assert_eq!(listed_differences(&core, None), []);
        link_with(&core, "a", tracking(Reading, "5", None), Some(tracking(Reading, "103", None)));
        assert_eq!(listed_differences(&core, None), [row("Series a", "two", "Reading · Chapter 103", "Reading · Chapter 105")]);
        // The first season isn't over.
        link_with(&core, "a", tracking(Planned, "", None), Some(tracking(Reading, "40", None)));
        assert_eq!(listed_differences(&core, None), []);
    }

    #[test]
    fn private_series_are_not_added_to_public_trackers() {
        let core = open_signed_in();
        link_with(&core, "a", Tracking { is_private: true, ..tracking(Reading, "5", None) }, None);
        assert_eq!(listed_differences(&core, None), []);
        link_with(&core, "a", Tracking { is_private: true, ..tracking(Reading, "5", None) }, Some(tracking(Reading, "3", None)));
        assert_eq!(listed_differences(&core, None).len(), 1, "it is there already");
    }

    #[test]
    fn unlinked_series_are_listed() {
        let core = open_signed_in();
        link_with(&core, "a", tracking(Reading, "5", None), Some(tracking(Reading, "5", None)));
        core.store.save_edit("one", item("b"), Some(tracking(Reading, "1", None))).unwrap();
        let missing = |tracker: &str, other: &str| core.unlinked_series(tracker.into(), other.into()).unwrap().into_iter().map(|e| e.item.title).collect::<Vec<_>>();
        assert_eq!(missing("one", "two"), ["Series b"]);
        assert_eq!(missing("two", "one"), Vec::<String>::new());
    }

    #[test]
    fn locked_series_are_not_listed() {
        let core = open_signed_in();
        link_with(&core, "a", tracking(Reading, "5", None), Some(tracking(Reading, "3", None)));
        core.store.save_edit("one", item("b"), Some(tracking(Reading, "1", None))).unwrap();
        let counts = || (listed_differences(&core, None).len(), core.unlinked_series("one".into(), "two".into()).unwrap().len());
        assert_eq!(counts(), (1, 1));
        core.add_category("one".into(), "Locked".into()).unwrap();
        core.set_category_membership("one".into(), "Locked".into(), vec!["a".into(), "b".into()], true).unwrap();
        core.set_category_rule("one".into(), "Locked".into(), CategoryRule::Locked).unwrap();
        assert_eq!(counts(), (0, 0));
        assert_eq!(core.unlinked_entries("one", "two").unwrap().len(), 1, "linking goes on");
    }
}
