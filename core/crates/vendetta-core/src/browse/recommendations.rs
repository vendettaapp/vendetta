//! Recommendations based on the series that the user liked, on what trackers list with those series, and on the authors that the user follows.
//! They are calculated on the device, from cached series pages and a few new requests at a time.

use std::collections::{HashMap, HashSet};

use futures_util::future::join_all;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::hidden_series::{ListContext, genre_key};
use super::is_fresh;
use crate::all_sources::{BUILT_IN, empty_section, listed_item};
use crate::model::*;
use crate::series::form::SeriesAnswer;
use crate::sources::chapter_matching::comparison_key;
use crate::t;
use crate::texts::current_language;
use crate::{CachedPage, CachedSection, LibraryEntry, Result, TrackingStatus, Vendetta};

/// The id of the section on a tracker's first page, and of the page that it opens.
pub(crate) const FOR_YOU: &str = "app.for-you";
/// The cache keys of the page, and of whether the user liked enough series for the section.
const PAGE_KEY: &str = "app.for-you page";
const WANTED_KEY: &str = "app.for-you wanted";

/// The number of liked series that recommendations are based on. Fewer than the minimum say too little about the user.
const MAX_LIKED_SERIES: usize = 12;
const MIN_LIKED_SERIES: usize = 3;
/// Scores from 0 to 1.
const GOOD_SCORE: f64 = 0.7;
const BAD_SCORE: f64 = 0.5;
/// The weights of series that have no score.
const COMPLETED_WEIGHT: f64 = 0.5;
const READING_WEIGHT: f64 = 0.35;
/// The factor for every further series that leads to the same recommendation.
const MULTIPLE_ORIGINS_FACTOR: f64 = 1.15;
/// The factor for every earlier recommendation that is based on the same series, for more variety.
const REPEATED_ORIGIN_FACTOR: f64 = 0.88;
const CONCURRENT_REQUESTS: usize = 3;
/// The number of series that are requested before the section or the sequels show.
const INITIAL_REQUESTS: usize = 6;
/// The number of completed series whose sequels are listed.
const MAX_COMPLETED_SERIES: usize = 40;
/// The section starts with up to this many sequels, and as many new series by followed authors.
const LEADING_ITEMS: usize = 3;
const RAIL_LIMIT: usize = 20;
const PAGE_LIMIT: usize = 40;
/// How long an empty section stays away before the app looks for recommendations again.
const WEEK_SECONDS: i64 = 7 * 24 * 3600;

/// A series that recommendations are based on, with the tracker that has its page.
pub(super) struct Origin {
    pub tracker: String,
    pub series: String,
    pub title: String,
    pub weight: f64,
    /// The series on every tracker where the library has it, as pairs of the tracker's id and the series' id.
    pub listed_series: Vec<(String, String)>,
}

/// The last result, with the series that it is based on.
#[derive(Serialize, Deserialize)]
struct CachedRecommendations<T> {
    value: T,
    #[serde(rename = "from")]
    origins: Vec<(String, String)>,
    /// The one that the reasons are in.
    #[serde(default)]
    language: String,
}

#[derive(Default)]
struct Recommendations {
    /// Sequels of series that the user completed.
    sequels: Vec<SeriesItem>,
    /// New series by authors that the user follows.
    new_works: Vec<SeriesItem>,
    recommended: Vec<SeriesItem>,
    /// All series that could be named as a reason.
    origins: Vec<(String, String)>,
}

/// The series in one part of a series page.
enum SeriesPart {
    Items(Vec<SeriesItem>),
    /// The id of the section that loads them.
    Section(String),
}

/// The normalized titles and the id of a series, to recognize it in another list.
pub(super) fn normalized_titles(item: &SeriesItem) -> impl Iterator<Item = String> + '_ {
    let other_languages = item.titles.iter().flat_map(|t| [&t.english, &t.romanized, &t.original, &t.site]).flatten();
    let titles = std::iter::once(&item.title).chain(&item.original_title).chain(&item.other_titles).chain(other_languages).map(|title| comparison_key(title));
    titles.filter(|title| !title.is_empty()).chain([format!("#{}", item.id)])
}

/// The normalized titles of all series that are in the library or were recommended already.
pub(super) struct SeenSeries(HashSet<String>);
impl SeenSeries {
    pub(super) fn new(library: &[LibraryEntry]) -> Self {
        Self(library.iter().flat_map(|e| normalized_titles(&e.item).chain(e.other_ids.iter().map(|id| format!("#{id}")))).collect())
    }
    pub(super) fn contains(&self, item: &SeriesItem) -> bool {
        normalized_titles(item).any(|title| self.0.contains(&title))
    }
    /// Returns whether the series wasn't there yet.
    fn insert(&mut self, item: &SeriesItem) -> bool {
        let is_new = !self.contains(item);
        self.0.extend(normalized_titles(item));
        is_new
    }
}

