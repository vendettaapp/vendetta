//! The pages of trackers: their sections, series and search. What came before shows at once, then what the network answers.

pub(crate) mod arranging;
pub(crate) mod filters;
pub(crate) mod hiding;
pub(crate) mod own_sections;
pub(crate) mod searches;
pub(crate) mod section_code;

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::all_sources::BUILT_IN;
use crate::all_sources::relist::relisted;
use crate::model::*;
use crate::series::form::SeriesAnswer;
use crate::{CoreError, Result, Vendetta};
use self::hiding::Screen;

/// Earlier results, so that screens can appear before the network answers.
#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedPage {
    pub value: Page,
    pub age_seconds: i64,
}
#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedSection {
    pub value: SectionContent,
    pub age_seconds: i64,
}
#[derive(Debug, Clone, uniffi::Record)]
pub struct CachedSeries {
    pub value: SeriesPage,
    pub age_seconds: i64,
}

fn sorted(map: HashMap<String, String>) -> BTreeMap<String, String> {
    map.into_iter().collect()
}

#[uniffi::export]
impl Vendetta {
    pub async fn page(&self, tracker: String, page: PageRef) -> Result<Page> {
        if let Some(own) = self.comments_page(&page) {
            return Ok(own.value);
        }
        let (asked, listed, (tracker, page)) = (tracker.clone(), page.clone(), self.real_page(tracker, page));
        let answer = self.fetch::<Page>(&tracker, "page", (page,)).await?;
        self.arranged(&asked, &listed, relisted(&asked, &tracker, self.shown(&tracker, answer)?))
    }
    pub fn cached_page(&self, tracker: String, page: PageRef) -> Option<CachedPage> {
        if let Some(own) = self.comments_page(&page) {
            return Some(own);
        }
        let known = self.known_page(tracker.clone(), page.clone())?;
        Some(CachedPage { value: self.arranged(&tracker, &page, known.value).ok()?, ..known })
    }

    /// `selected` maps selector ids to the chosen options.
    pub async fn section(
        &self,
        tracker: String,
        page: PageRef,
        section: String,
        selected: HashMap<String, String>,
        cursor: Option<String>,
    ) -> Result<SectionContent> {
        if let Some(own) = self.own_section(&tracker, &page, &section, &selected, &cursor).await? {
            return Ok(own);
        }
        self.tracker_section(tracker, page, section, selected, cursor).await
    }
    pub fn cached_section(
        &self,
        tracker: String,
        page: PageRef,
        section: String,
        selected: HashMap<String, String>,
    ) -> Option<CachedSection> {
        if let Some(own) = self.cached_own_section(&tracker, &page, &section, &selected) {
            return own;
        }
        self.cached_tracker_section(tracker, page, section, selected)
    }

    pub async fn series(&self, tracker: String, id: String) -> Result<SeriesPage> {
        let (asked, listed) = (tracker.clone(), id.clone());
        let (tracker, id) = self.real(tracker, id);
        let page = match self.fetch(&tracker, "series", (&id,)).await {
            Err(e @ CoreError::Network { offline: true, .. }) if self.cached::<SeriesAnswer>(&tracker, "series", (&id,)).is_none() => {
                self.downloaded_series(&tracker, &id)?.ok_or(e)?
            }
            answer => {
                let page = SeriesAnswer::page(answer?, &self.site_name(&tracker));
                if page.info.mature { self.store.add_mature(&tracker, &[&page.info.id]) } else { self.store.remove_mature(&tracker, &page.info.id) }?;
                page
            }
        };
        Ok(self.with_comments(&tracker, relisted(&asked, &tracker, self.shown(&tracker, self.with_chapters((&asked, &listed), &tracker, page)?)?)))
    }
    pub fn cached_series(&self, tracker: String, id: String) -> Option<CachedSeries> {
        let (asked, listed) = (tracker.clone(), id.clone());
        let (tracker, id) = self.real(tracker, id);
        let (value, age_seconds) = self.cached::<SeriesAnswer>(&tracker, "series", (id,))?;
        let value = value.page(&self.site_name(&tracker));
        let value = self.with_chapters((&asked, &listed), &tracker, value).ok()?;
        let known = relisted(&asked, &tracker, self.shown(&tracker, CachedSeries { value, age_seconds }).ok()?);
        Some(CachedSeries { value: self.with_comments(&tracker, known.value), ..known })
    }

    /// `chosen` only matters to trackers with a `leading_filter`.
    pub async fn search_filters(&self, tracker: String, chosen: HashMap<String, FilterValue>) -> Result<Vec<Filter>> {
        if tracker == BUILT_IN {
            return self.source_filters(&chosen).await;
        }
        self.plugin_filters(&tracker).await
    }

