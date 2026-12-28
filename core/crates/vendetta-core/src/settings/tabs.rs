//! The tab bar: the tabs of a tracker, their order and which of them are visible.

use crate::model::PageRef;
use crate::settings::app::{AppOptions, TabOrder};
use crate::t;
use crate::{CoreError, Result, Tracker, Vendetta};

/// No more fit on a phone.
const MAX_TABS: usize = 5;

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum TabContent {
    /// A page of the tracker.
    Page { page: PageRef },
    Library,
    Search,
    History,
    Downloads,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TabBarItem {
    pub id: String,
    pub title: String,
    /// The name of an icon in the plugin SDK.
    pub icon: String,
    pub content: TabContent,
    pub is_visible: bool,
    /// Whether the page has the same title as the tab.
    pub is_page_title: bool,
}

/// Returns `first` with the missing items of `second`, each inserted after the item that precedes it in `second`.
pub(crate) fn merge_order(first: Vec<String>, second: &[String]) -> Vec<String> {
    let mut all = first;
    for (index, id) in second.iter().enumerate() {
        if !all.contains(id) {
            let index = second[..index].iter().rev().find_map(|b| all.iter().position(|a| a == b)).map_or(0, |p| p + 1);
            all.insert(index, id.clone());
        }
    }
    all
}

/// Translates the titles of common tabs, because a tracker's titles can be in another language than the app's own tabs.
fn standard_title(id: &str) -> Option<&'static str> {
    Some(match id {
        "home" => t::tab_bar::HOME.get(),
        "browse" => t::tab_bar::BROWSE.get(),
        "releases" => t::tab_bar::RELEASES.get(),
        "updates" => t::tab_bar::UPDATES.get(),
        "forum" => t::tab_bar::FORUM.get(),
        _ => return None,
    })
}

pub(crate) fn bar(options: &AppOptions, tracker: &Tracker) -> Vec<TabBarItem> {
    let own = |id: &str, title: &str, icon: &str, content, is_shown| TabBarItem { id: id.into(), title: title.into(), icon: icon.into(), content, is_visible: is_shown, is_page_title: false };
    let mut tabs: Vec<_> = tracker.tabs.iter().map(|t| TabBarItem {
        is_page_title: t.page.title.as_ref() == Some(&t.title),
        ..own(&t.id, standard_title(&t.id).unwrap_or(&t.title), &t.icon, TabContent::Page { page: t.page.clone() }, !t.optional)
    }).collect();
    if tracker.tracking.is_some() {
        tabs.push(own("app library", t::tab_bar::LIBRARY.get(), "library", TabContent::Library, true));
    }
    tabs.push(own("app history", t::tab_bar::HISTORY.get(), "history", TabContent::History, false));
    tabs.push(own("app downloads", t::tab_bar::DOWNLOADS.get(), "download", TabContent::Downloads, false));
    tabs.push(own("app search", t::tab_bar::SEARCH.get(), "search", TabContent::Search, true));
    let usual: Vec<_> = tabs.iter().map(|t| t.id.clone()).collect();
    let chosen = options.for_tracker(&tracker.id).tab_order.unwrap_or_default();
    let order = merge_order(chosen.order, &usual);
    tabs.sort_by_key(|t| order.iter().position(|id| *id == t.id));
    for tab in &mut tabs {
        tab.is_visible = chosen.visibility.get(&tab.id).copied().unwrap_or(tab.is_visible);
    }
    // An update of the tracker can remove the last visible tab.
    if !tabs.iter().any(|t| t.is_visible) {
        tabs[0].is_visible = true;
    }
    let mut room = MAX_TABS;
    for tab in tabs.iter_mut().filter(|t| t.is_visible) {
        tab.is_visible = room > 0;
        room = room.saturating_sub(1);
    }
    tabs
}

#[uniffi::export]
impl Vendetta {
    /// All tabs, including hidden ones.
    pub fn tab_bar(&self, tracker: String) -> Result<Vec<TabBarItem>> {
        let options = self.app_options()?;
        Ok(self.trackers()?.iter().find(|t| t.id == tracker).map(|t| bar(&options, t)).unwrap_or_default())
    }
    /// Sets the visible tabs, in order.
    pub fn set_tab_bar(&self, tracker: String, shown: Vec<String>) -> Result<()> {
        if shown.is_empty() {
            return Err(CoreError::internal(t::tab_bar::AT_LEAST_ONE_TAB_HAS_TO.get()));
        }
        if shown.len() > MAX_TABS {
            return Err(CoreError::internal(t::tab_bar::no_room(MAX_TABS as u64)));
        }
        let here: Vec<_> = self.tab_bar(tracker.clone())?.into_iter().map(|t| t.id).collect();
        let bar = TabOrder { visibility: here.iter().map(|id| (id.clone(), shown.contains(id))).collect(), order: merge_order(shown, &here) };
        self.update_tracker_options(&tracker, |o| o.tab_order = Some(bar))
    }
    pub fn reset_tab_bar(&self, tracker: String) -> Result<()> {
        self.update_tracker_options(&tracker, |o| o.tab_order = None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn tabs_move_and_leave() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let sources = || crate::all_sources::BUILT_IN.to_owned();
        let shown = || core.tab_bar(sources()).unwrap().into_iter().filter(|t| t.is_visible).map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(shown(), ["home", "app library", "app search"]);
        core.set_tab_bar(sources(), ["app library", "app history", "home"].map(str::to_owned).into()).unwrap();
        assert_eq!(shown(), ["app library", "app history", "home"]);
        assert!(core.set_tab_bar(sources(), vec![]).is_err());
        assert_eq!(core.app_options().unwrap().trackers.len(), 1, "for this one only");
        core.reset_tab_bar(sources()).unwrap();
        assert_eq!(shown(), ["home", "app library", "app search"]);
    }

    #[test]
    fn what_is_new_goes_where_it_belongs() {
        let list = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(merge_order(list("c a"), &list("a b c")), list("c a b"));
        assert_eq!(merge_order(list("b"), &list("a b c")), list("a b c"));
    }
}