/// For each genre, how many series the user keeps, and how many they ignored, dropped or gave a bad score.
struct GenrePreferences(HashMap<String, (f64, f64)>);
impl GenrePreferences {
    fn new(library: &[LibraryEntry], ignored: &[SeriesItem], max_score: f64) -> Self {
        let mut counts: HashMap<String, (f64, f64)> = HashMap::new();
        for entry in library {
            let is_bad = entry.tracking.status == TrackingStatus::Dropped || entry.tracking.score.is_some_and(|s| s > 0.0 && s / max_score < BAD_SCORE);
            for genre in &entry.item.genres {
                let (good, bad) = counts.entry(genre_key(genre)).or_default();
                *if is_bad { bad } else { good } += 1.0;
            }
        }
        ignored.iter().flat_map(|item| &item.genres).for_each(|genre| counts.entry(genre_key(genre)).or_default().1 += 1.0);
        Self(counts)
    }
    /// The factor for a recommendation, from 0.5 to 1. A single bad series hardly changes it.
    fn multiplier(&self, item: &SeriesItem) -> f64 {
        let dislike = |genre: &String| self.0.get(&genre_key(genre)).map_or(0.0, |(good, bad)| bad / (good + bad + 3.0));
        1.0 - item.genres.iter().map(dislike).fold(0.0, f64::max) / 2.0
    }
}

/// How reliable each recommendation of a list is, from 0 to 1: by its number of votes, or by its position if the list has no votes.
pub(super) fn confidences(items: &[SeriesItem]) -> Vec<f64> {
    let max_votes = items.iter().filter_map(|i| i.votes).max().unwrap_or(0);
    let by_votes = |item: &SeriesItem| (f64::from(item.votes.unwrap_or(0)) / f64::from(max_votes)).sqrt();
    let by_position = |index: usize| 1.0 - 0.6 * index as f64 / items.len() as f64;
    items.iter().enumerate().map(|(index, item)| if max_votes > 1 { by_votes(item) } else { by_position(index) }).collect()
}

/// Combines the lists that the `origins` lead to. The best recommendations come first, each with its reason.
fn rank_recommendations(origins: &[&Origin], lists: Vec<Vec<SeriesItem>>, seen: &mut SeenSeries, preferences: &GenrePreferences) -> Vec<SeriesItem> {
    struct Candidate {
        item: SeriesItem,
        points: f64,
        /// The points from each origin, with its index. The most important one comes first.
        reasons: Vec<(f64, usize)>,
    }
    let mut candidates: Vec<Candidate> = vec![];
    let mut index_by_title: HashMap<String, usize> = HashMap::new();
    for (origin, items) in lists.into_iter().enumerate() {
        for (item, confidence) in items.iter().zip(confidences(&items)) {
            let points = origins[origin].weight * confidence;
            let index = normalized_titles(item).find_map(|title| index_by_title.get(&title).copied()).unwrap_or_else(|| {
                candidates.push(Candidate { item: item.clone(), points: 0.0, reasons: vec![] });
                candidates.len() - 1
            });
            index_by_title.extend(normalized_titles(item).map(|title| (title, index)));
            // A list that contains a series twice counts once.
            if candidates[index].reasons.iter().all(|(_, other)| *other != origin) {
                candidates[index].points += points;
                candidates[index].reasons.push((points, origin));
            }
        }
    }
    candidates.retain(|c| !seen.contains(&c.item));
    for candidate in &mut candidates {
        candidate.points *= MULTIPLE_ORIGINS_FACTOR.powi(candidate.reasons.len() as i32 - 1) * preferences.multiplier(&candidate.item);
        candidate.reasons.sort_by(|a, b| b.0.total_cmp(&a.0));
    }
    let mut ranked = vec![];
    let mut times_used = vec![0; origins.len()];
    while ranked.len() < PAGE_LIMIT && !candidates.is_empty() {
        let value = |c: &Candidate| c.points * REPEATED_ORIGIN_FACTOR.powi(times_used[c.reasons[0].1]);
        // The first one of several with the same value.
        let best = (0..candidates.len()).reduce(|a, b| if value(&candidates[b]) > value(&candidates[a]) { b } else { a }).unwrap_or(0);
        let Candidate { item, reasons, .. } = candidates.remove(best);
        times_used[reasons[0].1] += 1;
        let title = |index: usize| origins[reasons[index].1].title.as_str();
        let note = if reasons.len() > 1 { t::for_you::because_of_two(title(0), title(1)) } else { t::for_you::because(title(0)) };
        if seen.insert(&item) {
            ranked.push(with_note(item, note));
        }
    }
    ranked
}

