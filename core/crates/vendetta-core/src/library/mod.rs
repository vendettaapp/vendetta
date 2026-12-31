//! The user's library. It is read from a local copy, and edits are stored there until they are sent to the tracker.

pub(crate) mod agenda;
pub(crate) mod category_options;
pub(crate) mod chapter_step;
pub(crate) mod days;
pub(crate) mod details;
pub(crate) mod due_checks;
pub(crate) mod activity;
pub(crate) mod filters;
pub(crate) mod history;
pub(crate) mod last_activity;
pub(crate) mod library_prompts;
pub(crate) mod new_chapters;
pub(crate) mod notification_status;
pub(crate) mod order;
pub(crate) mod organization;
pub(crate) mod pending_changes;
pub(crate) mod privacy;
pub(crate) mod recent_changes;
pub(crate) mod removed_series;
pub(crate) mod shelf_list;
pub(crate) mod statistics;
pub(crate) mod suggestions;
pub(crate) mod text_search;
pub(crate) mod tidying;
pub(crate) mod tracking_input;
pub(crate) mod undo;
pub(crate) mod unrefreshed;
pub(crate) mod view;
pub(crate) mod volumes;
pub(crate) mod widgets;

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result};
use crate::jobs::tracker_lane;
use crate::library::details::Priority;
use crate::library::text_search::parse_number;
use crate::library::volumes::VolumeProgress;
use crate::log::{self, LogArea, LogOption, mark_title};
use crate::model::SeriesItem;
use crate::store::{is_within, now};
use crate::t;
use crate::{Account, Vendetta};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum TrackingStatus {
    #[default]
    Reading,
    Rereading,
    Completed,
    OnHold,
    Dropped,
    Planned,
}

impl TrackingStatus {
    pub(crate) const ALL: [Self; 6] = [Self::Reading, Self::Rereading, Self::Completed, Self::OnHold, Self::Dropped, Self::Planned];
}

#[uniffi::export]
impl TrackingStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Reading => t::library::READING.get(),
            Self::Rereading => t::library::REREADING.get(),
            Self::Completed => t::library::COMPLETED.get(),
            Self::OnHold => t::library::ON_HOLD.get(),
            Self::Dropped => t::library::DROPPED.get(),
            Self::Planned => t::library::PLAN_TO_READ.get(),
        }
        .to_owned()
    }
}

/// The status, progress and score of a series on a tracker. Chapters and volumes are labels, not numbers: "12.5" and "Extra" both occur.
/// `TrackingOptions::keeps` says which of the fields from `started_at` on a tracker supports.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, uniffi::Record)]
pub struct Tracking {
    pub status: TrackingStatus,
    /// The last chapter that was read.
    #[serde(default)]
    pub chapter: Option<String>,
    #[serde(default)]
    pub volume: Option<String>,
    #[serde(default)]
    pub score: Option<f64>,
    /// A date such as "2026-03-18". Trackers also have "2026-03" and "2026".
    #[serde(default, rename = "startedAt")]
    #[uniffi(default = None)]
    pub started_at: Option<String>,
    #[serde(default, rename = "finishedAt")]
    #[uniffi(default = None)]
    pub finished_at: Option<String>,
    /// How many times the series was reread. `None` for never.
    #[serde(default)]
    #[uniffi(default = None)]
    pub rereads: Option<u32>,
    #[serde(default)]
    #[uniffi(default = None)]
    pub note: Option<String>,
    /// Whether the entry is hidden from other users of the tracker.
    #[serde(default, rename = "private")]
    #[uniffi(default = false)]
    pub is_private: bool,
    /// The names of the custom lists on the tracker that contain the series.
    #[serde(default)]
    #[uniffi(default = [])]
    pub lists: Vec<String>,
    #[serde(default, deserialize_with = "crate::model::default_if_unknown")]
    #[uniffi(default = None)]
    pub priority: Option<Priority>,
}

