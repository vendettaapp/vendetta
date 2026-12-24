//! Chapters that came out since anyone last looked, for notifications.

use std::collections::HashMap;

use futures_util::future::join_all;

use crate::all_sources::{AT_ONCE, BUILT_IN, newest};
use crate::library::searching::number;
use crate::store::now;
use crate::t;
use crate::{Result, SeriesItem, TrackingStatus, Vendetta};

/// How long to leave a series alone, in seconds.
const ASK_AGAIN: i64 = 3600;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NewChapters {
    pub item: SeriesItem,
    /// The series', unless names stay out of notifications.
    pub title: String,
    /// Such as "Chapters 54 to 56 are out".
    pub text: String,
}

#[uniffi::export]
impl Vendetta {
    /// Fetches the library and tells what is new in it since the last time that it was fetched, here or on screen.
    /// For checks in the background: what the reader sees in the app needs no notification.
    pub async fn new_chapters(&self, tracker: String) -> Result<Vec<NewChapters>> {
        // The other trackers in its list are asked by themselves.
        let own = tracker == BUILT_IN;
        let known = if own { self.update_series().await? } else { self.sync_one(&tracker, true).await? };
        let options = self.app_options()?;
        let only_caught_up = options.notifies_caught_up;
        let quiet = self.quiet_series(&tracker)?;
        let (mut found, apart, place) = (vec![], self.apart()?, tracker.clone());
        for entry in if own { self.dressed(&tracker, self.store.library(&tracker)?)? } else { self.library(tracker)? } {
            let Some((before, now)) = known.get(&entry.item.id).copied().zip(number(entry.item.chapter.as_deref())) else { continue };
            let read = number(entry.tracking.chapter.as_deref()).unwrap_or(0.0);
            if quiet.contains(&entry.item.id) || !entry.tracking.status.is_active() || now <= before || now <= read || only_caught_up && read < before {
                continue;
            }
            found.push(if options.names_notifications && !self.is_locked(&apart, &place, &entry.item.id) {
                NewChapters { title: entry.item.title.clone(), text: text(before.max(read), now), item: entry.item }
            } else {
                NewChapters { title: t::news::NEW_CHAPTER.get().to_owned(), text: t::news::IN_A_SERIES_THAT_YOURE_READING.get().to_owned(), item: entry.item }
            });
        }
        found.sort_by(|a, b| a.item.title.cmp(&b.item.title));
        Ok(found)
    }
}

impl Vendetta {
    /// Some trackers don't say which chapter is the newest. The linked source knows.
    pub(crate) async fn ask_sources(&self, tracker: &str) -> Result<()> {
        let _turn = self.updating.lock().await;
        let asked = self.store.asked_sources(tracker)?;
        let mut wanted = vec![];
        for e in self.store.library(tracker)? {
            let last = asked.get(&e.item.id).copied();
            let is_read = matches!(e.tracking.status, TrackingStatus::Reading | TrackingStatus::Rereading);
            if is_read && (e.item.chapter.is_none() || last.is_some()) && now() - last.unwrap_or(0) >= ASK_AGAIN {
                if let Some(link) = self.store.links(tracker, &e.item.id)?.into_iter().next() {
                    wanted.push((last, e.item.id, link));
                }
            }
        }
        if wanted.is_empty() {
            return Ok(());
        }
        wanted.sort_by_key(|w| w.0);
        for some in wanted.chunks(AT_ONCE) {
            join_all(some.iter().map(|(_, series, link)| async move {
                match self.source_chapters(link.clone(), true).await {
                    Ok(chapters) => self.store.save_source_chapter(tracker, series, newest(&chapters)),
                    Err(e) => Ok(self.platform.log(format!("no chapters of {series}: {e}"))),
                }
            })).await.into_iter().collect::<Result<Vec<_>>>()?;
        }
        self.remember_latest(tracker)
    }

    pub(crate) fn latest(&self, tracker: &str) -> Result<HashMap<String, f64>> {
        let kept = self.store.setting(&format!("latest:{tracker}"))?;
        Ok(kept.and_then(|k| serde_json::from_str(&k).ok()).unwrap_or_default())
    }
    /// Whoever fetches the library calls this, so that nothing is news twice.
    pub(crate) fn remember_latest(&self, tracker: &str) -> Result<()> {
        let latest: HashMap<_, _> = self.store.library(tracker)?.into_iter()
            .filter_map(|e| Some((e.item.id, number(e.item.chapter.as_deref())?)))
            .collect();
        let text = serde_json::to_string(&latest).map_err(crate::CoreError::internal)?;
        self.store.set_setting(&format!("latest:{tracker}"), Some(&text))
    }
}

/// Chapters between are only guessed when they are whole numbers: 54.5 may or may not have a 55 before it.
fn text(before: f64, now: f64) -> String {
    let first = before.floor() + 1.0;
    if now.fract() != 0.0 || first >= now {
        return t::news::chapter_out(now);
    }
    if first + 1.0 == now { t::news::two_out(first, now) } else { t::news::many_out(first, now) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_name_all_new_chapters() {
        assert_eq!(text(53.0, 54.0), "Chapter 54 is out");
        assert_eq!(text(53.0, 56.0), "Chapters 54 to 56 are out");
        assert_eq!(text(53.0, 55.0), "Chapters 54 and 55 are out");
        assert_eq!(text(53.5, 54.0), "Chapter 54 is out");
        assert_eq!(text(53.0, 54.5), "Chapter 54.5 is out");
    }
}
