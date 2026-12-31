//! The details of a tracked series besides status and progress: dates, rereads, notes and lists.

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::library::text_search::parse_number;
use crate::library::{LibraryEntry, Tracking, TrackingStatus, changed_value};
use crate::series::chapter_numbers::is_date_number;
use crate::series::chapter_tiles::number_as_date;
use crate::t;
use crate::{Result, TrackingOptions, Vendetta};

/// A field that a tracker can support besides status and progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum TrackingField {
    StartedAt,
    FinishedAt,
    Rereads,
    Note,
    Private,
    Lists,
    Priority,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    Low,
    Medium,
    High,
}

#[uniffi::export]
impl Priority {
    pub fn label(&self) -> String {
        match self {
            Self::Low => t::library::LOW.get(),
            Self::Medium => t::library::MEDIUM.get(),
            Self::High => t::library::HIGH.get(),
        }
        .to_owned()
    }
}

/// What the form for a series in the library needs to know.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackingDetails {
    pub options: TrackingOptions,
    /// The tracker that has the series. In a merged library, the series belong to different trackers.
    pub tracker_name: String,
    /// The cached names of the user's custom lists on the tracker.
    pub lists: Vec<String>,
    /// The chapter that the user started with, or 0.
    pub first_chapter: u32,
    /// The difference between the tracker's and the source's chapter numbers. `None` in the built-in library, where the source is the tracker.
    pub chapter_offset: Option<i32>,
    /// The last read date, or "None", if the numbers of the chapters are dates. The tracker doesn't get them, and nobody can count on from one.
    pub last_read_date: Option<String>,
}

impl Tracking {
    /// Converts the score from a scale of 10 to the tracker's scale, and removes unsupported fields.
    pub(crate) fn fitted_to(self, options: &TrackingOptions) -> Self {
        let score = self.score.and_then(|s| {
            let scale = options.score.as_ref()?;
            Some((s / 10.0 * scale.max / scale.step).round() * scale.step).map(|s| s.clamp(scale.min, scale.max))
        });
        Self { score, ..self }.without_unsupported(options)
    }
    /// Removes the fields that the tracker doesn't support.
    pub(crate) fn without_unsupported(self, options: &TrackingOptions) -> Self {
        let supports = |field| options.keeps.contains(&field);
        Self {
            status: match self.status {
                TrackingStatus::Rereading if !options.statuses.contains(&TrackingStatus::Rereading) => TrackingStatus::Reading,
                s => s,
            },
            started_at: self.started_at.filter(|_| supports(TrackingField::StartedAt)),
            finished_at: self.finished_at.filter(|_| supports(TrackingField::FinishedAt)),
            rereads: self.rereads.filter(|_| supports(TrackingField::Rereads)),
            note: self.note.filter(|_| supports(TrackingField::Note)),
            is_private: self.is_private && supports(TrackingField::Private),
            lists: if supports(TrackingField::Lists) { self.lists } else { vec![] },
            priority: self.priority.filter(|_| supports(TrackingField::Priority)),
            ..self
        }
    }

    /// Fills the details from `remote`, with the changes from `base` to `desired`.
    pub(crate) fn with_merged_details(self, base: &Self, desired: &Self, remote: &Self) -> Self {
        // A date that is only on the tracker is kept, because the date here can be filled in automatically.
        let date = |get: fn(&Self) -> &Option<String>| if get(base).is_none() && get(remote).is_some() { get(remote) } else { changed_value(&get(base), &get(desired), &get(remote)) }.clone();
        Self {
            started_at: date(|t| &t.started_at),
            finished_at: date(|t| &t.finished_at),
            rereads: merge_rereads(base.rereads, desired.rereads, remote.rereads),
            note: merge_note(&base.note, &desired.note, &remote.note),
            is_private: changed_value(&base.is_private, &desired.is_private, &remote.is_private),
            lists: {
                let mut lists = remote.lists.clone();
                lists.retain(|l| desired.lists.contains(l) || !base.lists.contains(l));
                lists.extend(desired.lists.iter().filter(|l| !base.lists.contains(l) && !remote.lists.contains(l)).cloned());
                lists
            },
            priority: changed_value(&base.priority, &desired.priority, &remote.priority),
            ..self
        }
    }

