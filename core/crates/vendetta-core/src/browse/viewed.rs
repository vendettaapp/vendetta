//! Series that the user opened but didn't add to the library, so that they can be found again.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::all_sources::{BUILT_IN, listed_item};
use crate::model::SeriesItem;
use crate::store::now;
use crate::{CoreError, Result, Vendetta};

const MAX_VIEWED: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ViewedSeries {
    pub item: SeriesItem,
    /// Seconds since 1970.
    pub viewed_at: i64,
}

pub(crate) fn key(tracker: &str) -> String {
    format!("viewed:{tracker}")
}

#[uniffi::export]
impl Vendetta {
    /// Newest first, without the series that were added to the library since.
    pub fn viewed_series(&self, tracker: String) -> Result<Vec<ViewedSeries>> {
        let (options, apart) = (self.app_options()?, self.restricted_series()?);
        let (mut result, mut by_tracker) = (vec![], BTreeMap::<_, Vec<_>>::new());
        let trackers = self.trackers_in(tracker.clone())?;
        for tracker_id in &trackers {
            for view in self.load_viewed(tracker_id)? {
                // Older versions stored series of other trackers with the built-in tracker.
                let (tracker_id, item) = self.resolve_item(tracker_id.clone(), view.item);
                by_tracker.entry(tracker_id).or_default().push(ViewedSeries { item, ..view });
            }
        }
        for (tracker_id, mut views) in by_tracker {
            if !trackers.contains(&tracker_id) {
                continue;
            }
            let mut seen = HashSet::new();
            views.sort_by_key(|view| std::cmp::Reverse(view.viewed_at));
            views.retain(|view| seen.insert(view.item.id.clone()));
            let (library, series_options, locked) = (self.store.cached_library(&tracker_id)?, self.store.all_series_options(&tracker_id)?, apart.locked_ids(&tracker_id));
            // Series can become private after they were viewed.
            let is_private = |item: &SeriesItem| options.hides_mature_reading && item.mature || series_options.get(&item.id).is_some_and(|o| o.is_private);
            let (times, items): (Vec<_>, Vec<_>) = views.into_iter().map(|view| (view.viewed_at, view.item)).unzip();
            let items = self.with_display_details(&tracker_id, items)?.into_iter().zip(times).filter(|(item, _)| library.get(&item.id).is_none() && !locked.contains(&item.id) && !is_private(item));
            result.extend(items.map(|(item, viewed_at)| ViewedSeries { item: if tracker == BUILT_IN { listed_item(&tracker_id, item) } else { item }, viewed_at }));
        }
        result.sort_by_key(|view| std::cmp::Reverse(view.viewed_at));
        result.truncate(MAX_VIEWED);
        Ok(result)
    }
    /// Removes one series from the list, or all of them if `series` is `None`.
    pub fn remove_viewed_series(&self, tracker: String, series: Option<String>) -> Result<()> {
        let removed = series.map(|series| self.resolve_series(tracker.clone(), series));
        for tracker_id in self.trackers_in(tracker)? {
            let mut views = self.load_viewed(&tracker_id)?;
            views.retain(|view| removed.as_ref().is_some_and(|removed| self.resolve_series(tracker_id.clone(), view.item.id.clone()) != *removed));
            self.save_viewed(&tracker_id, &views)?;
        }
        Ok(())
    }
}

