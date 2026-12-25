//! What the reader tracks. The device's copy answers at once; edits wait in an outbox until the tracker has them.

pub(crate) mod history;
pub(crate) mod news;
pub(crate) mod shelf;
pub(crate) mod statistics;
pub(crate) mod undo;
pub(crate) mod filters;
pub(crate) mod searching;
pub(crate) mod view;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result};
use crate::model::SeriesItem;
use crate::t;
use crate::{Account, Vendetta};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum TrackingStatus {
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

/// Chapters and volumes are labels, not numbers: "12.5" and "Extra" both occur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Tracking {
    pub status: TrackingStatus,
    /// The last one read.
    #[serde(default)]
    pub chapter: Option<String>,
    #[serde(default)]
    pub volume: Option<String>,
    #[serde(default)]
    pub score: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    pub item: SeriesItem,
    pub tracking: Tracking,
    /// ISO 8601
    #[serde(default)]
    pub updated_at: Option<String>,
    /// When the progress last changed.
    #[serde(default)]
    pub read_at: Option<String>,
    /// When the reader added it.
    #[serde(default)]
    pub added_at: Option<String>,
    /// Not on the tracker yet.
    #[serde(skip)]
    pub pending: bool,
    /// Chapters out that haven't been read. Nothing when one of the labels isn't a number.
    #[serde(skip)]
    pub unread: Option<u32>,
    /// How much of what is out was read, from 0 to 1. Nothing for series that weren't started, or whose labels aren't numbers.
    #[serde(skip)]
    pub progress: Option<f64>,
    /// The names of all trackers that have it, when the list goes across trackers.
    #[serde(skip)]
    pub saved_in: Vec<String>,
    /// Its other ids in such a list.
    #[serde(skip)]
    pub also: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct LibraryPage {
    pub entries: Vec<LibraryEntry>,
    #[serde(default)]
    pub cursor: Option<String>,
}

/// An edit that hasn't been sent. `None` stands for "not in the library".
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub series: String,
    /// What the tracker said when the reader started editing.
    pub base: Option<Tracking>,
    pub wanted: Option<Tracking>,
}

impl Edit {
    /// Keeps changes made elsewhere to fields that the reader didn't touch here.
    pub(crate) fn onto(&self, remote: Option<&Tracking>) -> Option<Tracking> {
        let wanted = self.wanted.as_ref()?;
        let (Some(base), Some(remote)) = (&self.base, remote) else { return Some(wanted.clone()) };
        fn pick<T: PartialEq + Clone>(base: &T, wanted: &T, remote: &T) -> T {
            if wanted == base { remote.clone() } else { wanted.clone() }
        }
        // A chapter and its volume describe one position.
        let position = |t: &Tracking| (t.chapter.clone(), t.volume.clone());
        let (chapter, volume) = pick(&position(base), &position(wanted), &position(remote));
        Some(Tracking {
            status: pick(&base.status, &wanted.status, &remote.status),
            chapter,
            volume,
            score: pick(&base.score, &wanted.score, &remote.score),
        })
    }
}

/// Whether every other edit would fail just the same.
fn affects_all(e: &CoreError) -> bool {
    !matches!(e, CoreError::Http { .. } | CoreError::Plugin { .. })
}

/// Whether trying again later could help.
fn temporary(e: &CoreError) -> bool {
    match e {
        // Permission and account problems can be solved, and the edit is still wanted then.
        CoreError::Http { status } => *status >= 500 || matches!(status, 403 | 408),
        CoreError::Plugin { .. } => false,
        _ => true,
    }
}

const PAGE_LIMIT: usize = 500;

impl Vendetta {
    /// `_turn` keeps everything else about the library waiting until it is clear whose it is.
    async fn signed_in(&self, tracker: String, session: &crate::trackers::auth::Session, _turn: async_lock::MutexGuard<'_, ()>) -> Result<Account> {
        let account: Account = match self.call(&tracker, "account", [(); 0]).await {
            Ok(a) => a,
            Err(e) => {
                session.logout().await?;
                return Err(e);
            }
        };
        let previous = self.store.last_account(&tracker)?;
        if previous.is_some_and(|id| id != account.id) {
            self.store.clear_library(&tracker)?;
        }
        self.store.save_account(&tracker, &account)?;
        Ok(account)
    }
}

#[uniffi::export]
impl Vendetta {
    /// Opens the tracker's sign-in page and waits for the reader to finish.
    pub async fn login(&self, tracker: String) -> Result<Account> {
        if self.demo {
            return self.demo_login(&tracker).await;
        }
        let plugin = self.plugin(&tracker).await?;
        let session = plugin.session.clone().ok_or_else(|| CoreError::plugin(t::library::THIS_TRACKER_HAS_NO_LOGIN.get()))?;
        // One that is still running is about whoever was signed in before.
        let turn = session.login(&self.syncing).await?;
        self.signed_in(tracker, &session, turn).await
    }

    /// For trackers that ask for it in the app. `name` is empty for those that only want a token. Neither is kept, except
    /// for the token.
    pub async fn login_with(&self, tracker: String, name: String, secret: String) -> Result<Account> {
        if self.demo {
            return self.demo_login(&tracker).await;
        }
        let plugin = self.plugin(&tracker).await?;
        let session = plugin.session.clone().ok_or_else(|| CoreError::plugin(t::library::THIS_TRACKER_HAS_NO_LOGIN.get()))?;
        let turn = session.login_with(name.trim(), &secret, &self.syncing).await?;
        self.signed_in(tracker, &session, turn).await
    }

