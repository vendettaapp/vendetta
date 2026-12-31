//! Imports a library from a backup of another app. Other apps identify a series by its source, so it is searched on the tracker first.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_id};
use crate::backup::other_apps::{self, ImportedLibrary, ImportedSeries};
use crate::backup::local_backups::WayBack;
use crate::backup::{BookmarkRow, CategoryRow, HistoryRow, LinkRow, BackupTables, possible_time};
use crate::library::last_activity::ImportedProgress;
use crate::library::history::ChapterProgress;
use crate::library::organization::Bookmark;
use crate::library::text_search::parse_number;
use crate::model::{Action, Component, FilterValue, SearchResults, SeriesItem, SeriesPage};
use crate::series::chapter_numbers::CHAPTER_NUMBER_LIMIT;
use crate::series::chapters::normalize_number;
use crate::sources::chapter_matching::comparison_key;
use crate::sources::{ExtensionChange, SourceLink, SourceBackend, title_similarity};
use crate::store::now;
use crate::t;
use crate::trackers::differences::is_same_chapter;
use crate::trackers::install::sha256;
use crate::{CoreError, PluginKind, Result, SeriesOptions, Tracking, TrackingStatus, Vendetta};

/// How long the result of looking up an imported series is kept.
const MATCH_KEPT_SECONDS: u32 = 7 * 86_400;

/// The parsed backup of another app, or the library of an account.
#[derive(Debug, uniffi::Object)]
pub struct ImportFile {
    pub(super) library: ImportedLibrary,
    /// The id of the `AccountImporter` that loaded it.
    pub(super) importer: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportSummary {
    pub app: String,
    /// Seconds since 1970, if the app saves it.
    pub created_at: Option<i64>,
    pub series_count: u32,
    pub read_chapter_count: u32,
    pub category_count: u32,
    /// What the user should know before they import it.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportRow {
    pub index: u32,
    pub title: String,
    /// The cover's URL on the source, which may no longer work.
    pub cover: Option<String>,
    /// Such as "Reading · Chapter 45 · 8/10 · Some Scans".
    pub detail: String,
}

/// The candidates for an imported series on the tracker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ImportMatch {
    /// Whether the first candidate is certainly the series. Otherwise the user has to pick one.
    pub is_certain: bool,
    /// Best match first. Empty if nothing was found.
    pub candidates: Vec<SeriesItem>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportPick {
    pub index: u32,
    pub item: SeriesItem,
}

/// What importing a series does to the library.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum ImportEffect {
    Added,
    /// The library has the series with another status or progress. The current one stays unless the imported one is further.
    Different,
    /// The library has the series like this already.
    Same,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportComparison {
    pub index: u32,
    pub effect: ImportEffect,
    /// The status and progress in the library, now and afterwards, if they are different.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportReport {
    pub series_count: u32,
    pub chapter_count: u32,
    /// The names of sources with imported series whose extensions aren't installed.
    pub missing_sources: Vec<String>,
    /// Packages from the added repositories that provide missing sources, for `install_extensions`.
    pub available_extensions: Vec<String>,
}

#[uniffi::export]
impl ImportFile {
    pub fn summary(&self) -> ImportSummary {
        let library = &self.library;
        ImportSummary {
            app: library.app.to_owned(),
            created_at: library.created_at,
            series_count: library.series.len() as u32,
            read_chapter_count: library.series.iter().flat_map(|s| &s.chapters).filter(|c| c.is_read).count() as u32,
            category_count: library.categories.len() as u32,
            note: (library.left_out_count > 0).then(|| t::import::left_out(library.left_out_count.into(), library.app)),
        }
    }
    pub fn series(&self) -> Vec<ImportRow> {
        self.library.series.iter().enumerate().map(|(index, s)| {
            let tracking = tracking_from_import(s);
            let score = tracking.score.map(|n| format!("{}/10", normalize_number(&n.to_string())));
            let doubt = s.is_progress_uncertain.then(|| t::import::PROGRESS_UNCERTAIN.get().to_owned());
            let parts = [Some(tracking.status.label()), tracking.chapter.map(t::chapters::chapter), doubt, score, s.source.as_ref().map(|s| s.name.clone()).filter(|n| !n.is_empty())];
            ImportRow { index: index as u32, title: s.title.clone(), cover: s.cover.clone(), detail: parts.into_iter().flatten().collect::<Vec<_>>().join(" · ") }
        }).collect()
    }
}

#[uniffi::export]
impl Vendetta {
    pub fn open_import(&self, data: Vec<u8>) -> Result<Arc<ImportFile>> {
        other_apps::parse_import(&data).map(|library| Arc::new(ImportFile { library, importer: None }))
    }

