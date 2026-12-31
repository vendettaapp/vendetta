//! Moves many linked series from one source to another at once.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use futures_util::future::join_all;

use crate::all_sources::{BUILT_IN, listed_id, latest_chapter};
use crate::library::text_search::NameKey;
use crate::library::undo::Undo;
use crate::sources::search::{latest_if_plausible, single_title_match};
use crate::sources::chapter_matching::comparison_key;
use crate::sources::{ReadingSource, SourceLink, SourceManga, SourceBackend, title_similarity};
use crate::store::begin_action;
use crate::texts::{join_sentences, t};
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

/// What `migrate_series` does to the series that move and to the `left` ones that don't, for the question before it. `new` is `None` if each
/// one goes to whichever source has it.
#[uniffi::export]
fn explain_migration(moved: u32, left: u32, old: &str, new: Option<String>, keeps_old: bool) -> String {
    let moved = u64::from(moved);
    let moving = match new {
        _ if !keeps_old => t::moving::moved_lose_old(moved, old),
        Some(new) => t::moving::moved_keep_old(moved, new, old),
        None => t::moving::moved_to_any_keep_old(moved, old),
    };
    join_sentences([Some(moving), (left > 0).then(|| t::moving::others_stay(left.into(), old))])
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
                    is_installed: self.demo || link.backend != SourceBackend::Device || extensions.iter().any(|e| e.has_source(&link.source)),
                    backend: link.backend,
                    source: link.source,
                    name: link.source_name,
                    series_count: 1,
                }),
            }
        }
        sources.sort_by_cached_key(|s| (Reverse(s.series_count), NameKey::new(&s.name)));
        Ok(sources)
    }

    /// The series that are linked to a source, sorted by title.
    pub fn series_on_source(&self, tracker: String, place: SourceBackend, source: String, among: Vec<String>) -> Result<Vec<MigratableSeries>> {
        let library = self.library(tracker.clone())?;
        let links = self.links_in_library(&tracker)?.into_iter().filter(|(series, l)| l.backend == place && l.source == source && (among.is_empty() || among.contains(series)));
        let mut series_list: Vec<_> = links.map(|(series, link)| {
            let entry = library.iter().find(|e| e.item.id == series);
            MigratableSeries {
                title: entry.map_or(link.title, |e| e.item.title.clone()),
                cover: entry.map_or(link.cover, |e| e.item.cover.clone()),
                chapter: entry.and_then(|e| e.tracking.chapter.clone()),
                series,
            }
        }).collect();
        series_list.sort_by_cached_key(|m| NameKey::of_title(&m.title));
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
    pub fn migrate_series(&self, tracker: String, place: SourceBackend, source: String, moves: Vec<SeriesMigration>, keeps_old: bool) -> Result<Arc<Undo>> {
        let (action, count) = (begin_action()?, moves.len() as u64);
        let library = if tracker == BUILT_IN { self.merged_library()? } else { vec![] };
        for m in moves {
            // The library lists a series once, but several trackers can have a link to the old source.
            let ids = library.iter().find(|e| e.item.id == m.series).map_or_else(|| vec![m.series.clone()], |e| e.all_ids().cloned().collect());
            let mut owners = vec![];
            for id in ids {
                let (tracker, series) = self.resolve_series(tracker.clone(), id);
                let old: Vec<_> = self.store.source_links(&tracker, &series)?.into_iter().filter(|l| l.backend == place && l.source == source).collect();
                if !old.is_empty() {
                    owners.push((tracker, series, old));
                }
            }
            if owners.is_empty() {
                let (tracker, series) = self.resolve_series(tracker.clone(), m.series);
                owners.push((tracker, series, vec![]));
            }
            for (tracker, series, old) in owners {
                self.store.add_source_link(&tracker, &series, &m.link)?;
                // Failed downloads may work with the new source.
                self.store.retry_jobs(Some((&tracker, &series)))?;
                for old in old.iter().filter(|l| !keeps_old && **l != m.link) {
                    self.store.remove_source_link(&tracker, &series, old)?;
                }
            }
        }
        Ok(Undo::for_action(&action, t::undo::moved_series(count)))
    }
}

impl Vendetta {
    /// The links of a library, one for each series and source. For the built-in tracker's library, those of all trackers, with the ids as listed there.
    fn links_in_library(&self, tracker: &str) -> Result<Vec<(String, SourceLink)>> {
        let mut all = vec![];
        if tracker == BUILT_IN {
            // The library lists a series once, under the id of one of its trackers.
            let listed_ids: HashMap<_, _> = self.merged_library()?.into_iter().flat_map(|e| e.other_ids.into_iter().map(move |id| (id, e.item.id.clone()))).collect();
            for owner in self.library_tracker_ids()? {
                all.extend(self.store.all_source_links(&owner)?.into_iter().map(|(series, link)| {
                    let id = listed_id(&owner, &series);
                    (listed_ids.get(&id).cloned().unwrap_or(id), link)
                }));
            }
        } else {
            all = self.store.all_source_links(tracker)?;
        }
        let mut seen = HashSet::new();
        all.retain(|(series, link)| seen.insert((series.clone(), link.backend, link.source.clone())));
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::explain_migration;
    use crate::texts::{languages, with_language};

    #[test]
    fn the_question_says_what_happens_to_which_series() {
        let explain = |moved, left, new: Option<&str>, keeps_old| explain_migration(moved, left, "Old", new.map(Into::into), keeps_old);
        assert_eq!(explain(1, 0, Some("New"), false), "This series will no longer be linked to Old.");
        assert_eq!(explain(1, 0, Some("New"), true), "This series will use New first, and Old for chapters that New lacks.");
        assert_eq!(explain(3, 6, Some("New"), false), "These 3 series will no longer be linked to Old. The other 6 aren't moved and stay linked to Old.");
        assert_eq!(explain(3, 1, None, true), "These 3 series will use their new source first, and Old for chapters missing there. The other one isn't moved and stays linked to Old.");
        assert_eq!(explain(2, 0, None, false), "These 2 series will no longer be linked to Old.");
        for (language, _) in languages() {
            with_language(Some(language), || {
                let (kept, lost) = (explain(35, 47, Some("New"), true), explain(35, 47, Some("New"), false));
                assert!(kept.contains("New") && !lost.contains("New"), "{language}: {kept} / {lost}");
                assert!([&kept, &lost].iter().all(|s| s.contains("35") && s.contains("47") && s.matches("Old").count() == 2), "{language}: {kept} / {lost}");
            });
        }
    }
}
