//! The user's choice of what the pages of series show: which tabs and parts, and in which order. It applies to all series of a tracker.

use std::collections::HashSet;

use super::page_layout::PageChanges;
use crate::model::*;
use crate::series::form::part_title;
use crate::settings::tabs::merge_order;
use crate::t;
use crate::{CoreError, Result, Vendetta};

/// What the changes are stored under. No page of a tracker has such an id.
const SERIES_PAGE: &str = "series page";
/// Distinguishes a tab from a part with the same id.
const TAB_PREFIX: &str = "tab ";
const TABS: &str = "tabs";
const ABOVE_TABS: &str = "above";

/// A tab of a series page, or a part of one.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SeriesPart {
    pub id: String,
    pub title: String,
    pub is_visible: bool,
    /// The chapters always stay.
    pub can_hide: bool,
}

/// Parts among which the order can be changed: the tabs, what is above them, or what is in one of them.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SeriesPartGroup {
    pub id: String,
    pub title: String,
    /// In the user's order, including the hidden ones.
    pub parts: Vec<SeriesPart>,
}

/// The id of a section that loads later ends with the series, as in "releases:123".
fn part_id(section: &Section) -> &str {
    section.id.split([':', ' ']).next().unwrap_or(&section.id)
}
fn tab_id(tab: &Choice) -> String {
    format!("{TAB_PREFIX}{}", tab.id)
}
fn is_fixed(section: &Section) -> bool {
    matches!(section.id.as_str(), "header" | "actions")
}
fn has_chapters(id: &str) -> bool {
    id.ends_with("chapters")
}

/// Sorts by the user's order. What the user never saw stays next to its neighbors.
fn sort<T>(items: &mut [T], order: &[String], id: impl Fn(&T) -> String) {
    let order = merge_order(order.to_vec(), &items.iter().map(&id).collect::<Vec<_>>());
    items.sort_by_key(|item| order.iter().position(|other| *other == id(item)));
}

fn part(page: &Page, section: &Section, changes: &PageChanges) -> SeriesPart {
    let id = part_id(section);
    let title = section.title.clone().or_else(|| match id {
        // They have no title on the page.
        "description" => Some(t::page_editor::DESCRIPTION.get().into()),
        "ratings" => Some(t::page_editor::RATINGS.get().into()),
        _ => part_title(id).map(Into::into),
    });
    // The first part of a tab has no title if it would be the same.
    let tab_title = || page.tabs.iter().find(|tab| Some(&tab.id) == section.tab.as_ref()).map(|tab| tab.title.clone());
    let default_title = || section.component.as_ref().or(section.placeholder.as_ref()).map(|component| component.default_title().to_owned());
    SeriesPart { title: title.or_else(default_title).or_else(tab_title).unwrap_or_default(), is_visible: is_visible(changes, id), can_hide: !has_chapters(id), id: id.to_owned() }
}
fn is_visible(changes: &PageChanges, id: &str) -> bool {
    has_chapters(id) || changes.shown.get(id) != Some(&false)
}

fn groups(mut page: Page, changes: &PageChanges) -> Vec<SeriesPartGroup> {
    sort(&mut page.tabs, &changes.order, tab_id);
    sort(&mut page.sections, &changes.order, |section| part_id(section).to_owned());
    let tabs = page.tabs.iter().map(|tab| SeriesPart { id: tab_id(tab), title: tab.title.clone(), is_visible: is_visible(changes, &tab_id(tab)), can_hide: !has_chapters(&tab.id) }).collect();
    let mut groups = vec![SeriesPartGroup { id: TABS.into(), title: t::page_editor::TABS.get().into(), parts: tabs }];
    let parts_in = |tab: Option<&String>| page.sections.iter().filter(|section| !is_fixed(section) && section.tab.as_ref() == tab).map(|section| part(&page, section, changes)).collect();
    let above_title = if page.tabs.is_empty() { t::page_editor::ON_THE_PAGE } else { t::page_editor::ABOVE_TABS };
    groups.push(SeriesPartGroup { id: ABOVE_TABS.into(), title: above_title.get().into(), parts: parts_in(None) });
    groups.extend(page.tabs.iter().filter(|tab| is_visible(changes, &tab_id(tab))).map(|tab| SeriesPartGroup { id: tab_id(tab), title: tab.title.clone(), parts: parts_in(Some(&tab.id)) }));
    // There is nothing to choose about the only part of a tab.
    groups.retain(|group| group.parts.len() > usize::from(group.id != ABOVE_TABS));
    groups
}

fn apply(changes: &PageChanges, page: &mut Page) {
    if *changes == PageChanges::default() {
        return;
    }
    let first_ids: HashSet<_> = page.tabs.iter().filter_map(|tab| page.sections.iter().find(|section| section.tab.as_ref() == Some(&tab.id))).map(|section| section.id.clone()).collect();
    let titles: Vec<_> = page.tabs.clone();
    sort(&mut page.tabs, &changes.order, tab_id);
    page.tabs.retain(|tab| is_visible(changes, &tab_id(tab)));
    page.sections.retain(|section| is_fixed(section) || is_visible(changes, part_id(section)) && section.tab.as_ref().is_none_or(|id| page.tabs.iter().any(|tab| tab.id == *id)));
    page.tabs.retain(|tab| page.sections.iter().any(|section| section.tab.as_ref() == Some(&tab.id)));
    sort(&mut page.sections, &changes.order, |section| part_id(section).to_owned());
    page.sections.sort_by_key(|section| !is_fixed(section));
    // The title of the tab was enough for its first part. Below another one, the part needs its title back.
    let mut tabs_with_first = HashSet::new();
    for section in &mut page.sections {
        let Some(tab) = &section.tab else { continue };
        let is_first = tabs_with_first.insert(tab.clone());
        if !is_first && section.title.is_none() && first_ids.contains(&section.id) && part_title(part_id(section)).is_some() {
            section.title = titles.iter().find(|choice| choice.id == *tab).map(|choice| choice.title.clone());
        }
    }
    if page.tabs.len() < 2 {
        page.tabs.clear();
        page.sections.iter_mut().for_each(|section| section.tab = None);
    }
}