    /// Searches the tracker for the series at `index`. The result is kept for some days, because looking up thousands of series takes long.
    pub async fn match_import(&self, tracker: String, file: Arc<ImportFile>, index: u32) -> Result<ImportMatch> {
        let Some(s) = file.library.series.get(index as usize) else { return Ok(ImportMatch { is_certain: false, candidates: vec![] }) };
        if tracker == BUILT_IN && let Some(item) = self.item_from_import(s)? {
            return Ok(ImportMatch { is_certain: true, candidates: self.with_display_details(&tracker, vec![item])? });
        }
        let key = match_key(s);
        if let Some(known) = self.store.cached_response(&tracker, &key)?.and_then(|kept| serde_json::from_slice(&kept).ok()) {
            return Ok(known);
        }
        let titles: Vec<_> = [&s.title].into_iter().chain(&s.other_titles).cloned().collect();
        let found = self.match_series(&tracker, &titles, &s.tracker_urls).await?;
        // Something can be missing for only a moment, so that is looked up again.
        if !found.candidates.is_empty() {
            self.keep_match(&tracker, &key, &found)?;
        }
        Ok(found)
    }

    /// Remembers which series the user picked for the one at `index`, or that they left it out, for when they continue later.
    pub fn save_import_pick(&self, tracker: String, file: Arc<ImportFile>, index: u32, found: ImportMatch, pick: Option<SeriesItem>) -> Result<()> {
        let Some(s) = file.library.series.get(index as usize) else { return Ok(()) };
        let mut candidates = found.candidates;
        if let Some(pick) = &pick {
            candidates.retain(|c| c.id != pick.id);
            candidates.insert(0, pick.clone());
        }
        self.keep_match(&tracker, &match_key(s), &ImportMatch { is_certain: pick.is_some(), candidates })
    }

    /// What importing these does to the library.
    pub fn compare_import(&self, tracker: String, file: Arc<ImportFile>, picks: Vec<ImportPick>) -> Result<Vec<ImportComparison>> {
        let library = self.tracking_by_id(&tracker)?;
        picks.into_iter().filter_map(|pick| Some((file.library.series.get(pick.index as usize)?, pick))).map(|(series, pick)| {
            let imported = self.convert_tracking(&tracker, tracking_from_import(series))?;
            let (effect, detail) = match library.get(&pick.item.id) {
                None => (ImportEffect::Added, None),
                Some(current) => {
                    let is_same = |other: &Tracking| other.status == current.status && is_same_chapter(&other.chapter, &current.chapter);
                    let updated = merge_tracking(Some(current), imported.clone());
                    if !is_same(&updated) {
                        (ImportEffect::Different, Some(t::import::changes_to(updated.summary(), current.summary())))
                    } else if !is_same(&imported) {
                        (ImportEffect::Different, Some(t::import::stays(current.summary())))
                    } else {
                        (ImportEffect::Same, None)
                    }
                }
            };
            Ok(ImportComparison { index: pick.index, effect, detail })
        }).collect()
    }

    /// Searches the tracker for a series that the user picks. Hidden series and series in the library are included.
    pub async fn search_import_candidates(&self, tracker: String, query: String) -> Result<Vec<SeriesItem>> {
        let found: SearchResults = self.call(&tracker, "search.query", (query, HashMap::<String, FilterValue>::new(), None::<String>)).await?;
        self.with_display_details(&tracker, found.items)
    }

