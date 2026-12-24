//! Moves linked series from one reading source to another, all at once.

use std::collections::HashSet;

use crate::all_sources::{BUILT_IN, listed_id};
use crate::sources::matching::words;
use crate::sources::{SourceLink, SourceManga, SourcePlace};
use crate::{Result, Vendetta};

/// A source that series are linked to.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceUse {
    pub place: SourcePlace,
    pub source: String,
    pub name: String,
    pub series: u32,
    /// Otherwise its extension is gone, and nothing can be read with it.
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MovableSeries {
    /// The tracker's id.
    pub series: String,
    pub title: String,
    pub cover: Option<String>,
    /// How far the reader is.
    pub chapter: Option<String>,
}

/// What a series could be at another source.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceMatch {
    /// The first one is it, and has the chapters that the reader still wants.
    pub is_certain: bool,
    /// Best guess first.
    pub candidates: Vec<SourceManga>,
    /// The newest chapter of the first one.
    pub latest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SourceMove {
    pub series: String,
    pub link: SourceLink,
}

#[uniffi::export]
impl Vendetta {
    /// Most used first.
    pub fn sources_in_use(&self, tracker: String) -> Result<Vec<SourceUse>> {
        let extensions = self.store.extensions()?;
        let mut all: Vec<SourceUse> = vec![];
        for (_, link) in self.listed_links(&tracker)? {
            match all.iter_mut().find(|u| u.place == link.place && u.source == link.source) {
                Some(u) => u.series += 1,
                None => all.push(SourceUse {
                    installed: link.place == SourcePlace::Server || extensions.iter().any(|e| e.has(&link.source)),
                    place: link.place,
                    source: link.source,
                    name: link.source_name,
                    series: 1,
                }),
            }
        }
        all.sort_by(|a, b| b.series.cmp(&a.series).then_with(|| a.name.cmp(&b.name)));
        Ok(all)
    }

    /// The series linked to a source, by title.
    pub fn series_on_source(&self, tracker: String, place: SourcePlace, source: String) -> Result<Vec<MovableSeries>> {
        let library = self.library(tracker.clone())?;
        let mut known = HashSet::new();
        let links = self.listed_links(&tracker)?.into_iter().filter(|(series, l)| l.place == place && l.source == source && known.insert(series.clone()));
        let mut all: Vec<_> = links.map(|(series, link)| {
            let entry = library.iter().find(|e| e.item.id == series);
            MovableSeries {
                title: entry.map_or(link.title, |e| e.item.title.clone()),
                cover: entry.map_or(link.cover, |e| e.item.cover.clone()),
                chapter: entry.and_then(|e| e.tracking.chapter.clone()),
                series,
            }
        }).collect();
        all.sort_by_cached_key(|m| m.title.to_lowercase());
        Ok(all)
    }

    /// Looks for a series at another source, under all the names it is known by.
    pub async fn match_on_source(&self, tracker: String, series: String, place: SourcePlace, source: String) -> Result<SourceMatch> {
        let links = self.source_links(tracker.clone(), series.clone())?;
        let (tracker, series) = self.real(tracker, series);
        let entry = self.store.library(&tracker)?.into_iter().find(|e| e.item.id == series);
        let mut titles: Vec<String> = entry.iter().flat_map(|e| [&e.item.title].into_iter().chain(&e.item.other_titles)).cloned().collect();
        titles.extend(links.iter().map(|l| l.title.clone()).filter(|t| !titles.contains(t)).collect::<Vec<_>>());
        // It may have been linked there before.
        let known = links.iter().find(|l| l.place == place && l.source == source);
        let candidates = match known {
            Some(l) => vec![SourceManga { id: l.manga.clone(), title: l.title.clone(), cover: l.cover.clone(), detail: l.detail.clone() }],
            None => self.suggest_source_manga(place, source.clone(), titles.clone()).await?.into_iter().take(12).collect(),
        };
        let same = candidates.iter().filter(|m| titles.iter().any(|t| words(t) == words(&m.title))).count();
        let is_same = known.is_some() || same == 1;
        // Whether it has enough chapters is what decides, but only the likely ones are worth asking for.
        let (mut latest, mut has_enough) = (None, false);
        if let Some(m) = candidates.first().filter(|_| same > 0 || known.is_some()) {
            let link = SourceLink { place, source, source_name: String::new(), manga: m.id.clone(), title: m.title.clone(), cover: None, detail: m.detail.clone() };
            if let Ok(chapters) = self.source_chapters(link, false).await {
                let value = |label: &str| label.parse::<f64>().ok();
                latest = chapters.iter().filter_map(|c| c.number.as_deref()).filter_map(value).reduce(f64::max);
                let read = entry.and_then(|e| e.tracking.chapter).as_deref().and_then(value).unwrap_or(0.0);
                has_enough = latest.is_some_and(|l| l >= read);
            }
        }
        Ok(SourceMatch { is_certain: is_same && has_enough, candidates, latest: latest.map(|n| n.to_string()) })
    }

    /// The new links come first. With `keeps_old`, the source it was still has the chapters that the new one lacks.
    pub fn move_series(&self, tracker: String, place: SourcePlace, source: String, moves: Vec<SourceMove>, keeps_old: bool) -> Result<()> {
        for m in moves {
            let (tracker, series) = self.real(tracker.clone(), m.series);
            self.store.link(&tracker, &series, &m.link)?;
            if !keeps_old {
                for old in self.store.links(&tracker, &series)?.iter().filter(|l| l.place == place && l.source == source && **l != m.link) {
                    self.store.unlink(&tracker, &series, old)?;
                }
            }
        }
        Ok(())
    }
}

impl Vendetta {
    /// In the list that goes across trackers, those of all of them.
    fn listed_links(&self, tracker: &str) -> Result<Vec<(String, SourceLink)>> {
        if tracker != BUILT_IN {
            return self.store.all_links(tracker);
        }
        let mut all = vec![];
        for owner in self.all_trackers()? {
            all.extend(self.store.all_links(&owner)?.into_iter().map(|(series, link)| (listed_id(&owner, &series), link)));
        }
        Ok(all)
    }
}
