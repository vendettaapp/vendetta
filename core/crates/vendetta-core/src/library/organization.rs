//! What the user organizes on this device and trackers don't have: categories, group rules and bookmarks.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::library::order::category_key;
use crate::library::text_search::NameKey;
use crate::library::undo::Undo;
use crate::library::view::LibraryShelf;
use crate::model::{FilterValue, SeriesItem};
use crate::series::chapters::NamedChapter;
use crate::series::custom_covers::ApplyDetails;
use crate::settings::app::NewSeriesPlacement;
use crate::settings::options::choices;
use crate::store::{begin_action, now};
use crate::t;
use crate::{LibraryEntry, Result, Vendetta};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesCategory {
    pub name: String,
    /// The ids of the tracker.
    pub series: Vec<String>,
    pub rule: CategoryRule,
}

choices! {
    /// Where the series of a category can be seen.
    CategoryRule {
        /// Everywhere.
        #[default] Shown = t::categories::RULE_SHOWN,
        /// Only on the shelf of the category itself.
        Hidden = t::categories::RULE_HIDDEN,
        /// Like `Hidden`, and the app authenticates the user before it opens the category.
        Locked = t::categories::RULE_LOCKED,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum GroupChoice {
    /// Read the release of this group when a source has several.
    Prefer,
    Hide,
    /// Treat it like any other group. Overrides the global rule in one series.
    Show,
}

/// The user's rule for a group that translates chapters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct GroupRule {
    pub group: String,
    pub choice: GroupChoice,
    /// Whether the rule applies to all series. A rule of a series has precedence.
    #[serde(rename = "everywhere")]
    pub is_global: bool,
}

/// The choices for a group on the page of a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum GroupSetting {
    Show,
    Prefer,
    Hide,
    PreferEverywhere,
    HideEverywhere,
}

