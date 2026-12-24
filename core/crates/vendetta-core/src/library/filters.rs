//! Narrowing the library down, and what there is to choose from.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::library::searching::*;
use crate::library::shelf::SeriesCategory;
use crate::library::view::*;
use crate::model::{Filter, FilterOption, FilterValue};
use crate::settings::options::LibraryGrouping;
use crate::t;
use crate::{LibraryEntry, TrackingStatus};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LibraryStatistics {
    pub series: u32,
    /// Adds up the last chapter of each series.
    pub chapters_read: u64,
    /// In series that are being read.
    pub unread: u32,
    pub average_score: Option<f64>,
    pub scored: u32,
    /// Whether filters leave something out.
    pub is_partial: bool,
    pub breakdowns: Vec<Breakdown>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Breakdown {
    pub title: String,
    pub total: u32,
    /// The most frequent first.
    pub counts: Vec<BreakdownCount>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BreakdownCount {
    pub name: String,
    pub count: u32,
}

/// What the filters can ask about.
pub(crate) struct Facts<'a> {
    pub(crate) categories: HashMap<&'a str, HashSet<&'a str>>,
    /// The names of the sources that each series is linked to.
    pub(crate) linked: HashMap<String, HashSet<String>>,
    /// The ids of series with chapters on this device.
    pub(crate) downloaded: HashSet<String>,
    pub(crate) views: HashMap<String, HashMap<String, FilterValue>>,
}

impl Facts<'_> {
    fn has(&self, entry: &LibraryEntry, filter: &str, option: &str) -> bool {
        let id = entry.item.id.as_str();
        match (filter, option) {
            ("category", name) => self.is_in(entry, name),
            ("genre", name) => entry.item.genres.iter().any(|g| g == name),
            ("more", "source") => self.linked.contains_key(id),
            ("more", "sources") => self.linked.get(id).is_some_and(|all| all.len() > 1),
            ("saved", "several") => entry.saved_in.len() > 1,
            ("saved", name) => entry.saved_in.iter().any(|n| n == name),
            ("source", name) => self.linked.get(id).is_some_and(|all| all.contains(name)),
            ("more", "downloaded") => std::iter::once(&entry.item.id).chain(&entry.also).any(|id| self.downloaded.contains(id)),
            ("more", "score") => entry.tracking.score.is_some(),
            ("progress", "new") => entry.unread.is_some_and(|n| n > 0),
            ("progress", "caughtUp") => entry.unread == Some(0),
            ("progress", "notStarted") => entry.tracking.chapter.is_none(),
            (facet, value) => facet.strip_prefix("facet ").is_some_and(|name| entry.item.facets.get(name).is_some_and(|v| v == value)),
        }
    }
    fn is_in(&self, entry: &LibraryEntry, category: &str) -> bool {
        let ids = || std::iter::once(&entry.item.id).chain(&entry.also);
        self.categories.get(category).is_some_and(|all| ids().any(|id| all.contains(id.as_str())))
    }
    pub(crate) fn matches(&self, entry: &LibraryEntry, filters: &HashMap<String, FilterValue>) -> bool {
        filters.iter().all(|(id, value)| match value {
            FilterValue::MultiSelect { include, exclude } => {
                let has = |option: &String| self.has(entry, id, option);
                // A series has one type but many genres, so only for those does "both" make sense.
                let is_included = if id == "genre" || id == "more" || id == "saved" { include.iter().all(has) } else { include.is_empty() || include.iter().any(has) };
                is_included && !exclude.iter().any(has)
            }
            FilterValue::Range { min, max } => entry.tracking.score.is_some_and(|s| s >= min.unwrap_or(0.0) && s <= max.unwrap_or(f64::INFINITY)),
            _ => true,
        })
    }
    pub(crate) fn is_on(&self, entry: &LibraryEntry, shelf: &LibraryShelf) -> bool {
        match shelf {
            LibraryShelf::All => true,
            LibraryShelf::Status { status } => entry.tracking.status == *status,
            LibraryShelf::Category { name } => self.is_in(entry, name),
            LibraryShelf::Filtered { name } => self.views.get(name).is_some_and(|filters| self.matches(entry, filters)),
        }
    }
}