    pub async fn search(
        &self,
        tracker: String,
        query: String,
        filters: HashMap<String, FilterValue>,
        cursor: Option<String>,
    ) -> Result<SearchResults> {
        let asked = tracker.clone();
        let (tracker, filters) = self.real_search(tracker, filters);
        let hidden = self.hidden(&tracker, true, &filters)?;
        let mut cursor = cursor;
        let mut note: Option<String> = None;
        // Looks a little further when everything on a page is hidden, so that it doesn't seem like there is nothing.
        for _ in 0..4 {
            let mut found: SearchResults = self.call(&tracker, "search.query", (&query, &filters, &cursor)).await?;
            self.learn_mature(&tracker, &found.items)?;
            if let Some(hidden) = &hidden {
                found.items.screen(hidden);
            }
            found.note = match (note.take(), found.note.take()) {
                (Some(a), Some(b)) => Some(format!("{a}\n{b}")),
                (a, b) => a.or(b),
            };
            if !found.items.is_empty() || found.cursor.is_none() || found.cursor == cursor {
                return Ok(relisted(&asked, &tracker, self.dressed(&tracker, found)?));
            }
            cursor = found.cursor;
            note = found.note;
        }
        Ok(SearchResults { items: vec![], cursor, note })
    }
}

impl Vendetta {
    /// As the tracker made it.
    pub(crate) async fn tracker_section(&self, tracker: String, page: PageRef, section: String, selected: HashMap<String, String>, cursor: Option<String>) -> Result<SectionContent> {
        if let Some(comments) = self.comments_section(&tracker, &page, &section, &selected, &cursor).await? {
            return Ok(comments);
        }
        let (asked, (tracker, page)) = (tracker.clone(), self.real_page(tracker, page));
        // On the page of a series, the sections say it.
        let (tracker, section) = self.real(tracker, section);
        let args = (page, section, sorted(selected), &cursor);
        let mut answer: SectionContent = if cursor.is_some() { self.call(&tracker, "section", args).await? } else { self.fetch(&tracker, "section", args).await? };
        self.learn_mature(&tracker, answer.component.lists_mut().into_iter().flat_map(|items| &*items))?;
        Ok(relisted(&asked, &tracker, self.shown(&tracker, answer)?))
    }
    pub(crate) fn cached_tracker_section(&self, tracker: String, page: PageRef, section: String, selected: HashMap<String, String>) -> Option<CachedSection> {
        if let Some(comments) = self.cached_comments(&tracker, &page, &section, &selected) {
            return comments;
        }
        let (asked, (tracker, page)) = (tracker.clone(), self.real_page(tracker, page));
        // On the page of a series, the sections say it.
        let (tracker, section) = self.real(tracker, section);
        let (value, age_seconds) = self.cached(&tracker, "section", (page, section, sorted(selected), None::<String>))?;
        Some(relisted(&asked, &tracker, self.shown(&tracker, CachedSection { value, age_seconds }).ok()?))
    }

    /// As the tracker made it, before the reader's changes.
    pub(crate) fn known_page(&self, tracker: String, page: PageRef) -> Option<CachedPage> {
        let (asked, (tracker, page)) = (tracker.clone(), self.real_page(tracker, page));
        let (value, age_seconds) = self.cached(&tracker, "page", (page,))?;
        Some(relisted(&asked, &tracker, self.shown(&tracker, CachedPage { value, age_seconds }).ok()?))
    }

    pub(crate) async fn plugin_filters(&self, tracker: &str) -> Result<Vec<Filter>> {
        self.plugin(tracker).await?.call("search.filters", [(); 0], &self.environment(tracker)?).await
    }

    /// Calls the plugin and remembers the answer for `cached`.
    pub(crate) async fn fetch<T: DeserializeOwned + Serialize>(
        &self,
        tracker: &str,
        path: &'static str,
        args: impl Serialize,
    ) -> Result<T> {
        let value = self.call(tracker, path, &args).await?;
        self.remember_answer(tracker, path, args, &value)?;
        Ok(value)
    }
    pub(crate) fn remember_answer(&self, tracker: &str, path: &str, args: impl Serialize, value: &impl Serialize) -> Result<()> {
        let text = serde_json::to_string(value).map_err(CoreError::internal)?;
        self.store.cache_page(tracker, &self.cache_key(tracker, path, &args)?, &text)
    }

    pub(crate) fn cached<T: DeserializeOwned>(&self, tracker: &str, path: &str, args: impl Serialize) -> Option<(T, i64)> {
        let key = self.cache_key(tracker, path, &args).ok()?;
        let (text, age) = self.store.page_cached(tracker, &key).ok()??;
        Some((serde_json::from_str(&text).ok()?, age))
    }

    pub(crate) fn cache_key(&self, tracker: &str, path: &str, args: &impl Serialize) -> Result<String> {
        // As a value first, which sorts what is in maps. They have another order every time the app runs.
        let key = serde_json::to_value((path, args, self.mature_content()?, self.chosen_settings(tracker)?)).map_err(CoreError::internal)?;
        Ok(key.to_string())
    }
}