/// Replaces the details that only make sense on the page that the item comes from.
pub(super) fn with_note(item: SeriesItem, note: String) -> SeriesItem {
    SeriesItem { note: Some(note), subtitle: None, relation: None, votes: None, rank: None, change: None, ..item }.with_caption()
}

impl SeriesAnswer {
    /// The first of the `parts` that isn't empty.
    fn first_non_empty_part(self, parts: &[&str]) -> SeriesPart {
        let Self::Form(form) = self else { return SeriesPart::Items(vec![]) };
        let mut form = *form;
        for part in parts {
            let items = match *part {
                "related" => std::mem::take(&mut form.related),
                "recommended" => std::mem::take(&mut form.recommended),
                _ => std::mem::take(&mut form.alike),
            };
            if !items.is_empty() {
                return SeriesPart::Items(items);
            }
            if let Some(section) = form.parts.get(*part).and_then(|p| p.load.clone()) {
                return SeriesPart::Section(section);
            }
        }
        SeriesPart::Items(vec![])
    }
}

/// Recommendations by other users, or else similar series according to the tracker.
pub(super) const SUGGESTED: &[&str] = &["recommended", "alike"];
const RELATED: &[&str] = &["related"];

impl Vendetta {
    /// Adds the section with recommendations to a tracker's first page if the user liked enough series. Checking that takes a while in a large
    /// library, so a page from the cache (`is_cached`) uses the result from when it was fetched.
    pub(super) fn with_recommendations(&self, tracker: &str, page: &PageRef, mut value: Page, is_cached: bool) -> Result<Page> {
        let is_first = self.trackers()?.iter().any(|t| t.id == tracker && t.tabs.first().is_some_and(|tab| tab.page.id == page.id));
        let shows_section = || -> Result<bool> {
            Ok(match self.cached::<CachedRecommendations<SectionContent>>(tracker, FOR_YOU, ()) {
                Some((mut last, age)) => age > WEEK_SECONDS || last.value.component.series_lists_mut().iter().any(|items| !items.is_empty()),
                None if is_cached => self.cached(tracker, WANTED_KEY, ()).is_some_and(|(is_enough, _)| is_enough),
                None => {
                    let is_enough = self.liked_series(tracker, &self.library(tracker.to_owned())?)?.len() >= MIN_LIKED_SERIES;
                    self.cache_response(tracker, WANTED_KEY, (), &is_enough)?;
                    is_enough
                }
            })
        };
        if is_first && !value.sections.is_empty() && shows_section()? {
            value.sections.insert(1, Section {
                title: Some(t::for_you::TITLE.get().into()),
                see_all: Some(Action::OpenPage { page: PageRef { id: FOR_YOU.into(), title: Some(t::for_you::TITLE.get().into()), params: HashMap::new() } }),
                placeholder: Some(Component::series(SeriesLayout::Rail, vec![])),
                ..empty_section(FOR_YOU)
            });
        }
        Ok(value)
    }

    pub(super) async fn fetch_recommendations_section(&self, tracker: &str) -> Result<SectionContent> {
        self.check_followed_authors(tracker).await?;
        let liked = self.liked_series(tracker, &self.library(tracker.to_owned())?)?;
        let mut uncached = self.uncached_series(&liked, SUGGESTED);
        let Recommendations { sequels, new_works, recommended, origins } = loop {
            // The remaining series are requested another time, unless there would be nothing to show.
            let remaining = uncached.split_off(uncached.len().min(INITIAL_REQUESTS));
            self.fetch_parts(uncached, SUGGESTED).await?;
            let result = self.recommendations(tracker)?;
            if remaining.is_empty() || !result.recommended.is_empty() {
                break result;
            }
            uncached = remaining;
        };
        let first_items = sequels.into_iter().take(LEADING_ITEMS).chain(new_works.into_iter().take(LEADING_ITEMS));
        let items = first_items.chain(recommended).take(RAIL_LIMIT).collect();
        let content = SectionContent::new(Component::series(SeriesLayout::Rail, items), None);
        self.cache_recommendations(tracker, FOR_YOU, content, origins)
    }
    pub(super) fn cached_recommendations_section(&self, tracker: &str) -> Option<CachedSection> {
        let (value, age) = self.cached_recommendations(tracker, FOR_YOU)?;
        Some(CachedSection { value: self.prepare_for_display(tracker, ListContext::OnPage, value).ok()?, age_seconds: age, is_fresh: is_fresh(age) })
    }

