//! Finds sources for series automatically if the match is certain, and summarizes what a source has if the user has to choose.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use futures_util::future::join_all;
use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, latest_chapter};
use crate::jobs::lane_name;
use crate::library::text_search::parse_number;
use crate::library::undo::Undo;
use crate::sources::chapter_lists::missing_chapter_count;
use crate::sources::chapter_matching::{SourceChapter, comparison_key};
use crate::sources::migration::LinkedSource;
use crate::sources::{ReadingSource, SourceLink, SourceManga, SourceBackend};
use crate::store::{Job, JobKind, NewJob, begin_action, now};
use crate::t;
use crate::{CoreError, Result, SeriesItem, TrackingStatus, Vendetta};

/// Further sources are only searched manually.
const MAX_SEARCHED_SOURCES: usize = 6;
/// Titles up to this length often belong to several series.
const MAX_AMBIGUOUS_TITLE_CHARS: usize = 5;
/// How long chapter lists are cached for a search.
const RESULT_MAX_AGE_SECONDS: i64 = 3600;

/// What a source has of a series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceSummary {
    /// Such as "Up to chapter 120 · 3 missing".
    pub text: String,
    /// The number of the latest chapter.
    pub latest_chapter: Option<String>,
    /// Whether the source has clearly fewer chapters than the tracker or the current source.
    pub is_missing_chapters: bool,
}

/// The result of a search for one series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SearchedSeries {
    pub item: SeriesItem,
    /// The source, or the last chapter read if none was found.
    pub text: String,
}

/// The progress of the search for all series of a library.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct SourceSearchStatus {
    /// Series that are being read, have no source, and weren't searched yet.
    pub unsearched_count: u32,
    pub pending_count: u32,
    pub found: Vec<SearchedSeries>,
    /// Series without a certain match, for which the user has to choose a source.
    pub ambiguous: Vec<SearchedSeries>,
}

/// The stored data of a job that searches a source.
#[derive(Serialize, Deserialize)]
struct SourceSearchJob {
    item: SeriesItem,
    #[serde(default)]
    link: Option<SourceLink>,
}

/// What is known about the series to search for. The chapters are numbered as at the source.
pub(crate) struct SeriesQuery {
    pub titles: Vec<String>,
    /// The last chapter that was read.
    pub read_chapter: f64,
    /// The latest chapter at the tracker.
    pub latest_chapter: Option<f64>,
}