impl Facts<'_> {
    pub(crate) fn groups(&self, shown: &[&LibraryEntry], by: LibraryGrouping, categories: &[SeriesCategory], statuses: &[TrackingStatus]) -> Vec<LibraryGroup> {
        let part = |title: String, has: &dyn Fn(&LibraryEntry) -> bool| LibraryGroup {
            title,
            series: shown.iter().filter(|e| has(e)).map(|e| e.item.id.clone()).collect(),
        };
        let mut groups: Vec<_> = match by {
            LibraryGrouping::Off => return vec![],
            LibraryGrouping::Status => statuses.iter().map(|s| part(s.label(), &|e| e.tracking.status == *s)).collect(),
            LibraryGrouping::Category => categories.iter().map(|c| part(c.name.clone(), &|e| self.is_in(e, &c.name))).collect(),
            LibraryGrouping::Type => {
                let types = counted(shown.iter().filter_map(|e| e.item.facets.get(TYPE).map(String::as_str)));
                types.into_iter().map(|t| part(t.name.clone(), &|e| e.item.facets.get(TYPE) == Some(&t.name))).collect()
            }
            LibraryGrouping::Source => {
                let names: BTreeSet<_> = shown.iter().filter_map(|e| self.linked.get(&e.item.id)).flatten().collect();
                names.into_iter().map(|n| part(n.clone(), &|e| self.linked.get(&e.item.id).is_some_and(|all| all.contains(n)))).collect()
            }
        };
        let grouped: HashSet<_> = groups.iter().flat_map(|g| g.series.clone()).collect();
        let name = match by {
            LibraryGrouping::Category => t::library::NO_CATEGORY.get(),
            LibraryGrouping::Source => t::library::NO_SOURCE.get(),
            _ => t::library::OTHER.get(),
        };
        groups.push(part(name.to_owned(), &|e| !grouped.contains(&e.item.id)));
        groups.retain(|g| !g.series.is_empty());
        groups
    }
}

/// How often each value occurs, the most frequent first.
pub(crate) fn counted<'a>(values: impl Iterator<Item = &'a str>) -> Vec<BreakdownCount> {
    let mut counts: HashMap<&str, u32> = HashMap::new();
    values.for_each(|v| *counts.entry(v).or_default() += 1);
    let mut counts: Vec<_> = counts.into_iter().map(|(name, count)| BreakdownCount { name: name.to_owned(), count }).collect();
    counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    counts
}

/// What every tracker calls the one for manga, manhwa and so on. Also what the library can be grouped by.
pub(crate) const TYPE: &str = "Type";

/// Those that are the same everywhere show in the app's language. Others are in that of the tracker.
pub(crate) fn facet_name(name: &str) -> &str {
    match name {
        TYPE => t::library::TYPE.get(),
        "Publication" => t::library::PUBLICATION.get(),
        other => other,
    }
}

pub(crate) fn facets(entries: &[LibraryEntry]) -> BTreeSet<&str> {
    entries.iter().flat_map(|e| e.item.facets.keys().map(String::as_str)).collect()
}

pub(crate) fn facet<'a>(entries: &'a [LibraryEntry], name: &str) -> Vec<BreakdownCount> {
    counted(entries.iter().filter_map(|e| e.item.facets.get(name).map(String::as_str)))
}

