//! The library on this device, and the merged library of all trackers.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use futures_util::future::{join, join_all};

use crate::Vendetta;
use crate::backup::other_apps::ImportedSeries;
use crate::error::Result;
use crate::jobs::lock;
use crate::library::text_search::parse_number;
use crate::library::{LibraryEntry, Tracking, TrackingStatus};
use crate::model::*;
use crate::series::form::SeriesAnswer;
use crate::sources::chapter_matching::comparison_key;
use crate::sources::{SourceLink, SourceBackend};
use crate::store::is_within;
use crate::t;
use super::*;

/// A library update skips series that were checked less than this many seconds ago.
pub(super) const CHECK_INTERVAL_SECONDS: i64 = 15 * 60;

/// Descriptions and covers that are older are fetched again along with the chapters.
const DETAILS_MAX_AGE_SECONDS: i64 = 14 * 24 * 3600;

impl Vendetta {
    /// Saves tracking in the library on this device.
    pub(crate) fn save_local_tracking(&self, item: SeriesItem, tracking: Option<Tracking>) -> Result<()> {
        if tracking.is_some() && self.store.source_links(BUILT_IN, &item.id)?.is_empty() {
            // Backups and migration rely on links.
            self.store.add_source_link(BUILT_IN, &item.id, &self.original_link(&item.id)?)?;
        }
        // The subtitle in search results names the source, which can change later.
        self.store.save_edit(BUILT_IN, SeriesItem { subtitle: None, ..item }, tracking)
    }
    /// Saves the latest chapter. Returns whether it is a new one of a series in the library.
    pub(crate) fn save_latest_chapter(&self, series: &str, newest: Option<(String, String)>) -> Result<bool> {
        let Some((newest, date)) = newest else { return Ok(false) };
        let Some(entry) = self.store.entry(BUILT_IN, series)? else { return Ok(false) };
        if parse_number(entry.item.chapter.as_deref()) == parse_number(Some(&newest)) {
            return Ok(false);
        }
        self.store.update_item(BUILT_IN, SeriesItem { chapter: Some(newest), updated_at: Some(date), ..entry.item })?;
        Ok(true)
    }
    /// Fetches new chapters of the series that the user reads or plans to read. Each result is saved right away, so the update can be
    /// interrupted. `marks_seen` works like `is_seen` of `sync_one`.
    pub(crate) async fn update_chapters_of_series(&self, marks_seen: bool) -> Result<()> {
        use TrackingStatus::*;
        let _guard = self.updating.lock().await;
        let check_times = self.store.chapter_check_times()?;
        let last_check = |id: &String| check_times.get(id).copied().unwrap_or(0);
        let mut due_series: Vec<_> = self.store.library(BUILT_IN)?.into_iter()
            .filter(|e| matches!(e.tracking.status, Reading | Rereading | Planned | OnHold) && !is_within(last_check(&e.item.id), CHECK_INTERVAL_SECONDS))
            .map(|e| e.item.id)
            .collect();
        due_series.sort_by_key(last_check);
        let links_by_series = due_series.into_iter().map(|series| Ok((self.source_links(BUILT_IN.to_owned(), series.clone())?, series))).collect::<Result<Vec<_>>>()?;
        let updated_series = Mutex::new(vec![]);
        let (has_worked, error) = self.fetch_chapters_of_many(BUILT_IN, links_by_series, |series, lists| {
            self.save_latest_chapter(series, self.latest_corrected_chapter(BUILT_IN, series, lists)?)?;
            if self.store.cached_source_link(series)?.is_none() {
                self.store.cache_source_links(&[(series.to_owned(), self.original_link(series)?)])?;
            }
            lock(&updated_series).push(series.to_owned());
            self.store.mark_chapters_checked(series)
        }).await?;
        if marks_seen {
            self.mark_library_notified(BUILT_IN)?;
            let updated = std::mem::take(&mut *lock(&updated_series));
            self.refresh_old_details(&updated).await;
        }
        // The library lists the sources that didn't answer, see `refresh_problems`. Only a missing connection isn't in that list.
        let is_offline = |e: &CoreError| matches!(e, CoreError::Network { is_offline: true, .. });
        let error = error.filter(|e| !has_worked && is_offline(e));
        self.save_sync_result(BUILT_IN, error.as_ref())?;
        error.map_or(Ok(()), Err)
    }
    /// Fetches descriptions and covers again when they are old, because their urls change when a site moves. Only a few series each time,
    /// as each is one more request. The caller passes only series whose source responded, or sources that are down would be tried each time.
    pub(crate) async fn refresh_old_details(&self, series: &[String]) {
        let is_old = |id: &&String| self.cached::<SeriesAnswer>(BUILT_IN, "series", (id,)).is_none_or(|(_, age)| age > DETAILS_MAX_AGE_SECONDS);
        let outdated: Vec<_> = series.iter().filter(is_old).take(SOURCES_PER_REQUEST).collect();
        // Errors are ignored: fetching the chapters reported them already.
        join_all(outdated.into_iter().map(|id| self.fetch::<SeriesAnswer>(BUILT_IN, "series", (id,)))).await;
    }
    pub(crate) async fn sync_all_trackers(&self, fetch: bool) -> Result<()> {
        let mut trackers = vec![];
        for t in self.store.trackers()? {
            if self.store.account(&t.id)?.is_some() {
                trackers.push(t.id);
            }
        }
        let others = async {
            let mut result = Ok(());
            for t in trackers {
                let synced = self.sync_tracker(&t, fetch, true).await;
                result = result.and(synced.and_then(|problem| problem.map_or(Ok(()), Err)));
            }
            result
        };
        let local = async { if fetch { self.update_chapters_of_series(true).await } else { Ok(()) } };
        let (others, local) = join(others, local).await;
        others.and(local)
    }
    /// The library entries of all trackers. A series that several trackers have is listed once, with the entry that has the most progress.
    pub(crate) fn merged_library(&self) -> Result<Vec<LibraryEntry>> {
        let mut merged: Vec<LibraryEntry> = vec![];
        let mut indices: HashMap<String, usize> = HashMap::new();
        let series_numbers = self.store.series_numbers()?;
        for tracker in self.library_tracker_ids()? {
            let entries = self.with_display_details(&tracker, self.store.library(&tracker)?)?;
            if entries.is_empty() {
                continue;
            }
            let manifest = self.manifest(&tracker).ok();
            let tracker_name = if tracker == BUILT_IN { t::everything::THIS_DEVICE.get().to_owned() } else { manifest.as_ref().map_or(tracker.clone(), |m| m.name.clone()) };
            let max_score = manifest.and_then(|m| m.tracking?.score).map_or(10.0, |s| s.max);
            let mut links: HashMap<String, Vec<String>> = HashMap::new();
            for (series, link) in self.store.all_source_links(&tracker)? {
                links.entry(series).or_default().push(format!("link {}", series_id(link.backend, &link.source, &link.manga)));
            }
            // Without a login nothing will be sent, so nothing is pending.
            let is_signed_in = self.store.account(&tracker)?.is_some();
            let mut new_keys = vec![];
            for mut entry in entries {
                entry.is_pending &= is_signed_in;
                entry.tracking.score = entry.tracking.score.map(|s| s * 10.0 / max_score);
                let mut keys: Vec<_> = links.remove(&entry.item.id).unwrap_or_default();
                if tracker == BUILT_IN {
                    keys.push(format!("link {}", entry.item.id));
                }
                keys.extend(series_numbers.get(&(tracker.clone(), entry.item.id.clone())).map(|n| format!("series {n}")));
                let title_key = Some(comparison_key(&entry.item.title)).filter(|w| !w.is_empty()).unwrap_or_else(|| entry.item.id.clone());
                let main_key = format!("title {title_key}");
                // An alternative title only matches the main title of another entry, and short ones are too common to match.
                let other_title_keys: Vec<_> = entry.item.other_titles.iter().map(|t| comparison_key(t)).filter(|w| w.chars().count() > 3).collect();
                let same_series = keys.iter().chain([&main_key, &format!("other {title_key}")]).find_map(|k| indices.get(k))
                    .or_else(|| other_title_keys.iter().find_map(|o| indices.get(&format!("title {o}"))))
                    .copied();
                let id = listed_id(&tracker, &entry.item.id);
                let entry = LibraryEntry { item: SeriesItem { id, ..entry.item }, tracker_names: vec![tracker_name.clone()], ..entry };
                let index = match same_series {
                    Some(i) if !merged[i].tracker_names.contains(&tracker_name) => {
                        merged[i] = merge_entries(merged[i].clone(), entry);
                        i
                    }
                    _ => {
                        merged.push(entry);
                        merged.len() - 1
                    }
                };
                new_keys.extend(keys.into_iter().chain([main_key]).chain(other_title_keys.into_iter().map(|o| format!("other {o}"))).map(|k| (k, index)));
            }
            for (key, index) in new_keys {
                indices.entry(key).or_insert(index);
            }
        }
        Ok(merged)
    }
    fn load_source_names(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        if self.demo { self.demo_links(tracker) } else { self.store.linked_source_names(tracker) }
    }
    /// The names of the linked sources of each series, by the ids that the tracker's library uses.
    pub(crate) fn source_names_by_series(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        if tracker != BUILT_IN {
            return self.load_source_names(tracker);
        }
        let mut names_by_series: HashMap<String, HashSet<String>> = HashMap::new();
        for owner in self.library_tracker_ids()? {
            names_by_series.extend(self.load_source_names(&owner)?.into_iter().map(|(series, names)| (listed_id(&owner, &series), names)));
        }
        // A series that several trackers have can be read if any of its entries has a source.
        for entry in self.merged_library()? {
            let other_names: HashSet<String> = entry.other_ids.iter().filter_map(|id| names_by_series.get(id)).flatten().cloned().collect();
            if !other_names.is_empty() {
                names_by_series.entry(entry.item.id).or_default().extend(other_names);
            }
        }
        Ok(names_by_series)
    }
    /// The item for a series from another app's backup, if its source is installed. It needs no search then.
    pub(crate) fn item_from_import(&self, s: &ImportedSeries) -> Result<Option<SeriesItem>> {
        let Some((source, id)) = s.source.as_ref().and_then(|s| Some((s, s.id?.to_string()))).filter(|_| self.can_run_extensions()) else { return Ok(None) };
        let extensions = self.store.extensions()?;
        if !extensions.iter().any(|e| e.has_source(&id)) || source.manga.is_empty() {
            return Ok(None);
        }
        let link = SourceLink {
            backend: SourceBackend::Device,
            source: id,
            source_name: source.name.clone(),
            manga: source.manga.clone(),
            title: s.title.clone(),
            cover: s.cover.clone(),
            detail: Some(serde_json::json!({ "url": source.manga, "title": s.title }).to_string()),
        };
        let series = series_id(link.backend, &link.source, &link.manga);
        self.store.cache_source_links(&[(series.clone(), link)])?;
        Ok(Some(SeriesItem { id: series, title: s.title.clone(), other_titles: s.other_titles.clone(), cover: s.cover.clone(), ..Default::default() }))
    }
}

/// Merges two entries of the same series.
pub(super) fn merge_entries(a: LibraryEntry, b: LibraryEntry) -> LibraryEntry {
    let read_chapter = |e: &LibraryEntry| parse_number(e.tracking.chapter.as_deref()).unwrap_or(-1.0);
    let (mut main, rest) = if read_chapter(&b) > read_chapter(&a) { (b.clone(), a.clone()) } else { (a.clone(), b.clone()) };
    main.tracker_names = a.tracker_names.into_iter().chain(b.tracker_names).collect();
    main.other_ids.extend(rest.other_ids);
    main.other_ids.push(rest.item.id);
    main.is_pending |= rest.is_pending;
    main
}