#[uniffi::export]
impl Vendetta {
    /// Summarizes the chapters of a possible source for the series `series` of `tracker`.
    pub async fn fetch_source_summary(&self, tracker: String, series: String, link: SourceLink) -> Result<SourceSummary> {
        let current = self.source_links(tracker.clone(), series.clone())?.into_iter().next();
        let chapters = self.chapters_with_max_age(link.clone(), RESULT_MAX_AGE_SECONDS).await?;
        let latest_at_current = match current.filter(|u| *u != link) {
            Some(current) => latest_chapter(&self.cached_chapter_lists(&[current])?.remove(0).1),
            None => None,
        };
        let query = self.series_query(&tracker, &series, vec![])?;
        let expected = [parse_number(latest_at_current.map(|k| k.0).as_deref()), query.latest_chapter, Some(query.read_chapter)];
        let expected = expected.into_iter().flatten().fold(0.0, f64::max);
        let latest = latest_chapter(&chapters).map(|(n, _)| n);
        let gaps = missing_chapter_count(&chapters);
        let mut text = match &latest {
            Some(latest) => t::moving::has_up_to(latest),
            None => t::counts::chapters(chapters.len() as u64),
        };
        if gaps > 0 {
            text = format!("{text} · {}", t::finding::missing(gaps.into()));
        }
        let is_behind = parse_number(latest.as_deref()).is_none_or(|l| l + 1.0 < expected);
        Ok(SourceSummary { text, latest_chapter: latest, is_missing_chapters: is_behind })
    }
    /// Links a source if it certainly has the series, and returns how to undo that. `None` if the user has to choose.
    pub async fn link_matching_source(&self, tracker: String, series: String, titles: Vec<String>) -> Result<Option<Arc<Undo>>> {
        if !self.app_options()?.links_sources_automatically || !self.source_links(tracker.clone(), series.clone())?.is_empty() {
            return Ok(None);
        }
        let Some((link, _)) = self.find_certain_link(&self.series_query(&tracker, &series, titles)?, None).await? else { return Ok(None) };
        let label = t::finding::linked_to(&link.source_name);
        let action = begin_action()?;
        self.link_source(tracker, series, link)?;
        Ok(Some(Undo::for_action(&action, label)))
    }
    /// Starts to search sources for all series that are being read without one. Returns the number of series.
    pub fn start_source_search(&self, tracker: String) -> Result<u32> {
        let unlinked = self.series_without_source(&tracker)?;
        // Removes the results of the last search.
        let finished = self.source_search_jobs(&tracker)?.into_iter().filter(|j| !j.is_pending());
        self.store.remove_jobs(finished.map(|j| j.id).collect::<Vec<_>>())?;
        let jobs = unlinked.iter()
            .map(|((owner, series), item)| NewJob::new(owner, series, "", &SourceSearchJob { item: item.clone(), link: None }))
            .collect::<Result<Vec<_>>>()?;
        self.store.add_jobs(JobKind::Link, &jobs)?;
        Ok(jobs.len() as u32)
    }
    pub fn source_search_status(&self, tracker: String) -> Result<SourceSearchStatus> {
        let mut status = SourceSearchStatus::default();
        let mut unsearched = self.series_without_source(&tracker)?;
        let (jobs, mut links) = (self.source_search_jobs(&tracker)?, self.store.source_links_of_jobs()?);
        let mut libraries: HashMap<String, HashMap<String, Option<String>>> = HashMap::new();
        let mut finished = vec![];
        for job in jobs {
            let key = (job.tracker.clone(), job.series.clone());
            unsearched.remove(&key);
            if job.is_pending() {
                status.pending_count += 1;
                continue;
            }
            if !libraries.contains_key(&job.tracker) {
                let read_chapters = self.store.library(&job.tracker)?.into_iter().map(|e| (e.item.id.clone(), e.last_read_chapter().cloned())).collect();
                libraries.insert(job.tracker.clone(), read_chapters);
            }
            let read = libraries[&job.tracker].get(&job.series).cloned().flatten();
            let link = links.remove(&key).and_then(|all| all.into_iter().next());
            finished.push(((job.tracker.clone(), job.parse_data::<SourceSearchJob>()?.item), link, read));
        }
        let (items, outcomes): (Vec<_>, Vec<_>) = finished.into_iter().map(|(item, link, read)| (item, (link, read))).unzip();
        for ((owner, item), (link, read)) in self.with_display_details_for_all(items)?.into_iter().zip(outcomes) {
            let item = SeriesItem { id: self.listed_series_id(tracker.clone(), owner, item.id.clone()).unwrap_or(item.id.clone()), ..item };
            match link {
                Some(link) => status.found.push(SearchedSeries { item, text: link.source_name }),
                None => status.ambiguous.push(SearchedSeries { item, text: read.map_or(t::moving::NOT_STARTED.into(), t::moving::read_up_to) }),
            }
        }
        status.unsearched_count = unsearched.len() as u32;
        Ok(status)
    }
    /// Stops the search and removes the results. Linked sources stay.
    pub fn end_source_search(&self, tracker: String) -> Result<()> {
        self.store.remove_jobs(self.source_search_jobs(&tracker)?.into_iter().map(|job| job.id))
    }
}