/// `rules` are the rules of the series, from `group_rules`.
#[uniffi::export]
pub fn group_setting(rules: Vec<GroupRule>, group: &str) -> GroupSetting {
    match rules.iter().find(|r| r.group == group) {
        Some(GroupRule { choice: GroupChoice::Prefer, is_global, .. }) => if *is_global { GroupSetting::PreferEverywhere } else { GroupSetting::Prefer },
        Some(GroupRule { choice: GroupChoice::Hide, is_global, .. }) => if *is_global { GroupSetting::HideEverywhere } else { GroupSetting::Hide },
        _ => GroupSetting::Show,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Bookmark {
    pub item: SeriesItem,
    /// The id of the chapter on the tracker.
    pub chapter: String,
    pub name: String,
    /// Seconds since 1970. `set_bookmarks` sets it.
    pub added_at: i64,
}

impl Vendetta {
    pub(crate) fn new_series_placement(&self, tracker: &str) -> Result<Option<NewSeriesPlacement>> {
        Ok(self.app_options()?.for_tracker(tracker).new_series)
    }
    /// Puts a series that the user just added into the category for new series. Series from a sync or a backup aren't moved.
    pub(crate) fn apply_new_series_placement(&self, tracker: &str, series: &str) -> Result<()> {
        match self.new_series_placement(tracker)? {
            Some(NewSeriesPlacement::Category { name }) if self.store.categories(tracker)?.iter().any(|c| c.name == name) => self.set_category_membership(tracker.to_owned(), name, vec![series.to_owned()], true),
            _ => Ok(()),
        }
    }
}

#[uniffi::export]
impl Vendetta {
    /// In the user's order.
    pub fn categories(&self, tracker: String) -> Result<Vec<SeriesCategory>> {
        self.store.categories(&tracker)
    }
    /// Adds the category at the end. Fails if another shelf has this name. Case and spaces don't count.
    pub fn add_category(&self, tracker: String, name: String) -> Result<()> {
        let (name, _action) = (name.trim(), begin_action()?);
        // The setting for new series can still name a removed category, because undo can restore it. This new category is another one.
        self.require_unused_shelf_name(&tracker, name, None)?;
        if matches!(self.new_series_placement(&tracker)?, Some(NewSeriesPlacement::Category { name: chosen }) if chosen == name) {
            self.update_tracker_options(&tracker, |o| o.new_series = None)?;
        }
        self.store.add_category(&tracker, name)
    }
    /// Fails if another shelf has the new name.
    pub fn rename_category(&self, tracker: String, name: String, to: String) -> Result<()> {
        let to = to.trim();
        if to == name {
            return Ok(());
        }
        let _action = begin_action()?;
        self.require_unused_shelf_name(&tracker, to, Some(&LibraryShelf::Category { name: name.clone() }))?;
        self.rename_category_everywhere(&tracker, &name, to)
    }
    pub fn remove_category(&self, tracker: String, name: String) -> Result<Arc<Undo>> {
        let action = begin_action()?;
        self.store.remove_category(&tracker, &name)?;
        Ok(Undo::for_action(&action, t::undo::CATEGORY_REMOVED.get()))
    }
    pub fn set_category_rule(&self, tracker: String, name: String, rule: CategoryRule) -> Result<()> {
        let _action = begin_action()?;
        self.store.set_category_rule(&tracker, &name, rule)
    }
    pub fn reorder_categories(&self, tracker: String, names: Vec<String>) -> Result<()> {
        let _action = begin_action()?;
        self.store.reorder_categories(&tracker, &names)
    }
    /// Whether the app asks for the categories of each added series.
    pub fn should_ask_for_category(&self, tracker: String) -> Result<bool> {
        Ok(self.new_series_placement(&tracker)? == Some(NewSeriesPlacement::Ask) && !self.store.categories(&tracker)?.is_empty())
    }
    /// Puts these series into the category, or takes them out.
    pub fn set_category_membership(&self, tracker: String, category: String, series: Vec<String>, member: bool) -> Result<()> {
        let mut series = series;
        if tracker == BUILT_IN && !member {
            // The category may have another id of the series.
            let other_ids = self.library(tracker.clone())?.into_iter().filter(|e| series.contains(&e.item.id)).flat_map(|e| e.other_ids);
            series.extend(other_ids.collect::<Vec<_>>());
        }
        let _action = begin_action()?;
        self.store.set_category_membership(&tracker, &category, &series, member)
    }

    /// The rules that apply to this series: its own and the global ones. Without a series, only the global ones.
    /// Preferred groups come first, in the user's order.
    pub fn group_rules(&self, tracker: String, series: Option<String>) -> Result<Vec<GroupRule>> {
        let (tracker, series) = self.resolve_optional_series(tracker, series);
        let order = self.app_options()?.group_order;
        let mut rules = self.store.group_rules(&tracker, series.as_deref())?;
        // Groups that are preferred for this series come before globally preferred ones.
        rules.sort_by_cached_key(|r| (r.choice != GroupChoice::Prefer, r.is_global, order.iter().position(|g| *g == r.group).unwrap_or(usize::MAX), NameKey::new(&r.group)));
        Ok(rules)
    }
    /// `groups` are preferred groups, best first.
    pub fn reorder_preferred_groups(&self, groups: Vec<String>) -> Result<()> {
        let mut options = self.app_options()?;
        // Preferred groups of other trackers or series are kept at the end.
        let others: Vec<_> = options.group_order.into_iter().filter(|g| !groups.contains(g)).collect();
        options.group_order = groups.into_iter().chain(others).collect();
        self.set_app_options(options)
    }
    /// Sets the rule for one series, or for all without a series. Without a choice, the rule is removed.
    pub fn set_group_rule(&self, tracker: String, series: Option<String>, group: String, choice: Option<GroupChoice>) -> Result<()> {
        let (tracker, series) = self.resolve_optional_series(tracker, series);
        let _action = begin_action()?;
        if choice == Some(GroupChoice::Prefer) {
            let mut options = self.app_options()?;
            if !options.group_order.contains(&group) {
                options.group_order.push(group.clone());
                self.set_app_options(options)?;
            }
        }
        self.store.set_group_rule(&tracker, series.as_deref(), &group, choice)
    }
    pub fn set_group_setting(&self, tracker: String, series: String, group: String, standing: GroupSetting) -> Result<()> {
        let set = |series: Option<&String>, choice| self.set_group_rule(tracker.clone(), series.cloned(), group.clone(), choice);
        let this_series = Some(&series);
        match standing {
            GroupSetting::Prefer => set(this_series, Some(GroupChoice::Prefer)),
            GroupSetting::Hide => set(this_series, Some(GroupChoice::Hide)),
            GroupSetting::Show => {
                set(this_series, None)?;
                // A remaining rule is global. It stays, and a rule of this series overrides it.
                let has_global_rule = self.group_rules(tracker.clone(), this_series.cloned())?.iter().any(|r| r.group == group);
                if has_global_rule { set(this_series, Some(GroupChoice::Show)) } else { Ok(()) }
            }
            GroupSetting::PreferEverywhere | GroupSetting::HideEverywhere => {
                set(this_series, None)?;
                set(None, Some(if standing == GroupSetting::PreferEverywhere { GroupChoice::Prefer } else { GroupChoice::Hide }))
            }
        }
    }

    /// Newest first, of one series or of all.
    pub fn bookmarks(&self, tracker: String, series: Option<String>) -> Result<Vec<Bookmark>> {
        let is_built_in = tracker == BUILT_IN;
        let trackers = if series.is_some() { vec![] } else { self.trackers_in(tracker.clone())? };
        let (tracker, series) = self.resolve_optional_series(tracker, series);
        let restricted = if series.is_some() { RestrictedSeries::default() } else { self.restricted_series()? };
        let (mut bookmarks, mut looks) = (vec![], HashMap::new());
        for (tracker, mut bookmark) in self.store.bookmarks(&if series.is_some() { vec![tracker] } else { trackers }, series.as_deref())? {
            if self.is_locked(&restricted, &tracker, &bookmark.item.id) {
                continue;
            }
            if !looks.contains_key(&tracker) {
                looks.insert(tracker.clone(), self.display_details(&tracker)?);
            }
            bookmark.item.apply_details(&looks[&tracker]);
            bookmarks.push(Bookmark { item: if is_built_in { listed_item(&tracker, bookmark.item) } else { bookmark.item }, ..bookmark });
        }
        Ok(bookmarks)
    }
    /// Adds or removes the bookmarks of chapters.
    pub fn set_bookmarks(&self, tracker: String, item: SeriesItem, chapters: Vec<NamedChapter>, is_on: bool) -> Result<()> {
        let (tracker, item) = self.resolve_item(tracker, item);
        let _action = begin_action()?;
        if !is_on {
            return chapters.iter().try_for_each(|c| self.store.remove_bookmark(&tracker, &item.id, &c.id));
        }
        let item = self.with_original_details(&tracker, item)?;
        chapters.into_iter().try_for_each(|c| self.store.add_bookmark(&tracker, &Bookmark { item: item.clone(), chapter: c.id, name: c.name, added_at: now() }))
    }
    pub fn remove_bookmark(&self, tracker: String, series: String, chapter: String) -> Result<Arc<Undo>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let action = begin_action()?;
        self.store.remove_bookmark(&tracker, &series, &chapter)?;
        Ok(Undo::for_action(&action, t::undo::BOOKMARK_REMOVED.get()))
    }
}

#[cfg(test)]
impl Vendetta {
    pub fn add_bookmark(&self, tracker: String, bookmark: Bookmark) -> Result<()> {
        self.set_bookmarks(tracker, bookmark.item, vec![NamedChapter { id: bookmark.chapter, name: bookmark.name }], true)
    }
}

/// The series of hidden and locked categories, as pairs of tracker and id. Their linked series are included.
#[derive(Default)]
pub(crate) struct RestrictedSeries {
    hidden: HashSet<(String, String)>,
    locked: HashSet<(String, String)>,
    /// The locked series by their numbers in the store.
    pub(crate) locked_series_numbers: HashSet<i64>,
}

impl RestrictedSeries {
    /// The ids of the locked series of a tracker.
    pub(crate) fn locked_ids(&self, tracker: &str) -> HashSet<String> {
        self.locked.iter().filter(|(owner, _)| owner == tracker).map(|(_, series)| series.clone()).collect()
    }
    /// Whether the series is locked or hidden.
    pub(crate) fn contains(&self, series: &(String, String)) -> bool {
        self.locked.contains(series) || self.hidden.contains(series)
    }
}

/// Adds the linked series on other trackers, which would reveal the series otherwise. Linked series have the same number.
fn add_linked_series(numbers: &HashMap<(String, String), i64>, set: &mut HashSet<(String, String)>) {
    let included: HashSet<_> = set.iter().filter_map(|s| numbers.get(s)).copied().collect();
    set.extend(numbers.iter().filter(|(_, number)| included.contains(number)).map(|(s, _)| s.clone()));
}

impl Vendetta {
    /// `renamed` is the category that gets the name, which may only change its own case.
    /// Renames the category, also in the settings that refer to it by name: filters, orders and the category for new series.
    pub(crate) fn rename_category_everywhere(&self, tracker: &str, name: &str, to: &str) -> Result<()> {
        if !self.store.rename_category(tracker, name, to)? {
            return Ok(());
        }
        let mut options = self.app_options()?;
        if let Some(new_series) = options.trackers.get_mut(tracker).map(|o| &mut o.new_series) {
            *new_series = match new_series.take() {
                Some(NewSeriesPlacement::Category { name: chosen }) if chosen == name => Some(NewSeriesPlacement::Category { name: to.to_owned() }),
                // The setting named a removed category that had the new name. This is another one.
                Some(NewSeriesPlacement::Category { name: chosen }) if chosen == to => None,
                other => other,
            };
        }
        let remembered_filters = options.saved_library_filters.get_mut(tracker).into_iter().flatten().map(|v| &mut v.filters).chain(options.library_filters.get_mut(tracker));
        for filters in remembered_filters {
            if let Some(FilterValue::MultiSelect { include, exclude }) = filters.get_mut("category") {
                include.iter_mut().chain(exclude).filter(|n| **n == name).for_each(|n| *n = to.to_owned());
            }
        }
        let hidden = options.hidden_shelves.get_mut(tracker);
        hidden.into_iter().flatten().filter(|key| **key == category_key(name)).for_each(|key| *key = category_key(to));
        let orders = options.library_orders.get_mut(tracker);
        if let Some((orders, order)) = orders.and_then(|orders| orders.remove(&category_key(name)).map(|order| (orders, order))) {
            orders.insert(category_key(to), order);
        }
        self.set_app_options(options)
    }
    pub(crate) fn restricted_series(&self) -> Result<RestrictedSeries> {
        let mut restricted = RestrictedSeries::default();
        for (tracker, category) in self.store.categories_with_rules()? {
            let series = category.series.into_iter().map(|s| self.resolve_series(tracker.clone(), s));
            match category.rule {
                CategoryRule::Shown => {}
                CategoryRule::Hidden => restricted.hidden.extend(series),
                CategoryRule::Locked => restricted.locked.extend(series),
            }
        }
        if restricted.hidden.is_empty() && restricted.locked.is_empty() {
            return Ok(restricted);
        }
        let numbers = self.store.series_numbers()?;
        restricted.locked_series_numbers = restricted.locked.iter().filter_map(|s| numbers.get(s)).copied().collect();
        add_linked_series(&numbers, &mut restricted.hidden);
        add_linked_series(&numbers, &mut restricted.locked);
        Ok(restricted)
    }
    /// The series that are private on a tracker or in this app, as pairs of tracker and id. Their linked series are included.
    pub(crate) fn private_series(&self) -> Result<HashSet<(String, String)>> {
        let mut private = HashSet::new();
        for tracker in self.library_tracker_ids()? {
            let library = self.store.cached_library(&tracker)?;
            let on_tracker = library.entries.iter().filter(|e| e.tracking.is_private).map(|e| e.item.id.clone());
            let on_device = self.store.all_series_options(&tracker)?.into_iter().filter(|(_, o)| o.is_private).map(|(series, _)| series);
            private.extend(on_tracker.chain(on_device).map(|series| (tracker.clone(), series)));
        }
        if !private.is_empty() {
            add_linked_series(&self.store.series_numbers()?, &mut private);
        }
        Ok(private)
    }
    pub(crate) fn is_locked(&self, restricted: &RestrictedSeries, tracker: &str, series: &str) -> bool {
        !restricted.locked.is_empty() && restricted.locked.contains(&self.resolve_series(tracker.to_owned(), series.to_owned()))
    }
    pub(crate) fn is_hidden(&self, restricted: &RestrictedSeries, tracker: &str, series: &str) -> bool {
        !restricted.hidden.is_empty() && restricted.hidden.contains(&self.resolve_series(tracker.to_owned(), series.to_owned()))
    }
    /// Whether the entry is left out of the library's other shelves and of the pages.
    pub(crate) fn is_restricted(&self, restricted: &RestrictedSeries, tracker: &str, entry: &LibraryEntry) -> bool {
        entry.all_ids().any(|id| self.is_locked(restricted, tracker, id) || self.is_hidden(restricted, tracker, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn series_can_override_group_rules() {
        let fixture = crate::tests::Fixture::new();
        let core = fixture.open();
        let of = |series: &str| group_setting(core.group_rules("t".into(), Some(series.into())).unwrap(), "G");
        let set = |series: &str, standing| core.set_group_setting("t".into(), series.into(), "G".into(), standing).unwrap();
        set("1", GroupSetting::HideEverywhere);
        assert_eq!((of("1"), of("2")), (GroupSetting::HideEverywhere, GroupSetting::HideEverywhere));
        set("1", GroupSetting::Show);
        assert_eq!((of("1"), of("2")), (GroupSetting::Show, GroupSetting::HideEverywhere));
        set("2", GroupSetting::Prefer);
        assert_eq!((of("1"), of("2")), (GroupSetting::Show, GroupSetting::Prefer));
    }

    #[test]
    fn hidden_and_locked_categories_are_excluded() {
        use crate::{LibraryShelf, Tracking, TrackingStatus};
        let (fixture, t) = (crate::tests::Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let reading = Tracking { status: TrackingStatus::Reading, chapter: Some("1".into()), ..Default::default() };
        for id in ["a", "b", "c"] {
            let item = SeriesItem { id: id.into(), title: id.into(), chapter: Some("3".into()), ..Default::default() };
            core.set_tracking(t(), item.clone(), Some(reading.clone())).unwrap();
            let read = crate::ChapterProgress { chapter: "1".into(), name: "1".into(), page: 1, page_offset: 0.0, page_count: 9, is_finished: true, read_at: 0 };
            core.record_reading(t(), item.clone(), read, 5).unwrap();
            core.add_bookmark(t(), Bookmark { item, chapter: "1".into(), name: "1".into(), added_at: 0 }).unwrap();
        }
        for (name, series) in [("Quiet", "a"), ("Secret", "b")] {
            core.add_category(t(), name.into()).unwrap();
            core.set_category_membership(t(), name.into(), vec![series.into()], true).unwrap();
        }
        core.set_category_rule(t(), "Quiet".into(), CategoryRule::Hidden).unwrap();
        core.set_category_rule(t(), "Secret".into(), CategoryRule::Locked).unwrap();
        let view = |shelf| core.library_view(t(), shelf, String::new(), Default::default(), 0, 0).unwrap();
        let all = view(LibraryShelf::All);
        assert_eq!((all.series_ids.as_slice(), all.shelves[0].count), (["c".to_owned()].as_slice(), 1));
        assert_eq!(all.shelves.iter().map(|s| (s.title.as_str(), s.count, s.is_locked)).take(3).collect::<Vec<_>>(), [("All", 1, false), ("Quiet", 1, false), ("Secret", 1, true)]);
        assert_eq!(view(LibraryShelf::Category { name: "Secret".into() }).series_ids, ["b"]);
        assert_eq!(core.library_rail(t(), crate::LibraryRailKind::NewChapters).unwrap().len(), 1);
        assert_eq!(core.history(t(), String::new(), Default::default(), 0, 10).unwrap().iter().filter(|h| h.item.id == "b").count(), 0);
        assert_eq!(core.history(t(), String::new(), Default::default(), 1, 10).unwrap().len(), 1, "skipping doesn't count excluded series");

        let mut bookmarks: Vec<_> = core.bookmarks(t(), None).unwrap().into_iter().map(|b| b.item.id).collect();
        bookmarks.sort();
        assert_eq!(bookmarks, ["a", "c"]);
        assert_eq!(core.bookmarks(t(), Some("b".into())).unwrap().len(), 1, "the page of the series is behind the lock already");

        // Removing the category shows its series again, and that can be undone.
        let undo = core.remove_category(t(), "Quiet".into()).unwrap();
        assert_eq!(view(LibraryShelf::All).series_ids.len(), 2);
        core.undo(undo).unwrap();
        let back = core.categories(t()).unwrap();
        assert_eq!((back[0].name.as_str(), back[0].rule, back[0].series.as_slice()), ("Quiet", CategoryRule::Hidden, ["a".to_owned()].as_slice()));
    }

    #[test]
    fn new_series_follow_placement_setting() {
        use crate::library::undo::TrackingChange;
        use crate::settings::form::FormValue;
        let (fixture, t) = (crate::tests::Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let add = |id: &str| core.change_tracking(t(), vec![TrackingChange { item: SeriesItem { id: id.into(), title: id.into(), ..Default::default() }, tracking: Some(Default::default()) }]).unwrap();
        let choose = |value: &str| core.change_setting("newSeries".into(), FormValue::Text { text: value.into() }, Some(t())).unwrap();
        let shelf = || core.categories(t()).unwrap().into_iter().map(|c| (c.name, c.series)).collect::<Vec<_>>();
        core.add_category(t(), "Later".into()).unwrap();
        add("a");
        choose("in:Later");
        add("b");
        core.rename_category(t(), "Later".into(), "Soon".into()).unwrap();
        add("c");
        // This series is in the library already.
        add("a");
        assert_eq!(shelf(), [("Soon".to_owned(), vec!["b".to_owned(), "c".to_owned()])]);
        core.add_category(t(), "Other".into()).unwrap();
        let is_used = |result: Result<()>, name: &str| assert_eq!(result.unwrap_err().to_string(), format!("The name “{name}” is already used"));
        is_used(core.rename_category(t(), "Soon".into(), " Other ".into()), "Other");
        is_used(core.add_category(t(), " Soon ".into()), "Soon");
        is_used(core.add_category(t(), "so on".into()), "Soon");
        is_used(core.rename_category(t(), "Other".into(), "SOON".into()), "Soon");
        core.rename_category(t(), "Other".into(), "other".into()).unwrap();
        core.rename_category(t(), "other".into(), "Other".into()).unwrap();
        core.rename_category(t(), "Soon".into(), "Soon ".into()).unwrap();
        core.rename_category(t(), "Soon".into(), " ".into()).unwrap();
        core.undo(add("d").unwrap()).unwrap();
        assert_eq!(shelf()[0].1, ["b", "c"], "undo removes it from the category, too");
        core.undo(core.remove_category(t(), "Soon".into()).unwrap()).unwrap();
        add("e");
        assert_eq!(shelf()[0].1, ["b", "c", "e"], "the restored category is used again");
        core.remove_category(t(), "Soon".into()).unwrap();
        core.add_category(t(), "Soon".into()).unwrap();
        add("f");
        assert_eq!(shelf(), [("Other".to_owned(), vec![]), ("Soon".to_owned(), vec![])]);
        assert!(!core.should_ask_for_category(t()).unwrap());
        choose("ask");
        assert!(core.should_ask_for_category(t()).unwrap());
        // Without categories there is nothing to ask.
        core.remove_category(t(), "Soon".into()).unwrap();
        core.remove_category(t(), "Other".into()).unwrap();
        assert!(!core.should_ask_for_category(t()).unwrap());
    }

    #[test]
    fn renamed_categories_keep_order_and_series() {
        let store = Store::open(":memory:".as_ref()).unwrap();
        for name in ["B", "A", "B"] {
            store.add_category("t", name).unwrap();
        }
        store.set_category_membership("t", "B", &["1".into(), "2".into()], true).unwrap();
        store.set_category_membership("t", "B", &["1".into()], false).unwrap();
        store.set_category_membership("t", "nowhere", &["1".into()], true).unwrap();
        store.rename_category("t", "B", "A").unwrap();
        store.rename_category("t", "B", "C").unwrap();
        let shown = |store: &Store| store.categories("t").unwrap().into_iter().map(|c| (c.name, c.series)).collect::<Vec<_>>();
        assert_eq!(shown(&store), [("C".to_owned(), vec!["2".to_owned()]), ("A".to_owned(), vec![])]);
        store.reorder_categories("t", &["A".into(), "C".into()]).unwrap();
        assert_eq!(shown(&store)[0].0, "A");
        store.remove_category("t", "C").unwrap();
        store.add_category("t", "C").unwrap();
        assert_eq!(shown(&store)[1], ("C".to_owned(), vec![]));
    }

    #[test]
    fn series_group_rule_wins_over_global_rule() {
        let store = Store::open(":memory:".as_ref()).unwrap();
        store.set_group_rule("t", None, "Fast", Some(GroupChoice::Hide)).unwrap();
        store.set_group_rule("t", Some("1"), "Fast", Some(GroupChoice::Prefer)).unwrap();
        let of = |series| store.group_rules("t", series).unwrap().iter().map(|r| (r.choice, r.is_global)).collect::<Vec<_>>();
        assert_eq!(of(Some("1")), [(GroupChoice::Prefer, false)]);
        assert_eq!(of(Some("2")), [(GroupChoice::Hide, true)]);
        store.set_group_rule("t", Some("1"), "Fast", None).unwrap();
        assert_eq!(of(Some("1")), [(GroupChoice::Hide, true)]);
        assert_eq!(of(None), [(GroupChoice::Hide, true)]);
    }
}
