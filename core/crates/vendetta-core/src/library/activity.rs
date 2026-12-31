//! What happens in the background: the last sync of each tracker, the checks for new chapters, and the changes that trackers refused.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::library::PendingEdit;
use crate::model::SeriesItem;
use crate::store::{begin_action, now};
use crate::t;
use crate::{ChapterNews, CoreError, LibraryEntry, Result, Tracking, Vendetta, describe_error};

/// How many checks are kept. With one an hour, that is a day.
const MAX_SAVED_CHECKS: usize = 24;
/// Each different reason is a line of its own.
const MAX_FAILURES_PER_CHECK: usize = 5;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncActivity {
    pub trackers: Vec<TrackerActivity>,
    /// Changes that a tracker said no to, the newest first. They were taken back here.
    pub refused: Vec<RefusedChange>,
    /// Those while the app was closed, the newest first.
    pub checks: Vec<BackgroundCheck>,
    /// Whether anything that the user turned on needs these checks.
    pub needs_checks: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackerActivity {
    pub id: String,
    pub name: String,
    /// When its library was fetched last, in seconds since 1970.
    pub reached_at: Option<i64>,
    /// What went wrong since then.
    pub problem: Option<String>,
    /// How many changes wait for it.
    pub pending_count: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RefusedChange {
    pub tracker: String,
    pub series: String,
    pub title: String,
    pub cover: Option<String>,
    pub tracker_name: String,
    /// What the user desired, such as "Reading · Chapter 55".
    pub text: String,
    pub reason: String,
    pub refused_at: i64,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BackgroundCheck {
    pub tracker_name: String,
    pub checked_at: i64,
    /// What went wrong. Otherwise a line for each series with something new, how many had their source asked, and a line for each reason
    /// why some of them couldn't be checked.
    pub lines: Vec<String>,
}

/// Series that are being read, but of which no notification comes.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SilentSeries {
    pub reason: String,
    pub items: Vec<SeriesItem>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SyncResult {
    at: Option<i64>,
    problem: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct RefusedEdit {
    /// The tracking that the tracker had when it refused the edit. Missing in refusals that earlier versions stored.
    #[serde(default)]
    base: Option<Tracking>,
    desired: Option<Tracking>,
    reason: String,
    at: i64,
}
impl RefusedEdit {
    /// What is left of the edit if the tracker has `current` now, or `None` if nothing is. All that changed since the refusal is newer than the
    /// edit and stays.
    fn remaining(&self, current: Option<&Tracking>) -> Option<Option<Tracking>> {
        match (&self.base, &self.desired, current) {
            // The series wasn't read, rated or added again since.
            (Some(base), None, Some(current)) if base.has_same_position(current) && (base.status, base.score) == (current.status, current.score) => Some(None),
            (_, None, _) | (Some(_), Some(_), None) => None,
            (None, Some(desired), None) => Some(Some(desired.clone())),
            (base, Some(desired), Some(current)) => {
                let since = PendingEdit { series: String::new(), base: base.clone(), desired: Some(current.clone()) };
                since.merged_with(Some(desired)).filter(|merged| merged != current).map(Some)
            }
        }
    }
}
#[derive(Serialize, Deserialize)]
struct SavedCheck {
    tracker: String,
    at: i64,
    /// Their ids, and such as "Chapter 54 is out".
    found: Vec<(String, String)>,
    problem: Option<String>,
    #[serde(default)]
    series_count: u32,
    /// The reasons, and how many series each of them concerns.
    #[serde(default)]
    failures: Vec<(String, u32)>,
}

fn check_lines(mut found: Vec<String>, series_count: u32, failures: Vec<(String, u32)>) -> Vec<String> {
    if found.is_empty() { found.push(t::activity::NOTHING_NEW.get().to_owned()) }
    if series_count > 0 { found.push(t::activity::asked(series_count.into())) }
    found.extend(failures.into_iter().map(|(reason, count)| format!("{reason} · {}", t::counts::series(count.into()))));
    found
}

const CHECKS_KEY: &str = "checks";
fn sync_result_key(tracker: &str) -> String {
    format!("reached:{tracker}")
}
fn refused_edits_key(tracker: &str) -> String {
    format!("refused:{tracker}")
}

#[uniffi::export]
impl Vendetta {
    pub fn sync_activity(&self) -> Result<SyncActivity> {
        let (known, restricted) = (self.trackers()?, self.restricted_series()?);
        let (mut trackers, mut refusals, mut names) = (vec![], vec![], HashMap::new());
        for t in known.into_iter().filter(|t| t.account.is_some()) {
            let last: SyncResult = self.load_json(&sync_result_key(&t.id))?;
            let gone: HashMap<String, RefusedEdit> = self.load_json(&refused_edits_key(&t.id))?;
            refusals.extend(gone.into_iter().filter(|(series, _)| !self.is_locked(&restricted, &t.id, series)).map(|(series, r)| {
                let item = self.find_stored_item(&t.id, &series);
                RefusedChange {
                    title: item.as_ref().map_or_else(|| series.clone(), |i| i.title.clone()),
                    cover: item.and_then(|i| i.cover),
                    tracker: t.id.clone(),
                    tracker_name: t.name.clone(),
                    text: r.desired.as_ref().map_or_else(|| t::trackers::NOT_IN_THE_LIBRARY.get().to_owned(), Tracking::summary),
                    reason: r.reason,
                    refused_at: r.at,
                    series,
                }
            }));
            // The built-in tracker is always there, whether or not the user has any sources.
            if t.id != BUILT_IN || last.at.is_some() || last.problem.is_some() {
                trackers.push(TrackerActivity { pending_count: self.pending_change_count(t.id.clone())?, reached_at: last.at, problem: last.problem, name: t.name.clone(), id: t.id.clone() });
            }
            names.insert(t.id, t.name);
        }
        refusals.sort_by(|a, b| (b.refused_at, &a.series).cmp(&(a.refused_at, &b.series)));
        let mut checks: Vec<SavedCheck> = self.load_json(CHECKS_KEY)?;
        checks.reverse();
        let checks = checks.into_iter().filter_map(|c| {
            let tracker_name = names.get(&c.tracker)?.clone();
            let found = c.found.into_iter().filter(|(id, _)| !self.is_locked(&restricted, &c.tracker, id))
                .map(|(id, text)| self.find_stored_item(&c.tracker, &id).map_or_else(|| text.clone(), |i| format!("{} · {text}", i.title))).collect::<Vec<_>>();
            Some(BackgroundCheck { tracker_name, checked_at: c.at, lines: c.problem.map_or_else(|| check_lines(found, c.series_count, c.failures), |problem| vec![problem]) })
        }).collect();
        Ok(SyncActivity { trackers, refused: refusals, checks, needs_checks: self.should_check_in_background()? })
    }
    /// Makes the change again, except for what was changed on the tracker since. `sync` sends it.
    pub async fn redo_refused_change(&self, tracker: String, series: String) -> Result<()> {
        let _guard = self.sync_lock.lock().await;
        let remote: Option<Tracking> = self.call(&tracker, "library.get", (&series,)).await?;
        let mut all: HashMap<String, RefusedEdit> = self.load_json(&refused_edits_key(&tracker))?;
        let Some(edit) = all.remove(&series) else { return Ok(()) };
        let pending = self.store.pending_edits(&tracker)?.into_iter().find(|e| e.series == series);
        let current = pending.as_ref().map_or_else(|| remote.clone(), |e| e.merged_with(remote.as_ref()));
        if let Some(desired) = edit.remaining(current.as_ref()) {
            let item = self.find_stored_item(&tracker, &series).unwrap_or_else(|| SeriesItem { id: series.clone(), title: series, ..Default::default() });
            // The edit is based on what the tracker has, which can be newer than the library here.
            if let (None, Some(tracking), Some(entry)) = (pending, remote, self.store.entry(&tracker, &item.id)?) {
                self.store.restore_entry(&tracker, &LibraryEntry { tracking, ..entry })?;
            }
            let _action = begin_action()?;
            self.store.save_edit(&tracker, item, desired)?;
        }
        self.store_json(&refused_edits_key(&tracker), &all)
    }
    pub fn forget_refused_change(&self, tracker: String, series: String) -> Result<()> {
        self.remove_refused_edit(&tracker, &series)
    }
    /// Why nothing is heard of some, with those that have the same reason together. The others had nothing new.
    pub fn silent_series(&self, tracker: String) -> Result<Vec<SilentSeries>> {
        let only_caught_up = self.app_options()?.notifies_only_caught_up;
        let (quiet, restricted) = (self.collect_listed_ids(&tracker, |owner| self.series_without_chapter_notifications(owner))?, self.restricted_series()?);
        let muted_by_user = self.collect_listed_ids(&tracker, |owner| {
            Ok(self.store.all_series_options(owner)?.into_iter().filter(|(_, o)| o.is_muted).map(|(series, _)| series).collect())
        })?;
        let (mut muted, mut off_for_category, mut unknown, mut behind) = (vec![], vec![], vec![], vec![]);
        for entry in self.library(tracker.clone())? {
            if !entry.tracking.status.is_active() || self.is_locked(&restricted, &tracker, &entry.item.id) {
                continue;
            }
            let newest = entry.latest_position();
            if quiet.contains(&entry.item.id) {
                if muted_by_user.contains(&entry.item.id) { &mut muted } else { &mut off_for_category }.push(entry.item);
            } else if newest.is_none() {
                unknown.push(entry.item);
            } else if only_caught_up && entry.last_read_number().unwrap_or(0.0) < newest.unwrap_or(0.0) {
                behind.push(entry.item);
            }
        }
        Ok([(t::activity::MUTED, muted), (t::activity::OFF_FOR_CATEGORY, off_for_category), (t::activity::NEWEST_UNKNOWN, unknown), (t::activity::NOT_CAUGHT_UP, behind)].into_iter()
            .filter(|(_, items)| !items.is_empty()).map(|(reason, items)| SilentSeries { reason: reason.get().to_owned(), items }).collect())
    }
}

impl Vendetta {
    /// When the library of the tracker was last fetched.
    pub(crate) fn last_sync_time(&self, tracker: &str) -> Result<Option<i64>> {
        Ok(self.load_json::<SyncResult>(&sync_result_key(tracker))?.at)
    }
    /// Its library was fetched, or not.
    pub(crate) fn save_sync_result(&self, tracker: &str, error: Option<&CoreError>) -> Result<()> {
        let at = if error.is_none() { Some(now()) } else { self.load_json::<SyncResult>(&sync_result_key(tracker))?.at };
        self.store_json(&sync_result_key(tracker), &SyncResult { at, problem: error.map(|e| describe_error(e.clone()).title) })
    }
    pub(crate) fn save_refused_edit(&self, tracker: &str, edit: &PendingEdit, e: &CoreError) -> Result<()> {
        let mut all: HashMap<String, RefusedEdit> = self.load_json(&refused_edits_key(tracker))?;
        all.insert(edit.series.clone(), RefusedEdit { base: edit.base.clone(), desired: edit.desired.clone(), reason: describe_error(e.clone()).title, at: now() });
        self.store_json(&refused_edits_key(tracker), &all)
    }
    /// Compares the refused edits with the library of the tracker, which was just fetched. `new` are the series whose edits were refused right
    /// before. Edits of which nothing is left are forgotten, so that a removal can't hit a series that is added again later.
    pub(crate) fn update_refused_edits(&self, tracker: &str, entries: &[LibraryEntry], new: &[String]) -> Result<()> {
        let mut all: HashMap<String, RefusedEdit> = self.load_json(&refused_edits_key(tracker))?;
        if all.is_empty() {
            return Ok(());
        }
        all.retain(|series, edit| {
            let current = entries.iter().find(|e| e.item.id == *series).map(|e| &e.tracking);
            if new.contains(series) {
                // Until now, the edit was based on the library here, which can be older.
                let sent = PendingEdit { series: series.clone(), base: edit.base.take(), desired: edit.desired.take() };
                (edit.desired, edit.base) = (sent.merged_with(current), current.cloned());
            }
            edit.remaining(current).is_some()
        });
        self.store_json(&refused_edits_key(tracker), &all)
    }
    /// The user gave up on it, or a later change arrived.
    pub(crate) fn remove_refused_edit(&self, tracker: &str, series: &str) -> Result<()> {
        let mut all: HashMap<String, RefusedEdit> = self.load_json(&refused_edits_key(tracker))?;
        if all.remove(series).is_some() { self.store_json(&refused_edits_key(tracker), &all) } else { Ok(()) }
    }
    /// For whoever signs in next.
    pub(crate) fn clear_activity(&self, tracker: &str) -> Result<()> {
        self.store.set_setting(&sync_result_key(tracker), None)?;
        self.store.set_setting(&refused_edits_key(tracker), None)
    }
    /// `started_at` tells which answers and failures of sources belong to the check.
    pub(crate) fn save_check(&self, tracker: &str, started_at: i64, result: &Result<ChapterNews>) -> Result<()> {
        let mut all: Vec<SavedCheck> = self.load_json(CHECKS_KEY)?;
        let (found, problem) = match result {
            Ok(news) => (news.chapters.iter().map(|n| (n.item.id.clone(), n.text.clone())).collect(), None),
            Err(e) => (vec![], Some(describe_error(e.clone()).title)),
        };
        let mut failures: Vec<(String, u32)> = vec![];
        for (_, check) in self.store.failed_checks()?.into_iter().filter(|((owner, _), check)| owner == tracker && check.failed_at >= started_at) {
            let reason = describe_error(check.error).summary;
            match failures.iter_mut().find(|(r, _)| *r == reason) {
                Some((_, count)) => *count += 1,
                None => failures.push((reason, 1)),
            }
        }
        failures.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        failures.truncate(MAX_FAILURES_PER_CHECK);
        let series_count = self.store.answered_check_count(tracker, started_at)?;
        all.push(SavedCheck { tracker: tracker.to_owned(), at: now(), found, problem, series_count, failures });
        all.drain(..all.len().saturating_sub(MAX_SAVED_CHECKS));
        self.store_json(CHECKS_KEY, &all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{Account, SeriesOptions, TrackingStatus};

    #[test]
    fn activity_lists_refused_edits_and_problems() {
        let fixture = Fixture::with("export default { page: () => ({ sections: [] }) }");
        let core = fixture.open();
        let t = || "test".to_owned();
        futures_executor::block_on(core.install_tracker(t(), None)).unwrap();
        core.store.save_account("test", &Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        let desired = Some(Tracking { chapter: Some("5".into()), status: TrackingStatus::Reading, ..Default::default() });
        let edit = PendingEdit { series: "a".into(), base: None, desired };
        core.save_refused_edit("test", &edit, &CoreError::Http { status: 422 }).unwrap();
        core.save_sync_result("test", None).unwrap();
        core.save_sync_result("test", Some(&CoreError::Http { status: 500 })).unwrap();

        let shown = core.sync_activity().unwrap();
        assert_eq!(shown.refused.iter().map(|r| (r.series.as_str(), r.tracker.as_str())).collect::<Vec<_>>(), [("a", "test")]);
        let tracker = shown.trackers.iter().find(|a| a.id == "test").unwrap();
        assert!(tracker.reached_at.is_some() && tracker.problem.is_some(), "when it still worked, and what is wrong now");
        assert!(shown.trackers.iter().all(|a| a.id != BUILT_IN), "nothing was read from a source yet");
        core.save_sync_result(BUILT_IN, None).unwrap();
        assert!(core.sync_activity().unwrap().trackers.iter().any(|a| a.id == BUILT_IN));
    }

    #[test]
    fn checks_are_kept_for_a_while() {
        let fixture = Fixture::with("export default { page: () => ({ sections: [] }) }");
        let core = fixture.open();
        for _ in 0..MAX_SAVED_CHECKS + 5 {
            core.save_check(BUILT_IN, now(), &Err(CoreError::Http { status: 500 })).unwrap();
        }
        assert_eq!(core.load_json::<Vec<SavedCheck>>(CHECKS_KEY).unwrap().len(), MAX_SAVED_CHECKS);
    }

    #[test]
    fn a_check_says_what_it_found_and_what_failed() {
        assert_eq!(check_lines(vec![], 0, vec![]), ["Nothing new"]);
        assert_eq!(check_lines(vec!["A · Chapter 5".into()], 0, vec![]), ["A · Chapter 5"]);
        assert_eq!(check_lines(vec![], 2, vec![("No answer".into(), 2)]), ["Nothing new".to_owned(), t::activity::asked(2), "No answer · 2 series".into()]);
    }

    #[test]
    fn silence_has_a_reason() {
        let core = Fixture::with("export default { page: () => ({ sections: [] }) }").open();
        let add = |id: &str, newest: Option<&str>, read: &str| {
            let item = SeriesItem { id: id.into(), title: id.into(), chapter: newest.map(Into::into), ..Default::default() };
            core.store.save_edit("test", item, Some(Tracking { chapter: Some(read.into()), status: TrackingStatus::Reading, ..Default::default() })).unwrap();
        };
        add("fine", Some("9"), "9");
        add("behind", Some("9"), "3");
        add("unknown", None, "3");
        add("muted", None, "3");
        core.set_series_options("test".into(), "muted".into(), SeriesOptions { is_muted: true, ..Default::default() }).unwrap();
        let silent = || core.silent_series("test".into()).unwrap().into_iter().map(|s| s.items.into_iter().map(|i| i.id).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(silent(), [["muted"], ["unknown"]]);
        core.set_app_options(crate::AppOptions { notifies_only_caught_up: true, ..Default::default() }).unwrap();
        assert_eq!(silent(), [["muted"], ["unknown"], ["behind"]]);
    }
}