impl Vendetta {
    pub(crate) fn series_query(&self, tracker: &str, series: &str, mut titles: Vec<String>) -> Result<SeriesQuery> {
        let (tracker, series) = self.resolve_series(tracker.to_owned(), series.to_owned());
        let entry = self.store.entry(&tracker, &series)?;
        let saved_titles = entry.iter().flat_map(|e| std::iter::once(&e.item.title).chain(&e.item.other_titles));
        let saved_titles: Vec<_> = saved_titles.filter(|t| !titles.contains(t)).cloned().collect();
        titles.extend(saved_titles);
        // The tracker's numbers are converted to those of the source.
        let chapter_offset = f64::from(self.chapter_offset(&tracker, &series)?);
        let read_chapter = entry.as_ref().and_then(|e| parse_number(e.tracking.chapter.as_deref())).unwrap_or(chapter_offset) - chapter_offset;
        Ok(SeriesQuery { titles, read_chapter, latest_chapter: entry.and_then(|e| parse_number(e.item.chapter.as_deref())).map(|n| n - chapter_offset) })
    }
    fn source_search_jobs(&self, tracker: &str) -> Result<Vec<Job>> {
        let is_shown = |job: &Job| self.listed_series_id(tracker.to_owned(), job.tracker.clone(), job.series.clone()).is_some();
        Ok(self.store.jobs(None)?.into_iter().filter(|j| j.kind == JobKind::Link && is_shown(j)).collect())
    }
    /// The series of a library that are being read and have no source, by their tracker and its id.
    fn series_without_source(&self, tracker: &str) -> Result<BTreeMap<(String, String), SeriesItem>> {
        let (mut linked, mut items) = (HashSet::new(), HashMap::new());
        for owner in if tracker == BUILT_IN { self.library_tracker_ids()? } else { vec![tracker.to_owned()] } {
            linked.extend(self.store.series_with_links(&owner)?.into_iter().map(|series| (owner.clone(), series)));
            items.extend(self.store.library(&owner)?.into_iter().map(|e| ((owner.clone(), e.item.id.clone()), e.item)));
        }
        let mut unlinked = BTreeMap::new();
        for entry in self.library(tracker.to_owned())? {
            // Series that are only in the built-in tracker were added from a source.
            let mut series = std::iter::once(&entry.item.id).chain(&entry.other_ids).map(|id| self.resolve_series(tracker.to_owned(), id.clone()));
            if matches!(entry.tracking.status, TrackingStatus::Reading | TrackingStatus::Rereading) && !series.any(|p| p.0 == BUILT_IN || linked.contains(&p)) {
                let key = self.resolve_series(tracker.to_owned(), entry.item.id);
                unlinked.extend(items.remove(&key).map(|item| (key, item)));
            }
        }
        Ok(unlinked)
    }
    /// Runs a search job. Returns whether a source was linked.
    pub(crate) async fn run_source_search(&self, job: &mut Job) -> Result<bool> {
        let mut search: SourceSearchJob = job.parse_data()?;
        if self.store.source_links(&job.tracker, &job.series)?.is_empty() {
            search.link = self.find_certain_link(&self.series_query(&job.tracker, &job.series, vec![search.item.title.clone()])?, None).await?.map(|(link, _)| link);
        }
        job.done_at = Some(now());
        job.data = serde_json::to_string(&search).map_err(CoreError::internal)?;
        // The user may have stopped the search or chosen a source meanwhile.
        if self.store.save_job(job)? && let Some(link) = search.link && self.store.source_links(&job.tracker, &job.series)?.is_empty() {
            self.save_source_link(job.tracker.clone(), job.series.clone(), &link)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// The sources that are searched automatically, without the one that a series is moved away from.
    pub(crate) async fn searchable_sources(&self, excluded_source: Option<&LinkedSource>) -> Result<Vec<ReadingSource>> {
        let is_excluded = |s: &ReadingSource| excluded_source.is_some_and(|b| b.backend == s.backend && b.source == s.id);
        Ok(self.visible_sources().await?.into_iter().filter(|s| s.backend != SourceBackend::LocalFiles && !is_excluded(s)).take(MAX_SEARCHED_SOURCES).collect())
    }
    /// Searches all sources at once and returns the certain match with its latest chapter. The first source in the user's order wins, unless
    /// another one has clearly more chapters.
    pub(crate) async fn find_certain_link(&self, query: &SeriesQuery, excluded_source: Option<&LinkedSource>) -> Result<Option<(SourceLink, f64)>> {
        let backoffs = self.store.source_backoffs()?;
        let backoff = |s: &ReadingSource| backoffs.get(&lane_name(s.backend, &s.id)).filter(|r| r.is_active());
        let sources = self.searchable_sources(excluded_source).await?;
        // Skips sources in backoff: they are unreachable or need the user, which would be the same for each series.
        let (skipped, sources): (Vec<_>, Vec<_>) = sources.iter().partition(|s| backoff(s).is_some());
        let results = join_all(sources.iter().map(|source| self.find_certain_match(source, query))).await;
        let mut matches = vec![];
        let mut errors: Vec<_> = skipped.iter().filter_map(|s| backoff(s)).map(|r| r.error.clone()).collect();
        let has_response = results.iter().any(Result::is_ok) || skipped.is_empty() && results.is_empty();
        for (source, result) in sources.iter().zip(results) {
            let lane = lane_name(source.backend, &source.id);
            match result {
                Ok(found) => {
                    matches.extend(found);
                    if backoffs.contains_key(&lane) {
                        self.store.clear_backoff(Some(&lane))?;
                    }
                }
                Err(e) if e.is_offline() => return Err(e),
                Err(e) => {
                    self.record_failure(&lane, &e)?;
                    errors.push(e);
                }
            }
        }
        // Fails only if no source responded.
        if !has_response && let Some(e) = errors.pop() {
            return Err(e);
        }
        let highest = matches.iter().map(|(_, latest)| *latest).fold(0.0, f64::max);
        Ok(matches.into_iter().find(|(_, latest)| latest + 2.0 >= highest))
    }
    pub(crate) async fn find_certain_match(&self, source: &ReadingSource, query: &SeriesQuery) -> Result<Option<(SourceLink, f64)>> {
        let candidates = self.suggest_source_manga(source.backend, source.id.clone(), query.titles.clone()).await?;
        let Some(manga) = single_title_match(&candidates, &query.titles) else { return Ok(None) };
        let link = source.link(manga.clone());
        let chapters = self.chapters_with_max_age(link.clone(), RESULT_MAX_AGE_SECONDS).await?;
        Ok(latest_if_plausible(&chapters, query).filter(|latest| is_distinctive(&manga.title, *latest, query)).map(|latest| (link, latest)))
    }
}

/// The series that has one of these titles. `None` if there are several, as it could be any of them.
pub(crate) fn single_title_match<'a>(candidates: &'a [SourceManga], titles: &[String]) -> Option<&'a SourceManga> {
    let mut matches = candidates.iter().filter(|m| titles.iter().any(|t| comparison_key(t) == comparison_key(&m.title)));
    matches.next().filter(|_| matches.next().is_none())
}

