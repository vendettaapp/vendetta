//! The user's changes to a tracker's pages: the order, visibility and style of the sections, and custom sections. A custom section is a
//! search, a section of another page, or the result of its code.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::section_code::SectionCode;
use crate::all_sources::{BUILT_IN, WELCOME_SECTION};
use crate::model::*;
use crate::settings::options::choices;
use crate::settings::tabs::merge_order;
use crate::t;
use crate::{CoreError, Result, Vendetta};

pub(super) const CUSTOM_PREFIX: &str = "own ";
/// More sections would make the page slow.
const MAX_CUSTOM_SECTIONS: usize = 30;

pub(crate) fn key(tracker: &str) -> String {
    format!("pages:{tracker}")
}

choices! {
    /// How the results of a search are shown on a page.
    SearchLayout { #[default] Covers = t::search_layout::COVERS, Ranked = t::search_layout::RANKED, List = t::search_layout::LIST, Grid = t::search_layout::GRID }
}

impl SearchLayout {
    /// Whether more pages are loaded at the end. Lists that scroll sideways show only the first page.
    pub(super) fn is_paginated(self) -> bool {
        matches!(self, Self::List | Self::Grid)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SectionSource {
    Search { query: String, filters: HashMap<String, FilterValue>, layout: SearchLayout },
    Library { #[serde(rename = "show")] kind: LibraryRailKind },
    /// A section of another page of the same tracker.
    #[serde(rename = "borrowed")]
    OtherPage { page: PageRef, section: String },
    /// A page that is a list of series, shown as a row that opens it.
    List { page: PageRef, section: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct CustomSection {
    pub(super) id: String,
    pub(super) title: String,
    /// `None` for a section that consists only of code.
    #[serde(default)]
    pub(super) source: Option<SectionSource>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PageChanges {
    /// The ids of the sections in the user's order.
    pub(super) order: Vec<String>,
    /// Whether a section shows, for those that the user changed.
    pub(super) shown: HashMap<String, bool>,
    pub(super) styles: HashMap<String, String>,
    #[serde(rename = "own")]
    pub(super) custom_sections: Vec<CustomSection>,
    /// The code of custom sections, and of the tracker's sections that the user changed.
    pub(super) code: HashMap<String, SectionCode>,
}

/// A section on the screen where a page is edited.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct EditableSection {
    pub id: String,
    pub title: String,
    pub is_visible: bool,
    /// The style that the user chose.
    pub style: Option<String>,
    /// The section always would show series of the library, and none fit now.
    pub is_empty: bool,
    /// It stays last.
    pub is_endless: bool,
    /// The user added the section and can delete it.
    pub is_custom: bool,
    /// The user wrote or changed the code of the section.
    pub has_custom_code: bool,
    /// Whether changed code can be reset.
    pub can_reset: bool,
}

/// A section that can be added to a page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SectionSuggestion {
    pub title: String,
    /// The page or list that the section comes from.
    pub origin: String,
    pub source: SectionSource,
}

impl PageChanges {
    fn arrange(&self, sections: &mut Vec<Section>) {
        let default_order: Vec<_> = sections.iter().map(|s| s.id.clone()).collect();
        let order = merge_order(self.order.clone(), &default_order);
        // Sections below an endless one could never be reached.
        sections.sort_by_key(|s| (s.endless, order.iter().position(|id| *id == s.id)));
        for section in sections.iter_mut() {
            if let Some(style) = self.styles.get(&section.id) {
                section.style = Some(style.clone());
            }
        }
    }
    fn shows(&self, section: &Section) -> bool {
        self.shown.get(&section.id).copied().unwrap_or(!section.optional)
    }
}

#[uniffi::export]
impl Vendetta {
    /// All sections of a page that was opened before, in their order, including the hidden ones.
    pub fn editable_sections(&self, tracker: String, page: PageRef) -> Result<Vec<EditableSection>> {
        let changes = self.page_changes(&tracker, &page.id)?;
        let (page_title, mut sections) = self.original_page(&tracker, &page).map(|p| (p.title, p.sections)).unwrap_or_default();
        self.add_custom_sections(&tracker, &changes, &mut sections);
        changes.arrange(&mut sections);
        Ok(sections
            .into_iter()
            .map(|s| EditableSection {
                is_visible: changes.shows(&s),
                is_empty: match &s.component {
                    Some(Component::Series(list)) => list.library.is_some_and(|kind| self.library_rail(tracker.clone(), kind).is_ok_and(|r| r.is_empty())),
                    _ => false,
                },
                is_endless: s.endless,
                is_custom: s.id.starts_with(CUSTOM_PREFIX),
                has_custom_code: changes.code.contains_key(&s.id),
                can_reset: changes.custom_sections.iter().all(|o| o.id != s.id || o.source.is_some()),
                style: changes.styles.get(&s.id).cloned(),
                title: s.title.unwrap_or_else(|| {
                    let heading = s.selectors.iter().find(|s| s.style == SelectorStyle::Heading);
                    heading.map(|h| h.options.iter().map(|o| o.title.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_else(|| match &s.component {
                        Some(Component::Buttons(b)) if !b.buttons.is_empty() => b.buttons.iter().map(|b| b.title.as_str()).collect::<Vec<_>>().join(", "),
                        Some(component) => component.default_title().to_owned(),
                        // The section shows the subject of the page.
                        None => page_title.clone().or_else(|| page.title.clone()).unwrap_or_else(|| t::page_editor::SERIES.get().to_owned()),
                    })
                }),
                id: s.id,
            })
            .collect())
    }
    /// Whether the page has an edit button. Pages with only one list and what belongs to it, like a forum, have none, but can be edited from
    /// the settings. The welcome page has none either, because its sections go away with the first source.
    pub fn can_edit_page(&self, tracker: String, page: PageRef) -> bool {
        let is_built_in = tracker == BUILT_IN;
        self.editable_sections(tracker, page).is_ok_and(|sections| sections.len() > 2 && !(is_built_in && sections.iter().any(|s| s.id == WELCOME_SECTION)))
    }
    /// Shows only these sections, in this order.
    pub fn set_visible_sections(&self, tracker: String, page: PageRef, shown: Vec<String>) -> Result<()> {
        if shown.is_empty() {
            return Err(CoreError::internal(t::page_editor::AT_LEAST_ONE_SECTION_HAS_TO.get()));
        }
        let section_ids: Vec<_> = self.editable_sections(tracker.clone(), page.clone())?.into_iter().map(|s| s.id).collect();
        self.update_page_changes(&tracker, &page.id, |changes| {
            changes.shown = section_ids.iter().map(|id| (id.clone(), shown.contains(id))).collect();
            changes.order = merge_order(shown, &section_ids);
        })
    }
    /// `None` restores the style of the tracker.
    pub fn set_section_style(&self, tracker: String, page: PageRef, section: String, style: Option<String>) -> Result<()> {
        self.update_page_changes(&tracker, &page.id, |changes| {
            match style {
                Some(style) => changes.styles.insert(section, style),
                None => changes.styles.remove(&section),
            };
        })
    }
    /// Adds a section at the top, where it is noticed.
    pub fn add_section(&self, tracker: String, page: PageRef, title: String, source: SectionSource) -> Result<()> {
        self.insert_custom_section(&tracker, &page, title, Some(source), None).map(drop)
    }
    pub fn remove_section(&self, tracker: String, page: PageRef, section: String) -> Result<()> {
        self.update_page_changes(&tracker, &page.id, |changes| {
            changes.custom_sections.retain(|s| s.id != section);
            changes.order.retain(|id| *id != section);
            changes.shown.remove(&section);
            changes.styles.remove(&section);
            changes.code.remove(&section);
        })
    }
    /// Removes all changes and custom sections.
    pub fn reset_page(&self, tracker: String, page: PageRef) -> Result<()> {
        self.update_page_changes(&tracker, &page.id, |changes| *changes = PageChanges::default())
    }
    /// Sections that aren't on the page yet and that can be added with one tap.
    pub fn suggested_sections(&self, tracker: String, page: PageRef) -> Result<Vec<SectionSuggestion>> {
        let existing_sources: Vec<_> = self.page_changes(&tracker, &page.id)?.custom_sections.into_iter().filter_map(|o| o.source).collect();
        let sections = self.original_page(&tracker, &page).map(|p| p.sections).unwrap_or_default();
        let tracker_info = self.trackers()?.into_iter().find(|t| t.id == tracker);
        let mut suggestions = vec![];
        if tracker_info.as_ref().is_some_and(|t| t.tracking.is_some()) {
            for (title, kind) in [
                (t::page_editor::NEW_CHAPTERS_FROM_YOUR_LIBRARY.get(), LibraryRailKind::NewChapters),
                (t::page_editor::READING_HISTORY.get(), LibraryRailKind::History),
                (t::everything::PICK_UP_AGAIN.get(), LibraryRailKind::Inactive),
            ] {
                if !sections.iter().any(|s| matches!(&s.component, Some(Component::Series(s)) if s.library == Some(kind))) {
                    suggestions.push(SectionSuggestion { title: title.into(), origin: t::page_editor::YOUR_LIBRARY.get().into(), source: SectionSource::Library { kind } });
                }
            }
        }
        for saved in self.search_history(tracker.clone())?.saved {
            let source = SectionSource::Search { query: saved.query, filters: saved.filters, layout: SearchLayout::Covers };
            suggestions.push(SectionSuggestion { title: saved.name, origin: t::page_editor::SAVED_SEARCHES.get().into(), source });
        }
        for tab in tracker_info.map(|t| t.tabs).unwrap_or_default().into_iter().filter(|t| t.page.id != page.id) {
            let tab_sections = self.original_page(&tracker, &tab.page).map(|p| p.sections).unwrap_or_default();
            suggestions.extend(tab_sections.into_iter().filter(|s| s.title.is_some() && s.tab.is_none()).map(|s| SectionSuggestion {
                title: s.title.unwrap_or_default(),
                origin: tab.title.clone(),
                source: SectionSource::OtherPage { page: tab.page.clone(), section: s.id },
            }));
        }
        suggestions.retain(|o| !existing_sources.contains(&o.source));
        Ok(suggestions)
    }

}

impl Vendetta {
    /// The page as the tracker last returned it, with links as `tracker` needs them.
    pub(super) fn original_page(&self, tracker: &str, page: &PageRef) -> Option<Page> {
        self.cached_tracker_page(tracker.to_owned(), page.clone()).map(|p| p.value)
    }
    /// Whether a setting of this kind contains any code.
    pub(crate) fn has_code(text: &str) -> bool {
        serde_json::from_str::<HashMap<String, PageChanges>>(text).is_ok_and(|pages| pages.values().any(|changes| !changes.code.is_empty()))
    }
    fn all_page_changes(&self, tracker: &str) -> Result<HashMap<String, PageChanges>> {
        Ok(self.store.setting(&key(tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    pub(super) fn page_changes(&self, tracker: &str, page: &str) -> Result<PageChanges> {
        Ok(self.all_page_changes(tracker)?.remove(page).unwrap_or_default())
    }
    pub(super) fn update_page_changes(&self, tracker: &str, page: &str, change: impl FnOnce(&mut PageChanges)) -> Result<()> {
        let mut pages = self.all_page_changes(tracker)?;
        change(pages.entry(page.to_owned()).or_default());
        pages.retain(|_, changes| *changes != PageChanges::default());
        let text = serde_json::to_string(&pages).map_err(CoreError::internal)?;
        self.store.set_setting(&key(tracker), Some(text.as_str()).filter(|_| !pages.is_empty()))
    }

    pub(super) fn insert_custom_section(&self, tracker: &str, page: &PageRef, title: String, source: Option<SectionSource>, code: Option<SectionCode>) -> Result<String> {
        let title = title.trim().to_owned();
        let sections = self.editable_sections(tracker.to_owned(), page.clone())?;
        if sections.iter().filter(|s| s.is_custom).count() >= MAX_CUSTOM_SECTIONS {
            return Err(CoreError::internal(t::page_editor::THIS_PAGE_HAS_ENOUGH_SECTIONS_OF.get()));
        }
        let mut id = String::new();
        self.update_page_changes(tracker, &page.id, |changes| {
            let next_number = changes.custom_sections.iter().filter_map(|o| o.id.strip_prefix(CUSTOM_PREFIX)?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
            id = format!("{CUSTOM_PREFIX}{next_number}");
            changes.order = std::iter::once(&id).chain(sections.iter().map(|s| &s.id).filter(|i| **i != id)).cloned().collect();
            // A removed section with the same id may have been hidden.
            changes.shown.insert(id.clone(), true);
            changes.code.extend(code.map(|code| (id.clone(), code)));
            changes.custom_sections.push(CustomSection { id: id.clone(), title: if title.is_empty() { t::page_editor::MY_SECTION.get().into() } else { title }, source });
        })?;
        Ok(id)
    }

    /// Applies the user's changes to a page.
    pub(crate) fn with_page_changes(&self, tracker: &str, page: &PageRef, mut value: Page) -> Result<Page> {
        let changes = self.page_changes(tracker, &page.id)?;
        self.add_custom_sections(tracker, &changes, &mut value.sections);
        value.sections.retain(|s| changes.shows(s));
        changes.arrange(&mut value.sections);
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::empty_section;
    use crate::tests::Fixture;

    fn home() -> PageRef {
        PageRef { id: "home".into(), title: None, params: HashMap::new() }
    }
    fn section_ids(page: &Page) -> Vec<&str> {
        page.sections.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn sections_can_be_moved_hidden_and_styled() {
        let section = |id: &str| empty_section(id);
        let mut sections = vec![section("a"), Section { endless: true, ..section("all") }, section("b"), Section { optional: true, ..section("c") }];
        let mut changes = PageChanges::default();
        changes.arrange(&mut sections);
        assert_eq!(sections.iter().map(|s| (s.id.as_str(), changes.shows(s))).collect::<Vec<_>>(), [("a", true), ("b", true), ("c", false), ("all", true)]);
        changes.order = ["all", "b"].map(str::to_owned).into();
        changes.shown = HashMap::from([("a".to_owned(), false), ("c".to_owned(), true)]);
        changes.styles.insert("b".into(), "square".into());
        changes.arrange(&mut sections);
        // An endless section stays last, whatever its position in the order is.
        assert_eq!(sections.last().unwrap().id, "all");
        assert_eq!(sections.iter().find(|s| s.id == "b").unwrap().style.as_deref(), Some("square"));
        assert_eq!(sections.iter().filter(|s| changes.shows(s)).count(), 3);
    }

    #[test]
    fn the_welcome_page_has_no_edit_button() {
        let fixture = Fixture::with("export default {}");
        let core = fixture.open();
        let page = futures_executor::block_on(core.fetch_page(BUILT_IN.into(), home())).unwrap();
        assert!(page.sections.len() > 2 && page.sections.iter().any(|s| s.id == WELCOME_SECTION));
        assert!(!core.can_edit_page(BUILT_IN.into(), home()));
    }

    #[test]
    fn users_can_change_a_page() {
        let fixture = Fixture::with(
            "export default {
                page: () => ({ sections: [{ id: 'one', title: 'One', component: { type: 'expandableText', text: '1' } }, { id: 'two', title: 'Two' }] }),
                section: (page, id, selected, cursor) => ({ component: { type: 'expandableText', text: id } }),
                search: { query: (text) => ({ items: [{ id: 'x', title: text }], cursor: '2' }) },
            }",
        );
        let core = fixture.open();
        let tracker = || "test".to_owned();
        futures_executor::block_on(async {
            core.install_tracker(tracker(), None).await.unwrap();
            let page = || core.fetch_page(tracker(), home());
            assert_eq!(section_ids(&page().await.unwrap()), ["one", "two"]);
            core.add_section(tracker(), home(), "Mine".into(), SectionSource::Search { query: "solo".into(), filters: HashMap::new(), layout: SearchLayout::Grid }).unwrap();
            core.set_visible_sections(tracker(), home(), vec!["own 1".into(), "two".into()]).unwrap();
            assert_eq!(section_ids(&page().await.unwrap()), ["two", "own 1"]);
            assert_eq!(section_ids(&core.cached_page(tracker(), home()).unwrap().value), ["two", "own 1"]);
            assert_eq!(core.editable_sections(tracker(), home()).unwrap().iter().filter(|s| !s.is_visible).count(), 1);
            let content = core.fetch_section(tracker(), home(), "own 1".into(), HashMap::new(), None).await.unwrap();
            assert!(matches!(&content.component, Component::Series(SeriesSet { items, .. }) if items[0].title == "solo") && content.cursor.is_some());
            assert_eq!(core.cached_section(tracker(), home(), "own 1".into(), HashMap::new()).unwrap().value, content);
            assert!(core.set_visible_sections(tracker(), home(), vec![]).is_err());
            // Hidden sections count too, because the user couldn't show them again without the button.
            assert!(core.can_edit_page(tracker(), home()));
            core.remove_section(tracker(), home(), "own 1".into()).unwrap();
            assert_eq!(section_ids(&page().await.unwrap()), ["two"]);
            // Editing says why one of the library doesn't show.
            core.add_section(tracker(), home(), "Again".into(), SectionSource::Library { kind: LibraryRailKind::Inactive }).unwrap();
            assert_eq!(core.editable_sections(tracker(), home()).unwrap().iter().filter(|p| p.is_empty).map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Again"]);
            core.reset_page(tracker(), home()).unwrap();
            assert_eq!(section_ids(&page().await.unwrap()), ["one", "two"]);
        });
    }
}