    /// Sets the start date, finish date and reread count that follow from a status change. `today` is `None` if the user turned dates off.
    fn with_status_dates(mut self, previous: Option<&Self>, today: Option<String>) -> Self {
        use TrackingStatus::*;
        let previous_status = previous.map(|t| t.status);
        let starts = match previous_status {
            Some(Planned) => true,
            // A series added at a later chapter was started earlier.
            None => self.chapter.is_none() || parse_number(self.chapter.as_deref()).is_some_and(|n| n < 2.0),
            _ => false,
        };
        if self.status == Reading && starts {
            self.started_at = self.started_at.or(today);
        } else if self.status == Completed && matches!(previous_status, Some(Reading | OnHold)) {
            self.finished_at = self.finished_at.or(today);
        } else if self.status == Completed && previous_status == Some(Rereading) && previous.is_some_and(|t| t.rereads == self.rereads) {
            self.rereads = Some(self.rereads.unwrap_or(0) + 1);
        }
        self
    }
}

/// Adds up rereads that were finished here and on another device.
fn merge_rereads(base: Option<u32>, desired: Option<u32>, remote: Option<u32>) -> Option<u32> {
    let [base_count, desired_count, remote_count] = [base, desired, remote].map(Option::unwrap_or_default);
    if desired_count == base_count + 1 && remote_count != base_count && remote_count != desired_count { Some(remote_count + 1) } else { changed_value(&base, &desired, &remote) }
}
/// If the note was changed both here and on the tracker, the new note is appended to the tracker's.
fn merge_note(base: &Option<String>, desired: &Option<String>, remote: &Option<String>) -> Option<String> {
    match (desired, remote) {
        (Some(desired_note), Some(remote_note)) if base != desired && base != remote => Some(if remote_note.contains(desired_note.as_str()) { remote_note.clone() } else { format!("{remote_note}\n\n{desired_note}") }),
        _ => changed_value(base, desired, remote),
    }
}

#[uniffi::export]
impl Vendetta {
    pub fn tracking_details(&self, tracker: String, series: String) -> Result<TrackingDetails> {
        let (owner, series) = self.resolve_series(tracker.clone(), series);
        let series_options = self.store.series_options(&owner, &series)?;
        let trackers = self.trackers()?;
        let options = |id: &str| trackers.iter().find(|t| t.id == id).and_then(|t| t.tracking.clone());
        let owner_options = options(&owner).unwrap_or_default();
        // Status and score use the format of the displayed library, and the other fields those that the owning tracker supports.
        let shown = options(&tracker).unwrap_or_default();
        // A number that the tracker does have can be changed.
        let has_dates = |e: &LibraryEntry| match &e.tracking.chapter {
            Some(chapter) => is_date_number(Some(chapter)),
            None => e.last_read_date.is_some() || is_date_number(e.item.chapter.as_deref()),
        };
        let last_read_date = self.store.entry(&owner, &series)?.filter(has_dates)
            .map(|e| e.last_read_chapter().and_then(|read| number_as_date(read)).unwrap_or_else(|| t::library::NONE.get().to_owned()));
        Ok(TrackingDetails {
            options: TrackingOptions { statuses: shown.statuses, score: shown.score, volumes: shown.volumes, ..owner_options },
            last_read_date,
            first_chapter: series_options.first_chapter,
            chapter_offset: (owner != BUILT_IN).then_some(series_options.chapter_offset),
            tracker_name: trackers.iter().find(|t| t.id == owner).map(|t| t.display_name().to_owned()).unwrap_or_default(),
            lists: self.with_library_lists(&owner, self.cached::<Vec<String>>(&owner, LISTS_FUNCTION, [(); 0]).map(|(l, _)| l).unwrap_or_default())?,
        })
    }
    /// Fetches the user's custom lists from the tracker that has the series.
    pub async fn fetch_tracker_lists(&self, tracker: String, series: String) -> Result<Vec<String>> {
        let (owner, _) = self.resolve_series(tracker, series);
        // Older plugins don't have this function.
        let fetched: Option<Vec<String>> = self.fetch(&owner, LISTS_FUNCTION, [(); 0]).await?;
        self.with_library_lists(&owner, fetched.unwrap_or_default())
    }
}