/// The number of the latest chapter, if the list plausibly belongs to the series.
pub(crate) fn latest_if_plausible(chapters: &[SourceChapter], query: &SeriesQuery) -> Option<f64> {
    let latest = parse_number(latest_chapter(chapters)?.0.as_str().into())?;
    // With fewer chapters, it is another edition or another series with the same title.
    (latest >= query.read_chapter && query.latest_chapter.is_none_or(|at_tracker| latest >= at_tracker * 0.5)).then_some(latest)
}
/// Whether the title is long enough to identify the series. For short titles, the number of chapters has to be similar as well.
fn is_distinctive(title: &str, latest: f64, query: &SeriesQuery) -> bool {
    comparison_key(title).chars().count() > MAX_AMBIGUOUS_TITLE_CHARS || query.latest_chapter.is_some_and(|at_tracker| latest <= at_tracker * 1.5 + 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manga(title: &str) -> SourceManga {
        SourceManga { id: title.into(), title: title.into(), cover: None, detail: None }
    }
    fn chapters_up_to(n: u32) -> Vec<SourceChapter> {
        (1..=n).rev().map(|n| SourceChapter { id: n.to_string(), name: String::new(), number: Some(n.to_string()), volume: None, group: None, released_at: None, detail: None }).collect()
    }

    #[test]
    fn only_certain_matches_are_accepted() {
        let titles = ["The Tower".to_owned(), "Tower, the".to_owned()];
        let found = |all: &[&str]| single_title_match(&all.iter().map(|t| manga(t)).collect::<Vec<_>>(), &titles).map(|m| m.title.clone());
        assert_eq!(found(&["The Tower 2", "The tower!"]).as_deref(), Some("The tower!"));
        assert_eq!(found(&["The Tower", "The Tower"]), None, "one of them may be the novel");
        assert_eq!(found(&["The Towers"]), None);

        let query = |read, latest| SeriesQuery { titles: vec![], read_chapter: read, latest_chapter: latest };
        let is_match = |n, title: &str, w: SeriesQuery| latest_if_plausible(&chapters_up_to(n), &w).is_some_and(|latest| is_distinctive(title, latest, &w));
        assert!(is_match(50, "The Tower", query(0.0, None)) && is_match(50, "The Tower", query(50.0, Some(60.0))));
        assert!(!is_match(50, "The Tower", query(51.0, None)), "the next chapter to read is missing");
        assert!(!is_match(1, "The Tower", query(0.0, Some(60.0))), "a one-shot with the same title");
        assert!(!is_match(0, "The Tower", query(0.0, None)));
        assert!(!is_match(50, "Blue", query(0.0, None)) && !is_match(90, "Blue", query(0.0, Some(20.0))) && is_match(50, "Blue", query(0.0, Some(51.0))));
    }
}
