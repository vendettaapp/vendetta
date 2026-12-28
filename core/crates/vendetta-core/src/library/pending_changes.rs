//! Lists edits that weren't sent to the tracker yet, with the reason.

use crate::all_sources::BUILT_IN;
use crate::jobs::lock;
use crate::model::SeriesItem;
use crate::store::begin_action;
use crate::t;
use crate::{CoreError, Result, Tracking, Vendetta, describe_error};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PendingChange {
    /// The tracker of the edit. `series` is the id there.
    pub tracker: String,
    pub series: String,
    pub title: String,
    pub cover: Option<String>,
    pub tracker_name: String,
    /// A text such as "Reading · Chapter 54 → Reading · Chapter 55".
    pub text: String,
    /// The error of the last attempt to send the edit, or `None` if there was no attempt since the app started.
    pub reason: Option<String>,
}

/// How far many edits have been sent, such as after an import.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SendProgress {
    pub sent: u32,
    pub total: u32,
}

/// Fewer edits are sent within seconds, so they don't need a progress bar.
const MIN_FOR_PROGRESS: u32 = 20;

#[uniffi::export]
impl Vendetta {
    /// The pending edits of one tracker, or of all trackers for the built-in one.
    pub fn pending_changes(&self, tracker: String) -> Result<Vec<PendingChange>> {
        let (mut changes, restricted) = (vec![], self.restricted_series()?);
        for info in self.trackers()?.into_iter().filter(|t| !t.is_built_in && t.account.is_some() && (tracker == BUILT_IN || t.id == tracker)) {
            let edits = self.store.pending_edits(&info.id)?;
            if edits.is_empty() {
                continue;
            }
            let entries = self.library(info.id.clone())?;
            let failures = lock(&self.edit_failures);
            for edit in edits.into_iter().filter(|e| !self.is_locked(&restricted, &info.id, &e.series)) {
                let item = entries.iter().find(|e| e.item.id == edit.series).map(|e| e.item.clone()).or_else(|| self.find_stored_item(&info.id, &edit.series));
                let describe = |t: &Option<Tracking>| t.as_ref().map_or_else(|| t::trackers::NOT_IN_THE_LIBRARY.get().to_owned(), Tracking::summary);
                let (before, after) = (describe(&edit.base), describe(&edit.desired));
                changes.push(PendingChange {
                    title: item.as_ref().map_or_else(|| edit.series.clone(), |i| i.title.clone()),
                    cover: item.and_then(|i| i.cover),
                    tracker_name: info.name.clone(),
                    text: if before == after { t::library::DETAILS_CHANGED.get().to_owned() } else { format!("{before} → {after}") },
                    reason: failures.get(&(info.id.clone(), edit.series.clone())).or_else(|| failures.get(&(info.id.clone(), String::new()))).cloned(),
                    tracker: info.id.clone(),
                    series: edit.series,
                });
            }
        }
        Ok(changes)
    }
    /// Restores the tracking that the tracker has.
    pub fn discard_pending_change(&self, tracker: String, series: String) -> Result<()> {
        let Some(edit) = self.store.pending_edits(&tracker)?.into_iter().find(|e| e.series == series) else { return Ok(()) };
        let item = self.find_stored_item(&tracker, &series).unwrap_or_else(|| SeriesItem { id: series.clone(), title: series, ..Default::default() });
        let _action = begin_action()?;
        self.store.save_edit(&tracker, item, edit.base)?;
        if edit.desired.is_none() {
            // Removing the series deleted its details here, so the library has to be fetched again.
            lock(&self.library_fetched_at).retain(|t, _| *t != tracker && t != BUILT_IN);
        }
        Ok(())
    }
    /// The number of edits that are lost when the user signs out. Edits of locked series count as well, because the number doesn't identify them.
    pub fn pending_change_count(&self, tracker: String) -> Result<u32> {
        self.store.pending_edit_count(&tracker)
    }
    /// The progress of one tracker, or of all trackers for the built-in one or without one. `None` if there are only a few edits to send, or if the user is signed out.
    pub fn send_progress(&self, tracker: Option<String>) -> Result<Option<SendProgress>> {
        let tracker = tracker.filter(|t| t != BUILT_IN);
        let mut all = SendProgress { sent: 0, total: 0 };
        for info in self.trackers()?.into_iter().filter(|t| !t.is_built_in && t.account.is_some() && tracker.as_ref().is_none_or(|id| *id == t.id)) {
            let (pending, key) = (self.store.pending_edit_count(&info.id)?, format!("to-send:{}", info.id));
            // The highest number since everything was sent. It is stored, because sending can go on after the app was closed.
            let known: u32 = self.store.setting(&key)?.and_then(|n| n.parse().ok()).unwrap_or(0);
            let total = if pending == 0 { 0 } else { known.max(pending) };
            if total != known {
                self.store.set_setting(&key, (total > 0).then(|| total.to_string()).as_deref())?;
            }
            all = SendProgress { sent: all.sent + total - pending, total: all.total + total };
        }
        Ok(Some(all).filter(|p| p.total >= MIN_FOR_PROGRESS))
    }
}