#[uniffi::export]
impl Vendetta {
    /// The tabs and parts of a series page that was opened before.
    pub fn series_page_parts(&self, tracker: String, series: String) -> Result<Vec<SeriesPartGroup>> {
        let changes = self.page_changes(&tracker, SERIES_PAGE)?;
        Ok(self.cached_original_series(&tracker, &series).map(|cached| groups(cached.value.page, &changes)).unwrap_or_default())
    }
    /// Shows only these parts of a group, in this order, on the pages of all series of the tracker.
    pub fn set_series_page_parts(&self, tracker: String, series: String, group: String, shown: Vec<String>) -> Result<()> {
        let mut groups = self.series_page_parts(tracker.clone(), series)?;
        let Some(changed) = groups.iter_mut().find(|other| other.id == group) else { return Ok(()) };
        if shown.is_empty() && group == TABS {
            return Err(CoreError::internal(t::page_editor::AT_LEAST_ONE_SECTION_HAS_TO.get()));
        }
        changed.parts.sort_by_key(|part| shown.iter().position(|id| *id == part.id).unwrap_or(usize::MAX));
        let changed_ids: Vec<_> = changed.parts.iter().map(|part| part.id.clone()).collect();
        let order = groups.into_iter().flat_map(|group| group.parts).map(|part| part.id).collect();
        self.update_page_changes(&tracker, SERIES_PAGE, |changes| {
            // Other series can have parts that this one doesn't have.
            changes.order = merge_order(order, &changes.order);
            changes.shown.extend(changed_ids.into_iter().map(|id| (id.clone(), shown.contains(&id))));
        })
    }
    pub fn reset_series_page(&self, tracker: String) -> Result<()> {
        self.update_page_changes(&tracker, SERIES_PAGE, |changes| *changes = PageChanges::default())
    }
}

impl Vendetta {
    /// Applies the user's changes to the page of a series.
    pub(super) fn with_series_parts(&self, tracker: &str, mut page: SeriesPage) -> Result<SeriesPage> {
        apply(&self.page_changes(tracker, SERIES_PAGE)?, &mut page.page);
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn the_parts_of_series_pages_can_be_moved_and_hidden() {
        let fixture = Fixture::with(
            "export default {
                series: (id) => ({
                    id, title: 'A' + id, description: 'Text', readers: 5, tags: [{ text: 'Sea' }], related: [{ id: '9', title: 'B' }], chapters: ['en'],
                    links: [{ label: 'Read', chips: [{ text: 'Site' }] }], parts: { releases: { load: `releases:${id}` } },
                }),
            }",
        );
        let core = fixture.open();
        let tracker = || "test".to_owned();
        futures_executor::block_on(core.install_tracker(tracker(), None)).unwrap();
        let open = |id: &str| {
            let page = futures_executor::block_on(core.fetch_series(tracker(), id.into())).unwrap().page;
            assert_eq!(core.cached_series(tracker(), id.into()).unwrap().value.page, page);
            page
        };
        let tabs = |page: &Page| page.tabs.iter().map(|tab| tab.id.as_str()).collect::<Vec<_>>().join(" ");
        let sections = |page: &Page| page.sections.iter().filter(|section| section.tab.as_deref() == Some("about")).map(|section| section.id.as_str()).collect::<Vec<_>>().join(" ");
        let original = open("1");
        assert_eq!((tabs(&original).as_str(), sections(&original).as_str()), ("chapters about releases similar", "description tags links"));

        let group = |id: &str| core.series_page_parts(tracker(), "1".into()).unwrap().into_iter().find(|group| group.id == id).unwrap();
        assert_eq!(group("tab about").parts.iter().map(|part| part.id.as_str()).collect::<Vec<_>>(), ["description", "tags", "links"]);
        assert!(!group(TABS).parts[0].can_hide, "the chapters always stay");
        let set = |group: &str, shown: &[&str]| core.set_series_page_parts(tracker(), "1".into(), group.into(), shown.iter().map(|id| (*id).to_owned()).collect());
        set(TABS, &["tab about", "tab chapters", "tab releases"]).unwrap();
        set("tab about", &["links", "description"]).unwrap();
        for series in ["1", "2"] {
            let page = open(series);
            assert_eq!((tabs(&page).as_str(), sections(&page).as_str()), ("about chapters releases", "links description"), "for all series");
            assert_eq!(page.sections[0].id, "header");
        }
        assert_eq!(group(TABS).parts.iter().filter(|part| !part.is_visible).map(|part| part.id.as_str()).collect::<Vec<_>>(), ["tab similar"]);
        set(TABS, &["tab about"]).unwrap();
        assert_eq!(tabs(&open("1")), "about chapters", "the chapters can't be hidden");
        assert!(set(TABS, &[]).is_err());
        core.reset_series_page(tracker()).unwrap();
        assert_eq!(open("1"), original);
    }
}