    pub(super) async fn fetch_recommendations_page(&self, tracker: &str) -> Result<Page> {
        self.check_followed_authors(tracker).await?;
        let library = self.library(tracker.to_owned())?;
        self.fetch_parts(self.uncached_series(&self.liked_series(tracker, &library)?, SUGGESTED), SUGGESTED).await?;
        let mut completed = self.uncached_series(&self.completed_series(tracker, &library)?, RELATED);
        completed.truncate(INITIAL_REQUESTS);
        self.fetch_parts(completed, RELATED).await?;
        let Recommendations { sequels, new_works, recommended, origins } = self.recommendations(tracker)?;
        let authors = self.followed_author_chips(tracker)?;
        let list = |id: &str, title: &str, items: Vec<SeriesItem>| Section { title: Some(title.into()), component: Some(Component::series(SeriesLayout::Compact, items)), ..empty_section(id) };
        let mut sections = vec![
            list("next", t::for_you::NEXT_PARTS.get(), sequels),
            list("authors", t::for_you::NEW_FROM_AUTHORS.get(), new_works),
            list("picks", t::for_you::SUGGESTIONS.get(), recommended),
        ];
        sections.retain_mut(|s| s.component.iter_mut().flat_map(Component::series_lists_mut).any(|items| !items.is_empty()));
        if sections.is_empty() {
            let text = TextSet { title: Some(t::for_you::NOTHING_YET.get().into()), text: t::for_you::NOTHING_YET_TEXT.get().into(), icon: Some("book".into()), layout: TextLayout::Page, ..Default::default() };
            sections.push(Section { component: Some(Component::Text(text)), ..empty_section("nothing") });
        }
        if !authors.is_empty() {
            let chips = ChipSet { groups: vec![ChipGroup { chips: authors, ..Default::default() }], layout: ChipLayout::Wrap, limit: None };
            sections.push(Section { title: Some(t::for_you::AUTHORS_YOU_FOLLOW.get().into()), component: Some(Component::Chips(chips)), ..empty_section("followed") });
        }
        let page = Page { title: Some(t::for_you::TITLE.get().into()), tabs: vec![], sections, follow: None };
        self.cache_recommendations(tracker, PAGE_KEY, page, origins)
    }
    pub(super) fn cached_recommendations_page(&self, tracker: &str) -> Option<CachedPage> {
        let (value, age_seconds) = self.cached_recommendations(tracker, PAGE_KEY)?;
        Some(CachedPage { value: self.prepare_for_display(tracker, ListContext::OnPage, value).ok()?, age_seconds })
    }
    fn cache_recommendations<T: Serialize>(&self, tracker: &str, key: &str, value: T, origins: Vec<(String, String)>) -> Result<T> {
        let recommendations = CachedRecommendations { value, origins, language: current_language() };
        self.cache_response(tracker, key, (), &recommendations)?;
        Ok(recommendations.value)
    }
    /// `None` if one of the series that may be named was locked, hidden or made private since, or if the app has another language now.
    fn cached_recommendations<T: DeserializeOwned>(&self, tracker: &str, key: &str) -> Option<(T, i64)> {
        let (recommendations, age) = self.cached::<CachedRecommendations<T>>(tracker, key, ())?;
        if recommendations.language != current_language() {
            return None;
        }
        let (restricted, private) = (self.restricted_series().ok()?, self.private_series().ok()?);
        recommendations.origins.iter().all(|s| !restricted.contains(s) && !private.contains(s)).then_some((recommendations.value, age))
    }

    /// Calculates the recommendations from what is cached.
    fn recommendations(&self, tracker: &str) -> Result<Recommendations> {
        let library = self.library(tracker.to_owned())?;
        let mut seen = SeenSeries::new(&library);
        let (mut sequels, mut origins) = (vec![], vec![]);
        for completed in self.completed_series(tracker, &library)? {
            origins.extend(completed.listed_series.iter().cloned());
            for item in self.cached_part(tracker, &completed, RELATED)?.into_iter().flatten().filter(|i| i.relation_kind == Some(RelationKind::Sequel)) {
                if seen.insert(&item) {
                    sequels.push(with_note(item, t::for_you::follows(&completed.title)));
                }
            }
        }
        let new_works = self.recent_works(tracker)?.into_iter().filter(|item| seen.insert(item)).collect();
        let all_liked = self.liked_series(tracker, &library)?;
        let (mut liked_with_items, mut lists) = (vec![], vec![]);
        for liked in &all_liked {
            origins.extend(liked.listed_series.iter().cloned());
            if let Some(items) = self.cached_part(tracker, liked, SUGGESTED)? {
                liked_with_items.push(liked);
                lists.push(items);
            }
        }
        let preferences = GenrePreferences::new(&library, &self.ignored_series(tracker.to_owned())?, self.max_score(tracker)?);
        Ok(Recommendations { sequels, new_works, recommended: rank_recommendations(&liked_with_items, lists, &mut seen, &preferences), origins })
    }

