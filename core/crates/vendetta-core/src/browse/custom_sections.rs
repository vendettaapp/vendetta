//! The content of custom sections: a search, a section of another page, or what their code returns.

use std::collections::HashMap;
use std::pin::Pin;

use super::page_layout::*;
use super::hidden_series::ListContext;
use super::is_fresh;
use super::pinned_lists::row;
use super::section_code::section_not_found;
use crate::all_sources::empty_section;
use crate::model::*;
use crate::{CachedSection, Result, Vendetta};

/// The compiler can't infer the type of a future that may contain itself, so it is named.
pub(super) type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The cache key of what code returned.
const CODE_KEY: &str = "code";

impl From<&SearchLayout> for SeriesLayout {
    fn from(layout: &SearchLayout) -> Self {
        match layout {
            SearchLayout::Covers => Self::Rail,
            SearchLayout::Ranked => Self::Columns,
            SearchLayout::List => Self::Compact,
            SearchLayout::Grid => Self::Grid,
        }
    }
}

fn sorted(selected: &HashMap<String, String>) -> std::collections::BTreeMap<&String, &String> {
    selected.iter().collect()
}

impl Vendetta {
    /// Adds the custom sections of a page, and applies the user's code to all sections.
    pub(super) fn add_custom_sections(&self, tracker: &str, changes: &PageChanges, sections: &mut Vec<Section>) {
        for custom in &changes.custom_sections {
            let base = Section { title: Some(custom.title.clone()), ..empty_section(&custom.id) };
            sections.push(match &custom.source {
                None => base,
                Some(SectionSource::Library { kind }) => Section { component: Some(Component::library(*kind)), ..base },
                Some(SectionSource::Search { query, filters, layout }) => Section {
                    placeholder: Some(Component::series(layout.into(), vec![])),
                    endless: *layout == SearchLayout::Grid,
                    see_all: Some(Action::OpenSearch { query: query.clone(), filters: filters.clone() }),
                    ..base
                },
                Some(SectionSource::List { page, .. }) => Section {
                    placeholder: Some(Component::series(SeriesLayout::Rail, vec![])),
                    see_all: Some(Action::OpenPage { page: page.clone() }),
                    ..base
                },
                Some(SectionSource::OtherPage { page, section }) => {
                    let original = self.original_page(tracker, page).and_then(|p| p.sections.into_iter().find(|s| s.id == *section));
                    original.map_or(base.clone(), |s| Section { id: base.id, title: base.title, tab: None, optional: false, ..s })
                }
            });
        }
        for section in sections {
            if let Some(code) = changes.code.get(&section.id) {
                *section = code.apply_to(section);
            }
        }
    }
    /// The content of a custom section or of one with changed code. `None` for the tracker's own sections.
    pub(crate) async fn fetch_custom_section(
        &self,
        tracker: &str,
        page: &PageRef,
        section: &str,
        selected: &HashMap<String, String>,
        cursor: &Option<String>,
    ) -> Result<Option<SectionContent>> {
        let changes = self.page_changes(tracker, &page.id)?;
        if let Some(code) = changes.code.get(section) {
            let content = code.run(self, tracker, page, selected, cursor).await?;
            if cursor.is_none() {
                self.cache_response(tracker, CODE_KEY, (page, &code.text, &code.section.id, sorted(selected)), &content)?;
            }
            return Ok(Some(self.prepare_for_display(tracker, ListContext::on(page), content)?));
        }
        if !section.starts_with(CUSTOM_PREFIX) {
            return Ok(None);
        }
        let custom = changes.custom_sections.into_iter().find(|o| o.id == section).ok_or_else(section_not_found)?;
        let content = match custom.source.clone().ok_or_else(section_not_found)? {
            SectionSource::Library { kind } => SectionContent::new(Component::library(kind), None),
            // The section as the tracker made it, without the changes that the user made to it on its own page.
            SectionSource::OtherPage { page, section } => return self.fetch_tracker_section(tracker.to_owned(), page, section, selected.clone(), cursor.clone()).await.map(Some),
            SectionSource::List { page, section } => return self.fetch_tracker_section(tracker.to_owned(), page, section, HashMap::new(), None).await.map(|content| Some(row(content))),
            SectionSource::Search { query, filters, layout } => {
                let SearchResults { items, cursor, hidden, .. } = self.load_search_results(tracker.to_owned(), query, filters, cursor.clone()).await?;
                SectionContent { component: Component::series((&layout).into(), items), cursor: cursor.filter(|_| layout.is_paginated()), hidden }
            }
        };
        if cursor.is_none() {
            self.cache_response(tracker, CUSTOM_PREFIX, (&custom.source,), &content)?;
        }
        Ok(Some(content))
    }
    pub(crate) fn cached_custom_section(&self, tracker: &str, page: &PageRef, section: &str, selected: &HashMap<String, String>) -> Option<Option<CachedSection>> {
        let changes = self.page_changes(tracker, &page.id).ok()?;
        let cached_section = |cached: Option<(SectionContent, i64)>| cached.and_then(|(value, age)| Some(CachedSection { value: self.prepare_for_display(tracker, ListContext::on(page), value).ok()?, age_seconds: age, is_fresh: is_fresh(age) }));
        if let Some(code) = changes.code.get(section) {
            return Some(cached_section(self.cached(tracker, CODE_KEY, (page, &code.text, &code.section.id, sorted(selected)))));
        }
        if !section.starts_with(CUSTOM_PREFIX) {
            return None;
        }
        let custom = changes.custom_sections.into_iter().find(|o| o.id == section);
        Some(custom.and_then(|custom| match custom.source? {
            SectionSource::OtherPage { page, section } => self.cached_tracker_section(tracker.to_owned(), page, section, selected.clone()),
            SectionSource::List { page, section } => {
                let cached = self.cached_tracker_section(tracker.to_owned(), page, section, HashMap::new())?;
                Some(CachedSection { value: row(cached.value), ..cached })
            }
            source => cached_section(self.cached(tracker, CUSTOM_PREFIX, (Some(&source),))),
        }))
    }
}