pub(crate) fn filters(entries: &[LibraryEntry], categories: &[SeriesCategory], sources: BTreeSet<&String>, score: Option<(f64, f64)>) -> Vec<Filter> {
    let choice = |id: String, title: &str, options: Vec<(String, String)>| Filter::MultiSelect {
        id,
        title: title.to_owned(),
        options: options.into_iter().map(|(id, title)| FilterOption { id, title, group: None }).collect(),
        can_exclude: true,
    };
    let fixed = |options: &[(&str, &str)]| options.iter().map(|(id, title)| ((*id).to_owned(), (*title).to_owned())).collect();
    let same = |names: Vec<String>| names.into_iter().map(|n| (n.clone(), n)).collect();
    let mut all = vec![choice("progress".to_owned(), t::library::PROGRESS.get(), fixed(&[("new", t::library::NEW_CHAPTERS.get()), ("caughtUp", t::library::CAUGHT_UP.get()), ("notStarted", t::library::NOT_STARTED.get())]))];
    if !categories.is_empty() {
        all.push(choice("category".to_owned(), t::library::CATEGORIES.get(), same(categories.iter().map(|c| c.name.clone()).collect())));
    }
    for name in facets(entries) {
        let mut counts = facet(entries, name);
        counts.sort_by_key(|c| c.name == t::library::OTHER.english());
        all.push(choice(format!("facet {name}"), facet_name(name), same(counts.into_iter().map(|c| c.name).collect())));
    }
    // Not every tracker says so for its library.
    let genres: BTreeSet<&String> = entries.iter().flat_map(|e| &e.item.genres).collect();
    if !genres.is_empty() && entries.iter().all(|e| !e.item.genres.is_empty()) {
        all.push(choice("genre".to_owned(), t::library::GENRES.get(), same(genres.into_iter().cloned().collect())));
    }
    if !sources.is_empty() {
        all.push(choice("source".to_owned(), t::library::READING_SOURCE.get(), same(sources.into_iter().cloned().collect())));
    }
    // Only a list that goes across trackers says so.
    let places: BTreeSet<&String> = entries.iter().flat_map(|e| &e.saved_in).collect();
    if places.len() > 1 {
        let mut options = fixed(&[("several", t::library::MORE_THAN_ONE_PLACE.get())]);
        options.extend(places.into_iter().map(|p| (p.clone(), p.clone())));
        all.push(choice("saved".to_owned(), t::library::SAVED_IN.get(), options));
    }
    all.push(choice("more".to_owned(), t::library::MORE.get(), fixed(&[("downloaded", t::library::HAS_DOWNLOADS.get()), ("source", t::library::HAS_A_SOURCE.get()), ("sources", t::library::HAS_SEVERAL_SOURCES.get()), ("score", t::library::HAS_A_SCORE.get())])));
    if let Some((max, step)) = score {
        all.push(Filter::Range { id: "score".to_owned(), title: t::library::SCORE.get().to_owned(), min: 0.0, max, step });
    }
    all
}

pub(crate) fn still_there(mut wanted: HashMap<String, FilterValue>, all: &[Filter]) -> HashMap<String, FilterValue> {
    wanted.retain(|id, value| {
        all.iter().any(|filter| match (filter, &mut *value) {
            (Filter::MultiSelect { id: known, options, .. }, FilterValue::MultiSelect { include, exclude }) if known == id => {
                for list in [include, exclude] {
                    list.retain(|o| options.iter().any(|known| known.id == *o));
                }
                true
            }
            (Filter::Range { id: known, .. }, _) => known == id,
            _ => false,
        })
    });
    wanted
}

pub(crate) fn statistics(entries: &[LibraryEntry], is_partial: bool) -> LibraryStatistics {
    let scores: Vec<f64> = entries.iter().filter_map(|e| e.tracking.score).collect();
    let mut breakdowns = vec![(t::library::STATUS.get().to_owned(), {
        let labels: Vec<_> = entries.iter().map(|e| e.tracking.status.label()).collect();
        counted(labels.iter().map(String::as_str))
    })];
    breakdowns.extend(facets(entries).into_iter().map(|name| (facet_name(name).to_owned(), facet(entries, name))));
    LibraryStatistics {
        series: entries.len() as u32,
        chapters_read: entries.iter().filter_map(|e| number(e.tracking.chapter.as_deref())).sum::<f64>() as u64,
        unread: entries.iter().filter(|e| e.tracking.status.is_active()).filter_map(|e| e.unread).sum(),
        average_score: (!scores.is_empty()).then(|| scores.iter().sum::<f64>() / scores.len() as f64),
        scored: scores.len() as u32,
        is_partial,
        breakdowns: breakdowns.into_iter().map(|(title, counts)| Breakdown { title, total: counts.iter().map(|c| c.count).sum(), counts }).collect(),
    }
}