    /// Adds the picked series, chapters, bookmarks, categories and source links. Progress is never lowered. A local backup
    /// of the current state is created first. Call `sync` afterwards.
    pub fn finish_import(&self, tracker: String, file: Arc<ImportFile>, picks: Vec<ImportPick>) -> Result<ImportReport> {
        self.create_way_back(WayBack::Importing)?;
        let mut library = self.tracking_by_id(&tracker)?;
        let linked_sources = self.store.linked_source_names(&tracker)?;
        let extensions = self.store.extensions()?;
        // The clock of the other device can be wrong, and an account may only have the date of a release that is still to come.
        let imported_at = now();
        let past_time = |at: i64| possible_time(at).min(imported_at);
        let created_at = file.library.created_at.unwrap_or(imported_at);
        let mut tables = BackupTables::default();
        let mut categories: Vec<_> = file.library.categories.iter().map(|c| CategoryRow { tracker: tracker.clone(), name: c.clone(), series: vec![], rule: Default::default(), options: Default::default() }).collect();
        let (mut series_ids, mut missing_sources) = (HashSet::new(), BTreeMap::new());
        for pick in picks {
            let Some(s) = file.library.series.get(pick.index as usize) else { continue };
            let item = self.with_original_details(&tracker, pick.item)?;
            let imported = self.convert_tracking(&tracker, tracking_from_import(s))?;
            let previous = library.get(&item.id);
            let updated = merge_tracking(previous, imported);
            if previous != Some(&updated) {
                // Only the tracker that the user selected changes, not the ones that are linked to it.
                self.save_tracking(tracker.clone(), item.clone(), Some(updated.clone()), false, |_| false)?;
                if let Some((chapter, read_at)) = updated.chapter.clone().zip(s.read_at).filter(|(chapter, _)| previous.and_then(|p| p.chapter.as_ref()) != Some(chapter)) {
                    let (tracker, series) = self.resolve_series(tracker.clone(), item.id.clone());
                    self.update_series_options(&tracker, &series, |o| SeriesOptions { imported_progress: Some(ImportedProgress { chapter, read_at: past_time(read_at) }), ..o })?;
                }
                library.insert(item.id.clone(), updated);
            }
            if let Some(mode) = s.reader_mode {
                self.import_reader_mode(&tracker, &item.id, mode)?;
            }
            for c in categories.iter_mut().filter(|c| s.categories.contains(&c.name)) {
                c.series.push(item.id.clone());
            }
            // Some apps don't save when a chapter was read. The latest known time of the series is used then.
            let last_read = s.chapters.iter().filter_map(|c| c.read_at).max().unwrap_or(created_at);
            for c in s.chapters.iter().filter(|c| c.number >= 0.0) {
                let label = normalize_number(&c.number.to_string());
                let (chapter, name) = (format!("c{label}"), format!("Chapter {label}"));
                let read_at = past_time(c.read_at.unwrap_or(last_read));
                if c.is_bookmarked {
                    let bookmark = Bookmark { item: item.clone(), chapter: chapter.clone(), name: name.clone(), added_at: read_at };
                    tables.bookmarks.push(BookmarkRow { tracker: tracker.clone(), bookmark });
                }
                if c.is_read || c.page_index > 0 {
                    let reading = ChapterProgress { chapter, name, page: c.page_index, page_offset: 0.0, page_count: c.page_count, is_finished: c.is_read, read_at };
                    tables.history.push(HistoryRow { tracker: tracker.clone(), item: item.clone(), reading, seconds: c.seconds, first_read_at: read_at });
                }
            }
            if let Some((source, id)) = s.source.as_ref().and_then(|s| Some((s, s.id?.to_string()))).filter(|_| self.can_run_extensions()) {
                if !extensions.iter().any(|e| e.has_source(&id)) && !source.name.is_empty() {
                    missing_sources.insert(source.name.clone(), id.clone());
                }
                // Series that have source links already keep them.
                if !linked_sources.contains_key(&item.id) && !source.name.is_empty() {
                    let detail = serde_json::json!({ "url": source.manga, "title": s.title }).to_string();
                    let link = SourceLink {
                        backend: SourceBackend::Device, source: id, source_name: source.name.clone(), manga: source.manga.clone(),
                        title: s.title.clone(), cover: None, detail: Some(detail),
                    };
                    tables.links.push(LinkRow { tracker: tracker.clone(), series: item.id.clone(), link });
                }
            }
            series_ids.insert(item.id);
        }
        tables.categories = categories.into_iter().filter(|c| !c.series.is_empty()).collect();
        tables.limit_times();
        self.store.import_tables(&tables, |_| false)?;
        if let Some(importer) = file.importer {
            self.forget_account_import(importer.to_owned())?;
        }
        let chapter_ids = tables.history.iter().filter(|h| h.reading.is_finished).map(|h| (&h.item.id, &h.reading.chapter)).collect::<HashSet<_>>().len();
        let mut available = BTreeSet::new();
        for id in missing_sources.values() {
            available.extend(self.provider(SourceBackend::Device)?.extension_providing(id)?);
        }
        Ok(ImportReport { series_count: series_ids.len() as u32, chapter_count: chapter_ids as u32, missing_sources: missing_sources.into_keys().collect(), available_extensions: available.into_iter().collect() })
    }

