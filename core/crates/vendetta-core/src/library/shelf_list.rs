//! The row of shelves above the library: which of them it shows, and the one that it opens with.

use std::collections::HashMap;

use crate::library::order::{ShelfOrder, shelf_key};
use crate::library::organization::{CategoryRule, SeriesCategory};
use crate::library::view::LibraryShelf;
use crate::model::FilterValue;
use crate::settings::app::{AppOptions, SavedLibraryFilter};
use crate::settings::form::stored_name;
use crate::t;
use crate::{Result, TrackingStatus, Vendetta};

/// The value of `AppOptions::library_start` for the shelf that was open last.
pub(crate) const LAST_USED: &str = "last";

/// The shelf that was open last, on this device only.
pub(crate) fn last_shelf_key(tracker: &str) -> String {
    format!("lastShelf:{tracker}")
}

/// A shelf that can be left out of the row.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ShelfSetting {
    pub shelf: LibraryShelf,
    pub title: String,
    pub is_visible: bool,
}

#[uniffi::export]
impl Vendetta {
    /// The shelf that the library opens with. All series if the chosen one is gone or locked.
    pub fn library_start(&self, tracker: String) -> Result<LibraryShelf> {
        let wanted = match self.app_options()?.library_start {
            Some(last) if last == LAST_USED => self.store.setting(&last_shelf_key(&tracker))?,
            other => other,
        };
        let shelves = self.start_shelves(&tracker)?;
        Ok(shelves.into_iter().map(|(shelf, _)| shelf).find(|shelf| wanted.is_some() && start_value(shelf) == wanted).unwrap_or(LibraryShelf::All))
    }
    /// Every shelf except the one with all series, in the order of the row.
    pub fn shelf_settings(&self, tracker: String) -> Result<Vec<ShelfSetting>> {
        let options = self.app_options()?;
        Ok(self.all_shelves(&tracker)?.into_iter().map(|(shelf, title)| ShelfSetting { is_visible: options.shows_shelf(&tracker, &shelf), shelf, title }).collect())
    }
    pub fn set_shelf_visible(&self, tracker: String, shelf: LibraryShelf, is_visible: bool) -> Result<()> {
        let Some(key) = shelf_key(&shelf) else { return Ok(()) };
        self.update_shelves(&tracker, |hidden, _, _| {
            hidden.retain(|k| *k != key);
            if !is_visible {
                hidden.push(key);
            }
        })
    }
    /// Saves filters as a shelf of the library. Replaces the one with the same name.
    pub fn save_library_filter(&self, tracker: String, name: String, filters: HashMap<String, FilterValue>) -> Result<()> {
        let mut options = self.app_options()?;
        options.library_filters.remove(&tracker);
        let views = options.saved_library_filters.entry(tracker).or_default();
        let view = SavedLibraryFilter { name, filters };
        match views.iter().position(|v| v.name == view.name) {
            Some(place) => views[place] = view,
            None => views.push(view),
        }
        self.set_app_options(options)
    }
    /// Does nothing if another shelf of this kind has the new name.
    pub fn rename_library_filter(&self, tracker: String, name: String, to: String) -> Result<()> {
        let to = to.trim().to_owned();
        self.update_shelves(&tracker, |hidden, orders, saved| {
            if to.is_empty() || saved.iter().any(|v| v.name == to) {
                return;
            }
            let [old, new] = [&name, &to].map(|name| filter_key(name));
            hidden.iter_mut().filter(|k| **k == old).for_each(|k| k.clone_from(&new));
            if let Some(order) = orders.remove(&old) {
                orders.insert(new, order);
            }
            saved.iter_mut().filter(|v| v.name == name).for_each(|v| v.name.clone_from(&to));
        })
    }
    pub fn remove_library_filter(&self, tracker: String, name: String) -> Result<()> {
        self.update_shelves(&tracker, |hidden, orders, saved| {
            let key = filter_key(&name);
            hidden.retain(|k| *k != key);
            orders.remove(&key);
            saved.retain(|v| v.name != name);
        })
    }
}

fn filter_key(name: &str) -> String {
    format!("filtered {name}")
}
/// A shelf in the setting. Statuses are stored without a prefix, as they were before other shelves could be chosen.
pub(crate) fn start_value(shelf: &LibraryShelf) -> Option<String> {
    match shelf {
        LibraryShelf::Status { status } => Some(stored_name(status)),
        LibraryShelf::All | LibraryShelf::Category { .. } | LibraryShelf::SavedFilter { .. } => shelf_key(shelf),
    }
}