    fn max_score(&self, tracker: &str) -> Result<f64> {
        let tracking = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking);
        Ok(tracking.and_then(|options| options.score).map_or(10.0, |score| score.max))
    }

    /// The series with a good score. If there are too few of them, the series without a score that the user read are added. The latest come first.
    fn liked_series(&self, tracker: &str, library: &[LibraryEntry]) -> Result<Vec<Origin>> {
        let max_score = self.max_score(tracker)?;
        let score = |e: &LibraryEntry| e.tracking.score.filter(|s| *s > 0.0).map(|s| s / max_score);
        let mut latest: Vec<_> = library.iter().collect();
        latest.sort_by(|a, b| last_changed_at(b).cmp(&last_changed_at(a)));
        let scored = latest.iter().filter_map(|e| score(e).filter(|s| *s >= GOOD_SCORE).map(|s| (*e, s * s)));
        let mut liked = self.origins(tracker, scored, MAX_LIKED_SERIES)?;
        if liked.len() < MIN_LIKED_SERIES {
            let unscored = latest.iter().filter(|e| score(e).is_none()).filter_map(|e| match e.tracking.status {
                TrackingStatus::Completed => Some((*e, COMPLETED_WEIGHT)),
                TrackingStatus::Reading | TrackingStatus::Rereading if e.last_read_chapter().is_some() => Some((*e, READING_WEIGHT)),
                _ => None,
            });
            liked.extend(self.origins(tracker, unscored, MAX_LIKED_SERIES - liked.len())?);
        }
        Ok(liked)
    }
    /// The latest come first.
    fn completed_series(&self, tracker: &str, library: &[LibraryEntry]) -> Result<Vec<Origin>> {
        let mut completed: Vec<_> = library.iter().filter(|e| e.tracking.status == TrackingStatus::Completed).collect();
        let date = |e: &LibraryEntry| e.tracking.finished_at.clone().or_else(|| last_changed_at(e).cloned());
        completed.sort_by_cached_key(|e| std::cmp::Reverse(date(e)));
        self.origins(tracker, completed.into_iter().map(|e| (e, 0.0)), MAX_COMPLETED_SERIES)
    }
    /// Turns library entries with their weights into origins. Leaves out series that no tracker has a page for, and those that must not be named.
    fn origins<'a>(&self, tracker: &str, entries: impl Iterator<Item = (&'a LibraryEntry, f64)>, limit: usize) -> Result<Vec<Origin>> {
        let (restricted, private) = (self.restricted_series()?, self.private_series()?);
        // The linked series of the built-in tracker, read all at once because there can be thousands.
        let (mut link_by_series, mut linked_series) = (HashMap::new(), HashMap::new());
        if tracker == BUILT_IN {
            for (link, tracker, id) in self.store.all_linked_ids()? {
                if tracker == BUILT_IN { link_by_series.insert(id, link); } else { linked_series.entry(link).or_insert((tracker, id)); }
            }
        }
        let mut origins = vec![];
        for (entry, weight) in entries {
            if origins.len() >= limit {
                break;
            }
            let (mut owner, mut series) = self.resolve_series(tracker.to_owned(), entry.item.id.clone());
            let listed_series: Vec<_> = entry.all_ids().map(|id| self.resolve_series(tracker.to_owned(), id.clone())).collect();
            if listed_series.iter().any(|s| restricted.contains(s) || private.contains(s)) {
                continue;
            }
            if owner == BUILT_IN {
                let Some(linked) = link_by_series.get(&series).and_then(|link| linked_series.get(link)) else { continue };
                (owner, series) = linked.clone();
            }
            origins.push(Origin { tracker: owner, series, title: entry.item.title.clone(), weight, listed_series });
        }
        Ok(origins)
    }

    /// The sequel of a series if the cached page of the series names one that wasn't read or dropped. Never asks the tracker.
    pub(crate) fn cached_sequel(&self, tracker: &str, series: &str) -> Result<Option<SeriesItem>> {
        let origin = Origin { tracker: tracker.to_owned(), series: series.to_owned(), title: String::new(), weight: 0.0, listed_series: vec![] };
        let mut sequels = self.cached_part(tracker, &origin, RELATED)?.unwrap_or_default();
        sequels.retain(|i| i.relation_kind == Some(RelationKind::Sequel));
        if sequels.is_empty() {
            return Ok(None);
        }
        let mut ended = self.library(tracker.to_owned())?;
        ended.retain(|e| matches!(e.tracking.status, TrackingStatus::Completed | TrackingStatus::Dropped));
        Ok(sequels.into_iter().find(|i| !ended.iter().any(|e| e.item.id == i.id || e.other_ids.contains(&i.id))))
    }

    /// `None` if the series page isn't cached yet. The ids are those that `requested_tracker` uses.
    pub(super) fn cached_part(&self, requested_tracker: &str, origin: &Origin, parts: &[&str]) -> Result<Option<Vec<SeriesItem>>> {
        let items = match self.cached::<SeriesAnswer>(&origin.tracker, "series", (&origin.series,)).map(|(answer, _)| answer.first_non_empty_part(parts)) {
            None => return Ok(None),
            Some(SeriesPart::Items(items)) => items,
            Some(SeriesPart::Section(section)) => match self.cached::<SectionContent>(&origin.tracker, "section", section_request(&section)) {
                None => return Ok(None),
                Some((mut content, _)) => content.component.series_lists_mut().into_iter().flat_map(std::mem::take).collect(),
            },
        };
        let items = self.prepare_for_display(&origin.tracker, ListContext::OnPage, items)?;
        Ok(Some(if requested_tracker == origin.tracker { items } else { items.into_iter().map(|i| listed_item(&origin.tracker, i)).collect() }))
    }
    fn uncached_series(&self, origins: &[Origin], parts: &[&str]) -> Vec<(String, String)> {
        origins.iter().filter(|o| matches!(self.cached_part(&o.tracker, o, parts), Ok(None))).map(|o| (o.tracker.clone(), o.series.clone())).collect()
    }
    /// Fails only if none of the requests succeeded.
    pub(super) async fn fetch_parts(&self, series: Vec<(String, String)>, parts: &[&str]) -> Result<()> {
        let mut has_succeeded = series.is_empty();
        let mut error = None;
        for batch in series.chunks(CONCURRENT_REQUESTS) {
            for result in join_all(batch.iter().map(|(tracker, series)| self.fetch_part(tracker, series, parts))).await {
                match result {
                    Ok(()) => has_succeeded = true,
                    Err(e) => error = Some(e),
                }
            }
        }
        error.filter(|_| !has_succeeded).map_or(Ok(()), Err)
    }
    async fn fetch_part(&self, tracker: &str, series: &str, parts: &[&str]) -> Result<()> {
        let answer = match self.cached::<SeriesAnswer>(tracker, "series", (series,)) {
            Some((answer, _)) => answer,
            None => self.fetch(tracker, "series", (series,)).await?,
        };
        self.fetch_items(tracker, answer.first_non_empty_part(parts)).await.map(drop)
    }
    async fn fetch_items(&self, tracker: &str, part: SeriesPart) -> Result<Vec<SeriesItem>> {
        let items = match part {
            SeriesPart::Items(items) => items,
            SeriesPart::Section(section) => {
                let mut content: SectionContent = self.fetch(tracker, "section", section_request(&section)).await?;
                content.component.series_lists_mut().into_iter().flat_map(std::mem::take).collect()
            }
        };
        self.save_mature_ids(tracker, &items)?;
        Ok(items)
    }

    /// The completed series whose sequels the user hears of. The latest come first.
    pub(super) fn series_with_sequels(&self, tracker: &str) -> Result<Vec<CompletedSeries>> {
        let mut library = self.library(tracker.to_owned())?;
        let muted = self.collect_listed_ids(tracker, |owner| self.muted_series(owner))?;
        library.retain(|e| !e.all_ids().any(|id| muted.contains(id)));
        let mut series = vec![];
        for origin in self.completed_series(tracker, &library)? {
            // Those in the list of a tracker with an account are checked along with that list.
            if origin.tracker == tracker || self.store.account(&origin.tracker)?.is_none() {
                series.push(CompletedSeries { id: format!("{}:{}", origin.tracker, origin.series), owner: origin.tracker, series: origin.series, title: origin.title });
            }
        }
        Ok(series)
    }
    pub(super) async fn fetch_sequels(&self, tracker: &str, series: &str) -> Result<Vec<SeriesItem>> {
        let answer: SeriesAnswer = self.fetch(tracker, "series", (series,)).await?;
        let mut items = self.fetch_items(tracker, answer.first_non_empty_part(RELATED)).await?;
        items.retain(|i| i.relation_kind == Some(RelationKind::Sequel));
        Ok(items)
    }
}