    /// Edits that were never sent are lost.
    pub async fn logout(&self, tracker: String) -> Result<()> {
        if let Some(session) = self.plugin(&tracker).await?.session.clone() {
            session.logout().await?;
        }
        // One that is still running would bring the library back.
        let _turn = self.syncing.lock().await;
        self.store.clear_library(&tracker)?;
        self.store.forget_account(&tracker)
    }

    pub fn library(&self, tracker: String) -> Result<Vec<LibraryEntry>> {
        if tracker == BUILT_IN { self.everything() } else { self.dressed(&tracker, self.store.library(&tracker)?) }
    }

    /// Sends waiting edits, then fetches the library if `fetch` is set.
    pub async fn sync(&self, tracker: String, fetch: bool) -> Result<()> {
        if tracker == BUILT_IN {
            return self.sync_everything(fetch).await;
        }
        let result = self.sync_one(&tracker, fetch).await.map(drop);
        self.sync_twins(&tracker).await?;
        result
    }
}

impl Vendetta {
    /// Changes the device's copy. `sync` sends it.
    pub(crate) fn set_tracking(&self, tracker: String, item: SeriesItem, tracking: Option<Tracking>) -> Result<()> {
        self.track(tracker, item, tracking, |_| true)
    }

    /// `passes_on` says which of the other trackers that have the series hear of it.
    pub(crate) fn track(&self, tracker: String, item: SeriesItem, tracking: Option<Tracking>, passes_on: impl Fn(&str) -> bool) -> Result<()> {
        let asked = tracker.clone();
        let (tracker, item) = self.real_item(tracker, item);
        let tracking = match tracking {
            Some(t) if asked != tracker => Some(self.translated(&tracker, t)?),
            t => t,
        };
        let item = self.undressed(&tracker, item)?;
        let (id, now) = (item.id.clone(), tracking.clone());
        if tracker == BUILT_IN { self.set_own_tracking(item, tracking)? } else { self.store.edit(&tracker, item, tracking)? }
        now.map_or(Ok(()), |t| self.tell_twins(&tracker, &id, &t, passes_on))
    }

    /// Returns the newest chapters that were known before.
    pub(crate) async fn sync_one(&self, tracker: &str, fetch: bool) -> Result<HashMap<String, f64>> {
        let turn = self.syncing.lock().await;
        let known = self.latest(tracker)?;
        let result = self.synchronize(tracker, fetch).await;
        if result == Err(CoreError::LoginRequired) {
            self.store.forget_account(tracker)?;
        }
        result?;
        // Sources can be slow, and nobody has to wait for them to sign in or save.
        drop(turn);
        if fetch {
            self.ask_sources(tracker).await?;
        }
        Ok(known)
    }

    async fn synchronize(&self, tracker: &str, fetch: bool) -> Result<()> {
        if self.demo {
            return self.settle_demo(tracker);
        }
        // One refused edit must not hold up the others.
        let (mut refused, mut waiting) = (None, None);
        for edit in self.store.edits(tracker)? {
            match self.send(tracker, &edit).await {
                Ok(now) => self.store.settle(tracker, &edit, now.as_ref())?,
                Err(e) if affects_all(&e) => return Err(e),
                Err(e) if temporary(&e) => waiting = Some(e),
                Err(e) => {
                    self.platform.log(format!("{tracker} refused an edit: {e}"));
                    self.store.settle(tracker, &edit, edit.base.as_ref())?;
                    refused = Some(e);
                }
            }
        }
        // A refused edit was wrong about something, so look again.
        if fetch || refused.is_some() {
            let mut entries = vec![];
            let mut cursor = None;
            for _ in 0..PAGE_LIMIT {
                let page: LibraryPage = self.call(tracker, "library.list", (&cursor,)).await?;
                entries.extend(page.entries);
                if page.cursor.is_none() || page.cursor == cursor {
                    break;
                }
                cursor = page.cursor;
            }
            self.store.replace_library(tracker, &entries)?;
            self.remember_latest(tracker)?;
        }
        refused.or(waiting).map_or(Ok(()), Err)
    }

    /// Returns what the tracker holds afterwards.
    async fn send(&self, tracker: &str, edit: &Edit) -> Result<Option<Tracking>> {
        let remote: Option<Tracking> = self.call(tracker, "library.get", (&edit.series,)).await?;
        let target = edit.onto(remote.as_ref());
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
        Tracking { status, chapter: Some(chapter.into()), volume: None, score: Some(score) }
    }

    #[test]
    fn edits_merge_with_changes_made_elsewhere() {
        use TrackingStatus::*;
        let edit = |base, wanted| Edit { series: "s".into(), base, wanted };
        let base = t(Reading, "5", 7.0);
        let scored = edit(Some(base.clone()), Some(t(Reading, "5", 9.0)));
        assert_eq!(scored.onto(Some(&t(Completed, "12", 7.0))), Some(t(Completed, "12", 9.0)));
        assert_eq!(scored.onto(None), Some(t(Reading, "5", 9.0)), "removed elsewhere, then edited here");
        assert_eq!(edit(Some(base.clone()), None).onto(Some(&base)), None);
        assert_eq!(edit(None, Some(base.clone())).onto(Some(&t(Dropped, "1", 1.0))), Some(base));
    }
}