    /// Installs all packages it can, and returns the first error afterwards.
    pub async fn install_extensions(&self, packages: Vec<String>) -> Result<()> {
        let mut result = Ok(());
        for package in packages {
            result = result.and(self.change_extension(SourceBackend::Device, package, ExtensionChange::Install).await);
        }
        result
    }
}

impl Vendetta {
    /// The status and progress of all series, by their id in the tracker's library. The one that is all trackers together has those of each.
    fn tracking_by_id(&self, tracker: &str) -> Result<HashMap<String, Tracking>> {
        let mut library = HashMap::new();
        for owner in self.trackers_in(tracker.to_owned())? {
            library.extend(self.store.library(&owner)?.into_iter().map(|e| (if owner == tracker { e.item.id } else { listed_id(&owner, &e.item.id) }, e.tracking)));
        }
        Ok(library)
    }
    fn keep_match(&self, tracker: &str, key: &str, found: &ImportMatch) -> Result<()> {
        self.store.cache_response(tracker, key, &serde_json::to_vec(found).map_err(CoreError::internal)?, MATCH_KEPT_SECONDS)
    }
    /// Searches a tracker or a comment provider for a series. `titles` are all its titles, the main one first. `urls` are its pages on other sites.
    pub(crate) async fn match_series(&self, tracker: &str, titles: &[String], urls: &[String]) -> Result<ImportMatch> {
        // A link to the series is more reliable than titles.
        if let Some(id) = urls.iter().find_map(|p| self.series_id_for_url(tracker, p)) && let Ok(page) = self.load_series(tracker.to_owned(), id).await {
            return Ok(ImportMatch { is_certain: true, candidates: self.with_display_details(tracker, vec![page.info.item(None)])? });
        }
        let main_title = titles.first().map(|t| comparison_key(t)).unwrap_or_default();
        let mut candidates: Vec<SeriesItem> = vec![];
        for query in search_queries(titles) {
            let items = self.search_plugin(tracker, query).await?;
            candidates.extend(items.into_iter().filter(|m| !candidates.iter().any(|f| f.id == m.id)).collect::<Vec<_>>());
            if candidates.iter().any(|m| title_match_score(m, titles) == 1000) {
                break;
            }
        }
        candidates.sort_by_key(|m| std::cmp::Reverse((title_match_score(m, titles), comparison_key(&m.title) == main_title)));
        candidates.truncate(8);
        let exact_count = candidates.iter().filter(|m| title_match_score(m, titles) == 1000).count();
        let exact_main_title_count = candidates.iter().take(exact_count).filter(|m| comparison_key(&m.title) == main_title).count();
        let mut is_certain = exact_count == 1 || exact_main_title_count == 1;
        if !is_certain && !urls.is_empty() {
            // Without a certain title, a candidate that links to one of the known pages is the series.
            let likely_count = candidates.iter().take(3).filter(|m| title_match_score(m, titles) >= MIN_LIKELY_SCORE).count();
            for i in 0..likely_count {
                if self.external_urls(tracker, &candidates[i].id).await?.iter().any(|l| normalized_url(l).is_some_and(|l| urls.iter().any(|u| normalized_url(u).as_ref() == Some(&l)))) {
                    let candidate = candidates.remove(i);
                    candidates.insert(0, candidate);
                    is_certain = true;
                    break;
                }
            }
        }
        Ok(ImportMatch { is_certain, candidates: self.with_display_details(tracker, candidates)? })
    }
    fn has_comments(&self, plugin: &str) -> bool {
        self.manifest(plugin).is_ok_and(|m| m.kind == PluginKind::Comments)
    }
    /// Searches a tracker or a comment provider by title.
    pub(crate) async fn search_plugin(&self, plugin: &str, query: String) -> Result<Vec<SeriesItem>> {
        if self.has_comments(plugin) {
            return self.call(plugin, "search", (query,)).await;
        }
        // `search` isn't used, because it leaves out hidden series and can leave out series in the library.
        let results: SearchResults = self.call(plugin, "search.query", (query, HashMap::<String, FilterValue>::new(), None::<String>)).await?;
        Ok(results.items)
    }
    /// The URLs of the series on other sites.
    async fn external_urls(&self, plugin: &str, series: &str) -> Result<Vec<String>> {
        if self.has_comments(plugin) {
            return self.call(plugin, "links?", (series,)).await.map(Option::unwrap_or_default);
        }
        Ok(page_urls(&self.load_series(plugin.to_owned(), series.to_owned()).await?).into_iter().map(str::to_owned).collect())
    }
}

/// The key of a match in the cache of the tracker.
fn match_key(s: &ImportedSeries) -> String {
    let names: Vec<_> = [&s.title].into_iter().chain(&s.other_titles).chain(&s.tracker_urls).map(String::as_str).collect();
    format!("import:{}", sha256(names.join("\n").as_bytes()))
}

/// The titles to search for, best first.
fn search_queries(titles: &[String]) -> Vec<String> {
    let without_additions = |title: &String| {
        // Sources add text such as "(Official)" and "[Season 2]", and some use dashes instead of spaces.
        let mut depth = 0;
        let title: String = title.chars().filter(|c| {
            depth += i32::from(matches!(c, '(' | '['));
            let is_kept = depth == 0;
            depth -= i32::from(matches!(c, ')' | ']') && depth > 0);
            is_kept
        }).collect();
        title.replace(['-', '_'], " ").trim().to_owned()
    };
    let mut seen = HashSet::new();
    let first = titles.first().into_iter().flat_map(|t| [t.trim().to_owned(), without_additions(t)]);
    let other_titles = titles.iter().skip(1).filter(|t| t.is_ascii()).cloned();
    first.chain(other_titles).filter(|t| !t.is_empty() && seen.insert(t.to_lowercase())).take(3).collect()
}

/// The `title_match_score` from which a candidate is worth checking further.
pub(crate) const MIN_LIKELY_SCORE: u32 = 500;

/// The similarity of the best pair of titles, from 0 to 1000.
pub(crate) fn title_match_score(item: &SeriesItem, titles: &[String]) -> u32 {
    let item_titles = [&item.title].into_iter().chain(&item.other_titles);
    item_titles.filter(|t| !comparison_key(t).is_empty()).map(|t| title_similarity(t, titles)).max().unwrap_or(0)
}

/// The URLs that the chips of a series page open.
pub(crate) fn page_urls(page: &SeriesPage) -> Vec<&str> {
    let chips = page.page.sections.iter().flat_map(|s| match &s.component {
        Some(Component::Facts(f)) => f.rows.iter().flat_map(|r| &r.chips).collect::<Vec<_>>(),
        Some(Component::Chips(c)) => c.groups.iter().flat_map(|g| &g.chips).collect(),
        _ => vec![],
    });
    chips.filter_map(|c| match &c.action {
        Some(Action::OpenUrl { url }) => Some(url.as_str()),
        _ => None,
    }).collect()
}

/// A comparable form of a page's URL: "anilist.co/manga/11" for all its variants.
fn normalized_url(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?.trim_start_matches("www.").replace("kitsu.io", "kitsu.app").replace("shikimori.one", "shikimori.io");
    let path: Vec<_> = url.path_segments()?.filter(|p| !p.is_empty()).take(2).collect();
    let query = url.query().filter(|_| url.path().ends_with(".html")).unwrap_or_default();
    (!path.is_empty()).then(|| format!("{host}/{}?{query}", path.join("/")).to_lowercase())
}

/// The progress, status and score of an imported series. The score is on a scale from 0 to 10.
fn tracking_from_import(s: &ImportedSeries) -> Tracking {
    let read = s.chapters.iter().filter(|c| c.is_read && c.number >= 0.0).map(|c| c.number);
    let last = read.chain(s.tracker_chapter).filter(|n| *n < CHAPTER_NUMBER_LIMIT).reduce(f64::max);
    let status = s.status.unwrap_or_else(|| {
        if last.is_none() && !s.chapters.iter().any(|c| c.is_read) {
            TrackingStatus::Planned
        } else if s.is_complete && !s.chapters.is_empty() && s.chapters.iter().all(|c| c.is_read) {
            TrackingStatus::Completed
        } else {
            TrackingStatus::Reading
        }
    });
    let label = |n: f64| normalize_number(&n.to_string());
    Tracking {
        status,
        chapter: last.map(label),
        volume: s.volume.map(label),
        score: s.score,
        started_at: s.started_at.clone(),
        finished_at: s.finished_at.clone(),
        rereads: s.rereads,
        note: s.note.clone(),
        ..Default::default()
    }
}

/// Combines the current tracking with an imported one. Current values win, except that the higher progress is used. Neither the chapter nor
/// the volume gets lower.
pub(crate) fn merge_tracking(current: Option<&Tracking>, imported: Tracking) -> Tracking {
    let Some(current) = current else { return imported };
    let chapter_number = |t: &Tracking| parse_number(t.chapter.as_deref());
    // Trackers can count volumes differently, so a higher volume with a lower chapter isn't certain to be higher progress.
    let has_lower_chapter = chapter_number(&imported).zip(chapter_number(current)).is_some_and(|(imported, current)| imported < current);
    let has_higher_progress = imported.is_ahead_of(current) && !has_lower_chapter;
    let (chapter, volume) = if has_higher_progress {
        (imported.chapter.or_else(|| current.chapter.clone()), imported.volume.or_else(|| current.volume.clone()))
    } else {
        // Of a lower position, one half says nothing about the current one. A position with only one half is separate information.
        let (imported_chapter, imported_volume) = if imported.chapter.is_some() && imported.volume.is_some() { (None, None) } else { (imported.chapter, imported.volume) };
        (current.chapter.clone().or(imported_chapter), current.volume.clone().or(imported_volume))
    };
    Tracking {
        status: if current.status == TrackingStatus::Planned { imported.status } else { current.status },
        chapter,
        volume,
        score: current.score.or(imported.score),
        started_at: current.started_at.clone().or(imported.started_at),
        finished_at: current.finished_at.clone().or(imported.finished_at),
        rereads: current.rereads.max(imported.rereads),
        note: current.note.clone().or(imported.note),
        is_private: current.is_private || imported.is_private,
        lists: if current.lists.is_empty() { imported.lists } else { current.lists.clone() },
        priority: current.priority.or(imported.priority),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::other_apps::{ImportedChapter, tests::mihon_file};
    use crate::tests::{Fixture, package_with, publish};
    use futures::executor::block_on;
    use serde_json::json;

    fn item(id: &str, title: &str) -> SeriesItem {
        serde_json::from_value(json!({ "id": id, "title": title })).unwrap()
    }

    /// The search finds two series named "One", and only one of them links to the AniList page of the imported series.
    const PLUGIN: &str = r#"
export default {
  search: { query: (text) => ({ items: text === "One"
    ? [{ id: "x", title: "One Two" }, { id: "a", title: "One" }, { id: "b", title: "ONE!" }]
    : [{ id: "c", title: "Zwei", otherTitles: ["two"] }], cursor: null }) },
  series: (id) => ({ info: { id, title: id }, page: { sections: [{ id: "l", component: { type: "metadataList", rows: [
    { label: "Trackers", chips: id === "b" ? [{ text: "AniList", action: { type: "openUrl", url: "https://www.anilist.co/manga/11/One" } }] : [] }] } }] } }),
};"#;

    #[test]
    fn importing_adds_series_and_history() {
        let fixture = Fixture::new();
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", PLUGIN, json!({})));
        let (core, t) = (fixture.open(), || "test".to_owned());
        block_on(core.install_tracker(t(), None)).unwrap();
        let file = core.open_import(mihon_file()).unwrap();
        let summary = file.summary();
        assert_eq!((summary.app.as_str(), summary.series_count, summary.read_chapter_count), ("Mihon", 2, 3));
        let rows = file.series();
        assert_eq!((rows[0].detail.as_str(), rows[1].detail.as_str()), ("On Hold · Chapter 2.1 · 8.5/10 · Some Scans", "Completed · Chapter 1"));

        let match_at = |i| block_on(core.match_import(t(), file.clone(), i)).unwrap();
        let (one, two) = (match_at(0), match_at(1));
        assert_eq!((one.is_certain, one.candidates[0].id.as_str(), one.candidates.len()), (true, "b", 3));
        assert_eq!((two.is_certain, two.candidates[0].id.as_str()), (true, "c"));

        core.set_tracking(t(), item("c", "Zwei"), Some(Tracking { status: TrackingStatus::Dropped, chapter: Some("9".into()), ..Default::default() })).unwrap();
        let picks = vec![ImportPick { index: 0, item: one.candidates[0].clone() }, ImportPick { index: 1, item: two.candidates[0].clone() }];
        for _ in 0..2 {
            let report = core.finish_import(t(), file.clone(), picks.clone()).unwrap();
            assert_eq!((report.series_count, report.chapter_count), (2, 3));
        }
        let library: HashMap<_, _> = core.library(t()).unwrap().into_iter().map(|e| (e.item.id, e.tracking)).collect();
        assert_eq!(library["b"], Tracking { status: TrackingStatus::OnHold, chapter: Some("2.1".into()), score: Some(8.5), ..Default::default() });
        assert_eq!((library["c"].status, library["c"].chapter.as_deref()), (TrackingStatus::Dropped, Some("9")), "the current progress is higher");
        let mode = |id: &str| core.reader_options(crate::ReaderScope::Series { tracker: t(), id: id.into() }).unwrap().mode;
        assert_eq!((mode("b"), mode("c")), (crate::ReaderMode::LongStrip, crate::ReaderMode::Automatic));
        let history = core.series_history(t(), "b".into()).unwrap();
        assert_eq!(history.len(), 3);
        assert!(history.iter().any(|r| r.chapter == "c3" && !r.is_finished && r.page == 6));
        assert_eq!(core.categories(t()).unwrap().iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Favourites", "Later"]);
        assert_eq!(core.bookmarks(t(), Some("b".into())).unwrap().len(), 1);
    }

    #[test]
    fn matches_and_picks_are_there_when_the_import_continues() {
        let fixture = Fixture::new();
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", PLUGIN, json!({})));
        let (core, t) = (fixture.open(), || "test".to_owned());
        block_on(core.install_tracker(t(), None)).unwrap();
        let file = core.open_import(mihon_file()).unwrap();
        let found = block_on(core.match_import(t(), file.clone(), 0)).unwrap();
        assert_eq!(found.candidates[0].id, "b");
        core.save_import_pick(t(), file.clone(), 0, found.clone(), Some(found.candidates[1].clone())).unwrap();
        let again = core.open_import(mihon_file()).unwrap();
        let picked = block_on(core.match_import(t(), again.clone(), 0)).unwrap();
        assert_eq!((picked.candidates[0].id.as_str(), picked.is_certain, picked.candidates.len()), (found.candidates[1].id.as_str(), true, 3));
        core.save_import_pick(t(), again.clone(), 0, picked, None).unwrap();
        assert!(!block_on(core.match_import(t(), again, 0)).unwrap().is_certain, "it was left out");
    }

    #[test]
    fn importing_converts_scores_and_leaves_linked_trackers_alone() {
        let fixture = Fixture::new();
        let core = fixture.open();
        for (id, max) in [("one", 100), ("two", 10)] {
            crate::trackers::differences::tests::install_tracker_with(&core, id, json!({ "statuses": ["reading", "completed"], "score": { "min": 1, "max": max, "step": 1 } }));
            core.store.save_tracker(id, "1.0.0", "", "", "").unwrap();
            core.store.save_account(id, &crate::Account { id: "me".into(), name: "Me".into(), avatar: None }).unwrap();
        }
        let here = || "one".to_owned();
        let read = |chapter: &str| Some(Tracking { status: TrackingStatus::Reading, chapter: Some(chapter.into()), ..Default::default() });
        core.set_tracking("two".into(), item("b", "One"), read("1")).unwrap();
        core.set_tracking(here(), item("a", "One"), read("1")).unwrap();
        core.link_tracker_series(here(), item("a", "One"), "two".into(), item("b", "One")).unwrap();
        let file = core.open_import(b"title,chapter,score of 10\nOne,5,8".to_vec()).unwrap();
        core.finish_import(here(), file, vec![ImportPick { index: 0, item: item("a", "One") }]).unwrap();
        let tracking = |tracker: &str, id: &str| core.tracking_of(tracker, id).unwrap().unwrap();
        assert_eq!((tracking("one", "a").chapter.as_deref(), tracking("one", "a").score), (Some("5"), Some(80.0)));
        assert_eq!((tracking("two", "b").chapter.as_deref(), tracking("two", "b").score), (Some("1"), None));
    }

    #[test]
    fn exported_csv_can_be_imported() {
        let fixture = Fixture::new();
        let (core, t) = (fixture.open(), || "test".to_owned());
        let tracking = Tracking {
            status: TrackingStatus::OnHold, chapter: Some("12.5".into()), volume: Some("3".into()), score: Some(8.5), started_at: Some("2024-02-29".into()),
            finished_at: Some("2025-03".into()), rereads: Some(2), note: Some("Read 3 of 5\nagain".into()), ..Default::default()
        };
        core.set_tracking(t(), item("a", "One"), Some(tracking.clone())).unwrap();
        core.set_tracking(t(), item("b", "Secret"), Some(tracking.clone())).unwrap();
        core.add_category(t(), "Mine".into()).unwrap();
        core.set_category_membership(t(), "Mine".into(), vec!["b".into()], true).unwrap();
        core.set_category_rule(t(), "Mine".into(), crate::CategoryRule::Locked).unwrap();
        let file = core.open_import(core.export_library_csv(t()).unwrap()).unwrap();
        assert_eq!(file.series().iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["One"], "locked series aren't exported");
        let other = Fixture::new();
        let other = other.open();
        other.finish_import(t(), file, vec![ImportPick { index: 0, item: item("a", "One") }]).unwrap();
        assert_eq!(other.library(t()).unwrap()[0].tracking, tracking);
    }

    #[test]
    fn search_queries_drop_bracketed_text() {
        let titles = ["One (Official) [HQ]".to_owned(), "One".to_owned(), "一".to_owned(), "Uno".to_owned()];
        assert_eq!(search_queries(&titles), ["One (Official) [HQ]", "One", "Uno"]);
        assert_eq!(search_queries(&["(G)I-DLE".to_owned()]), ["(G)I-DLE", "I DLE"]);
        assert_eq!(normalized_url("https://www.mangaupdates.com/series.html?id=5"), Some("mangaupdates.com/series.html?id=5".into()));
        assert_eq!(normalized_url("https://kitsu.io/manga/5/"), normalized_url("https://kitsu.app/manga/5"));
        assert_eq!(normalized_url("https://anilist.co/"), None);
    }

    #[test]
    fn unparseable_links_do_not_match() {
        const ROOT_LINK_PLUGIN: &str = r#"
export default {
  search: { query: () => ({ items: [{ id: "wrong", title: "One" }, { id: "right", title: "ONE!" }], cursor: null }) },
  series: (id) => ({ info: { id, title: id }, page: { sections: [{ id: "l", component: { type: "metadataList", rows: [
    { label: "Official", chips: id === "wrong" ? [{ text: "Site", action: { type: "openUrl", url: "https://publisher.example/" } }] : [] }] } }] } }),
};"#;
        let fixture = Fixture::new();
        publish(&fixture.repository(), "1.0.0", &package_with("1.0.0", ROOT_LINK_PLUGIN, json!({})));
        let (core, t) = (fixture.open(), || "test".to_owned());
        block_on(core.install_tracker(t(), None)).unwrap();
        let file = Arc::new(ImportFile { importer: None, library: ImportedLibrary {
            app: "Mihon",
            created_at: None,
            series: vec![ImportedSeries {
                title: "One".into(),
                tracker_urls: vec!["https://anilist.co/".into()],
                ..Default::default()
            }],
            ..Default::default()
        } });
        let m = block_on(core.match_import(t(), file, 0)).unwrap();
        assert!(!m.is_certain, "a URL without a path matched another series");
    }

    /// Some sources number their chapters by date.
    #[test]
    fn dates_are_not_progress() {
        let marker = |number: f64| json!({ "chapter": { "chapNum": number, "mangaId": "m", "sourceId": "S" }, "completed": true, "time": 700_000_000 });
        let backup = json!({
            "library": [{ "manga": { "id": "I", "titles": ["One"] } }],
            "sourceMangas": [{ "mangaId": "m", "sourceId": "S", "manga": { "id": "I" } }],
            "chapterMarkers": [marker(12.0), marker(20_240_115.0), marker(1e300)],
        });
        let core = Fixture::new().open();
        let file = core.open_import(backup.to_string().into_bytes()).unwrap();
        core.finish_import("test".into(), file, vec![ImportPick { index: 0, item: item("a", "One") }]).unwrap();
        assert_eq!(core.library("test".into()).unwrap()[0].tracking.chapter.as_deref(), Some("12"));
    }

    #[test]
    fn mihon_keeps_fractional_tracker_chapter() {
        let mut bytes = vec![];
        // A backup with one series that has no chapters and is at chapter 12.1 on a tracker.
        let mut track = vec![];
        prost::encoding::int32::encode(1, &99, &mut track); // An unknown tracker.
        prost::encoding::float::encode(6, &12.1_f32, &mut track);
        let mut manga = vec![];
        prost::encoding::string::encode(3, &"One".to_owned(), &mut manga);
        prost::encoding::int32::encode(8, &2, &mut manga); // The publication is completed.
        prost::encoding::bytes::encode(18, &track, &mut manga);
        let mut backup = vec![];
        prost::encoding::bytes::encode(1, &manga, &mut backup);
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        std::io::Write::write_all(&mut gz, &backup).unwrap();
        bytes.extend(gz.finish().unwrap());

        let imported = other_apps::parse_import(&bytes).unwrap();
        let t = tracking_from_import(&imported.series[0]);
        assert_eq!((t.status, t.chapter.as_deref()), (TrackingStatus::Reading, Some("12.1")),
            "expected Reading at 12.1; got {:?} at {:?}", t.status, t.chapter);
    }

    #[test]
    fn importing_keeps_the_regular_backups() {
        let fixture = Fixture::new();
        let (core, t) = (fixture.open(), || "test".to_owned());
        core.set_app_options(crate::AppOptions { max_backup_count: 1, ..core.app_options().unwrap() }).unwrap();
        core.set_tracking(t(), item("a", "One"), Some(Tracking { status: TrackingStatus::Reading, ..Default::default() })).unwrap();
        let regular = core.create_local_backup().unwrap();
        let file = core.open_import(mihon_file()).unwrap();
        core.finish_import(t(), file, vec![ImportPick { index: 0, item: item("b", "Two") }]).unwrap();
        let backups = core.local_backups();
        assert_eq!(backups.iter().map(|b| b.label.as_deref()).collect::<Vec<_>>(), [Some("Before Importing"), None]);
        assert_eq!(backups[1], regular);
    }

    #[test]
    fn importing_never_lowers_what_the_library_has() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let t = || "test".to_owned();
        let series = |title: &str, chapter: f64, status| ImportedSeries { title: title.into(), tracker_chapter: Some(chapter), status: Some(status), read_at: Some(1000), ..Default::default() };
        use TrackingStatus::*;
        let file = Arc::new(ImportFile { importer: None, library: ImportedLibrary { series: vec![
            series("new", 5.0, Reading), series("lower", 5.0, Reading), series("higher", 9.0, Completed), series("same", 7.0, Reading), series("planned", 3.0, Dropped),
        ], ..Default::default() } });
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        for (id, status, chapter) in [("lower", Completed, Some("7")), ("higher", Reading, Some("7")), ("same", Reading, Some("7")), ("planned", Planned, None)] {
            core.set_tracking(t(), item(id), Some(Tracking { status, chapter: chapter.map(Into::into), ..Default::default() })).unwrap();
        }
        let picks: Vec<_> = file.series().into_iter().map(|r| ImportPick { index: r.index, item: item(&r.title) }).collect();
        let compared: Vec<_> = core.compare_import(t(), file.clone(), picks.clone()).unwrap().into_iter().map(|c| (c.effect, c.detail)).collect();
        let different = |text: &str| (ImportEffect::Different, Some(text.to_owned()));
        assert_eq!(compared, [
            (ImportEffect::Added, None),
            different("Stays: Completed · Chapter 7"),
            different("Now: Reading · Chapter 7. After: Reading · Chapter 9"),
            (ImportEffect::Same, None),
            different("Now: Plan to Read. After: Dropped · Chapter 3"),
        ]);
        core.finish_import(t(), file.clone(), picks).unwrap();
        let state = |id: &str| core.store.entry("test", id).unwrap().map(|e| (e.tracking.status, e.tracking.chapter.unwrap())).unwrap();
        assert_eq!(["new", "lower", "higher", "same", "planned"].map(state), [
            (Reading, "5".into()), (Completed, "7".into()), (Reading, "9".into()), (Reading, "7".into()), (Dropped, "3".into()),
        ]);
        let imported = |id: &str| core.store.series_options("test", id).unwrap().imported_progress.map(|p| p.chapter);
        assert_eq!(["new", "lower", "higher", "same"].map(imported), [Some("5".into()), None, Some("9".into()), None], "only progress that was imported");
    }

    #[test]
    fn imported_chapters_were_not_read_in_the_future() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let next_week = now() + 7 * 86_400;
        let chapter = ImportedChapter { number: 5.0, is_read: true, read_at: Some(next_week), ..Default::default() };
        let series = ImportedSeries { title: "a".into(), tracker_chapter: Some(5.0), read_at: Some(next_week), chapters: vec![chapter], ..Default::default() };
        let file = Arc::new(ImportFile { importer: None, library: ImportedLibrary { series: vec![series], ..Default::default() } });
        let item = SeriesItem { id: "a".into(), title: "a".into(), ..Default::default() };
        core.finish_import("test".into(), file, vec![ImportPick { index: 0, item }]).unwrap();
        assert!(core.store.series_options("test", "a").unwrap().imported_progress.unwrap().read_at <= now());
        let history = core.series_history("test".into(), "a".into()).unwrap();
        assert!(!history.is_empty() && history.iter().all(|r| r.read_at <= now()));
    }
}
