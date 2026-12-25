//! The library on this device, and everything that is saved anywhere.

use std::collections::{HashMap, HashSet};

use futures_util::future::{join, join_all};

use crate::Vendetta;
use crate::backup::foreign::ForeignSeries;
use crate::error::Result;
use crate::library::searching::number;
use crate::library::{Edit, LibraryEntry, Tracking, TrackingStatus};
use crate::model::*;
use crate::sources::matching::{SourceChapter, words};
use crate::sources::{SourceLink, SourcePlace};
use crate::store::now;
use crate::t;
use super::*;
use super::series::*;

/// How long a series isn't asked about again when the library is updated.
pub(super) const CHECK_AGAIN: i64 = 15 * 60;

impl Vendetta {
    /// Nobody else has to hear about it.
    pub(crate) fn set_own_tracking(&self, item: SeriesItem, tracking: Option<Tracking>) -> Result<()> {
        let id = item.id.clone();
        if tracking.is_some() && self.store.links(BUILT_IN, &id)?.is_empty() {
            // Backups and moving to another source go by links.
            self.store.link(BUILT_IN, &id, &self.own_link(&id)?)?;
        }
        // The line below a title in search results names the source, which isn't true for long.
        self.store.edit(BUILT_IN, SeriesItem { subtitle: None, ..item }, tracking.clone())?;
        self.store.settle(BUILT_IN, &Edit { series: id, base: None, wanted: tracking.clone() }, tracking.as_ref())
    }
    /// Returns whether a series in the library has something new.
    pub(super) fn note_chapters(&self, series: &str, chapters: &[SourceChapter]) -> Result<bool> {
        let Some((newest, date)) = newest(chapters) else { return Ok(false) };
        let Some(entry) = self.store.library(BUILT_IN)?.into_iter().find(|e| e.item.id == series) else { return Ok(false) };
        if number(entry.item.chapter.as_deref()) == number(Some(&newest)) {
            return Ok(false);
        }
        self.store.update_item(BUILT_IN, SeriesItem { chapter: Some(newest), updated_at: Some(date), ..entry.item })?;
        Ok(true)
    }
    /// Asks the sources for new chapters of what is being read. Each is kept at once, so it can be cut short.
    /// Returns the newest chapters that were known before.
    pub(crate) async fn update_series(&self) -> Result<HashMap<String, f64>> {
        use TrackingStatus::*;
        let _turn = self.updating.lock().await;
        let known = self.latest(BUILT_IN)?;
        let checked = self.store.checked_series()?;
        let last = |id: &String| checked.get(id).copied().unwrap_or(0);
        let mut wanted: Vec<_> = self.store.library(BUILT_IN)?.into_iter()
            .filter(|e| matches!(e.tracking.status, Reading | Rereading | Planned | OnHold) && now() - last(&e.item.id) >= CHECK_AGAIN)
            .map(|e| e.item.id)
            .collect();
        wanted.sort_by_key(last);
        let (mut worked, mut failure) = (wanted.is_empty(), None);
        for some in wanted.chunks(AT_ONCE) {
            let results = join_all(some.iter().map(|series| async move {
                let link = self.link_in_use(series)?;
                self.source_chapters(link, true).await
            })).await;
            for (series, result) in some.iter().zip(results) {
                match result {
                    Ok(chapters) => {
                        worked = true;
                        self.note_chapters(series, &chapters)?;
                        if self.store.remembered_series(series)?.is_none() {
                            self.store.remember_series(&[(series.clone(), self.own_link(series)?)])?;
                        }
                        self.store.check_series(series)?;
                    }
                    Err(e) => {
                        self.platform.log(format!("no chapters of {series}: {e}"));
                        failure = Some(e);
                    }
                }
            }
        }
        self.remember_latest(BUILT_IN)?;
        // One source that is down shouldn't look like a failure of all.
        failure.filter(|_| !worked).map_or(Ok(known), Err)
    }
    pub(crate) async fn sync_everything(&self, fetch: bool) -> Result<()> {
        let mut trackers = vec![];
        for t in self.store.trackers()? {
            if self.store.account(&t.id)?.is_some() {
                trackers.push(t.id);
            }
        }
        let others = async {
            let mut result = Ok(());
            for t in trackers {
                let one = self.sync_one(&t, fetch).await.map(drop);
                result = result.and(one);
            }
            result
        };
        let own = async { if fetch { self.update_series().await.map(drop) } else { Ok(()) } };
        let (others, own) = join(others, own).await;
        others.and(own)
    }
    /// What is saved anywhere. A series that is in several places is there once, as the place where the reader is furthest has it.
    pub(crate) fn everything(&self) -> Result<Vec<LibraryEntry>> {
        let mut all: Vec<LibraryEntry> = vec![];
        let mut known: HashMap<String, usize> = HashMap::new();
        let clusters: HashMap<_, _> = self.store.all_twins()?.into_iter().map(|t| ((t.tracker, t.item.id), t.cluster)).collect();
        for tracker in self.all_trackers()? {
            let entries = self.dressed(&tracker, self.store.library(&tracker)?)?;
            if entries.is_empty() {
                continue;
            }
            let manifest = self.manifest(&tracker).ok();
            let name = if tracker == BUILT_IN { t::everything::THIS_DEVICE.get().to_owned() } else { manifest.as_ref().map_or(tracker.clone(), |m| m.name.clone()) };
            let most = manifest.and_then(|m| m.tracking?.score).map_or(10.0, |s| s.max);
            let mut links: HashMap<String, Vec<String>> = HashMap::new();
            for (series, link) in self.store.all_links(&tracker)? {
                links.entry(series).or_default().push(format!("link {}", series_id(link.place, &link.source, &link.manga)));
            }
            // Signed out, nothing is about to be sent.
            let sends = self.store.account(&tracker)?.is_some();
            let mut fresh = vec![];
            for mut entry in entries {
                entry.pending &= sends;
                entry.tracking.score = entry.tracking.score.map(|s| s * 10.0 / most);
                let mut keys: Vec<_> = links.remove(&entry.item.id).unwrap_or_default();
                if tracker == BUILT_IN {
                    keys.push(format!("link {}", entry.item.id));
                }
                keys.extend(clusters.get(&(tracker.clone(), entry.item.id.clone())).map(|c| format!("twin {c}")));
                let name_words = Some(words(&entry.item.title)).filter(|w| !w.is_empty()).unwrap_or_else(|| entry.item.id.clone());
                let main = format!("title {name_words}");
                // Another name only counts when it's the other's main one. Short ones are shared too often.
                let others: Vec<_> = entry.item.other_titles.iter().map(|t| words(t)).filter(|w| w.chars().count() > 3).collect();
                let same = keys.iter().chain([&main, &format!("other {name_words}")]).find_map(|k| known.get(k))
                    .or_else(|| others.iter().find_map(|o| known.get(&format!("title {o}"))))
                    .copied();
                let id = listed_id(&tracker, &entry.item.id);
                let entry = LibraryEntry { item: SeriesItem { id, ..entry.item }, saved_in: vec![name.clone()], ..entry };
                let place = match same {
                    Some(i) if !all[i].saved_in.contains(&name) => {
                        all[i] = joined(all[i].clone(), entry);
                        i
                    }
                    _ => {
                        all.push(entry);
                        all.len() - 1
                    }
                };
                fresh.extend(keys.into_iter().chain([main]).chain(others.into_iter().map(|o| format!("other {o}"))).map(|k| (k, place)));
            }
            for (key, place) in fresh {
                known.entry(key).or_insert(place);
            }
        }
        Ok(all)
    }
    fn linked_sources(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        if self.demo { self.demo_links(tracker) } else { self.store.linked_sources(tracker) }
    }
    /// The names of the sources by series, as the ids are in that tracker's library.
    pub(crate) fn linked(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        if tracker != BUILT_IN {
            return self.linked_sources(tracker);
        }
        let mut all: HashMap<String, HashSet<String>> = HashMap::new();
        for owner in self.all_trackers()? {
            all.extend(self.linked_sources(&owner)?.into_iter().map(|(series, names)| (listed_id(&owner, &series), names)));
        }
        // One that is saved in several places can be read when any of them has a source.
        for entry in self.everything()? {
            let more: HashSet<String> = entry.also.iter().filter_map(|id| all.get(id)).flatten().cloned().collect();
            if !more.is_empty() {
                all.entry(entry.item.id).or_default().extend(more);
            }
        }
        Ok(all)
    }
    /// Another app's series, when it's from a source that can run here. Nothing has to be looked up then.
    pub(crate) fn imported_item(&self, s: &ForeignSeries) -> Result<Option<SeriesItem>> {
        let Some((source, id)) = s.source.as_ref().and_then(|s| Some((s, s.id?.to_string()))).filter(|_| self.runs_extensions()) else { return Ok(None) };
        let extensions = self.store.extensions()?;
        if !extensions.iter().any(|e| e.has(&id)) || source.manga.is_empty() {
            return Ok(None);
        }
        let link = SourceLink {
            place: SourcePlace::Device,
            source: id,
            source_name: source.name.clone(),
            manga: source.manga.clone(),
            title: s.title.clone(),
            cover: s.cover.clone(),
            detail: Some(serde_json::json!({ "url": source.manga, "title": s.title }).to_string()),
        };
        let series = series_id(link.place, &link.source, &link.manga);
        self.store.remember_series(&[(series.clone(), link)])?;
        Ok(Some(SeriesItem { id: series, title: s.title.clone(), other_titles: s.other_titles.clone(), cover: s.cover.clone(), ..Default::default() }))
    }
}

/// One series from two places.
pub(super) fn joined(a: LibraryEntry, b: LibraryEntry) -> LibraryEntry {
    let read = |e: &LibraryEntry| number(e.tracking.chapter.as_deref()).unwrap_or(-1.0);
    let (mut main, rest) = if read(&b) > read(&a) { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
    main.saved_in = a.saved_in.into_iter().chain(b.saved_in).collect();
    main.also.extend(rest.also);
    main.also.push(rest.item.id);
    main.pending |= rest.pending;
    main
}
