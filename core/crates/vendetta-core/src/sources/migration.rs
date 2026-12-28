//! Moves many linked series from one source to another at once.

use std::collections::HashSet;

use futures_util::future::join_all;

use crate::all_sources::{BUILT_IN, listed_id, latest_chapter};
use crate::sources::search::{latest_if_plausible, single_title_match};
use crate::sources::chapter_matching::comparison_key;
use crate::sources::{ReadingSource, SourceLink, SourceManga, SourceBackend, title_similarity};
use crate::store::begin_action;
use crate::{Result, Vendetta};

/// A source that series are linked to.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LinkedSource {
    pub backend: SourceBackend,
    pub source: String,
    pub name: String,
    pub series_count: u32,
    /// `false` if the source was uninstalled, so its chapters can't be loaded.
    pub is_installed: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MigratableSeries {
    /// The id at the tracker.
    pub series: String,
    pub title: String,
    pub cover: Option<String>,
    /// The last chapter that was read.
    pub chapter: Option<String>,
}

/// The possible matches for a series at another source.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceMatch {
    /// Whether the first candidate is certainly the same series and has the chapters that are still to be read.
    pub is_certain: bool,
    /// Sorted by similarity, best match first.
    pub candidates: Vec<SourceLink>,
    /// The latest chapter of the first candidate.
    pub latest_chapter: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SeriesMigration {
    pub series: String,
    pub link: SourceLink,
}

#[uniffi::export]
impl Vendetta {
    /// The sources that series can be moved to.
    pub async fn migration_targets(&self) -> Result<Vec<ReadingSource>> {
        Ok(self.visible_sources().await?.into_iter().filter(|s| s.backend != SourceBackend::LocalFiles).collect())
    }
    /// The sources that series are linked to, most used first. `among` limits this to certain series; if it is empty, all count.
    pub fn sources_in_use(&self, tracker: String, among: Vec<String>) -> Result<Vec<LinkedSource>> {
        let extensions = self.store.extensions()?;
        let mut sources: Vec<LinkedSource> = vec![];
        for (_, link) in self.links_in_library(&tracker)?.into_iter().filter(|(series, _)| among.is_empty() || among.contains(series)) {
            match sources.iter_mut().find(|u| u.backend == link.backend && u.source == link.source) {
                Some(u) => u.series_count += 1,
                None => sources.push(LinkedSource {
                    is_installed: link.backend != SourceBackend::Device || extensions.iter().any(|e| e.has_source(&link.source)),
                    backend: link.backend,
                    source: link.source,
                    name: link.source_name,
                    series_count: 1,
                }),
            }
        }
        sources.sort_by(|a, b| b.series_count.cmp(&a.series_count).then_with(|| a.name.cmp(&b.name)));
        Ok(sources)
    }

    /// The series that are linked to a source, sorted by title.
    pub fn series_on_source(&self, tracker: String, place: SourceBackend, source: String, among: Vec<String>) -> Result<Vec<MigratableSeries>> {
        let library = self.library(tracker.clone())?;
        let mut seen = HashSet::new();
        let links = self.links_in_library(&tracker)?.into_iter().filter(|(series, l)| {
            l.backend == place && l.source == source && (among.is_empty() || among.contains(series)) && seen.insert(series.clone())
        });
        let mut series_list: Vec<_> = links.map(|(series, link)| {
            let entry = library.iter().find(|e| e.item.id == series);
            MigratableSeries {
                title: entry.map_or(link.title, |e| e.item.title.clone()),
                cover: entry.map_or(link.cover, |e| e.item.cover.clone()),
                chapter: entry.and_then(|e| e.tracking.chapter.clone()),
                series,
            }
        }).collect();
        series_list.sort_by_cached_key(|m| m.title.to_lowercase());
        Ok(series_list)
    }