/// Every shelf with its title. The user's own come before those of the tracker.
pub(crate) fn shelves_in_order(categories: &[SeriesCategory], saved: &[SavedLibraryFilter], statuses: &[TrackingStatus]) -> Vec<(LibraryShelf, String)> {
    let categories = categories.iter().map(|c| (LibraryShelf::Category { name: c.name.clone() }, c.name.clone()));
    let saved = saved.iter().map(|v| (LibraryShelf::SavedFilter { name: v.name.clone() }, v.name.clone()));
    categories.chain(saved).chain(statuses.iter().map(|s| (LibraryShelf::Status { status: *s }, s.label()))).collect()
}

impl Vendetta {
    fn all_shelves(&self, tracker: &str) -> Result<Vec<(LibraryShelf, String)>> {
        let statuses = self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking).map(|t| t.statuses).unwrap_or_default();
        let saved = self.app_options()?.saved_library_filters.remove(tracker).unwrap_or_default();
        Ok(shelves_in_order(&self.categories(tracker.to_owned())?, &saved, &statuses))
    }
    /// The library can't open with a locked category, because it would have to ask first.
    fn start_shelves(&self, tracker: &str) -> Result<Vec<(LibraryShelf, String)>> {
        let locked: Vec<_> = self.categories(tracker.to_owned())?.into_iter().filter(|c| c.rule == CategoryRule::Locked).map(|c| c.name).collect();
        let is_locked = |shelf: &LibraryShelf| matches!(shelf, LibraryShelf::Category { name } if locked.contains(name));
        Ok(self.all_shelves(tracker)?.into_iter().filter(|(shelf, _)| !is_locked(shelf)).collect())
    }
    /// The options of the setting. Without a tracker, only the shelves that all of them have.
    pub(crate) fn start_options(&self, tracker: Option<&str>) -> Result<Vec<(String, String)>> {
        let shelves = match tracker {
            Some(tracker) => self.start_shelves(tracker)?,
            None => TrackingStatus::ALL.iter().map(|status| (LibraryShelf::Status { status: *status }, status.label())).collect(),
        };
        let fixed = [(String::new(), t::settings::ALL.get().to_owned()), (LAST_USED.to_owned(), t::settings::LAST_USED_SHELF.get().to_owned())];
        Ok(fixed.into_iter().chain(shelves.iter().filter_map(|(shelf, title)| Some((start_value(shelf)?, title.clone())))).collect())
    }
    pub(crate) fn remember_shelf(&self, tracker: &str, shelf: &LibraryShelf) -> Result<()> {
        let (key, value) = (last_shelf_key(tracker), start_value(shelf));
        if self.store.setting(&key)? != value { self.store.set_setting(&key, value.as_deref()) } else { Ok(()) }
    }
    /// Calls `change` with the keys of the hidden shelves, the orders by shelf, and the saved filters of a tracker.
    fn update_shelves(
        &self,
        tracker: &str,
        change: impl FnOnce(&mut Vec<String>, &mut HashMap<String, ShelfOrder>, &mut Vec<SavedLibraryFilter>),
    ) -> Result<()> {
        let mut options = self.app_options()?;
        let tracker = || tracker.to_owned();
        change(
            options.hidden_shelves.entry(tracker()).or_default(),
            options.library_orders.entry(tracker()).or_default(),
            options.saved_library_filters.entry(tracker()).or_default(),
        );
        options.hidden_shelves.retain(|_, all| !all.is_empty());
        options.library_orders.retain(|_, all| !all.is_empty());
        options.saved_library_filters.retain(|_, all| !all.is_empty());
        self.set_app_options(options)
    }
}