const LISTS_FUNCTION: &str = "library.lists?";

impl Vendetta {
    /// Adds the lists of series in the library, which can have lists that the user just created.
    fn with_library_lists(&self, tracker: &str, mut lists: Vec<String>) -> Result<Vec<String>> {
        for list in self.store.library(tracker)?.into_iter().flat_map(|e| e.tracking.lists) {
            if !lists.contains(&list) {
                lists.push(list);
            }
        }
        Ok(lists)
    }
    /// Whether the tracker stores the volume. The library on this device only does so for itself, and other trackers can be linked to it.
    pub(crate) fn has_volumes(&self, tracker: &str) -> bool {
        tracker != BUILT_IN && self.manifest(tracker).ok().and_then(|m| m.tracking).is_none_or(|options| options.volumes)
    }
    /// Keeps the progress of `existing` if the new one is a date, and removes the volume if the tracker has none. In a later volume where the
    /// numbers start again, the tracker keeps the higher chapter of `existing` until a number is higher, because progress must never go down by
    /// itself. A tracker with volumes only does so if its numbers count on. Nothing is kept there if the user edited it (`is_by_hand`).
    pub(crate) fn without_unsupported_progress(&self, (tracker, series): (&str, &str), existing: Option<&Tracking>, tracking: Tracking, is_by_hand: bool) -> Result<Tracking> {
        // The library on this device has volumes, although they can't be edited there. It only compares numbers, so dates work as well.
        if tracker == BUILT_IN {
            return Ok(tracking);
        }
        let tracking = tracking.without_date_number(existing);
        let higher = existing.filter(|e| tracking.is_in_later_volume(None) && e.has_higher_chapter(&tracking));
        if !self.has_volumes(tracker) {
            return Ok(Tracking { volume: None, chapter: higher.map_or(tracking.chapter, |e| e.chapter.clone()), ..tracking });
        }
        Ok(match higher {
            Some(e) if !is_by_hand && self.counts_on(tracker, series, e)? => Tracking { chapter: e.chapter.clone(), volume: e.volume.clone(), ..tracking },
            _ => tracking,
        })
    }
    /// Adds the dates that follow from a status change, and removes fields that the tracker doesn't support.
    pub(crate) fn with_status_dates(&self, (tracker, series): (&str, &str), before: Option<&Tracking>, tracking: Tracking) -> Result<Tracking> {
        let options = if tracker == BUILT_IN { self.built_in_tracker()?.tracking } else { self.manifest(tracker).ok().and_then(|m| m.tracking) };
        let Some(options) = options else { return Ok(tracking) };
        let today = if self.app_options()?.for_tracker(tracker).fills_dates() { Some(self.store.today()?) } else { None };
        // On trackers without a rereading status, only the entry says that the series is reread.
        let is_rereading = self.store.entry(tracker, series)?.is_some_and(|e| e.is_rereading());
        let before = before.cloned().map(|b| if is_rereading && b.status == TrackingStatus::Reading { Tracking { status: TrackingStatus::Rereading, ..b } } else { b });
        Ok(tracking.with_status_dates(before.as_ref(), today).without_unsupported(&options))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::PendingEdit;
    use TrackingStatus::*;

    fn at(status: TrackingStatus) -> Tracking {
        Tracking { status, ..Default::default() }
    }

    #[test]
    fn status_changes_set_dates() {
        let today = || Some("2026-12-26".to_owned());
        let dates = |before: Option<Tracking>, now: Tracking| {
            let now = now.with_status_dates(before.as_ref(), today());
            (now.started_at.is_some(), now.finished_at.is_some(), now.rereads)
        };
        let chapter = |c: &str| Tracking { chapter: Some(c.into()), ..at(Reading) };
        assert_eq!(dates(None, at(Reading)), (true, false, None));
        assert_eq!(dates(None, chapter("1.5")), (true, false, None));
        assert_eq!(dates(None, chapter("54")), (false, false, None), "added in the middle");
        assert_eq!(dates(Some(at(Planned)), chapter("3")), (true, false, None));
        assert_eq!(dates(Some(at(OnHold)), at(Reading)), (false, false, None), "continuing isn't starting");
        assert_eq!(dates(Some(at(Reading)), at(Completed)), (false, true, None));
        assert_eq!(dates(None, at(Completed)), (false, false, None), "read at an unknown time");
        assert_eq!(dates(Some(at(Rereading)), at(Completed)), (false, false, Some(1)));
        let twice = |status| Tracking { rereads: Some(2), ..at(status) };
        assert_eq!(dates(Some(twice(Rereading)), twice(Completed)).2, Some(3));
        assert_eq!(dates(Some(at(Rereading)), twice(Completed)).2, Some(2), "the user set the count");

        let started = Tracking { started_at: Some("2019".into()), ..at(Reading) };
        assert_eq!(started.clone().with_status_dates(Some(&at(Planned)), today()).started_at.as_deref(), Some("2019"));
        assert_eq!(at(Reading).with_status_dates(None, None), at(Reading), "dates are turned off");
    }

    #[test]
    fn details_changed_on_both_sides_are_merged() {
        let edit = |base: Tracking, desired: Tracking, remote: Tracking| PendingEdit { series: "s".into(), base: Some(base), desired: Some(desired) }.merged_with(Some(&remote)).unwrap();
        let noted = |n: &str| Tracking { note: Some(n.into()), ..at(Reading) };
        assert_eq!(edit(at(Reading), noted("new"), noted("old")).note.as_deref(), Some("old\n\nnew"), "the old note wasn't known here");
        assert_eq!(edit(at(Reading), noted("new"), noted("old\n\nnew")).note.as_deref(), Some("old\n\nnew"), "sent, but the response was lost");
        assert_eq!(edit(noted("old"), noted("new"), noted("old")).note.as_deref(), Some("new"));
        assert_eq!(edit(noted("old"), at(Reading), noted("old")).note, None);
        assert_eq!(edit(at(Planned), at(Reading), noted("old")).note.as_deref(), Some("old"));

        let read = |n: u32| Tracking { rereads: Some(n).filter(|n| *n > 0), ..at(Completed) };
        assert_eq!(edit(read(0), read(1), read(3)).rereads, Some(4));
        assert_eq!(edit(read(0), read(1), read(1)).rereads, Some(1), "sent, but the response was lost");
        assert_eq!(edit(read(3), read(0), read(3)).rereads, None);

        let in_lists = |all: &[&str]| Tracking { lists: all.iter().map(|l| l.to_string()).collect(), ..at(Reading) };
        assert_eq!(edit(in_lists(&["a", "b"]), in_lists(&["b", "c"]), in_lists(&["a", "b", "d"])).lists, ["b", "d", "c"]);

        let started = |day: &str| Tracking { started_at: Some(day.into()), ..at(Reading) };
        assert_eq!(edit(at(Planned), started("2026-12-26"), started("2020-01-02")).started_at.as_deref(), Some("2020-01-02"));
        assert_eq!(edit(started("2020-01-02"), started("2021"), started("2020-01-02")).started_at.as_deref(), Some("2021"));

        // The series is added here while the tracker already has it.
        let added = PendingEdit { series: "s".into(), base: None, desired: Some(at(OnHold)) };
        let remote = Tracking { note: Some("old".into()), lists: vec!["a".into()], is_private: true, priority: Some(Priority::High), ..at(Dropped) };
        assert_eq!(added.merged_with(Some(&remote)), Some(Tracking { status: OnHold, ..remote }));
    }
}
