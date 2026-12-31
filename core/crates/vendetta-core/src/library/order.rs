//! The order of the library, which can differ for each shelf. Series can also be sorted manually, and pinned series come first.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::all_sources::listed_id;
use crate::library::text_search::sort_entries;
use crate::library::view::{LibraryShelf, LibrarySort};
use crate::settings::app::AppOptions;
use crate::settings::form::stored_name;
use crate::series::options::SeriesOptions;
use crate::store::begin_action;
use crate::{LibraryEntry, Result, Vendetta};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase", default)]
pub struct ShelfOrder {
    pub sort: LibrarySort,
    pub is_reversed: bool,
    /// Whether the shelf has its own order instead of the common one.
    #[serde(skip)]
    pub is_custom: bool,
}

/// The key in `library_orders`. The shelf with all series uses the common order, which has its own options.
pub(crate) fn shelf_key(shelf: &LibraryShelf) -> Option<String> {
    match shelf {
        LibraryShelf::All => None,
        LibraryShelf::Status { status } => Some(format!("status {}", stored_name(status))),
        LibraryShelf::Category { name } => Some(category_key(name)),
        LibraryShelf::SavedFilter { name } => Some(format!("filtered {name}")),
    }
}
pub(crate) fn category_key(name: &str) -> String {
    format!("category {name}")
}

/// The settings key of the manual order, a list of series ids.
pub(crate) fn manual_order_key(tracker: &str) -> String {
    format!("order:{tracker}")
}

/// The manual positions and the pinned series of a library.
#[derive(Default)]
pub(crate) struct LibraryPositions {
    /// The index of each series in the manual order.
    manual: HashMap<String, usize>,
    pinned: HashSet<String>,
}

impl LibraryPositions {
    /// Series without a manual position come last.
    pub(crate) fn manual_position(&self, e: &LibraryEntry) -> usize {
        e.all_ids().find_map(|id| self.manual.get(id)).copied().unwrap_or(usize::MAX)
    }
    pub(crate) fn is_pinned(&self, e: &LibraryEntry) -> bool {
        !self.pinned.is_empty() && e.all_ids().any(|id| self.pinned.contains(id))
    }
}

#[uniffi::export]
impl Vendetta {
    /// Sets the order of a shelf. Without `is_custom`, it becomes the common order of all shelves that don't have their own. A shelf that has its own
    /// order loses it instead, and the common order doesn't change.
    pub fn set_library_order(&self, tracker: String, shelf: LibraryShelf, order: ShelfOrder) -> Result<()> {
        let mut options = self.app_options()?;
        let previous = options.shelf_order(&tracker, &shelf);
        if order.sort == LibrarySort::Manual && previous.sort != order.sort && self.manual_order(&tracker)?.is_empty() {
            // The manual order starts with the current order.
            let (entries, positions) = (self.library(tracker.clone())?, self.library_positions(&tracker)?);
            let mut sorted: Vec<_> = entries.iter().collect();
            sort_entries(&mut sorted, &previous, &positions);
            self.save_manual_order(&tracker, &sorted.into_iter().map(|e| e.item.id.clone()).collect::<Vec<_>>())?;
        }
        let orders = options.library_orders.entry(tracker).or_default();
        match shelf_key(&shelf).filter(|_| order.is_custom) {
            Some(key) => drop(orders.insert(key, order)),
            None => {
                let had_custom_order = shelf_key(&shelf).is_some_and(|key| orders.remove(&key).is_some());
                if !had_custom_order {
                    (options.library_sort, options.is_library_reversed) = (order.sort, order.is_reversed);
                }
            }
        }
        options.library_orders.retain(|_, orders| !orders.is_empty());
        self.set_app_options(options)
    }
    /// Changes the manual order of these series. They take each other's positions, so that other series stay where they are.
    pub fn reorder_library(&self, tracker: String, series: Vec<String>) -> Result<()> {
        let mut order = self.manual_order(&tracker)?;
        let existing: HashSet<_> = order.iter().cloned().collect();
        order.extend(series.iter().filter(|id| !existing.contains(*id)).cloned());
        let moved: HashSet<_> = series.iter().cloned().collect();
        let mut next = series.into_iter();
        for position in order.iter_mut().filter(|id| moved.contains(*id)) {
            if let Some(id) = next.next() {
                *position = id;
            }
        }
        self.save_manual_order(&tracker, &order)
    }
    /// Pins a series before all others in every order.
    pub fn set_series_pinned(&self, tracker: String, series: String, is_pinned: bool) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let _action = begin_action()?;
        self.update_series_options(&tracker, &series, |o| SeriesOptions { is_pinned, ..o })
    }
}

