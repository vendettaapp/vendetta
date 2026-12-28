//! Lists that someone made, such as a reading list by another user, can be kept as a row on the tracker's first page.

use super::page_layout::SectionSource;
use crate::model::*;
use crate::trackers::manifest::TrackerTab;
use crate::{Result, Vendetta};

/// Whether a list is on the first page of its tracker.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ListPin {
    /// The name of the first page.
    pub page_title: String,
    pub is_pinned: bool,
}

/// Turns the content of a list into a row. The whole list is only a tap away.
pub(super) fn row(content: SectionContent) -> SectionContent {
    match content.component {
        Component::Series(set) => SectionContent { cursor: None, hidden: vec![], component: Component::series(SeriesLayout::Rail, set.items) },
        _ => content,
    }
}

impl Vendetta {
    fn first_tab(&self, tracker: &str) -> Result<Option<TrackerTab>> {
        Ok(self.trackers()?.into_iter().find(|t| t.id == tracker && !t.is_built_in).and_then(|t| t.tabs.into_iter().next()))
    }
    /// The id of the row with the list.
    fn pinned_section(&self, tracker: &str, first: &PageRef, list: &PageRef) -> Result<Option<String>> {
        let is_list = |source: &Option<SectionSource>| matches!(source, Some(SectionSource::List { page, .. }) if (&page.id, &page.params) == (&list.id, &list.params));
        Ok(self.page_changes(tracker, &first.id)?.custom_sections.into_iter().find(|s| is_list(&s.source)).map(|s| s.id))
    }
}

#[uniffi::export]
impl Vendetta {
    /// `None` if the list can't be pinned, such as a tab of the tracker.
    pub fn list_pin(&self, tracker: String, page: PageRef) -> Result<Option<ListPin>> {
        let is_tab = self.trackers()?.iter().any(|t| t.id == tracker && t.tabs.iter().any(|tab| tab.page.id == page.id));
        let Some(first) = self.first_tab(&tracker)?.filter(|_| !is_tab) else { return Ok(None) };
        Ok(Some(ListPin { is_pinned: self.pinned_section(&tracker, &first.page, &page)?.is_some(), page_title: first.title }))
    }
    /// Puts a list that was opened before at the top of the tracker's first page, or takes it away from there.
    pub fn set_list_pinned(&self, tracker: String, page: PageRef, is_pinned: bool) -> Result<()> {
        let Some(first) = self.first_tab(&tracker)? else { return Ok(()) };
        let existing = self.pinned_section(&tracker, &first.page, &page)?;
        match existing {
            Some(section) if !is_pinned => self.remove_section(tracker, first.page, section),
            None if is_pinned => {
                let Some(list) = self.original_page(&tracker, &page) else { return Ok(()) };
                let is_series_list = |s: &&Section| matches!(s.component.as_ref().or(s.placeholder.as_ref()), Some(Component::Series(_)));
                let Some(section) = list.sections.iter().find(is_series_list).map(|s| s.id.clone()) else { return Ok(()) };
                let title = list.title.or(page.title.clone()).unwrap_or_default();
                self.add_section(tracker, first.page, title.clone(), SectionSource::List { page: PageRef { title: Some(title), ..page }, section })
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::tests::Fixture;
    use futures_executor::block_on;
    use serde_json::json;

    #[test]
    fn a_list_can_be_kept_on_the_first_page() {
        let fixture = Fixture::new();
        fixture.publish_with(
            "export default {
                page: (ref) => ref.id === 'list'
                    ? { title: `List ${ref.params.id}`, sections: [{ id: 'about' }, { id: 'items', placeholder: 'grid', endless: true }] }
                    : { sections: [{ id: 'one', title: 'One' }] },
                section: (page, id) => ({ component: { type: 'series', layout: 'grid', items: [{ id: 'x', title: `From ${page.params.id}` }] }, cursor: '2' }),
            }",
            json!({ "tabs": [{ "id": "home", "title": "Home", "icon": "home", "page": { "id": "home" } }] }),
        );
        let (core, tracker) = (fixture.open(), || "test".to_owned());
        block_on(core.install_tracker(tracker(), None)).unwrap();
        let first = core.trackers().unwrap().into_iter().find(|t| t.id == "test").unwrap().tabs.remove(0).page;
        let list = |id: &str| PageRef { id: "list".into(), title: None, params: HashMap::from([("id".to_owned(), id.to_owned())]) };
        for page in [first.clone(), list("7"), list("8")] {
            block_on(core.fetch_page(tracker(), page)).unwrap();
        }
        let is_pinned = |id: &str| core.list_pin(tracker(), list(id)).unwrap().unwrap().is_pinned;
        assert_eq!(core.list_pin(tracker(), first.clone()).unwrap(), None);
        core.set_list_pinned(tracker(), list("7"), true).unwrap();
        core.set_list_pinned(tracker(), list("7"), true).unwrap();
        assert_eq!((is_pinned("7"), is_pinned("8")), (true, false));

        let page = core.cached_page(tracker(), first.clone()).unwrap().value;
        assert_eq!(page.sections.iter().map(|s| s.title.as_deref().unwrap()).collect::<Vec<_>>(), ["List 7", "One"]);
        assert!(!page.sections[0].endless && matches!(&page.sections[0].see_all, Some(Action::OpenPage { page }) if page.params["id"] == "7"));
        let content = block_on(core.fetch_section(tracker(), first.clone(), page.sections[0].id.clone(), HashMap::new(), None)).unwrap();
        assert!(content.cursor.is_none() && matches!(&content.component, Component::Series(set) if set.layout == SeriesLayout::Rail && set.items[0].title == "From 7"));
        assert_eq!(core.cached_section(tracker(), first, page.sections[0].id.clone(), HashMap::new()).unwrap().value, content);

        core.set_list_pinned(tracker(), list("7"), false).unwrap();
        assert!(!is_pinned("7"));
    }
}