impl Vendetta {
    /// Finds the title and cover of a series that isn't in the library any more, from the reading history or the cached series page.
    pub(super) fn find_stored_item(&self, tracker: &str, series: &str) -> Option<SeriesItem> {
        if let Ok(Some(item)) = self.store.stored_item(tracker, series) {
            return Some(item);
        }
        let (cached, _) = self.cached::<crate::series::form::SeriesAnswer>(tracker, "series", (series,))?;
        let info = cached.info();
        Some(SeriesItem { id: series.to_owned(), title: info.title.clone(), cover: info.cover.clone(), ..Default::default() })
    }
    /// Saves the reason why an edit couldn't be sent. An empty `series` means all edits of the tracker.
    pub(crate) fn save_edit_failure(&self, tracker: &str, series: &str, e: &CoreError) {
        lock(&self.edit_failures).insert((tracker.to_owned(), series.to_owned()), describe_error(e.clone()).title);
    }
    pub(crate) fn clear_edit_failures(&self, tracker: &str) {
        lock(&self.edit_failures).retain(|(t, _), _| t != tracker);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{Account, CategoryRule, TrackingStatus};

    #[test]
    fn progress_counts_from_the_highest_number_until_all_is_sent() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        futures_executor::block_on(core.install_tracker(t(), None)).unwrap();
        let add = |core: &Vendetta, id: usize| {
            let item = SeriesItem { id: id.to_string(), title: "A".into(), ..Default::default() };
            core.set_tracking(t(), item, Some(Tracking { status: TrackingStatus::Reading, ..Default::default() })).unwrap();
        };
        let send = |core: &Vendetta, count: usize| core.store.pending_edits("test").unwrap().iter().take(count).for_each(|e| core.store.complete_edit("test", e, e.desired.as_ref()).unwrap());
        (0..30).for_each(|id| add(&core, id));
        assert_eq!(core.send_progress(None).unwrap(), None, "signed out");
        core.store.save_account("test", &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        assert_eq!(core.send_progress(Some(t())).unwrap(), Some(SendProgress { sent: 0, total: 30 }));
        send(&core, 25);
        drop(core);
        let core = fixture.open();
        assert_eq!(core.send_progress(None).unwrap(), Some(SendProgress { sent: 25, total: 30 }), "goes on after the app was closed");
        assert_eq!(core.send_progress(Some(BUILT_IN.into())).unwrap(), core.send_progress(None).unwrap());
        assert_eq!(core.send_progress(Some("other".into())).unwrap(), None);
        send(&core, 5);
        assert_eq!(core.send_progress(None).unwrap(), None);
        (40..45).for_each(|id| add(&core, id));
        assert_eq!(core.send_progress(None).unwrap(), None, "starts again, and these are few");
    }

    #[test]
    fn pending_change_has_reason_and_can_be_discarded() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        futures_executor::block_on(core.install_tracker(t(), None)).unwrap();
        core.store.save_account("test", &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        let at = |chapter: &str| Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() };
        let item = SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.set_tracking(t(), item.clone(), Some(at("5"))).unwrap();
        // The edit counts as sent.
        core.store.complete_edit("test", &core.store.pending_edits("test").unwrap()[0], Some(&at("5"))).unwrap();
        assert_eq!(core.pending_changes(t()).unwrap(), []);

        core.set_tracking(t(), item.clone(), Some(at("6"))).unwrap();
        let change = || core.pending_changes(BUILT_IN.into()).unwrap().remove(0);
        assert_eq!((change().title.as_str(), change().text.as_str(), change().reason), ("A", "Reading · Chapter 5 → Reading · Chapter 6", None));
        core.save_edit_failure("test", "", &CoreError::Network { reason: "x".into(), is_offline: true });
        assert_eq!(change().reason.as_deref(), Some("You're offline"));
        core.add_category(t(), "Locked".into()).unwrap();
        core.set_category_membership(t(), "Locked".into(), vec!["a".into()], true).unwrap();
        core.set_category_rule(t(), "Locked".into(), CategoryRule::Locked).unwrap();
        assert_eq!(core.pending_changes(t()).unwrap(), [], "a locked series isn't named elsewhere");
        assert_eq!(core.pending_change_count(t()).unwrap(), 1, "signing out also deletes edits of locked series");
        core.set_category_rule(t(), "Locked".into(), CategoryRule::Shown).unwrap();
        core.discard_pending_change(t(), "a".into()).unwrap();
        assert_eq!((core.pending_changes(t()).unwrap(), core.tracking_of("test", "a").unwrap()), (vec![], Some(at("5"))));

        let noted = Tracking { note: Some("Good".into()), ..at("5") };
        core.store.save_edit("test", item.clone(), Some(noted)).unwrap();
        assert_eq!(change().text, "Notes, dates or lists");
        core.set_tracking(t(), item, None).unwrap();
        assert_eq!(change().text, "Reading · Chapter 5 → Not in the library");
        lock(&core.library_fetched_at).extend([(t(), crate::store::now()), (BUILT_IN.into(), crate::store::now())]);
        core.discard_pending_change(t(), "a".into()).unwrap();
        assert!(!core.is_library_fresh(t()) && !core.is_library_fresh(BUILT_IN.into()), "the details have to be fetched again");
        assert_eq!(core.tracking_of("test", "a").unwrap(), Some(at("5")), "back in the library");
    }
}
