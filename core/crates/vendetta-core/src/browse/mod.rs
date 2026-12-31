//! Loads the pages of trackers: their sections, series and search. The cached version shows first, then the new one.

pub(crate) mod custom_sections;
pub(crate) mod filters;
pub(crate) mod followed_authors;
pub(crate) mod hidden_series;
pub(crate) mod page_layout;
pub(crate) mod pagination;
mod pinned_lists;
pub(crate) mod recommendations;
pub(crate) mod search_history;
pub(crate) mod section_code;
pub(crate) mod series_parts;
mod similar;
pub(crate) mod viewed;
pub(crate) mod watched_lists;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::all_sources::BUILT_IN;
use crate::all_sources::listed_ids::with_listed_ids;
use crate::awaited::run_awaited;
use crate::library::text_search::normalize_punctuation;
use crate::model::*;
use crate::series::form::SeriesAnswer;
use crate::series::friends::friends_target;
use crate::{CoreError, Result, Vendetta};
use self::hidden_series::{ListContext, RemoveHidden};
use self::recommendations::FOR_YOU;
use self::similar::similar_target;

/// Cached results, so that screens can show something before the network answers.
#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedPage {
    pub value: Page,
    pub age_seconds: i64,
}
#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedSection {
    pub value: SectionContent,
    pub age_seconds: i64,
    /// The section doesn't have to be fetched again yet.
    pub is_fresh: bool,
}
#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedSeries {
    pub value: SeriesPage,
    pub is_fresh: bool,
}

/// For how many seconds a result is fresh. Going back and forth doesn't load the same page again in that time.
const FRESH_SECONDS: i64 = 60;

/// `age` is in seconds.
pub(crate) fn is_fresh(age: i64) -> bool {
    age < FRESH_SECONDS
}

fn sorted(map: HashMap<String, String>) -> BTreeMap<String, String> {
    map.into_iter().collect()
}

