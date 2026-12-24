//! The bar at the bottom: which tabs a tracker has, which of them show, and in what order.

use crate::model::PageRef;
use crate::settings::app::{AppOptions, TabOrder};
use crate::t;
use crate::{CoreError, Result, Tracker, Vendetta};

/// More don't fit next to each other on a phone.
const MOST: usize = 5;

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum TabContent {
    /// One of the tracker's own pages.
    Page { page: PageRef },
    Library,
    Search,
    History,
    Downloads,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BarTab {
    pub id: String,
    pub title: String,
    /// One of the plugin SDK's names.
    pub icon: String,
    pub content: TabContent,
    pub is_shown: bool,
    /// Its page is called the same, rather than by a name of the tracker.
    pub names_page: bool,
}

/// `first`, with what only `second` has put behind whatever comes before it there.
pub(crate) fn merged(first: Vec<String>, second: &[String]) -> Vec<String> {
    let mut all = first;
    for (index, id) in second.iter().enumerate() {
        if !all.contains(id) {
            let place = second[..index].iter().rev().find_map(|b| all.iter().position(|a| a == b)).map_or(0, |p| p + 1);
            all.insert(place, id.clone());
        }
    }
    all
}

/// Trackers in another language have these too, and next to the app's own tabs they have to be in its language.
fn usual_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "home" => t::tab_bar::HOME.get(),
        "browse" => t::tab_bar::BROWSE.get(),
        "releases" => t::tab_bar::RELEASES.get(),
        "updates" => t::tab_bar::UPDATES.get(),
        "forum" => t::tab_bar::FORUM.get(),
        _ => return None,
    })
}

pub(crate) fn bar(options: &AppOptions, tracker: &Tracker) -> Vec<BarTab> {
    let own = |id: &str, title: &str, icon: &str, content, is_shown| BarTab { id: id.into(), title: title.into(), icon: icon.into(), content, is_shown, names_page: false };
    let mut tabs: Vec<_> = tracker.tabs.iter().map(|t| BarTab {
        names_page: t.page.title.as_ref() == Some(&t.title),
        ..own(&t.id, usual_name(&t.id).unwrap_or(&t.title), &t.icon, TabContent::Page { page: t.page.clone() }, !t.optional)
    }).collect();
    if tracker.tracking.is_some() {
        tabs.push(own("app library", t::tab_bar::LIBRARY.get(), "library", TabContent::Library, true));
    }
    tabs.push(own("app history", t::tab_bar::HISTORY.get(), "history", TabContent::History, false));
    tabs.push(own("app downloads", t::tab_bar::DOWNLOADS.get(), "download", TabContent::Downloads, false));
    tabs.push(own("app search", t::tab_bar::SEARCH.get(), "search", TabContent::Search, true));
    let usual: Vec<_> = tabs.iter().map(|t| t.id.clone()).collect();
    let chosen = options.of(&tracker.id).bar.unwrap_or_default();
    let order = merged(chosen.order, &usual);
    tabs.sort_by_key(|t| order.iter().position(|id| *id == t.id));
    for tab in &mut tabs {
        tab.is_shown = chosen.shown.get(&tab.id).copied().unwrap_or(tab.is_shown);
    }
    // An update of the tracker can take away what was left.
    if !tabs.iter().any(|t| t.is_shown) {
        tabs[0].is_shown = true;
    }
    let mut room = MOST;
    for tab in tabs.iter_mut().filter(|t| t.is_shown) {
        tab.is_shown = room > 0;
        room = room.saturating_sub(1);
    }
    tabs
}

#[uniffi::export]
impl Vendetta {
    /// All there are, with the ones that don't show too.
    pub fn tab_bar(&self, tracker: String) -> Result<Vec<BarTab>> {
        let options = self.app_options()?;
        Ok(self.trackers()?.iter().find(|t| t.id == tracker).map(|t| bar(&options, t)).unwrap_or_default())
    }
    /// The ones to show, in order.
    pub fn set_tab_bar(&self, tracker: String, shown: Vec<String>) -> Result<()> {
        if shown.is_empty() {
            return Err(CoreError::internal(t::tab_bar::AT_LEAST_ONE_TAB_HAS_TO.get()));
        }
        if shown.len() > MOST {
            return Err(CoreError::internal(t::tab_bar::no_room(MOST as u64)));
        }
        let here: Vec<_> = self.tab_bar(tracker.clone())?.into_iter().map(|t| t.id).collect();
        let bar = TabOrder { shown: here.iter().map(|id| (id.clone(), shown.contains(id))).collect(), order: merged(shown, &here) };
        self.change_tracker_options(&tracker, |o| o.bar = Some(bar))
    }
    pub fn reset_tab_bar(&self, tracker: String) -> Result<()> {
        self.change_tracker_options(&tracker, |o| o.bar = None)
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
        let shown = || core.tab_bar(sources()).unwrap().into_iter().filter(|t| t.is_shown).map(|t| t.id).collect::<Vec<_>>();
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
        assert_eq!(merged(list("c a"), &list("a b c")), list("c a b"));
        assert_eq!(merged(list("b"), &list("a b c")), list("a b c"));
    }
}
