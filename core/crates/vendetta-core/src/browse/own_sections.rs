//! What stands in the reader's own sections: a search, a part of another page, or what their code puts together.

use std::collections::HashMap;
use std::pin::Pin;

use super::arranging::*;
use super::section_code::gone;
use crate::all_sources::empty;
use crate::model::*;
use crate::{CachedSection, Result, Vendetta};

/// Named, because the compiler can't find out the type of something that may contain itself.
pub(super) type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Names what code answered, for what is remembered.
const CODED: &str = "code";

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
    /// With what the reader's code makes of those that were there.
    pub(super) fn add_own(&self, tracker: &str, changes: &Arrangement, sections: &mut Vec<Section>) {
        for own in &changes.own {
            let base = Section { title: Some(own.title.clone()), ..empty(&own.id) };
            sections.push(match &own.source {
                None => base,
                Some(SectionSource::Library { show }) => Section { component: Some(Component::library(*show)), ..base },
                Some(SectionSource::Search { query, filters, layout }) => Section {
                    placeholder: Some(Component::series(layout.into(), vec![])),
                    endless: *layout == SearchLayout::Grid,
                    see_all: Some(Action::OpenSearch { query: query.clone(), filters: filters.clone() }),
                    ..base
                },
                Some(SectionSource::Borrowed { page, section }) => {
                    let found = self.plain_page(tracker, page).and_then(|p| p.sections.into_iter().find(|s| s.id == *section));
                    found.map_or(base.clone(), |s| Section { id: base.id, title: base.title, tab: None, optional: false, ..s })
                }
            });
        }
        for section in sections {
            if let Some(code) = changes.code.get(&section.id) {
                *section = code.over(section);
            }
        }
    }
    /// The content of a section that the reader made or changed. Nothing when it is the tracker's.
    pub(crate) async fn own_section(
        &self,
        tracker: &str,
        page: &PageRef,
        section: &str,
        selected: &HashMap<String, String>,
        cursor: &Option<String>,
    ) -> Result<Option<SectionContent>> {
        let changes = self.arrangement(tracker, &page.id)?;
        if let Some(code) = changes.code.get(section) {
            let content = code.content(self, tracker, page, selected, cursor).await?;
            if cursor.is_none() {
                self.remember_answer(tracker, CODED, (page, &code.text, &code.section.id, sorted(selected)), &content)?;
            }
            return Ok(Some(self.shown(tracker, content)?));
        }
        if !section.starts_with(OWN) {
            return Ok(None);
        }
        let own = changes.own.into_iter().find(|o| o.id == section).ok_or_else(gone)?;
        let content = match own.source.clone().ok_or_else(gone)? {
            SectionSource::Library { show } => SectionContent { component: Component::library(show), cursor: None },
            // The tracker's, whatever the reader made of it on its own page.
            SectionSource::Borrowed { page, section } => return self.tracker_section(tracker.to_owned(), page, section, selected.clone(), cursor.clone()).await.map(Some),
            SectionSource::Search { query, filters, layout } => {
                let SearchResults { items, cursor, .. } = self.search(tracker.to_owned(), query, filters, cursor.clone()).await?;
                SectionContent { component: Component::series((&layout).into(), items), cursor: cursor.filter(|_| layout.goes_on()) }
            }
        };
        if cursor.is_none() {
            self.remember_answer(tracker, OWN, (&own.source,), &content)?;
        }
        Ok(Some(content))
    }
    pub(crate) fn cached_own_section(&self, tracker: &str, page: &PageRef, section: &str, selected: &HashMap<String, String>) -> Option<Option<CachedSection>> {
        let changes = self.arrangement(tracker, &page.id).ok()?;
        let known = |found: Option<(SectionContent, i64)>| found.and_then(|(value, age_seconds)| Some(CachedSection { value: self.shown(tracker, value).ok()?, age_seconds }));
        if let Some(code) = changes.code.get(section) {
            return Some(known(self.cached(tracker, CODED, (page, &code.text, &code.section.id, sorted(selected)))));
        }
        if !section.starts_with(OWN) {
            return None;
        }
        let own = changes.own.into_iter().find(|o| o.id == section);
        Some(own.and_then(|own| match own.source? {
            SectionSource::Borrowed { page, section } => self.cached_tracker_section(tracker.to_owned(), page, section, selected.clone()),
            source => known(self.cached(tracker, OWN, (Some(&source),))),
        }))
    }
}