impl Vendetta {
    /// The page as the tracker arranged it.
    pub(crate) fn cached_original_series(&self, requested_tracker: &str, requested_id: &str) -> Option<CachedSeries> {
        let (tracker, id) = self.resolve_series(requested_tracker.to_owned(), requested_id.to_owned());
        let (value, age) = self.cached::<SeriesAnswer>(&tracker, "series", (id,))?;
        let value = value.page(&self.site_name(&tracker));
        let value = self.with_chapters_tab((requested_tracker, requested_id), &tracker, value).ok()?;
        let cached = with_listed_ids(requested_tracker, &tracker, self.prepare_for_display(&tracker, ListContext::WithSeries, CachedSeries { value, is_fresh: is_fresh(age) }).ok()?);
        let value = self.with_similar_section(requested_tracker, requested_id, cached.value).ok()?;
        Some(CachedSeries { value: self.with_custom_links(self.with_friends(&tracker, self.with_comments_tab(&tracker, value)).ok()?).ok()?, ..cached })
    }
    /// Whether the user opened a page, such as that of a source. The first page of a tab loads whenever the app starts.
    fn is_opened_page(&self, tracker: &str, page: &PageRef) -> bool {
        if tracker == BUILT_IN { page.id == "source" } else { self.manifest(tracker).is_ok_and(|m| !m.tabs.iter().any(|tab| tab.page.id == page.id)) }
    }
    pub(crate) async fn load_series(&self, tracker: String, id: String) -> Result<SeriesPage> {
        let (requested_tracker, requested_id) = (tracker.clone(), id.clone());
        let (tracker, id) = self.resolve_series(tracker, id);
        let page = match self.fetch(&tracker, "series", (&id,)).await {
            Err(e @ CoreError::Network { is_offline: true, .. }) if self.cached::<SeriesAnswer>(&tracker, "series", (&id,)).is_none() => {
                self.offline_series_page(&tracker, &id)?.ok_or(e)?
            }
            answer => {
                let page = SeriesAnswer::page(answer?, &self.site_name(&tracker));
                self.record_view(&tracker, page.info.clone().item(None))?;
                if page.info.mature { self.store.add_mature(&tracker, &[&page.info.id]) } else { self.store.remove_mature(&tracker, &page.info.id) }?;
                page
            }
        };
        let page = with_listed_ids(&requested_tracker, &tracker, self.prepare_for_display(&tracker, ListContext::WithSeries, self.with_chapters_tab((&requested_tracker, &requested_id), &tracker, page)?)?);
        let page = self.with_similar_section(&requested_tracker, &requested_id, page)?;
        self.with_series_parts(&requested_tracker, self.with_custom_links(self.with_friends(&tracker, self.with_comments_tab(&tracker, page))?)?)
    }
    pub(crate) async fn load_search_results(
        &self,
        tracker: String,
        query: String,
        filters: HashMap<String, FilterValue>,
        cursor: Option<String>,
    ) -> Result<SearchResults> {
        let requested_tracker = tracker.clone();
        let (tracker, filters) = self.resolve_search(tracker, filters);
        let hidden = self.hidden_series(&tracker, ListContext::InSearch, &filters)?;
        let has_many_sources = Self::searches_many_sources(&tracker, &filters);
        let query = normalize_punctuation(&query);
        let mut cursor = cursor;
        let mut note: Option<String> = None;
        let mut wanted_check: Option<WantedCheck> = None;
        let mut removed = vec![];
        // If all series on a page are hidden, the following ones are searched too, because it would otherwise look like there are no results.
        for _ in 0..4 {
            let results: SearchResults = self.call(&tracker, "search.query", (&query, &filters, &cursor)).await?;
            self.save_mature_ids(&tracker, &results.items)?;
            let mut results = self.with_display_details(&tracker, results)?;
            // Only the app itself may ask the user to open a page.
            results.wanted_check = WantedCheck::join(wanted_check.take(), results.wanted_check.filter(|_| tracker == BUILT_IN));
            if let Some(hidden) = &hidden {
                results.remove_hidden(hidden);
            }
            removed.append(&mut results.hidden);
            if has_many_sources {
                results = self.join_copies(SearchResults::default(), results)?;
            }
            results.note = match (note.take(), results.note.take()) {
                (Some(a), Some(b)) => Some(format!("{a}\n{b}")),
                (a, b) => a.or(b),
            };
            if !results.items.is_empty() || results.cursor.is_none() || results.cursor == cursor {
                return Ok(with_listed_ids(&requested_tracker, &tracker, SearchResults { hidden: removed, ..results }));
            }
            cursor = results.cursor;
            note = results.note;
            wanted_check = results.wanted_check;
        }
        Ok(with_listed_ids(&requested_tracker, &tracker, SearchResults { cursor, note, wanted_check, hidden: removed, ..Default::default() }))
    }
}

#[uniffi::export]
impl Vendetta {
    pub async fn fetch_page(&self, tracker: String, page: PageRef) -> Result<Page> {
        if let Some(comments_page) = self.comments_page(&page) {
            return Ok(comments_page.value);
        }
        if page.id == FOR_YOU {
            return self.fetch_recommendations_page(&tracker).await;
        }
        let (requested_tracker, requested_page, (tracker, page)) = (tracker.clone(), page.clone(), self.resolve_page(tracker, page));
        let context = ListContext::on(&page);
        let answer = run_awaited(self.is_opened_page(&tracker, &page), self.fetch::<Page>(&tracker, "page", (page,))).await?;
        let answer = with_listed_ids(&requested_tracker, &tracker, self.prepare_for_display(&tracker, context, answer)?);
        self.with_page_changes(&requested_tracker, &requested_page, self.with_recommendations(&requested_tracker, &requested_page, answer, false)?)
    }
    pub fn cached_page(&self, tracker: String, page: PageRef) -> Option<CachedPage> {
        if let Some(comments_page) = self.comments_page(&page) {
            return Some(comments_page);
        }
        if page.id == FOR_YOU {
            return self.cached_recommendations_page(&tracker);
        }
        let cached = self.cached_tracker_page(tracker.clone(), page.clone())?;
        Some(CachedPage { value: self.with_page_changes(&tracker, &page, cached.value).ok()?, ..cached })
    }