/// A series that the user completed, on the tracker that has its page.
pub(super) struct CompletedSeries {
    /// Contains the tracker.
    pub id: String,
    pub owner: String,
    pub series: String,
    pub title: String,
}

/// The arguments for a plugin's `section` that loads a part of a series page.
fn section_request(section: &str) -> (PageRef, &str, HashMap<String, String>, Option<String>) {
    (PageRef { id: "series".into(), title: None, params: HashMap::new() }, section, HashMap::new(), None)
}

fn last_changed_at(entry: &LibraryEntry) -> Option<&String> {
    entry.read_at.as_ref().or(entry.updated_at.as_ref()).or(entry.added_at.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{SeriesOptions, Tracking};
    use serde_json::json;

    const PLUGIN: &str = r#"
        const all = {
            a: { recommended: [["x", 10], ["y", 40], ["d", 40]], related: ["a2"] },
            b: { recommended: [["x", 30], ["z", 30]] },
            c: { parts: { recommended: { load: "of c" } } },
            d: { recommended: [["w", 5]], related: ["d2"] },
            e: { recommended: [["secret", 5]] },
        };
        const item = ([id, votes]) => ({ id, title: `Title ${id}`, votes, subtitle: "votes", genres: id === "z" ? ["Horror"] : [] });
        export default {
            page: () => ({ sections: [{ id: "one" }, { id: "two" }] }),
            series: (id) => {
                if (id === "gone") throw new Error("not there");
                const { recommended = [], related = [], parts } = all[id] ?? {};
                return { id, title: id, recommended: recommended.map(item), parts, related: related.map((r) => ({ ...item([r]), relationKind: "sequel" })) };
            },
            section: (page, id) => ({ component: { type: "series", items: id === "of c" ? [item(["x", 1]), item(["v", 1])] : [] } }),
        }"#;

    fn home() -> PageRef {
        PageRef { id: "home".into(), title: None, params: HashMap::new() }
    }
    fn recommendations_page() -> PageRef {
        PageRef { id: FOR_YOU.into(), ..home() }
    }
    fn tracker() -> String {
        "test".into()
    }
    struct Library(Fixture, std::sync::Arc<Vendetta>);
    impl Library {
        fn new() -> Self {
            let fixture = Fixture::with(PLUGIN);
            fixture.publish_with(PLUGIN, json!({
                "tabs": [{ "id": "home", "title": "Home", "icon": "home", "page": { "id": "home" } }],
                "tracking": { "statuses": ["reading", "completed", "dropped"], "score": { "min": 1, "max": 10, "step": 1 } },
            }));
            let core = fixture.open();
            futures_executor::block_on(core.install_tracker(tracker(), None)).unwrap();
            Self(fixture, core)
        }
        fn add(&self, id: &str, status: TrackingStatus, score: Option<f64>) {
            let item = SeriesItem { id: id.into(), title: format!("Title {id}"), ..Default::default() };
            let tracking = Tracking { status, score, chapter: Some("5".into()), ..Default::default() };
            self.1.set_tracking(tracker(), item, Some(tracking)).unwrap();
        }
        fn section_ids(&self) -> Vec<String> {
            futures_executor::block_on(self.1.fetch_page(tracker(), home())).unwrap().sections.into_iter().map(|s| s.id).collect()
        }
        fn section_items(&self) -> Vec<(String, String)> {
            series_and_notes(&mut futures_executor::block_on(self.1.fetch_section(tracker(), home(), FOR_YOU.into(), HashMap::new(), None)).unwrap().component)
        }
        fn page_lists(&self) -> Vec<(String, Vec<(String, String)>)> {
            let page = futures_executor::block_on(self.1.fetch_page(tracker(), recommendations_page())).unwrap();
            page.sections.into_iter().map(|s| (s.id, s.component.map(|mut c| series_and_notes(&mut c)).unwrap_or_default())).collect()
        }
    }
    fn series_and_notes(component: &mut Component) -> Vec<(String, String)> {
        component.series_lists_mut().into_iter().flatten().map(|i| (i.id.clone(), i.note.clone().unwrap_or_default())).collect()
    }
    fn ids(items: &[(String, String)]) -> Vec<&str> {
        items.iter().map(|(id, _)| id.as_str()).collect()
    }

    #[test]
    fn recommendations_of_several_liked_series_come_first() {
        let library = Library::new();
        library.add("a", TrackingStatus::Reading, Some(8.0));
        // A higher score than the others, because the time of adding would otherwise decide which title comes first.
        library.add("b", TrackingStatus::Reading, Some(8.5));
        assert_eq!(library.section_ids(), ["one", "two"], "too few liked series");
        library.add("c", TrackingStatus::Reading, Some(8.0));
        library.add("d", TrackingStatus::Reading, Some(3.0));
        let cached_count = || library.1.cached_page(tracker(), home()).unwrap().value.sections.len();
        assert_eq!(cached_count(), 2, "a cached page doesn't go through the library");
        assert_eq!(library.section_ids(), ["one", FOR_YOU, "two"]);
        assert_eq!(cached_count(), 3);

        let items = library.section_items();
        assert_eq!(items[0], ("x".into(), "Because you read Title b and Title c".into()));
        assert!(!ids(&items).contains(&"d") && !ids(&items).contains(&"w"), "d is in the library and has a bad score: {items:?}");
        assert!(items.contains(&("y".into(), "Because you read Title a".into())));
        assert_eq!(series_and_notes(&mut library.1.cached_section(tracker(), home(), FOR_YOU.into(), HashMap::new()).unwrap().value.component), items);

        let y = SeriesItem { id: "y".into(), title: "Title y".into(), ..Default::default() };
        library.1.set_series_ignored(tracker(), y, true).unwrap();
        assert!(!ids(&library.section_items()).contains(&"y"));
    }

    #[test]
    fn genres_of_ignored_series_count_less() {
        let library = Library::new();
        for id in ["a", "b", "c"] {
            library.add(id, TrackingStatus::Reading, Some(8.0));
        }
        let position = || ids(&library.section_items()).iter().position(|id| *id == "z").unwrap();
        let before = position();
        for n in 0..6 {
            let item = SeriesItem { id: format!("no{n}"), title: format!("No {n}"), genres: vec!["Horror".into()], ..Default::default() };
            library.1.set_series_ignored(tracker(), item, true).unwrap();
        }
        assert!(position() > before);
    }

    #[test]
    fn without_scores_the_read_series_count_and_sequels_are_listed() {
        let library = Library::new();
        library.add("a", TrackingStatus::Completed, None);
        library.add("b", TrackingStatus::Reading, None);
        library.add("gone", TrackingStatus::Reading, None);
        library.add("d", TrackingStatus::Reading, None);
        let page = library.page_lists();
        assert_eq!(page.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["next", "picks"]);
        assert_eq!(page[0].1, [("a2".into(), "Sequel to Title a".into())], "d isn't completed");
        assert_eq!(library.1.cached_page(tracker(), recommendations_page()).unwrap().value.sections.len(), 2);
        library.add("a2", TrackingStatus::Reading, None);
        assert_eq!(library.page_lists()[0].0, "picks");
    }

    #[test]
    fn the_sequel_is_suggested_after_the_last_chapter() {
        let library = Library::new();
        let suggestion = || library.1.suggest_next_series(tracker(), "a".into()).unwrap().map(|s| s.label);
        assert_eq!(suggestion(), None, "its page isn't cached");
        futures_executor::block_on(library.1.fetch_series(tracker(), "a".into())).unwrap();
        assert_eq!(suggestion().as_deref(), Some("Sequel: Title a2"));
        library.add("a2", TrackingStatus::Planned, None);
        assert_eq!(suggestion().as_deref(), Some("Sequel: Title a2"));
        library.add("a2", TrackingStatus::Completed, None);
        assert_eq!(suggestion(), None);
    }

    #[test]
    fn private_series_are_never_named_as_a_reason() {
        let library = Library::new();
        for id in ["a", "b", "c", "e"] {
            library.add(id, TrackingStatus::Reading, Some(9.0));
        }
        let names_private_series = || ids(&library.section_items()).contains(&"secret");
        let is_cached = || (library.1.cached_section(tracker(), home(), FOR_YOU.into(), HashMap::new()).is_some(), library.1.cached_page(tracker(), recommendations_page()).is_some());
        let set_private = |is_private| library.1.set_series_options(tracker(), "e".into(), SeriesOptions { is_private, ..Default::default() }).unwrap();
        assert!(names_private_series());
        library.page_lists();
        assert_eq!(is_cached(), (true, true));
        assert_eq!(crate::texts::with_language(Some("de"), is_cached), (false, false), "the reasons are in the old language");
        set_private(true);
        assert_eq!(is_cached(), (false, false), "the cached recommendations could name it");
        assert!(!names_private_series());
        assert!(is_cached().0);

        set_private(false);
        assert!(names_private_series());
        // The same series is private on a linked tracker.
        let item = |id: &str| SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
        library.1.store.save_tracker("other", "1.0.0", "", "", "").unwrap();
        library.1.store.link_series(("test", &item("e")), ("other", &item("o"))).unwrap();
        let tracking = |is_private| Tracking { status: TrackingStatus::Reading, is_private, ..Default::default() };
        library.1.store.save_edit("other", item("o"), Some(tracking(true))).unwrap();
        assert!(!is_cached().0 && !names_private_series());
        library.1.store.save_edit("other", item("o"), Some(tracking(false))).unwrap();
        assert!(names_private_series());

        library.1.add_category(tracker(), "Locked".into()).unwrap();
        library.1.set_category_membership(tracker(), "Locked".into(), vec!["e".into()], true).unwrap();
        library.1.set_category_rule(tracker(), "Locked".into(), crate::CategoryRule::Locked).unwrap();
        assert!(!is_cached().0 && !names_private_series());
    }
}