    /// Searches a series by all of its titles, in the source `to` or in all sources but `from`. If several sources certainly have it, the
    /// first one in the user's order wins, unless another one has clearly more chapters.
    pub async fn match_for_migration(&self, tracker: String, series: String, from: LinkedSource, to: Option<ReadingSource>) -> Result<SourceMatch> {
        let links = self.source_links(tracker.clone(), series.clone())?;
        let (tracker, series) = self.resolve_series(tracker, series);
        let mut query = self.series_query(&tracker, &series, vec![])?;
        let linked_titles: Vec<_> = links.iter().map(|l| l.title.clone()).filter(|t| !query.titles.contains(t)).collect();
        query.titles.extend(linked_titles);
        let Some(to) = to else {
            if let Some((link, latest)) = self.find_certain_link(&query, Some(&from)).await? {
                return Ok(SourceMatch { is_certain: true, candidates: vec![link], latest_chapter: Some(latest.to_string()) });
            }
            let title = query.titles.first().cloned().unwrap_or_default();
            let mut candidates = self.search_for_migration(title, from, None).await?;
            candidates.sort_by_key(|l| std::cmp::Reverse(title_similarity(&l.title, &query.titles)));
            return Ok(SourceMatch { is_certain: false, candidates, latest_chapter: None });
        };
        let titles = &query.titles;
        // The series may already be linked to that source.
        let existing = links.iter().find(|l| l.backend == to.backend && l.source == to.id);
        let results = match existing {
            Some(l) => vec![SourceManga { id: l.manga.clone(), title: l.title.clone(), cover: l.cover.clone(), detail: l.detail.clone() }],
            None => self.suggest_source_manga(to.backend, to.id.clone(), titles.clone()).await?.into_iter().take(12).collect(),
        };
        let is_likely = results.first().is_some_and(|m| existing.is_some() || titles.iter().any(|t| comparison_key(t) == comparison_key(&m.title)));
        let is_same = existing.is_some() || single_title_match(&results, titles).is_some();
        let candidates: Vec<_> = results.into_iter().map(|m| to.link(m)).collect();
        // The match is only certain if the source has enough chapters. This is only requested for likely matches.
        let (mut latest, mut has_enough) = (None, false);
        if let Some(link) = candidates.first().filter(|_| is_likely)
            && let Ok(chapters) = self.fetch_source_chapters(link.clone(), false).await
        {
            latest = latest_chapter(&chapters).map(|(number, _)| number);
            has_enough = latest_if_plausible(&chapters, &query).is_some();
        }
        Ok(SourceMatch { is_certain: is_same && has_enough, candidates, latest_chapter: latest })
    }
    /// Searches manually, in the source `to` or in all sources but `from`.
    pub async fn search_for_migration(&self, query: String, from: LinkedSource, to: Option<ReadingSource>) -> Result<Vec<SourceLink>> {
        let (sources, max_per_source) = match to {
            Some(to) => (vec![to], usize::MAX),
            None => (self.searchable_sources(Some(&from)).await?, 4),
        };
        let responses = join_all(sources.iter().map(|s| self.search_source(s.backend, s.id.clone(), query.clone(), 1))).await;
        let (mut links, mut last_error) = (vec![], None);
        for (source, answer) in sources.iter().zip(responses) {
            match answer {
                Ok(answer) => links.extend(answer.items.into_iter().take(max_per_source).map(|m| source.link(m))),
                Err(e) => last_error = Some(e),
            }
        }
        last_error.filter(|_| links.is_empty()).map_or(Ok(links), Err)
    }

    /// Links the series to their new sources, which are used first. With `keeps_old`, the old source stays linked for chapters that the new
    /// one doesn't have.
    pub fn migrate_series(&self, tracker: String, place: SourceBackend, source: String, moves: Vec<SeriesMigration>, keeps_old: bool) -> Result<()> {
        let _action = begin_action()?;
        for m in moves {
            let (tracker, series) = self.resolve_series(tracker.clone(), m.series);
            self.store.add_source_link(&tracker, &series, &m.link)?;
            // Failed downloads may work with the new source.
            self.store.retry_jobs(Some((&tracker, &series)))?;
            if !keeps_old {
                for old in self.store.source_links(&tracker, &series)?.iter().filter(|l| l.backend == place && l.source == source && **l != m.link) {
                    self.store.remove_source_link(&tracker, &series, old)?;
                }
            }
        }
        Ok(())
    }
}

impl Vendetta {
    /// All links of a library. For the built-in tracker's library, those of all trackers, with the ids as listed there.
    fn links_in_library(&self, tracker: &str) -> Result<Vec<(String, SourceLink)>> {
        if tracker != BUILT_IN {
            return self.store.all_source_links(tracker);
        }
        let mut all = vec![];
        for owner in self.library_tracker_ids()? {
            all.extend(self.store.all_source_links(&owner)?.into_iter().map(|(series, link)| (listed_id(&owner, &series), link)));
        }
        Ok(all)
    }
}