impl AppOptions {
    pub(crate) fn shows_shelf(&self, tracker: &str, shelf: &LibraryShelf) -> bool {
        shelf_key(shelf).is_none_or(|key| !self.hidden_shelves.get(tracker).is_some_and(|hidden| hidden.contains(&key)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use serde_json::json;

    use crate::settings::app::{APP_PREFIX, GLOBAL_SCOPE, OLD_APP_KEY};
    use crate::tests::Fixture;
    use crate::trackers::differences::tests::install_tracker_with;
    use crate::{FormValue, SeriesItem, Tracking};

    fn open() -> Arc<Vendetta> {
        let core = Fixture::new().open();
        install_tracker_with(&core, "test", json!({ "statuses": ["reading", "completed", "planned"] }));
        core.store.save_tracker("test", "1.0.0", "", "", "").unwrap();
        core
    }
    fn t() -> String {
        "test".to_owned()
    }
    fn opened(core: &Vendetta, shelf: LibraryShelf) -> Vec<LibraryShelf> {
        core.library_view(t(), shelf, String::new(), HashMap::new(), 0, 0).unwrap().shelves.into_iter().map(|s| s.shelf).collect()
    }
    fn category(name: &str) -> LibraryShelf {
        LibraryShelf::Category { name: name.into() }
    }
    fn saved(name: &str) -> LibraryShelf {
        LibraryShelf::SavedFilter { name: name.into() }
    }

    #[test]
    fn the_library_opens_on_the_chosen_shelf() {
        let core = open();
        let choose = |value: &str| core.change_setting("libraryStatus".into(), FormValue::Text { text: value.into() }, Some(t())).unwrap();
        core.add_category(t(), "Best".into()).unwrap();
        core.save_library_filter(t(), "Scored".into(), HashMap::new()).unwrap();
        assert_eq!(core.library_start(t()).unwrap(), LibraryShelf::All);
        for (value, shelf) in [
            ("planned", LibraryShelf::Status { status: TrackingStatus::Planned }),
            ("category Best", category("Best")),
            ("filtered Scored", saved("Scored")),
            ("category Gone", LibraryShelf::All),
            ("", LibraryShelf::All),
        ] {
            choose(value);
            assert_eq!(core.library_start(t()).unwrap(), shelf, "{value}");
        }
        choose("last");
        assert_eq!(core.library_start(t()).unwrap(), LibraryShelf::All, "none was open yet");
        opened(&core, category("Best"));
        assert_eq!(core.library_start(t()).unwrap(), category("Best"));
        core.set_category_rule(t(), "Best".into(), CategoryRule::Locked).unwrap();
        assert_eq!(core.library_start(t()).unwrap(), LibraryShelf::All, "a locked one asks first");
        opened(&core, LibraryShelf::All);
        core.set_category_rule(t(), "Best".into(), CategoryRule::Shown).unwrap();
        assert_eq!(core.library_start(t()).unwrap(), LibraryShelf::All);
    }

    #[test]
    fn a_status_chosen_in_an_older_version_still_counts() {
        let core = open();
        let planned = LibraryShelf::Status { status: TrackingStatus::Planned };
        // Version 0.1.1 stored all settings as one text, and only a status could be chosen.
        core.store.set_setting(OLD_APP_KEY, Some(r#"{"libraryStatus":"planned"}"#)).unwrap();
        core.migrate_settings().unwrap();
        assert_eq!(core.library_start(t()).unwrap(), planned);
        for (stored, shelf) in [(json!(null), LibraryShelf::All), (json!("planned"), planned)] {
            core.store.update_settings(APP_PREFIX, &[(GLOBAL_SCOPE, "libraryStatus", Some(&stored))]).unwrap();
            assert_eq!(core.library_start(t()).unwrap(), shelf, "{stored}");
        }
    }

    #[test]
    fn shelves_can_be_left_out() {
        let core = open();
        core.set_tracking(t(), SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }, Some(Tracking::default())).unwrap();
        core.add_category(t(), "Best".into()).unwrap();
        core.save_library_filter(t(), "Scored".into(), HashMap::new()).unwrap();
        let reading = LibraryShelf::Status { status: TrackingStatus::Reading };
        let all = opened(&core, LibraryShelf::All);
        assert_eq!(all[..3], [LibraryShelf::All, category("Best"), saved("Scored")]);
        for shelf in [&reading, &category("Best"), &saved("Scored"), &LibraryShelf::All] {
            core.set_shelf_visible(t(), shelf.clone(), false).unwrap();
        }
        let left: Vec<_> = all.iter().filter(|s| ![&reading, &category("Best"), &saved("Scored")].contains(s)).cloned().collect();
        assert_eq!(opened(&core, LibraryShelf::All), left);
        assert!(opened(&core, reading.clone()).contains(&reading), "the open one is there, however it was opened");
        // A new name changes nothing else.
        core.set_library_order(t(), saved("Scored"), ShelfOrder { is_reversed: true, is_custom: true, ..Default::default() }).unwrap();
        core.rename_library_filter(t(), "Scored".into(), " Rated ".into()).unwrap();
        core.rename_category(t(), "Best".into(), "Top".into()).unwrap();
        assert_eq!(opened(&core, LibraryShelf::All), left);
        assert!(core.app_options().unwrap().shelf_order("test", &saved("Rated")).is_reversed);
        core.set_shelf_visible(t(), saved("Rated"), true).unwrap();
        core.set_shelf_visible(t(), category("Top"), true).unwrap();
        assert_eq!(opened(&core, LibraryShelf::All)[1..3], [category("Top"), saved("Rated")]);
        core.set_shelf_visible(t(), saved("Rated"), false).unwrap();
        core.remove_library_filter(t(), "Rated".into()).unwrap();
        core.save_library_filter(t(), "Rated".into(), HashMap::new()).unwrap();
        assert!(opened(&core, LibraryShelf::All).contains(&saved("Rated")), "a new one is another one");
        assert!(!core.app_options().unwrap().shelf_order("test", &saved("Rated")).is_custom);
    }
}