impl Vendetta {
    fn manual_order(&self, tracker: &str) -> Result<Vec<String>> {
        self.load_json(&manual_order_key(tracker))
    }
    fn save_manual_order(&self, tracker: &str, series: &[String]) -> Result<()> {
        self.store_json(&manual_order_key(tracker), &series)
    }
    /// Uses the manual order of a backup. Series that the backup doesn't have go to the end.
    pub(crate) fn merge_manual_order(&self, tracker: &str, mut incoming: Vec<String>) -> Result<()> {
        let current = self.manual_order(tracker)?;
        incoming.extend(current.into_iter().filter(|id| !incoming.contains(id)).collect::<Vec<_>>());
        self.save_manual_order(tracker, &incoming)
    }
    pub(crate) fn library_positions(&self, tracker: &str) -> Result<LibraryPositions> {
        let mut pinned = HashSet::new();
        for owner in self.trackers_in(tracker.to_owned())? {
            let series = self.store.all_series_options(&owner)?.into_iter().filter(|(_, o)| o.is_pinned).map(|(id, _)| id);
            pinned.extend(series.map(|id| if owner == tracker { id } else { listed_id(&owner, &id) }));
        }
        Ok(LibraryPositions { manual: self.manual_order(tracker)?.into_iter().enumerate().map(|(position, id)| (id, position)).collect(), pinned })
    }
}

impl AppOptions {
    pub(crate) fn shelf_order(&self, tracker: &str, shelf: &LibraryShelf) -> ShelfOrder {
        match shelf_key(shelf).and_then(|key| self.library_orders.get(tracker)?.get(&key)) {
            Some(custom) => ShelfOrder { is_custom: true, ..custom.clone() },
            None => ShelfOrder { sort: self.library_sort, is_reversed: self.is_library_reversed, is_custom: false },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{SeriesItem, Tracking, TrackingStatus};

    #[test]
    fn shelves_have_separate_orders() {
        let (core, t) = (Fixture::new().open(), || "test".to_owned());
        for (id, status) in [("a", TrackingStatus::Reading), ("b", TrackingStatus::Reading), ("c", TrackingStatus::Planned), ("d", TrackingStatus::Reading)] {
            let item = SeriesItem { id: id.into(), title: id.into(), ..Default::default() };
            core.set_tracking(t(), item, Some(Tracking { status, ..Default::default() })).unwrap();
        }
        core.add_category(t(), "Best".into()).unwrap();
        core.set_category_membership(t(), "Best".into(), ["a", "b", "d"].map(str::to_owned).into(), true).unwrap();
        let best = |name: &str| LibraryShelf::Category { name: name.into() };
        let view = |shelf| core.library_view(t(), shelf, String::new(), HashMap::new(), 0, 0).unwrap();
        let order = |sort, is_reversed, is_custom| ShelfOrder { sort, is_reversed, is_custom };
        core.set_library_order(t(), LibraryShelf::All, order(LibrarySort::Title, false, false)).unwrap();
        core.set_library_order(t(), best("Best"), order(LibrarySort::Title, true, true)).unwrap();
        assert_eq!((view(LibraryShelf::All).series_ids.concat(), view(best("Best")).series_ids.concat()), ("abcd".into(), "dba".into()));
        assert!(view(best("Best")).order.is_custom && !view(LibraryShelf::All).order.is_custom);
        core.rename_category(t(), "Best".into(), "Top".into()).unwrap();
        assert_eq!(view(best("Top")).series_ids.concat(), "dba", "renaming a category keeps its order");
        // Without its own order, a shelf uses the common one. The common order doesn't change.
        core.set_library_order(t(), best("Top"), order(LibrarySort::Title, true, false)).unwrap();
        assert_eq!((view(LibraryShelf::All).series_ids.concat(), view(best("Top")).series_ids.concat()), ("abcd".into(), "abd".into()));

        core.set_library_order(t(), LibraryShelf::All, order(LibrarySort::Manual, false, false)).unwrap();
        assert_eq!(view(LibraryShelf::All).series_ids.concat(), "abcd", "the manual order starts with the previous one");
        core.reorder_library(t(), ["d", "a", "b"].map(str::to_owned).into()).unwrap();
        assert_eq!((view(LibraryShelf::All).series_ids.concat(), view(best("Top")).series_ids.concat()), ("dacb".into(), "dab".into()), "c keeps its position");

        core.set_series_pinned(t(), "b".into(), true).unwrap();
        let library = view(LibraryShelf::All);
        assert_eq!((library.series_ids.concat(), library.pinned_ids.concat()), ("bdac".into(), "b".into()));
        core.set_library_order(t(), LibraryShelf::All, order(LibrarySort::Title, true, false)).unwrap();
        assert_eq!(view(LibraryShelf::All).series_ids.concat(), "bdca", "pinned series are also first in reversed orders");
    }
}