    /// `selected` maps selector ids to the chosen options.
    pub async fn fetch_section(
        &self,
        tracker: String,
        page: PageRef,
        section: String,
        selected: HashMap<String, String>,
        cursor: Option<String>,
    ) -> Result<SectionContent> {
        if let Some(content) = self.fetch_custom_section(&tracker, &page, &section, &selected, &cursor).await? {
            return Ok(content);
        }
        let (owner, owner_page) = self.resolve_page(tracker.clone(), page.clone());
        run_awaited(self.is_opened_page(&owner, &owner_page), self.fetch_tracker_section(tracker, page, section, selected, cursor)).await
    }
    pub fn cached_section(
        &self,
        tracker: String,
        page: PageRef,
        section: String,
        selected: HashMap<String, String>,
    ) -> Option<CachedSection> {
        if let Some(cached) = self.cached_custom_section(&tracker, &page, &section, &selected) {
            return cached;
        }
        self.cached_tracker_section(tracker, page, section, selected)
    }

    pub async fn fetch_series(&self, tracker: String, id: String) -> Result<SeriesPage> {
        run_awaited(true, self.load_series(tracker, id)).await
    }
    pub fn cached_series(&self, tracker: String, id: String) -> Option<CachedSeries> {
        let cached = self.cached_original_series(&tracker, &id)?;
        Some(CachedSeries { value: self.with_series_parts(&tracker, cached.value).ok()?, ..cached })
    }

    /// `chosen` only matters to trackers with a `leading_filter`.
    pub async fn fetch_search_filters(&self, tracker: String, chosen: HashMap<String, FilterValue>) -> Result<Vec<Filter>> {
        if tracker == BUILT_IN {
            return self.source_filters(&chosen).await;
        }
        self.fetch_plugin_filters(&tracker).await
    }
    /// All genres of a tracker that has a filter for them, by name.
    pub async fn fetch_genres(&self, tracker: String) -> Result<Vec<FilterOption>> {
        Ok(filters::genres(self.fetch_search_filters(tracker, HashMap::new()).await?))
    }

    /// A check of a site only opens by itself if the user chose the source or tracker. A search of many sources goes on without those that
    /// want one, and returns their names.
    pub async fn search(
        &self,
        tracker: String,
        query: String,
        filters: HashMap<String, FilterValue>,
        cursor: Option<String>,
    ) -> Result<SearchResults> {
        // What a list shows before anybody has typed or chosen something isn't worth a check.
        let is_awaited = !Self::searches_many_sources(&tracker, &filters) && (!query.trim().is_empty() || !filters.is_empty());
        run_awaited(is_awaited, self.load_search_results(tracker, query, filters, cursor)).await
    }
}

impl Vendetta {
    /// Fetches a section as the tracker made it.
    pub(crate) async fn fetch_tracker_section(&self, tracker: String, page: PageRef, section: String, selected: HashMap<String, String>, cursor: Option<String>) -> Result<SectionContent> {
        if let Some(comments) = self.fetch_comments_section(&tracker, &page, &section, &selected, &cursor).await? {
            return self.without_hidden_comments(comments);
        }
        if section == FOR_YOU {
            return self.fetch_recommendations_section(&tracker).await;
        }
        if let Some(series) = similar_target(&section) {
            return self.fetch_similar(series).await;
        }
        if let Some(series) = friends_target(&page, &section) {
            return self.fetch_friends(tracker, series).await;
        }
        let (requested_tracker, (tracker, page)) = (tracker.clone(), self.resolve_page(tracker, page));
        // On the page of a series, the id of the series is part of the section.
        let (tracker, section) = self.resolve_series(tracker, section);
        let (context, selected) = (ListContext::on(&page), sorted(selected));
        let mut cursor = cursor;
        let (mut attempts, mut removed) = (0, vec![]);
        loop {
            let args = (&page, &section, &selected, &cursor);
            let mut answer: SectionContent = if cursor.is_some() { self.call(&tracker, "section", args).await? } else { self.fetch(&tracker, "section", args).await? };
            self.save_mature_ids(&tracker, answer.component.series_lists_mut().into_iter().flat_map(|items| &*items))?;
            let series_count = answer.component.series_count();
            let mut content = self.prepare_for_display(&tracker, context, answer)?;
            attempts += 1;
            removed.append(&mut content.hidden);
            // As in a search, an empty list would look like there is nothing more.
            if series_count == 0 || content.component.series_count() > 0 || content.cursor.is_none() || content.cursor == cursor || attempts == 4 {
                return self.without_hidden_comments(with_listed_ids(&requested_tracker, &tracker, SectionContent { hidden: removed, ..content }));
            }
            cursor = content.cursor.take();
        }
    }
    pub(crate) fn cached_tracker_section(&self, tracker: String, page: PageRef, section: String, selected: HashMap<String, String>) -> Option<CachedSection> {
        if let Some(comments) = self.cached_comments(&tracker, &page, &section, &selected) {
            return comments.and_then(|c| self.cached_without_hidden_comments(c));
        }
        if section == FOR_YOU {
            return self.cached_recommendations_section(&tracker);
        }
        if let Some(series) = similar_target(&section) {
            return self.cached_similar(series).map(|value| CachedSection { value, age_seconds: 0, is_fresh: true });
        }
        if let Some(series) = friends_target(&page, &section) {
            return self.cached_friends(tracker, series);
        }
        let (requested_tracker, (tracker, page)) = (tracker.clone(), self.resolve_page(tracker, page));
        // On the page of a series, the id of the series is part of the section.
        let (tracker, section) = self.resolve_series(tracker, section);
        let context = ListContext::on(&page);
        let (value, age) = self.cached(&tracker, "section", (page, section, sorted(selected), None::<String>))?;
        self.cached_without_hidden_comments(with_listed_ids(&requested_tracker, &tracker, self.prepare_for_display(&tracker, context, CachedSection { value, age_seconds: age, is_fresh: is_fresh(age) }).ok()?))
    }
    fn cached_without_hidden_comments(&self, cached: CachedSection) -> Option<CachedSection> {
        Some(CachedSection { value: self.without_hidden_comments(cached.value).ok()?, ..cached })
    }

