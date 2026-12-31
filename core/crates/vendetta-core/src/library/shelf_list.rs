//! The row of shelves above the library: which of them it shows, and the one that it opens with.

use std::collections::HashMap;

use crate::library::order::{ShelfOrder, shelf_key};
use crate::library::organization::{CategoryRule, SeriesCategory};
use crate::library::filters::{LENGTH, LIMIT};
use crate::library::text_search::is_same_name;
use crate::library::view::{LibraryShelf, LibrarySort};
use crate::model::FilterValue;
use crate::settings::app::{AppOptions, SavedLibraryFilter};
use crate::settings::form::stored_name;
use crate::t;
use crate::texts::Text;
use crate::{CoreError, Result, TrackingStatus, Vendetta};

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

/// Filters that many users want, which can be added as a shelf without setting them.
struct ReadyShelf {
    name: &'static str,
    /// The status that the filters ask for. A tracker without it doesn't get the shelf.
    status: Option<TrackingStatus>,
    filters: HashMap<String, FilterValue>,
    sort: Option<LibrarySort>,
}

fn ready_shelves() -> Vec<ReadyShelf> {
    let shelf = |name: Text, status: Option<TrackingStatus>, filters: &[(&str, FilterValue)], sort| {
        let status_filter = status.map(|s| ("status", FilterValue::MultiSelect { include: vec![stored_name(&s)], exclude: vec![] }));
        let filters = filters.iter().cloned().chain(status_filter).map(|(id, value)| (id.to_owned(), value)).collect();
        ReadyShelf { name: name.get(), status, filters, sort }
    };
    let select = |value: &str| FilterValue::Select { value: value.into() };
    let without_score = FilterValue::MultiSelect { include: vec![], exclude: vec!["score".into()] };
    vec![
        shelf(t::ready_shelves::RECENTLY_ADDED, None, &[("added", select("in 90")), (LIMIT, select("20"))], Some(LibrarySort::Added)),
        shelf(t::ready_shelves::OLD_PLANS, Some(TrackingStatus::Planned), &[("added", select("over 180"))], None),
        shelf(t::ready_shelves::SHORT_PLANS, Some(TrackingStatus::Planned), &[(LENGTH, select("up 50"))], None),
        shelf(t::ready_shelves::LONG_ON_HOLD, Some(TrackingStatus::OnHold), &[("read", select("over 90"))], None),
        shelf(t::ready_shelves::NO_SCORE, Some(TrackingStatus::Completed), &[("more", without_score)], None),
    ]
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
    /// The names of the ready-made shelves that the library doesn't have yet.
    pub fn ready_library_shelves(&self, tracker: String) -> Result<Vec<String>> {
        let statuses = self.tracking_statuses(&tracker)?;
        let saved = self.app_options()?.saved_library_filters.remove(&tracker).unwrap_or_default();
        let is_new = |shelf: &ReadyShelf| saved.iter().all(|v| !is_same_name(&v.name, shelf.name) && v.filters != shelf.filters);
        Ok(ready_shelves().into_iter().filter(|shelf| shelf.status.is_none_or(|s| statuses.contains(&s)) && is_new(shelf)).map(|shelf| shelf.name.to_owned()).collect())
    }
    /// Adds a ready-made shelf. From then on, it is like one that the user saved.
    pub fn add_ready_library_shelf(&self, tracker: String, name: String) -> Result<()> {
        let Some(shelf) = ready_shelves().into_iter().find(|shelf| shelf.name == name) else { return Ok(()) };
        self.update_shelves(&tracker, |_, orders, saved| {
            if saved.iter().any(|v| is_same_name(&v.name, &name)) {
                return;
            }
            if let Some(sort) = shelf.sort {
                orders.insert(filter_key(&name), ShelfOrder { sort, is_custom: true, ..Default::default() });
            }
            saved.push(SavedLibraryFilter { name, filters: shelf.filters });
        })
    }
    /// Saves filters that were set on the shelf `from` as a new shelf of the library. Fails if another shelf has the name. Case and spaces don't count.
    pub fn save_library_filter(&self, tracker: String, name: String, filters: HashMap<String, FilterValue>, from: LibraryShelf) -> Result<()> {
        self.require_unused_shelf_name(&tracker, &name, None)?;
        let mut options = self.app_options()?;
        options.saved_library_filters.entry(tracker.clone()).or_default().push(SavedLibraryFilter { name, filters });
        // They were set to be saved, so the other shelves show everything again. A saved shelf doesn't use them.
        if !matches!(from, LibraryShelf::SavedFilter { .. }) {
            options.library_filters.remove(&tracker);
        }
        self.set_app_options(options)
    }
    /// Replaces the filters of a saved shelf.
    pub fn change_library_filter(&self, tracker: String, name: String, filters: HashMap<String, FilterValue>) -> Result<()> {
        // Earlier versions allowed names that only differ in case, so it is looked for by its exact name.
        self.update_shelves(&tracker, |_, _, saved| saved.iter_mut().filter(|v| v.name == name).for_each(|v| v.filters.clone_from(&filters)))
    }
    /// Fails if another shelf has the new name. Case and spaces don't count.
    pub fn rename_library_filter(&self, tracker: String, name: String, to: String) -> Result<()> {
        let to = to.trim().to_owned();
        if to.is_empty() || to == name {
            return Ok(());
        }
        self.require_unused_shelf_name(&tracker, &to, Some(&LibraryShelf::SavedFilter { name: name.clone() }))?;
        self.update_shelves(&tracker, |hidden, orders, saved| {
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
    fn tracking_statuses(&self, tracker: &str) -> Result<Vec<TrackingStatus>> {
        Ok(self.trackers()?.into_iter().find(|t| t.id == tracker).and_then(|t| t.tracking).map(|t| t.statuses).unwrap_or_default())
    }
    fn all_shelves(&self, tracker: &str) -> Result<Vec<(LibraryShelf, String)>> {
        let statuses = self.tracking_statuses(tracker)?;
        let saved = self.app_options()?.saved_library_filters.remove(tracker).unwrap_or_default();
        Ok(shelves_in_order(&self.categories(tracker.to_owned())?, &saved, &statuses))
    }
    /// Fails if another shelf has the name, also one for a status, as nobody could tell the two tabs apart. Case and spaces don't count.
    pub(crate) fn require_unused_shelf_name(&self, tracker: &str, name: &str, renamed: Option<&LibraryShelf>) -> Result<()> {
        let fixed = (LibraryShelf::All, t::library::ALL.get().to_owned());
        let taken = std::iter::once(fixed).chain(self.all_shelves(tracker)?).find(|(shelf, title)| Some(shelf) != renamed && is_same_name(title, name));
        taken.map_or(Ok(()), |(_, name)| Err(CoreError::NameTaken { name }))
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
    use crate::{FormValue, LibraryEntry, SeriesItem, Tracking};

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
        core.save_library_filter(t(), "Scored".into(), HashMap::new(), LibraryShelf::All).unwrap();
        assert_eq!(core.library_start(t()).unwrap(), LibraryShelf::All);
        for (value, shelf) in [
            ("planned", LibraryShelf::Status { status: TrackingStatus::Planned }),
            ("category Best", category("Best")),
            ("filtered Scored", saved("Scored")),
            ("category Gone", LibraryShelf::All),
            ("moon phase", LibraryShelf::All),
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
        core.save_library_filter(t(), "Scored".into(), HashMap::new(), LibraryShelf::All).unwrap();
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
        core.save_library_filter(t(), "Rated".into(), HashMap::new(), LibraryShelf::All).unwrap();
        assert!(opened(&core, LibraryShelf::All).contains(&saved("Rated")), "a new one is another one");
        assert!(!core.app_options().unwrap().shelf_order("test", &saved("Rated")).is_custom);
    }

    #[test]
    fn ready_made_shelves_can_be_added() {
        let core = open();
        let ready = || core.ready_library_shelves(t()).unwrap();
        assert_eq!(ready(), ["Recently Added", "Planned Over Six Months Ago", "Planned and Short", "Completed Without a Score"], "the tracker can't put series on hold");
        let entry = |id: &str, status: &str, score: serde_json::Value, added: i64, chapter: &str| -> LibraryEntry {
            let added = crate::dates::format_iso(crate::store::now() - added * 86_400);
            let entry = json!({ "item": { "id": id, "title": id, "chapter": chapter }, "tracking": { "status": status, "score": score }, "addedAt": added });
            serde_json::from_value(entry).unwrap()
        };
        let entries = [
            entry("new", "planned", json!(null), 3, "200"), entry("newer", "reading", json!(null), 1, "20"), entry("old", "planned", json!(null), 400, "30"),
            entry("done", "completed", json!(null), 500, "10"), entry("scored", "completed", json!(7.0), 500, "10"),
        ];
        core.store.replace_library("test", &entries).unwrap();
        for name in ready() {
            core.add_ready_library_shelf(t(), name).unwrap();
        }
        assert!(ready().is_empty());
        let shown = |name: &str| core.library_view(t(), saved(name), String::new(), HashMap::new(), 0, 0).unwrap().series_ids;
        assert_eq!(shown("Recently Added"), ["newer", "new"]);
        assert_eq!((shown("Planned Over Six Months Ago"), shown("Planned and Short"), shown("Completed Without a Score")), (vec!["old".to_owned()], vec!["old".to_owned()], vec!["done".to_owned()]));
        let error = core.rename_library_filter(t(), "Recently Added".into(), " Planned and Short".into()).unwrap_err();
        assert_eq!(error.to_string(), "The name “Planned and Short” is already used");
        core.rename_library_filter(t(), "Recently Added".into(), "Recently Added ".into()).unwrap();
        core.rename_library_filter(t(), "Recently Added".into(), "New".into()).unwrap();
        assert!(ready().is_empty(), "it has only another name");
        core.remove_library_filter(t(), "New".into()).unwrap();
        assert_eq!(ready(), ["Recently Added"]);
    }

    #[test]
    fn no_two_shelves_have_the_same_name() {
        let core = open();
        core.add_category(t(), "Best".into()).unwrap();
        core.save_library_filter(t(), "Scored".into(), HashMap::new(), LibraryShelf::All).unwrap();
        for (name, taken) in [("reading", "Reading"), ("ALL", "All"), ("scored", "Scored"), ("Be st", "Best")] {
            let is_refused = |result: Result<()>| assert_eq!(result, Err(CoreError::NameTaken { name: taken.into() }), "{name}");
            is_refused(core.add_category(t(), name.into()));
            is_refused(core.save_library_filter(t(), name.into(), HashMap::new(), LibraryShelf::All));
            if taken != "Best" {
                is_refused(core.rename_category(t(), "Best".into(), name.into()));
            }
            if taken != "Scored" {
                is_refused(core.rename_library_filter(t(), "Scored".into(), name.into()));
            }
        }
        core.add_category(t(), "Dropped".into()).unwrap();
        // An import or an earlier version may have brought one.
        core.store.add_category("test", "Planned").unwrap();
        core.rename_category(t(), "Planned".into(), "Later".into()).unwrap();
    }

    #[test]
    fn only_filters_that_became_a_shelf_are_cleared() {
        let core = open();
        let filters = |status: &str| HashMap::from([("status".to_owned(), FilterValue::MultiSelect { include: vec![status.into()], exclude: vec![] })]);
        let set = || {
            let mut options = core.app_options().unwrap();
            options.library_filters.insert(t(), filters("reading"));
            core.set_app_options(options).unwrap();
        };
        let left = || core.app_options().unwrap().library_filters.remove("test");
        set();
        core.save_library_filter(t(), "First".into(), filters("reading"), LibraryShelf::All).unwrap();
        assert_eq!(left(), None);
        set();
        core.save_library_filter(t(), "Second".into(), filters("planned"), saved("First")).unwrap();
        assert_eq!(left(), Some(filters("reading")), "nobody touched those of the other shelves");
        core.change_library_filter(t(), "Second".into(), filters("completed")).unwrap();
        assert_eq!(core.app_options().unwrap().saved_library_filters["test"][1].filters, filters("completed"), "the open shelf can be changed");
        for (name, from) in [("Second", LibraryShelf::All), ("Second", saved("Second")), (" se cond", saved("First")), ("SECOND", saved("Second"))] {
            let error = core.save_library_filter(t(), name.into(), filters("planned"), from).unwrap_err();
            assert_eq!(crate::failures::describe_error(error).title, "The name “Second” is already used");
        }
        assert_eq!(left(), Some(filters("reading")), "a refused name changes nothing");
        assert_eq!(core.app_options().unwrap().saved_library_filters["test"].iter().map(|v| &v.filters).collect::<Vec<_>>(), [&filters("reading"), &filters("completed")]);
        core.rename_library_filter(t(), "Second".into(), "second".into()).unwrap();
        assert_eq!(core.rename_library_filter(t(), "second".into(), "first".into()), Err(CoreError::NameTaken { name: "First".into() }));
        let mut options = core.app_options().unwrap();
        options.saved_library_filters.get_mut("test").unwrap().push(SavedLibraryFilter { name: "SECOND".into(), filters: HashMap::new() });
        core.set_app_options(options).unwrap();
        core.change_library_filter(t(), "SECOND".into(), filters("dropped")).unwrap();
        assert_eq!(core.app_options().unwrap().saved_library_filters["test"][2].filters, filters("dropped"), "from a version that allowed both names");
    }

    #[test]
    fn a_shelf_shows_only_the_first_series() {
        let core = open();
        for number in 0..13 {
            core.set_tracking(t(), SeriesItem { id: number.to_string(), title: format!("Title {number}"), ..Default::default() }, Some(Tracking::default())).unwrap();
        }
        core.set_library_order(t(), LibraryShelf::All, ShelfOrder { sort: LibrarySort::Title, ..Default::default() }).unwrap();
        let limit = HashMap::from([(LIMIT.to_owned(), FilterValue::Select { value: "10".into() })]);
        core.save_library_filter(t(), "Few".into(), limit.clone(), LibraryShelf::All).unwrap();
        let few = core.library_view(t(), saved("Few"), String::new(), HashMap::new(), 0, 0).unwrap();
        assert_eq!(few.series_ids, (0..10).map(|n| n.to_string()).collect::<Vec<_>>());
        let counts = |view: crate::LibraryView| view.shelves.into_iter().map(|s| s.count).collect::<Vec<_>>();
        assert_eq!(counts(few)[..2], [13, 10], "only that shelf is limited");
        let filtered = core.library_view(t(), LibraryShelf::All, String::new(), limit, 0, 0).unwrap();
        assert_eq!((filtered.series_ids.len(), filtered.statistics.series_count), (10, 13));
        assert_eq!(counts(filtered)[0], 10);
        core.set_series_pinned(t(), "12".into(), true).unwrap();
        let pinned = core.library_view(t(), saved("Few"), String::new(), HashMap::new(), 1, 0).unwrap().series_ids;
        assert_eq!((pinned.len(), pinned[0].as_str(), pinned[9].as_str()), (10, "12", "8"));
    }

    #[test]
    fn a_filter_from_another_version_matches_nothing() {
        let core = open();
        core.set_tracking(t(), SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() }, Some(Tracking::default())).unwrap();
        let unknown = HashMap::from([("progress".to_owned(), FilterValue::MultiSelect { include: vec!["moonPhase".into()], exclude: vec![] })]);
        let count = |shelf, filter: &HashMap<_, _>| core.library_count(t(), shelf, String::new(), filter.clone()).unwrap();
        core.save_library_filter(t(), "Moon".into(), unknown.clone(), LibraryShelf::All).unwrap();
        assert_eq!(count(saved("Moon"), &HashMap::new()), 0);
        assert_eq!(count(LibraryShelf::All, &unknown), 1, "one that was only remembered is ignored");
    }
}
