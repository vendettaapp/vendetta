//! Lists that are checked in the background for series that weren't in them before, for notifications: the works of followed authors,
//! saved searches, and the sequels of completed series.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::hidden_series::ListContext;
use super::recommendations::SeenSeries;
use super::search_history::SavedSearch;
use crate::all_sources::{BUILT_IN, listed_item};
use crate::library::new_chapters::NewChapters;
use crate::library::privacy::{Disclosure, PrivacyRules, Surface};
use crate::log::LogArea;
use crate::model::SeriesItem;
use crate::store::{is_within, now};
use crate::t;
use crate::texts::Text;
use crate::{CoreError, Result, Vendetta, describe_error};

pub(super) const DAY_SECONDS: i64 = 24 * 3600;
/// The number of days for which a series is listed as new.
const NEW_DAYS: i64 = 30;
/// Few at a time, because the system stops the app if a check takes long.
const LISTS_PER_CHECK: usize = 2;
/// The number of pages of a search that are read at first, so that a series that only moved up doesn't count as new later.
const FIRST_SEARCH_PAGES: usize = 3;
const DAYS_BETWEEN_SEQUEL_CHECKS: i64 = 14;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct WatchedList {
    /// `None` until the first check, whose series don't count as new.
    #[serde(rename = "known")]
    pub known_ids: Option<Vec<String>>,
    #[serde(rename = "new")]
    pub new_series: Vec<NewSeries>,
    #[serde(rename = "askedAt")]
    pub checked_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NewSeries {
    pub item: SeriesItem,
    pub found_at: i64,
    /// Whether there was a notification about it.
    #[serde(default, rename = "isTold")]
    pub is_notified: bool,
}

impl WatchedList {
    pub fn record(&mut self, items: Vec<SeriesItem>, now: i64) {
        let is_first_check = self.known_ids.is_none();
        let known_ids = self.known_ids.get_or_insert_default();
        for item in items {
            if !known_ids.contains(&item.id) {
                known_ids.push(item.id.clone());
                if !is_first_check {
                    self.new_series.push(NewSeries { item, found_at: now, is_notified: false });
                }
            }
        }
        self.new_series.retain(|s| now - s.found_at < NEW_DAYS * DAY_SECONDS);
        self.checked_at = now;
    }
    pub fn unnotified(&self) -> Vec<SeriesItem> {
        self.new_series.iter().filter(|s| !s.is_notified).map(|s| s.item.clone()).collect()
    }
    pub fn mark_notified(&mut self) {
        self.new_series.iter_mut().for_each(|s| s.is_notified = true);
    }
}

type WatchedLists = BTreeMap<String, WatchedList>;

fn searches_key(tracker: &str) -> String {
    format!("watched-searches:{tracker}")
}
fn sequels_key(tracker: &str) -> String {
    format!("watched-sequels:{tracker}")
}
/// Another search under the same name starts anew. Converted to a value first, which sorts the filters.
fn search_id(search: &SavedSearch) -> Result<String> {
    Ok(serde_json::to_value((&search.query, &search.filters)).map_err(CoreError::internal)?.to_string())
}

impl Vendetta {
    fn watched_lists(&self, key: &str) -> Result<WatchedLists> {
        Ok(self.store.setting(key)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    fn save_watched_lists(&self, key: &str, lists: &WatchedLists) -> Result<()> {
        let text = serde_json::to_string(lists).map_err(CoreError::internal)?;
        self.store.set_setting(key, Some(text.as_str()).filter(|_| !lists.is_empty()))
    }
    fn watched_searches(&self, tracker: &str) -> Result<Vec<(String, SavedSearch)>> {
        self.search_history(tracker.to_owned())?.saved.into_iter().filter(|s| s.notifies_new_series).map(|s| Ok((search_id(&s)?, s))).collect()
    }

    /// Looks for new results of the saved searches that the user wants to hear of, once a day.
    pub(crate) async fn check_saved_searches(&self, tracker: &str) -> Result<()> {
        let (searches, key) = (self.watched_searches(tracker)?, searches_key(tracker));
        let (ids, lists): (HashSet<_>, _) = (searches.iter().map(|(id, _)| id.clone()).collect(), self.watched_lists(&key)?);
        let mut due: Vec<_> = searches.into_iter().map(|(id, search)| (lists.get(&id).map_or(0, |l| l.checked_at), id, search)).filter(|(at, ..)| !is_within(*at, DAY_SECONDS)).collect();
        due.sort_by_key(|(at, ..)| *at);
        for (_, id, search) in due.into_iter().take(LISTS_PER_CHECK) {
            let page_count = if lists.get(&id).is_none_or(|l| l.known_ids.is_none()) { FIRST_SEARCH_PAGES } else { 1 };
            let items = self.fetch_search_items(tracker, search, page_count).await;
            if !self.record_check(&key, id, &ids, items)? {
                break;
            }
        }
        Ok(())
    }
    async fn fetch_search_items(&self, tracker: &str, search: SavedSearch, page_count: usize) -> Result<Vec<SeriesItem>> {
        let (mut items, mut cursor) = (vec![], None);
        for _ in 0..page_count {
            let page = self.load_search_results(tracker.to_owned(), search.query.clone(), search.filters.clone(), cursor.clone()).await?;
            items.extend(page.items);
            if page.cursor.is_none() || page.cursor == cursor {
                break;
            }
            cursor = page.cursor;
        }
        Ok(items)
    }

    /// Looks for new sequels of the series that the user completed last.
    pub(crate) async fn check_sequels(&self, tracker: &str) -> Result<()> {
        let (completed, key) = (self.series_with_sequels(tracker)?, sequels_key(tracker));
        let (ids, lists): (HashSet<_>, _) = (completed.iter().map(|c| c.id.clone()).collect(), self.watched_lists(&key)?);
        let mut due: Vec<_> = completed.into_iter().map(|c| (lists.get(&c.id).map_or(0, |l| l.checked_at), c)).filter(|(at, _)| !is_within(*at, DAYS_BETWEEN_SEQUEL_CHECKS * DAY_SECONDS)).collect();
        due.sort_by_key(|(at, _)| *at);
        for (_, series) in due.into_iter().take(LISTS_PER_CHECK) {
            let items = self.fetch_sequels(&series.owner, &series.series).await;
            if !self.record_check(&key, series.id, &ids, items)? {
                break;
            }
        }
        Ok(())
    }

    /// Saves the result of one check, and removes the lists that aren't in `ids`. Returns whether it makes sense to check other lists of the tracker
    /// now. A list with an error of its own counts as checked, so that it doesn't block the others.
    fn record_check(&self, key: &str, id: String, ids: &HashSet<String>, items: Result<Vec<SeriesItem>>) -> Result<bool> {
        // Loaded only now, because the user may have seen the notifications about the others during the request.
        let mut lists = self.watched_lists(key)?;
        lists.retain(|id, _| ids.contains(id));
        let list = lists.entry(id).or_default();
        match items {
            Ok(items) => list.record(items, now()),
            Err(e) => {
                self.platform.log_warning(LogArea::Trackers, format!("Couldn't look for new series in a list: {}", e.log_text()));
                if !describe_error(e).is_item_specific {
                    return Ok(false);
                }
                list.checked_at = now();
            }
        }
        self.save_watched_lists(key, &lists)?;
        Ok(true)
    }

    /// New results of saved searches and new sequels that there was no notification about yet, until `mark_new_series_notified`.
    /// A series that is both is listed as a sequel only.
    pub(crate) fn unnotified_series(&self, tracker: &str) -> Result<Vec<NewChapters>> {
        let (rules, seen) = (self.privacy_rules()?, SeenSeries::new(&self.library(tracker.to_owned())?));
        let (searches, sequels) = (self.watched_lists(&searches_key(tracker))?, self.watched_lists(&sequels_key(tracker))?);
        let mut found: Vec<NewChapters> = vec![];
        for series in self.series_with_sequels(tracker)? {
            let Some(list) = sequels.get(&series.id) else { continue };
            for item in self.prepare_for_display(&series.owner, ListContext::OnPage, list.unnotified())? {
                let item = if series.owner == tracker { item } else { listed_item(&series.owner, item) };
                if !seen.contains(&item) && found.iter().all(|other| other.item.id != item.id) {
                    found.push(self.notification(&rules, tracker, item, t::for_you::follows(&series.title), t::news::A_SEQUEL));
                }
            }
        }
        for (id, search) in self.watched_searches(tracker)? {
            let Some(list) = searches.get(&id) else { continue };
            let mut new = self.prepare_for_display(tracker, ListContext::InSearch, list.unnotified())?;
            new.retain(|item| !seen.contains(item) && found.iter().all(|other| other.item.id != item.id));
            // One notification for all of them.
            let text = match new.len() {
                0 => continue,
                1 => t::news::in_search(&search.name),
                count => t::news::in_search_with_more((count - 1) as u64, &search.name),
            };
            found.push(self.notification(&rules, tracker, new.remove(0), text, t::news::IN_A_SAVED_SEARCH));
        }
        Ok(found)
    }
    pub(crate) fn mark_new_series_notified(&self, tracker: &str) -> Result<()> {
        for key in [searches_key(tracker), sequels_key(tracker)] {
            let mut lists = self.watched_lists(&key)?;
            if lists.values().any(|l| !l.unnotified().is_empty()) {
                lists.values_mut().for_each(WatchedList::mark_notified);
                self.save_watched_lists(&key, &lists)?;
            }
        }
        Ok(())
    }
    /// About a series that the library doesn't have. `unnamed` is for when names stay out of notifications.
    pub(super) fn notification(&self, rules: &PrivacyRules, tracker: &str, item: SeriesItem, text: String, unnamed: Text) -> NewChapters {
        match self.disclosure(rules, Surface::Notification, tracker, &item) {
            Disclosure::Named { cover } => NewChapters { title: item.title.clone(), text, cover, latest_chapter: None, item },
            Disclosure::Hidden | Disclosure::Unnamed => NewChapters { title: t::news::NEW_SERIES.get().into(), text: unnamed.get().into(), cover: None, latest_chapter: None, item },
        }
    }
}

#[uniffi::export]
impl Vendetta {
    /// Turns notifications about new results of a saved search on or off. The built-in tracker has none, because its searches ask many sources.
    pub fn set_search_notifications(&self, tracker: String, name: String, is_on: bool) -> Result<()> {
        self.update_search_history(&tracker, |history| {
            history.saved.iter_mut().filter(|s| s.name == name).for_each(|s| s.notifies_new_series = is_on && tracker != BUILT_IN);
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use futures_executor::block_on;
    use serde_json::json;

    use super::*;
    use crate::tests::Fixture;
    use crate::{Tracking, TrackingStatus};

    const PLUGIN: &str = "
        const item = (id) => ({ id, title: `Title ${id}`, relationKind: id.startsWith('prequel') ? 'prequel' : 'sequel' });
        export default {
            search: { query: (query, filters, cursor) => cursor ? { items: ['c'].map(item) } : { items: RESULTS.map(item), cursor: 'more' } },
            series: (id) => ({ id, title: `Title ${id}`, related: RELATED.map(item) }),
        }";

    fn tracker() -> String {
        "test".into()
    }
    fn published(results: &str, related: &str) -> String {
        PLUGIN.replace("RESULTS", results).replace("RELATED", related)
    }

    #[test]
    fn new_results_and_sequels_are_reported_once() {
        let fixture = Fixture::with(&published("['a', 'b']", "['prequel', 's1']"));
        let core = fixture.open();
        let completed = SeriesItem { id: "done".into(), title: "Done".into(), ..Default::default() };
        core.set_tracking(tracker(), completed, Some(Tracking { status: TrackingStatus::Completed, ..Default::default() })).unwrap();
        for name in ["Mine", "Quiet"] {
            core.save_search(tracker(), SavedSearch { name: name.into(), query: name.into(), filters: HashMap::new(), notifies_new_series: false }).unwrap();
        }
        core.set_search_notifications(tracker(), "Mine".into(), true).unwrap();
        core.set_app_options(crate::AppOptions { notifies_new_chapters: true, ..Default::default() }).unwrap();
        let check = |days: i64| {
            for key in [searches_key("test"), sequels_key("test")] {
                let mut lists = core.watched_lists(&key).unwrap();
                lists.values_mut().for_each(|l| l.checked_at -= days * DAY_SECONDS);
                core.save_watched_lists(&key, &lists).unwrap();
            }
            block_on(core.fetch_new_chapters(tracker(), vec![])).unwrap().chapters.into_iter().map(|n| (n.title, n.text)).collect::<Vec<_>>()
        };
        let install = |js: &str, version: &str| {
            fixture.publish_with(js, json!({ "version": version }));
            block_on(core.install_tracker(tracker(), None)).unwrap();
        };
        block_on(core.install_tracker(tracker(), None)).unwrap();
        assert_eq!(check(0), [], "the first check only remembers what is there");

        // `c` was on the second page before.
        install(&published("['s2', 'new', 'c', 'newer', 'a']", "['prequel', 's1', 's2', 'prequel2']"), "1.0.1");
        assert_eq!(check(0), [], "too soon");
        let news = |title: &str, text: &str| (title.to_owned(), text.to_owned());
        assert_eq!(check(1), [news("Title s2", "New in “Mine”, with 2 more")]);
        assert_eq!(check(13), [news("Title s2", "Sequel to Done"), news("Title new", "New in “Mine”, with 1 more")], "a series only once");
        core.mark_new_chapters_notified(tracker()).unwrap();
        assert_eq!(check(14), []);

        // Whoever saves another search under the name doesn't hear of all of its results.
        core.save_search(tracker(), SavedSearch { name: "Mine".into(), query: "other".into(), filters: HashMap::new(), notifies_new_series: false }).unwrap();
        assert!(core.search_history(tracker()).unwrap().saved[0].notifies_new_series, "the choice stays");
        assert_eq!(check(1), []);
    }

    /// A tracker with a watched search and a completed series. Both have something new since the first check.
    fn with_new_series() -> (Fixture, std::sync::Arc<Vendetta>) {
        let fixture = Fixture::with(&published("['a']", "['s1']"));
        let core = fixture.open();
        block_on(core.install_tracker(tracker(), None)).unwrap();
        let completed = SeriesItem { id: "done".into(), title: "Done".into(), ..Default::default() };
        core.set_tracking(tracker(), completed, Some(Tracking { status: TrackingStatus::Completed, ..Default::default() })).unwrap();
        core.save_search(tracker(), SavedSearch { name: "Mine".into(), query: "mine".into(), filters: HashMap::new(), notifies_new_series: false }).unwrap();
        core.set_search_notifications(tracker(), "Mine".into(), true).unwrap();
        check_again(&core);
        fixture.publish_with(&published("['a', 'b']", "['s1', 's2']"), json!({ "version": "1.0.1" }));
        block_on(core.install_tracker(tracker(), None)).unwrap();
        check_again(&core);
        (fixture, core)
    }
    fn make_due(core: &Vendetta) {
        for key in [searches_key("test"), sequels_key("test"), sequels_key(BUILT_IN)] {
            let mut lists = core.watched_lists(&key).unwrap();
            lists.values_mut().for_each(|l| l.checked_at = 0);
            core.save_watched_lists(&key, &lists).unwrap();
        }
    }
    fn check_again(core: &Vendetta) {
        make_due(core);
        block_on(async {
            core.check_saved_searches("test").await.unwrap();
            core.check_sequels("test").await.unwrap();
            core.check_sequels(BUILT_IN).await.unwrap();
        });
    }
    fn unnotified(core: &Vendetta, tracker: &str) -> Vec<String> {
        core.unnotified_series(tracker).unwrap().into_iter().map(|n| n.item.id).collect()
    }

    #[test]
    fn series_seen_during_a_check_are_not_reported_again() {
        let (_fixture, core) = with_new_series();
        assert_eq!(unnotified(&core, "test"), ["s2", "b"]);
        make_due(&core);
        block_on(async {
            let mut checks = std::pin::pin!(async { futures_util::join!(core.check_saved_searches("test"), core.check_sequels("test")) });
            // The plugin runs in a thread of its own, which can be done by now.
            let result = futures_util::poll!(checks.as_mut());
            core.mark_new_series_notified("test").unwrap();
            let result = if let std::task::Poll::Ready(result) = result { result } else { checks.await };
            result.0.unwrap();
        });
        assert_eq!(unnotified(&core, "test"), [""; 0]);
    }

    #[test]
    fn all_sources_reports_no_sequels_of_muted_series_or_in_the_library() {
        let (_fixture, core) = with_new_series();
        assert_eq!(unnotified(&core, BUILT_IN), ["@test/s2"]);
        let mute = |is_muted| core.set_series_options(tracker(), "done".into(), crate::SeriesOptions { is_muted, ..Default::default() }).unwrap();
        mute(true);
        assert_eq!(unnotified(&core, BUILT_IN), [""; 0]);
        mute(false);
        let sequel = SeriesItem { id: "s2".into(), title: "Another Title".into(), ..Default::default() };
        core.set_tracking(tracker(), sequel, Some(Tracking::default())).unwrap();
        assert_eq!(unnotified(&core, BUILT_IN), [""; 0]);
    }
}