    /// The cached page as the tracker made it, with the section that the app adds, but without the user's changes.
    pub(crate) fn cached_tracker_page(&self, tracker: String, page: PageRef) -> Option<CachedPage> {
        let (requested_tracker, requested_page, (tracker, page)) = (tracker.clone(), page.clone(), self.resolve_page(tracker, page));
        let context = ListContext::on(&page);
        let (value, age_seconds) = self.cached(&tracker, "page", (page,))?;
        let cached = with_listed_ids(&requested_tracker, &tracker, self.prepare_for_display(&tracker, context, CachedPage { value, age_seconds }).ok()?);
        Some(CachedPage { value: self.with_recommendations(&requested_tracker, &requested_page, cached.value, true).ok()?, ..cached })
    }

    pub(crate) async fn fetch_plugin_filters(&self, tracker: &str) -> Result<Vec<Filter>> {
        self.plugin(tracker).await?.call("search.filters", [(); 0], &self.environment(tracker)?).await
    }

    /// Calls the plugin and caches the answer for `cached`.
    pub(crate) async fn fetch<T: DeserializeOwned + Serialize>(
        &self,
        tracker: &str,
        path: &'static str,
        args: impl Serialize,
    ) -> Result<T> {
        let value = self.call(tracker, path, &args).await?;
        self.cache_response(tracker, path, args, &value)?;
        Ok(value)
    }
    pub(crate) fn cache_response(&self, tracker: &str, path: &str, args: impl Serialize, value: &impl Serialize) -> Result<()> {
        let text = serde_json::to_string(value).map_err(CoreError::internal)?;
        self.store.cache_page(tracker, &self.cache_key(tracker, path, &args)?, &text)
    }

    pub(crate) fn cached<T: DeserializeOwned>(&self, tracker: &str, path: &str, args: impl Serialize) -> Option<(T, i64)> {
        let key = self.cache_key(tracker, path, &args).ok()?;
        let (text, age) = self.store.cached_page(tracker, &key).ok()??;
        Some((serde_json::from_str(&text).ok()?, age))
    }

    pub(crate) fn cache_key(&self, tracker: &str, path: &str, args: &impl Serialize) -> Result<String> {
        // Converted to a value first, which sorts maps. Their order would otherwise be different every time the app runs.
        let key = serde_json::to_value((path, args, self.allows_mature_content()?, self.saved_tracker_settings(tracker)?)).map_err(CoreError::internal)?;
        Ok(key.to_string())
    }
}