impl Tracking {
    /// Whether the progress is higher than that of `other`. `false` if the labels aren't numbers.
    pub(crate) fn is_ahead_of(&self, other: &Self) -> bool {
        let numbers = |t: &Self| [&t.volume, &t.chapter].map(|label| parse_number(label.as_deref()));
        match (numbers(self), numbers(other)) {
            ([Some(a), _], [Some(b), _]) if a != b => a > b,
            ([_, Some(a)], [_, Some(b)]) => a > b,
            ([_, Some(a)], _) => a > 0.0 && other.chapter.is_none(),
            ([volume, None], [other_volume, None]) => volume.is_some() && other_volume.is_none(),
            _ => false,
        }
    }
    /// Whether the user completed the series before and now reads it again from the start.
    pub(crate) fn starts_reread(&self, previous: &Self) -> bool {
        let is_reading = matches!(self.status, TrackingStatus::Reading | TrackingStatus::Rereading);
        previous.status == TrackingStatus::Completed && is_reading && (previous.is_ahead_of(self) || self.status == TrackingStatus::Rereading && previous.chapter.is_none())
    }
    /// Whether the user went on to a later volume since `previous`. Without a volume, they were in the first one.
    pub(crate) fn is_in_later_volume(&self, previous: Option<&Self>) -> bool {
        let volume = |t: &Self| parse_number(t.volume.as_deref()).unwrap_or(1.0);
        volume(self) > previous.map_or(1.0, volume)
    }
    /// Whether the chapter has a higher number than that of `other`, whatever their volumes are.
    pub(crate) fn has_higher_chapter(&self, other: &Self) -> bool {
        parse_number(self.chapter.as_deref()).zip(parse_number(other.chapter.as_deref())).is_some_and(|(a, b)| a > b)
    }
    /// Compares chapter and volume, which only describe a position together.
    pub(crate) fn has_same_position(&self, other: &Self) -> bool {
        (&self.chapter, &self.volume) == (&other.chapter, &other.volume)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    pub item: SeriesItem,
    pub tracking: Tracking,
    /// ISO 8601
    #[serde(default)]
    pub updated_at: Option<String>,
    /// When the progress last changed, as ISO 8601.
    #[serde(default)]
    pub read_at: Option<String>,
    /// When the user added the series, as ISO 8601.
    #[serde(default)]
    pub added_at: Option<String>,
    /// The tracking before the current reread, if the user is rereading the series.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(rename = "before")]
    pub previous_tracking: Option<Tracking>,
    /// Whether the last edit wasn't sent to the tracker yet.
    #[serde(skip)]
    pub is_pending: bool,
    /// The number of released chapters that weren't read. `None` if one of the labels isn't a number.
    #[serde(skip)]
    pub unread_count: Option<u32>,
    /// The read part of the released chapters, from 0 to 1. `None` for series that weren't started or whose labels aren't numbers.
    #[serde(skip)]
    pub progress: Option<f64>,
    /// The highest chapter that was finished on this device, if the chapters have dates as numbers and it is after the chapter of `tracking`.
    /// Trackers don't store dates.
    #[serde(skip)]
    pub last_read_date: Option<String>,
    /// Only for series whose chapter numbers start again in every volume.
    #[serde(skip)]
    pub volumes: Option<VolumeProgress>,
    /// The names of all trackers that have the series, in a library that merges trackers.
    #[serde(skip)]
    pub tracker_names: Vec<String>,
    /// The ids of the series on the other trackers in a merged library.
    #[serde(skip)]
    pub other_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct LibraryPage {
    pub entries: Vec<LibraryEntry>,
    #[serde(default)]
    pub cursor: Option<String>,
}

/// An edit that wasn't sent to the tracker yet. A tracking of `None` means that the series isn't in the library.
#[derive(Debug, Clone, PartialEq)]
pub struct PendingEdit {
    pub series: String,
    /// The tracking on the tracker when the user started editing.
    pub base: Option<Tracking>,
    pub desired: Option<Tracking>,
}

impl PendingEdit {
    /// Applies the edit to what the tracker has now. Fields that the user didn't edit here keep the tracker's value. Progress that arrives
    /// late, for example from a phone that was offline, doesn't lower the progress. A lower progress is always set on purpose, so it is kept.
    pub(crate) fn merged_with(&self, remote: Option<&Tracking>) -> Option<Tracking> {
        let desired = self.desired.as_ref()?;
        let Some(remote) = remote else { return Some(desired.clone()) };
        let base = self.base.as_ref();
        let is_moved = base.is_none_or(|b| !b.has_same_position(desired));
        let goes_back = base.is_some_and(|b| b.is_ahead_of(desired));
        let is_late = is_moved && !goes_back && (remote.is_ahead_of(desired) || remote.has_same_position(desired));
        // Starting a series sets its status to reading. If the progress is late, this status is as well, unless the tracker still has the old one.
        let starts = matches!(desired.status, TrackingStatus::Reading | TrackingStatus::Planned)
            && base.is_none_or(|b| matches!(b.status, TrackingStatus::Planned | TrackingStatus::OnHold) && b.status != remote.status);
        let keeps_status = base.is_some_and(|b| b.status == desired.status) || is_late && starts;
        let position = if is_moved && !is_late { desired } else { remote };
        // Some trackers and sources have no volumes. The volume of the tracker is kept then.
        let volume = remote.volume.clone().filter(|_| position.chapter == remote.chapter && base.is_none_or(|b| b.volume.is_none()));
        let merged = Tracking {
            status: if keeps_status { remote.status } else { desired.status },
            chapter: position.chapter.clone(),
            volume: position.volume.clone().or(volume),
            score: match base {
                Some(b) if b.score == desired.score => remote.score,
                Some(_) => desired.score,
                None => desired.score.or(remote.score),
            },
            ..Default::default()
        };
        Some(merged.with_merged_details(base.unwrap_or(&Tracking::default()), desired, remote))
    }
}

/// The value of a field after an edit: the user's if the user changed it, otherwise the tracker's.
pub(crate) fn changed_value<T: PartialEq + Clone>(base: &T, desired: &T, remote: &T) -> T {
    if desired == base { remote.clone() } else { desired.clone() }
}

/// Whether the error would also occur with every other edit.
fn is_tracker_wide(e: &CoreError) -> bool {
    !matches!(e, CoreError::Http { .. } | CoreError::Plugin { .. })
}

/// Whether the edit can succeed later.
fn is_temporary(e: &CoreError) -> bool {
    match e {
        // The user can solve problems with permissions and accounts, so the edit is kept.
        CoreError::Http { status } => *status >= 500 || matches!(status, 403 | 408),
        CoreError::Plugin { .. } => false,
        _ => true,
    }
}

const MAX_LIBRARY_PAGES: usize = 500;

/// For the log.
fn describe_tracking(tracking: Option<&Tracking>) -> String {
    tracking.map_or("removed".into(), |t| format!("{:?}, chapter {}", t.status, t.chapter.as_deref().unwrap_or("none")))
}

/// How long after a fetch the library isn't fetched again automatically.
const FRESH_SECONDS: i64 = 300;

impl Vendetta {
    /// Saves who has signed in.
    pub(crate) fn save_account(&self, tracker: &str, account: &Account) -> Result<()> {
        self.store.save_account(tracker, account)?;
        self.record_login(tracker, Some(&account.id))
    }
    /// Loads the account after a login. `_guard` is the lock on syncing, so that no sync runs until the account is known.
    async fn complete_login(&self, tracker: String, session: &crate::trackers::auth::Session, _guard: async_lock::MutexGuard<'_, ()>) -> Result<Account> {
        let account: Account = match self.call(&tracker, "account", [(); 0]).await {
            Ok(a) => a,
            Err(e) => {
                self.platform.log_problem(LogArea::Trackers, format!("Signed in to {tracker}, but the account couldn't be loaded: {}", e.log_text()));
                session.logout().await?;
                self.forget_login(&tracker)?;
                return Err(e);
            }
        };
        let previous = self.store.last_account(&tracker)?;
        if previous.is_some_and(|previous_id| previous_id != account.id) {
            self.store.clear_library(&tracker)?;
        }
        log::hide_name(&account.name);
        self.save_account(&tracker, &account)?;
        self.platform.log_note(LogArea::Trackers, format!("Signed in to {tracker}"));
        self.library_fetched_at.lock().unwrap().remove(&tracker);
        // Jobs that waited for the login can run again.
        self.store.clear_backoff(Some(&tracker_lane(&tracker)))?;
        Ok(account)
    }
}

#[uniffi::export]
impl Vendetta {
    /// Opens the tracker's sign-in page and waits until the user is signed in.
    pub async fn login(&self, tracker: String) -> Result<Account> {
        if self.demo {
            return self.demo_login(&tracker).await;
        }
        let plugin = self.plugin(&tracker).await?;
        let session = plugin.session.clone().ok_or_else(|| CoreError::plugin(t::library::THIS_TRACKER_HAS_NO_LOGIN.get()))?;
        // Waits for a running sync, which belongs to the previous account.
        let guard = session.login(&self.sync_lock, &|| self.record_login(&tracker, None)).await.inspect_err(|e| self.log_failed_login(&tracker, e))?;
        self.complete_login(tracker, &session, guard).await
    }

    /// Signs in to trackers whose name and password are entered in the app. `name` is empty for trackers that only need a token. Only a token is saved.
    pub async fn login_with_credentials(&self, tracker: String, name: String, secret: String) -> Result<Account> {
        if self.demo {
            return self.demo_login(&tracker).await;
        }
        let plugin = self.plugin(&tracker).await?;
        let session = plugin.session.clone().ok_or_else(|| CoreError::plugin(t::library::THIS_TRACKER_HAS_NO_LOGIN.get()))?;
        log::hide_secret(&secret);
        log::hide_name(name.trim());
        let guard = session.login_with(name.trim(), &secret, &self.sync_lock, &|| self.record_login(&tracker, None)).await.inspect_err(|e| self.log_failed_login(&tracker, e))?;
        self.complete_login(tracker, &session, guard).await
    }

    /// Deletes the local copy of the tracker's library, including edits that weren't sent.
    pub async fn logout(&self, tracker: String) -> Result<()> {
        if let Some(session) = self.plugin(&tracker).await?.session.clone() {
            session.logout().await?;
        }
        self.forget_login(&tracker)?;
        // Waits for a running sync, which would save the library again.
        let _guard = self.sync_lock.lock().await;
        self.store.clear_library(&tracker)?;
        self.clear_activity(&tracker)?;
        self.platform.log_note(LogArea::Trackers, format!("Signed out of {tracker}"));
        self.store.remove_account(&tracker)
    }

    pub fn library(&self, tracker: String) -> Result<Vec<LibraryEntry>> {
        if tracker == BUILT_IN { self.merged_library() } else { self.with_display_details(&tracker, self.store.library(&tracker)?) }
    }

    /// Sends pending edits, then fetches the library if `fetch` is set.
    pub async fn sync(&self, tracker: String, fetch: bool) -> Result<()> {
        let result = self.sync_with_linked_trackers(&tracker, fetch).await;
        // A tracker that refuses isn't asked again whenever the user comes back to the app. Without a connection it wasn't asked at all.
        if fetch && !matches!(result, Err(CoreError::Network { .. } | CoreError::Cancelled)) {
            self.library_fetched_at.lock().unwrap().insert(tracker, now());
        }
        result
    }
    /// Whether the tracker was asked for the library a moment ago.
    pub fn is_library_fresh(&self, tracker: String) -> bool {
        self.library_fetched_at.lock().unwrap().get(&tracker).is_some_and(|at| is_within(*at, FRESH_SECONDS))
    }
}

impl Vendetta {
    async fn sync_with_linked_trackers(&self, tracker: &str, fetch: bool) -> Result<()> {
        if tracker == BUILT_IN {
            return self.sync_all_trackers(fetch).await;
        }
        let result = self.sync_tracker(tracker, fetch, true).await;
        self.sync_linked_trackers(tracker).await?;
        result?.map_or(Ok(()), Err)
    }

    fn log_failed_login(&self, tracker: &str, e: &CoreError) {
        if *e == CoreError::Cancelled {
            self.platform.log_note(LogArea::Trackers, format!("The user canceled signing in to {tracker}"));
        } else {
            self.platform.log_problem(LogArea::Trackers, format!("Couldn't sign in to {tracker}: {}", e.log_text()));
        }
    }

    /// Saves an edit in the local copy and on linked trackers. `sync` sends it.
    pub(crate) fn set_tracking(&self, tracker: String, item: SeriesItem, tracking: Option<Tracking>) -> Result<()> {
        if let Some(progress) = &tracking {
            self.mark_unsupported_progress(&tracker, &item, progress)?;
        }
        self.save_tracking(tracker, item, tracking, true, |_| true)
    }

    /// Like `set_tracking`. The chapter comes from the list of a source unless the user edited the entry `is_by_hand`. `should_update` selects the
    /// linked trackers that the edit is copied to.
    pub(crate) fn save_tracking(&self, tracker: String, item: SeriesItem, tracking: Option<Tracking>, is_by_hand: bool, should_update: impl Fn(&str) -> bool) -> Result<()> {
        let requested_tracker = tracker.clone();
        let (tracker, item) = self.resolve_item(tracker, item);
        // Linked trackers may support a status that this tracker doesn't have.
        let original_status = tracking.as_ref().map(|t| t.status);
        let tracking = match tracking {
            Some(t) if requested_tracker != tracker => Some(self.convert_tracking(&tracker, t)?),
            t => t,
        };
        let item = self.with_original_details(&tracker, item)?;
        let previous = self.tracking_of(&tracker, &item.id)?;
        if tracking.is_some() || previous.is_some() {
            self.set_removed(&tracker, &item.id, tracking.is_none())?;
        }
        let tracking = tracking.map(|t| self.with_status_dates((&tracker, &item.id), previous.as_ref(), t)).transpose()?;
        let (id, updated) = (item.id.clone(), tracking.clone().zip(original_status).map(|(t, status)| Tracking { status, ..t }));
        // The linked trackers get the volume even if this one has none.
        let tracking = tracking.map(|t| self.without_unsupported_progress((&tracker, &id), previous.as_ref(), t, is_by_hand)).transpose()?;
        self.clear_unread_if_completed(&tracker, &id, tracking.as_ref())?;
        self.platform.log_note(LogArea::Library, format!("Changed {} on {tracker}: {}", mark_title(&item.title), describe_tracking(tracking.as_ref())));
        if tracker == BUILT_IN { self.save_local_tracking(item, tracking)? } else { self.store.save_edit(&tracker, item, tracking)? }
        updated.map_or(Ok(()), |updated| self.update_linked_trackers(&tracker, &id, previous, updated, should_update))
    }

    /// `is_seen` is set if the user sees the result, so that no notification is shown for it later. Returns the error of a single edit, which
    /// doesn't stop the library from being fetched.
    pub(crate) async fn sync_tracker(&self, tracker: &str, fetch: bool, is_seen: bool) -> Result<Option<CoreError>> {
        let guard = self.sync_lock.lock().await;
        let started_at = Instant::now();
        let result = self.send_and_fetch(tracker, fetch).await;
        if let Err(e) = &result && !matches!(e, CoreError::Cancelled | CoreError::LoginRequired) {
            let message = format!("The library of {tracker} couldn't be {} after {} ms: {}", if fetch { "refreshed" } else { "changed" }, started_at.elapsed().as_millis(), e.log_text());
            if e.is_offline() { self.platform.log_warning(LogArea::Library, message) } else { self.platform.log_problem(LogArea::Library, message) }
        } else if result.is_ok() && fetch {
            let count = self.store.cached_library(tracker)?.entries.len();
            self.platform.log_note(LogArea::Library, format!("Refreshed the library of {tracker} with {count} series in {} ms", started_at.elapsed().as_millis()));
        }
        if result == Err(CoreError::LoginRequired) {
            if self.store.account(tracker)?.is_some() {
                self.platform.log_problem(LogArea::Trackers, format!("{tracker} doesn't accept the login anymore"));
            }
            self.store.remove_account(tracker)?;
        }
        if fetch {
            self.save_sync_result(tracker, result.as_ref().err())?;
        }
        let edit_error = result?;
        if fetch && is_seen {
            self.mark_library_notified(tracker)?;
        }
        // Sources can be slow, so the lock is released first. Signing in and saving don't have to wait for them.
        drop(guard);
        if fetch {
            self.check_linked_sources(tracker, is_seen).await?;
        }
        Ok(edit_error)
    }

    async fn send_and_fetch(&self, tracker: &str, fetch: bool) -> Result<Option<CoreError>> {
        if self.demo {
            return self.settle_demo(tracker).map(|()| None);
        }
        // A refused edit doesn't stop the others.
        let (mut refused, mut refused_series, mut pending) = (None, vec![], None);
        self.clear_edit_failures(tracker);
        let edits = self.store.pending_edits(tracker)?;
        if edits.is_empty() && !fetch {
            return Ok(None);
        }
        // The login on this device can belong to another library. The changes stay until the user signs in here. Trackers without accounts have none.
        if !self.has_own_login(tracker)? && self.plugin(tracker).await?.session.is_some() {
            self.save_edit_failure(tracker, "", &CoreError::LoginRequired);
            return Err(CoreError::LoginRequired);
        }
        let (count, mut sent_count) = (edits.len(), 0);
        for edit in edits {
            match self.send_edit(tracker, &edit).await {
                Ok(updated) => {
                    sent_count += 1;
                    self.platform.log_detail(LogOption::Trackers, LogArea::Trackers, || format!("Sent {} to {tracker}: {}", mark_title(&edit.series), describe_tracking(updated.as_ref())));
                    self.store.complete_edit(tracker, &edit, updated.as_ref())?;
                    self.remove_refused_edit(tracker, &edit.series)?;
                }
                Err(e) if is_tracker_wide(&e) => {
                    self.platform.log_warning(LogArea::Trackers, format!("{sent_count} of {count} changes were sent to {tracker}, the others have to wait: {}", e.log_text()));
                    self.save_edit_failure(tracker, "", &e);
                    return Err(e);
                }
                Err(e) if is_temporary(&e) => {
                    self.platform.log_warning(LogArea::Trackers, format!("A change of {} has to wait for {tracker}: {}", mark_title(&edit.series), e.log_text()));
                    self.save_edit_failure(tracker, &edit.series, &e);
                    pending = Some(e);
                }
                Err(e) => {
                    self.platform.log_problem(LogArea::Trackers, format!("{tracker} refused a change of {}: {}", mark_title(&edit.series), e.log_text()));
                    self.store.complete_edit(tracker, &edit, edit.base.as_ref())?;
                    self.save_refused_edit(tracker, &edit, &e)?;
                    refused_series.push(edit.series);
                    refused = Some(e);
                }
            }
        }
        if sent_count > 0 {
            self.platform.log_note(LogArea::Trackers, format!("Sent {sent_count} of {count} changes to {tracker}"));
        }
        // After a refused edit the local copy may be wrong, so the library is fetched again.
        if fetch || refused.is_some() {
            let mut entries = vec![];
            let mut cursor = None;
            for _ in 0..MAX_LIBRARY_PAGES {
                let page: LibraryPage = self.call(tracker, "library.list", (&cursor,)).await?;
                self.platform.log_detail(LogOption::Trackers, LogArea::Library, || format!("{tracker} sent {} series{}", page.entries.len(), if page.cursor.is_some() { ", and there are more" } else { "" }));
                entries.extend(page.entries);
                if page.cursor.is_none() || page.cursor == cursor {
                    break;
                }
                cursor = page.cursor;
            }
            let known_removed = self.store.removed_series(tracker)?.into_iter().map(|e| e.item.id).collect();
            self.move_download_folders(self.store.replace_library(tracker, &entries)?);
            self.update_refused_edits(tracker, &entries, &refused_series)?;
            self.record_tracker_releases(tracker, &entries)?;
            self.follow_replaced_series(tracker, &known_removed).await?;
        }
        Ok(refused.or(pending))
    }

    /// Sends an edit and returns the tracking that the tracker has afterwards.
    async fn send_edit(&self, tracker: &str, edit: &PendingEdit) -> Result<Option<Tracking>> {
        let remote: Option<Tracking> = self.call(tracker, "library.get", (&edit.series,)).await?;
        // Earlier versions could save a date as progress.
        let target = edit.merged_with(remote.as_ref()).map(|t| t.without_date_number(remote.as_ref()));
        if target == remote {
            return Ok(remote);
        }
        let _: serde_json::Value = match &target {
            Some(t) => self.call(tracker, "library.save", (&edit.series, t, &remote)).await?,
            None => self.call(tracker, "library.remove", (&edit.series,)).await?,
        };
        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(status: TrackingStatus, chapter: &str, score: f64) -> Tracking {
        Tracking { status, chapter: Some(chapter.into()), score: Some(score), ..Default::default() }
    }

    #[test]
    fn pending_edits_merge_with_remote_changes() {
        use TrackingStatus::*;
        let edit = |base, desired| PendingEdit { series: "s".into(), base, desired };
        let base = t(Reading, "5", 7.0);
        let scored = edit(Some(base.clone()), Some(t(Reading, "5", 9.0)));
        assert_eq!(scored.merged_with(Some(&t(Completed, "12", 7.0))), Some(t(Completed, "12", 9.0)));
        assert_eq!(scored.merged_with(None), Some(t(Reading, "5", 9.0)), "removed elsewhere, then edited here");
        assert_eq!(edit(Some(base.clone()), None).merged_with(Some(&base)), None);
        assert_eq!(edit(None, Some(base.clone())).merged_with(Some(&t(Dropped, "1", 1.0))), Some(base));
    }

    #[test]
    fn late_edits_never_lower_progress() {
        use TrackingStatus::*;
        let merge = |base: Option<Tracking>, desired: Tracking, remote: Tracking| PendingEdit { series: "s".into(), base, desired: Some(desired) }.merged_with(Some(&remote)).unwrap();
        // The user read to 7 offline here and to 12 on another device.
        assert_eq!(merge(Some(t(Reading, "6", 7.0)), t(Reading, "7", 7.0), t(Reading, "12", 7.0)), t(Reading, "12", 7.0));
        assert_eq!(merge(Some(t(Planned, "0", 7.0)), t(Reading, "3", 7.0), t(Completed, "90", 7.0)), t(Completed, "90", 7.0), "started long ago");
        assert_eq!(merge(Some(t(OnHold, "6", 7.0)), t(Reading, "7", 7.0), t(OnHold, "9", 7.0)), t(Reading, "9", 7.0), "read on elsewhere, but only continued here");
        assert_eq!(merge(None, t(Reading, "3", 7.0), t(Completed, "90", 9.0)), t(Completed, "90", 7.0), "the entry on the tracker wasn't known here");
        // A score changed in the same edit is still applied.
        assert_eq!(merge(Some(t(Reading, "6", 7.0)), t(Reading, "7", 9.0), t(Reading, "12", 7.0)), t(Reading, "12", 9.0));
        assert_eq!(merge(Some(t(Reading, "6", 7.0)), t(Dropped, "7", 7.0), t(Reading, "12", 7.0)), t(Dropped, "12", 7.0));
        assert_eq!(merge(Some(t(Reading, "12", 7.0)), t(Reading, "5", 7.0), t(Reading, "13", 7.0)), t(Reading, "5", 7.0), "lowered on purpose");
        let at = |volume: Option<&str>, chapter| Tracking { volume: volume.map(Into::into), ..t(Reading, chapter, 7.0) };
        assert_eq!(merge(Some(at(Some("1"), "9")), at(Some("2"), "1"), at(Some("1"), "10")), at(Some("2"), "1"), "chapter numbers restart in each volume");
        assert_eq!(merge(Some(at(None, "6")), at(None, "7"), at(Some("2"), "7")), at(Some("2"), "7"), "a volume that only the tracker knows");
    }
}
