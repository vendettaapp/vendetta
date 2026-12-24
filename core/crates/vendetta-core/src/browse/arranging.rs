//! What the reader changed about a tracker's pages: the order of the sections, which of them show, how they look, and
//! sections of their own. Those can be searches, parts of other pages, or whatever their code puts together.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::section_code::Code;
use crate::model::*;
use crate::settings::options::choices;
use crate::settings::tabs::merged;
use crate::t;
use crate::{CoreError, Result, Vendetta};

pub(super) const OWN: &str = "own ";
/// More would only make the page slow.
const MOST_OWN: usize = 30;

pub(crate) fn key(tracker: &str) -> String {
    format!("pages:{tracker}")
}

choices! {
    /// How the results of a search show on a page.
    SearchLayout { #[default] Covers = t::search_layout::COVERS, Ranked = t::search_layout::RANKED, List = t::search_layout::LIST, Grid = t::search_layout::GRID }
}

impl SearchLayout {
    /// What goes sideways ends there.
    pub(super) fn goes_on(self) -> bool {
        matches!(self, Self::List | Self::Grid)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SectionSource {
    Search { query: String, filters: HashMap<String, FilterValue>, layout: SearchLayout },
    Library { show: LibraryRailKind },
    /// A section of another page of the same tracker.
    Borrowed { page: PageRef, section: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct OwnSection {
    pub(super) id: String,
    pub(super) title: String,
    /// Without one, its code is all there is.
    #[serde(default)]
    pub(super) source: Option<SectionSource>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Arrangement {
    /// Those that were moved, in order.
    pub(super) order: Vec<String>,
    /// Where that isn't as usual.
    pub(super) shown: HashMap<String, bool>,
    pub(super) styles: HashMap<String, String>,
    pub(super) own: Vec<OwnSection>,
    /// Of the reader's own sections, and of others that they changed.
    pub(super) code: HashMap<String, Code>,
}

/// A section, for the screen where a page is changed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PagePart {
    pub id: String,
    pub title: String,
    pub is_shown: bool,
    /// The reader's choice for it.
    pub style: Option<String>,
    /// It stays last.
    pub is_endless: bool,
    /// The reader made it, and can delete it.
    pub is_own: bool,
    /// The reader wrote or changed its code.
    pub has_own_code: bool,
    /// There is something to go back to from that.
    pub has_original: bool,
}

/// Something to put on a page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SectionOffer {
    pub title: String,
    /// Where it comes from.
    pub place: String,
    pub source: SectionSource,
}

impl Arrangement {
    fn arrange(&self, sections: &mut Vec<Section>) {
        let usual: Vec<_> = sections.iter().map(|s| s.id.clone()).collect();
        let order = merged(self.order.clone(), &usual);
        // Whatever is under something endless is never reached.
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
    /// All sections of a page that was opened before, in order, with those that don't show too.
    pub fn page_parts(&self, tracker: String, page: PageRef) -> Result<Vec<PagePart>> {
        let changes = self.arrangement(&tracker, &page.id)?;
        let (name, mut sections) = self.plain_page(&tracker, &page).map(|p| (p.title, p.sections)).unwrap_or_default();
        self.add_own(&tracker, &changes, &mut sections);
        changes.arrange(&mut sections);
        Ok(sections
            .into_iter()
            .map(|s| PagePart {
                is_shown: changes.shows(&s),
                is_endless: s.endless,
                is_own: s.id.starts_with(OWN),
                has_own_code: changes.code.contains_key(&s.id),
                has_original: changes.own.iter().all(|o| o.id != s.id || o.source.is_some()),
                style: changes.styles.get(&s.id).cloned(),
                title: s.title.unwrap_or_else(|| {
                    let heading = s.selectors.iter().find(|s| s.style == SelectorStyle::Heading);
                    heading.map(|h| h.options.iter().map(|o| o.title.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_else(|| match &s.component {
                        Some(Component::Buttons(b)) if !b.buttons.is_empty() => b.buttons.iter().map(|b| b.title.as_str()).collect::<Vec<_>>().join(", "),
                        Some(component) => component.name().to_owned(),
                        // What the page is about.
                        None => name.clone().or_else(|| page.title.clone()).unwrap_or_else(|| t::page_editor::SERIES.get().to_owned()),
                    })
                }),
                id: s.id,
            })
            .collect())
    }
    /// Whether the page itself has a button for that. One list and what belongs to it, like a forum, is not much to arrange; the
    /// settings can still do it.
    pub fn is_page_arrangeable(&self, tracker: String, page: PageRef) -> bool {
        self.page_parts(tracker, page).is_ok_and(|parts| parts.len() > 2)
    }
    /// The ones to show, in order.
    pub fn set_page_parts(&self, tracker: String, page: PageRef, shown: Vec<String>) -> Result<()> {
        if shown.is_empty() {
            return Err(CoreError::internal(t::page_editor::AT_LEAST_ONE_SECTION_HAS_TO.get()));
        }
        let here: Vec<_> = self.page_parts(tracker.clone(), page.clone())?.into_iter().map(|p| p.id).collect();
        self.rearrange(&tracker, &page.id, |a| {
            a.shown = here.iter().map(|id| (id.clone(), shown.contains(id))).collect();
            a.order = merged(shown, &here);
        })
    }
    /// Nothing goes back to the page's.
    pub fn set_part_style(&self, tracker: String, page: PageRef, section: String, style: Option<String>) -> Result<()> {
        self.rearrange(&tracker, &page.id, |a| {
            match style {
                Some(style) => a.styles.insert(section, style),
                None => a.styles.remove(&section),
            };
        })
    }
    /// At the top, where it is seen at once.
    pub fn add_section(&self, tracker: String, page: PageRef, title: String, source: SectionSource) -> Result<()> {
        self.add(&tracker, &page, title, Some(source), None).map(drop)
    }
    pub fn remove_section(&self, tracker: String, page: PageRef, section: String) -> Result<()> {
        self.rearrange(&tracker, &page.id, |a| {
            a.own.retain(|o| o.id != section);
            a.order.retain(|id| *id != section);
            a.shown.remove(&section);
            a.styles.remove(&section);
            a.code.remove(&section);
        })
    }
    /// As the tracker made it. What the reader added is gone, too.
    pub fn reset_page(&self, tracker: String, page: PageRef) -> Result<()> {
        self.rearrange(&tracker, &page.id, |a| *a = Arrangement::default())
    }
    /// What isn't on the page yet and needs no more than a tap.
    pub fn sections_to_add(&self, tracker: String, page: PageRef) -> Result<Vec<SectionOffer>> {
        let has: Vec<_> = self.arrangement(&tracker, &page.id)?.own.into_iter().filter_map(|o| o.source).collect();
        let here = self.plain_page(&tracker, &page).map(|p| p.sections).unwrap_or_default();
        let known = self.trackers()?.into_iter().find(|t| t.id == tracker);
        let mut offers = vec![];
        if known.as_ref().is_some_and(|t| t.tracking.is_some()) {
            for (title, show) in [(t::page_editor::NEW_CHAPTERS_FROM_YOUR_LIBRARY.get(), LibraryRailKind::NewChapters), (t::page_editor::READING_HISTORY.get(), LibraryRailKind::History)] {
                if !here.iter().any(|s| matches!(&s.component, Some(Component::Series(s)) if s.library == Some(show))) {
                    offers.push(SectionOffer { title: title.into(), place: t::page_editor::YOUR_LIBRARY.get().into(), source: SectionSource::Library { show } });
                }
            }
        }
        for saved in self.searches(tracker.clone())?.saved {
            let source = SectionSource::Search { query: saved.query, filters: saved.filters, layout: SearchLayout::Covers };
            offers.push(SectionOffer { title: saved.name, place: t::page_editor::SAVED_SEARCHES.get().into(), source });
        }
        for tab in known.map(|t| t.tabs).unwrap_or_default().into_iter().filter(|t| t.page.id != page.id) {
            let sections = self.plain_page(&tracker, &tab.page).map(|p| p.sections).unwrap_or_default();
            offers.extend(sections.into_iter().filter(|s| s.title.is_some() && s.tab.is_none()).map(|s| SectionOffer {
                title: s.title.unwrap_or_default(),
                place: tab.title.clone(),
                source: SectionSource::Borrowed { page: tab.page.clone(), section: s.id },
            }));
        }
        offers.retain(|o| !has.contains(&o.source));
        Ok(offers)
    }

}

impl Vendetta {
    /// The page as the tracker last answered it, with where its links go as `tracker` needs it.
    pub(super) fn plain_page(&self, tracker: &str, page: &PageRef) -> Option<Page> {
        self.known_page(tracker.to_owned(), page.clone()).map(|p| p.value)
    }
    /// Whether something here was written by someone.
    pub(crate) fn has_code(text: &str) -> bool {
        serde_json::from_str::<HashMap<String, Arrangement>>(text).is_ok_and(|all| all.values().any(|a| !a.code.is_empty()))
    }
    fn arrangements(&self, tracker: &str) -> Result<HashMap<String, Arrangement>> {
        Ok(self.store.setting(&key(tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    pub(super) fn arrangement(&self, tracker: &str, page: &str) -> Result<Arrangement> {
        Ok(self.arrangements(tracker)?.remove(page).unwrap_or_default())
    }
    pub(super) fn rearrange(&self, tracker: &str, page: &str, change: impl FnOnce(&mut Arrangement)) -> Result<()> {
        let mut all = self.arrangements(tracker)?;
        change(all.entry(page.to_owned()).or_default());
        all.retain(|_, a| *a != Arrangement::default());
        let text = serde_json::to_string(&all).map_err(CoreError::internal)?;
        self.store.set_setting(&key(tracker), Some(text.as_str()).filter(|_| !all.is_empty()))
    }

    pub(super) fn add(&self, tracker: &str, page: &PageRef, title: String, source: Option<SectionSource>, code: Option<Code>) -> Result<String> {
        let title = title.trim().to_owned();
        let here = self.page_parts(tracker.to_owned(), page.clone())?;
        if here.iter().filter(|p| p.is_own).count() >= MOST_OWN {
            return Err(CoreError::internal(t::page_editor::THIS_PAGE_HAS_ENOUGH_SECTIONS_OF.get()));
        }
        let mut id = String::new();
        self.rearrange(tracker, &page.id, |a| {
            let next = a.own.iter().filter_map(|o| o.id.strip_prefix(OWN)?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
            id = format!("{OWN}{next}");
            a.order = std::iter::once(&id).chain(here.iter().map(|p| &p.id).filter(|i| **i != id)).cloned().collect();
            // One that had this id before may have been hidden.
            a.shown.insert(id.clone(), true);
            a.code.extend(code.map(|c| (id.clone(), c)));
            a.own.push(OwnSection { id: id.clone(), title: if title.is_empty() { t::page_editor::MY_SECTION.get().into() } else { title }, source });
        })?;
        Ok(id)
    }

    /// The page as the reader wants it.
    pub(crate) fn arranged(&self, tracker: &str, page: &PageRef, mut value: Page) -> Result<Page> {
        let changes = self.arrangement(tracker, &page.id)?;
        self.add_own(tracker, &changes, &mut value.sections);
        value.sections.retain(|s| changes.shows(s));
        changes.arrange(&mut value.sections);
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::empty;
    use crate::tests::Fixture;

    fn home() -> PageRef {
        PageRef { id: "home".into(), title: None, params: HashMap::new() }
    }
    fn titles(page: &Page) -> Vec<&str> {
        page.sections.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn sections_move_hide_and_change() {
        let section = |id: &str| empty(id);
        let mut sections = vec![section("a"), Section { endless: true, ..section("all") }, section("b"), Section { optional: true, ..section("c") }];
        let mut a = Arrangement::default();
        a.arrange(&mut sections);
        assert_eq!(sections.iter().map(|s| (s.id.as_str(), a.shows(s))).collect::<Vec<_>>(), [("a", true), ("b", true), ("c", false), ("all", true)]);
        a.order = ["all", "b"].map(str::to_owned).into();
        a.shown = HashMap::from([("a".to_owned(), false), ("c".to_owned(), true)]);
        a.styles.insert("b".into(), "square".into());
        a.arrange(&mut sections);
        // Endless ones stay last, wherever they were put.
        assert_eq!(sections.last().unwrap().id, "all");
        assert_eq!(sections.iter().find(|s| s.id == "b").unwrap().style.as_deref(), Some("square"));
        assert_eq!(sections.iter().filter(|s| a.shows(s)).count(), 3);
    }

    #[test]
    fn readers_change_a_page() {
        let fixture = Fixture::with(
            "export default {
                page: () => ({ sections: [{ id: 'one', title: 'One', component: { type: 'expandableText', text: '1' } }, { id: 'two', title: 'Two' }] }),
                section: (page, id, selected, cursor) => ({ component: { type: 'expandableText', text: id } }),
                search: { query: (text) => ({ items: [{ id: 'x', title: text }], cursor: '2' }) },
            }",
        );
        let core = fixture.open();
        let t = || "test".to_owned();
        futures_executor::block_on(async {
            core.install_tracker(t(), None).await.unwrap();
            let page = || core.page(t(), home());
            assert_eq!(titles(&page().await.unwrap()), ["one", "two"]);
            core.add_section(t(), home(), "Mine".into(), SectionSource::Search { query: "solo".into(), filters: HashMap::new(), layout: SearchLayout::Grid }).unwrap();
            core.set_page_parts(t(), home(), vec!["own 1".into(), "two".into()]).unwrap();
            assert_eq!(titles(&page().await.unwrap()), ["two", "own 1"]);
            assert_eq!(titles(&core.cached_page(t(), home()).unwrap().value), ["two", "own 1"]);
            assert_eq!(core.page_parts(t(), home()).unwrap().iter().filter(|p| !p.is_shown).count(), 1);
            let mine = core.section(t(), home(), "own 1".into(), HashMap::new(), None).await.unwrap();
            assert!(matches!(&mine.component, Component::Series(SeriesSet { items, .. }) if items[0].title == "solo") && mine.cursor.is_some());
            assert_eq!(core.cached_section(t(), home(), "own 1".into(), HashMap::new()).unwrap().value, mine);
            assert!(core.set_page_parts(t(), home(), vec![]).is_err());
            // Hidden ones count, or nobody would get them back.
            assert!(core.is_page_arrangeable(t(), home()));
            core.remove_section(t(), home(), "own 1".into()).unwrap();
            assert_eq!(titles(&page().await.unwrap()), ["two"]);
            core.reset_page(t(), home()).unwrap();
            assert_eq!(titles(&page().await.unwrap()), ["one", "two"]);
        });
    }
}