impl Vendetta {
    fn load_viewed(&self, tracker: &str) -> Result<Vec<ViewedSeries>> {
        Ok(self.store.setting(&key(tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    fn save_viewed(&self, tracker: &str, views: &[ViewedSeries]) -> Result<()> {
        self.store.set_setting(&key(tracker), Some(&serde_json::to_string(views).map_err(CoreError::internal)?))
    }
    /// `item` has the id and the title of its own tracker.
    pub(crate) fn record_view(&self, tracker: &str, item: SeriesItem) -> Result<()> {
        if self.tracking_of(tracker, &item.id)?.is_some() || self.is_reading_private(tracker.to_owned(), item.id.clone(), item.mature)? {
            return Ok(());
        }
        let mut views = self.load_viewed(tracker)?;
        views.retain(|view| view.item.id != item.id);
        // Lists don't show the other titles.
        views.insert(0, ViewedSeries { item: SeriesItem { other_titles: vec![], ..item }, viewed_at: now() });
        views.truncate(MAX_VIEWED);
        self.save_viewed(tracker, &views)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;
    use crate::{AppOptions, SeriesOptions};

    fn item(id: &str) -> SeriesItem {
        SeriesItem { id: id.into(), title: id.into(), ..Default::default() }
    }

    #[test]
    fn records_viewed_series_that_are_not_in_the_library() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let view = |id: &str| core.record_view("test", item(id)).unwrap();
        let viewed_ids = || core.viewed_series(tracker()).unwrap().into_iter().map(|v| v.item.id).collect::<String>();
        ["a", "b", "c", "a"].into_iter().for_each(view);
        assert_eq!(viewed_ids(), "acb");
        let tracking = serde_json::from_value(serde_json::json!({ "status": "reading" })).unwrap();
        core.set_tracking(tracker(), item("c"), Some(tracking)).unwrap();
        view("c");
        assert_eq!(viewed_ids(), "ab", "c is in the library");
        core.set_series_options(tracker(), "d".into(), SeriesOptions { is_private: true, ..Default::default() }).unwrap();
        view("d");
        core.remove_viewed_series(tracker(), Some("a".into())).unwrap();
        assert_eq!(viewed_ids(), "b");
        core.set_app_options(AppOptions { is_private: true, ..core.app_options().unwrap() }).unwrap();
        view("e");
        assert_eq!(viewed_ids(), "b");
        for n in 0..MAX_VIEWED + 5 {
            core.set_app_options(AppOptions { is_private: false, ..core.app_options().unwrap() }).unwrap();
            view(&format!("many {n}"));
        }
        assert_eq!(core.viewed_series(tracker()).unwrap().len(), MAX_VIEWED);
        core.remove_viewed_series(tracker(), None).unwrap();
        assert_eq!(viewed_ids(), "");
    }

    #[test]
    fn built_in_tracker_lists_viewed_series_of_all_trackers() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.store.save_tracker("test", "1", "", "", "").unwrap();
        core.record_view("test", item("a")).unwrap();
        core.record_view(BUILT_IN, item("b")).unwrap();
        let viewed_ids = |tracker: &str| { let mut ids: Vec<_> = core.viewed_series(tracker.into()).unwrap().into_iter().map(|v| v.item.id).collect(); ids.sort(); ids };
        assert_eq!(viewed_ids(BUILT_IN), ["@test/a", "b"]);
        assert_eq!(viewed_ids("test"), ["a"]);
        core.remove_viewed_series(BUILT_IN.into(), Some("@test/a".into())).unwrap();
        assert_eq!((viewed_ids(BUILT_IN), viewed_ids("test").len()), (vec!["b".to_owned()], 0));
        core.record_view("test", item("a")).unwrap();
        core.remove_viewed_series(BUILT_IN.into(), None).unwrap();
        assert_eq!((viewed_ids(BUILT_IN).len(), viewed_ids("test").len()), (0, 0));
    }

    #[test]
    fn views_stored_with_the_built_in_tracker_belong_to_their_own_tracker() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.store.save_tracker("test", "1", "", "", "").unwrap();
        let views = ["@test/a", "@test/b", "@test/c", "@test/d", "@gone/e", "f"].map(|id| ViewedSeries { item: item(id), viewed_at: 5 });
        core.save_viewed(BUILT_IN, &views).unwrap();
        core.record_view("test", item("d")).unwrap();
        let viewed_ids = || core.viewed_series(BUILT_IN.into()).unwrap().into_iter().map(|v| v.item.id).collect::<Vec<_>>();
        assert_eq!(viewed_ids(), ["@test/d", "f", "@test/a", "@test/b", "@test/c"], "each one once, and none of a removed tracker");
        core.add_category("test".into(), "Mine".into()).unwrap();
        core.set_category_membership("test".into(), "Mine".into(), vec!["a".into()], true).unwrap();
        core.set_category_rule("test".into(), "Mine".into(), crate::CategoryRule::Locked).unwrap();
        core.set_series_options("test".into(), "b".into(), SeriesOptions { is_private: true, ..Default::default() }).unwrap();
        assert_eq!(viewed_ids(), ["@test/d", "f", "@test/c"]);
        core.remove_viewed_series(BUILT_IN.into(), Some("@test/d".into())).unwrap();
        assert_eq!(viewed_ids(), ["f", "@test/c"]);
    }

    #[test]
    fn private_series_are_not_listed_as_viewed() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        for id in ["a", "b", "c"] {
            core.record_view("test", item(id)).unwrap();
        }
        let viewed_ids = || core.viewed_series(tracker()).unwrap().into_iter().map(|v| v.item.id).collect::<String>();
        core.set_series_options(tracker(), "a".into(), SeriesOptions { is_private: true, ..Default::default() }).unwrap();
        assert_eq!(viewed_ids(), "cb");
        core.store.add_mature("test", &["b"]).unwrap();
        assert_eq!(viewed_ids(), "cb");
        core.set_app_options(AppOptions { hides_mature_reading: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!(viewed_ids(), "c");
        futures::executor::block_on(core.remove_tracker(tracker())).unwrap();
        assert_eq!(viewed_ids(), "", "a removed tracker has no viewed series");
    }
}
