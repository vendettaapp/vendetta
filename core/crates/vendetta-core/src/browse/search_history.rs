//! The search history and the saved searches.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::all_sources::BUILT_IN;
use crate::browse::filters::{active_filters, active_filters_of};
use crate::model::{Filter, FilterValue};
use crate::{CoreError, Result, Vendetta};

const MAX_RECENT: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SavedSearch {
    pub name: String,
    pub query: String,
    #[serde(default)]
    pub filters: HashMap<String, FilterValue>,
    /// Whether the user hears of series that weren't among the results before.
    #[serde(default, rename = "notifiesNew")]
    #[uniffi(default = false)]
    pub notifies_new_series: bool,
}

/// A search from the history.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct RecentSearch {
    /// The query, or the chosen filters if there was no query.
    pub title: String,
    /// The filters that were chosen along with the query.
    pub detail: Option<String>,
    pub query: String,
    pub filters: HashMap<String, FilterValue>,
}
impl RecentSearch {
    fn from_query(query: String) -> Self {
        Self { title: query.clone(), query, ..Default::default() }
    }
    /// Whether both look the same in the list. The sort order, for example, isn't part of the title.
    fn has_same_label(&self, other: &Self) -> bool {
        (&self.title, &self.detail, &self.query) == (&other.title, &other.detail, &other.query)
    }
}

/// Versions up to 0.1.1 stored only the queries.
fn deserialize_recent<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Vec<RecentSearch>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StoredSearch {
        Words(String),
        Search(RecentSearch),
    }
    let all = Vec::<StoredSearch>::deserialize(deserializer)?;
    Ok(all.into_iter().map(|stored| match stored {
        StoredSearch::Words(query) => RecentSearch::from_query(query),
        StoredSearch::Search(search) => search,
    }).collect())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct SearchHistory {
    /// Newest first.
    #[serde(deserialize_with = "deserialize_recent")]
    pub recent: Vec<RecentSearch>,
    /// In the order they were saved.
    pub saved: Vec<SavedSearch>,
    /// The name of the saved search that the search screen opens with.
    #[serde(rename = "start")]
    pub default_name: Option<String>,
}
#[uniffi::export]
impl SearchHistory {
    /// The saved search that the search screen opens with.
    pub fn default_search(&self) -> Option<SavedSearch> {
        self.saved.iter().find(|s| Some(&s.name) == self.default_name.as_ref()).cloned()
    }
}

impl SearchHistory {
    /// Adds older searches after the existing ones.
    pub(crate) fn add_recent(&mut self, older: Vec<RecentSearch>) {
        for search in older {
            if !self.recent.iter().any(|r| r.has_same_label(&search)) {
                self.recent.push(search);
            }
        }
        self.recent.truncate(MAX_RECENT);
    }
}

pub(crate) fn key(tracker: &str) -> String {
    format!("searches:{tracker}")
}

#[uniffi::export]
impl Vendetta {
    pub fn search_history(&self, tracker: String) -> Result<SearchHistory> {
        let mut history: SearchHistory = self.store.setting(&key(&tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        // Older versions could store the same search twice.
        let recent = std::mem::take(&mut history.recent);
        history.add_recent(recent);
        Ok(history)
    }
    /// Records a search in which the user opened a result. `available` are the filters that could be chosen. Nothing is recorded while
    /// reading privately.
    pub fn add_recent_search(&self, tracker: String, query: String, filters: HashMap<String, FilterValue>, available: Vec<Filter>) -> Result<()> {
        if self.app_options()?.is_private {
            return Ok(());
        }
        // The filter for the source is shown apart from the others.
        let source = available.first().filter(|_| tracker == BUILT_IN).map(|f| active_filters_of(f, &filters)).unwrap_or_default();
        let labels: Vec<_> = source.into_iter().chain(active_filters(available, filters.clone())).map(|filter| filter.text).collect();
        let (query, labels) = (query.trim().to_owned(), labels.join(" · "));
        let search = match (query.is_empty(), labels.is_empty()) {
            (true, true) => return Ok(()),
            (true, false) => RecentSearch { title: labels, detail: None, query, filters },
            (false, _) => RecentSearch { detail: Some(labels).filter(|l| !l.is_empty()), filters, ..RecentSearch::from_query(query) },
        };
        self.update_search_history(&tracker, |s| {
            // Only the last filters are kept for the same query.
            s.recent.retain(|r| search.query.is_empty() || r.query.to_lowercase() != search.query.to_lowercase());
            let older = std::mem::replace(&mut s.recent, vec![search]);
            s.add_recent(older);
        })
    }
    /// Removes one search from the history, or all of them if `search` is `None`.
    pub fn remove_recent_search(&self, tracker: String, search: Option<RecentSearch>) -> Result<()> {
        self.update_search_history(&tracker, |s| s.recent.retain(|r| search.as_ref().is_some_and(|search| r != search)))
    }
    /// Replaces a saved search with the same name, except whether there are notifications.
    pub fn save_search(&self, tracker: String, search: SavedSearch) -> Result<()> {
        self.update_search_history(&tracker, |s| match s.saved.iter_mut().find(|saved| saved.name == search.name) {
            Some(saved) => *saved = SavedSearch { notifies_new_series: saved.notifies_new_series, ..search },
            None => s.saved.push(search),
        })
    }
    pub fn remove_saved_search(&self, tracker: String, name: String) -> Result<()> {
        self.update_search_history(&tracker, |s| {
            s.saved.retain(|saved| saved.name != name);
            s.default_name = s.default_name.take().filter(|default_name| *default_name != name);
        })
    }
    /// Sets the saved search that the search screen opens with. With `None` it opens empty.
    pub fn set_default_search(&self, tracker: String, name: Option<String>) -> Result<()> {
        self.update_search_history(&tracker, |s| s.default_name = name)
    }
}
impl Vendetta {
    pub(crate) fn update_search_history(&self, tracker: &str, change: impl FnOnce(&mut SearchHistory)) -> Result<()> {
        let mut history = self.search_history(tracker.to_owned())?;
        change(&mut history);
        self.store.set_setting(&key(tracker), Some(&serde_json::to_string(&history).map_err(CoreError::internal)?))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::FilterOption;
    use crate::tests::Fixture;

    #[test]
    fn stores_recent_and_saved_searches() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let option = |id: &str, title: &str| FilterOption { id: id.into(), title: title.into(), group: None };
        let available = || vec![
            Filter::Select { id: "sort".into(), title: "Sort".into(), options: vec![option("new", "New")] },
            Filter::Select { id: "type".into(), title: "Type".into(), options: vec![option("1", "Manga"), option("2", "Manhwa")] },
        ];
        let select = |id: &str, value: &str| HashMap::from([(id.to_owned(), FilterValue::Select { value: value.into() })]);
        let remember = |query: &str, filters| core.add_recent_search(tracker(), query.into(), filters, available()).unwrap();
        let recent = || core.search_history(tracker()).unwrap().recent.into_iter().map(|r| (r.title, r.detail)).collect::<Vec<_>>();
        let (without_filters, with_manga) = (|w: &str| (w.to_owned(), None::<String>), |w: &str| (w.to_owned(), Some("Manga".to_owned())));
        // Stored by a version that didn't keep the filters.
        core.store.set_setting(&key("test"), Some(r#"{"recent":["Old"]}"#)).unwrap();
        for query in ["solo", " ", "Tower", "Solo "] {
            remember(query, HashMap::new());
        }
        assert_eq!(recent(), ["Solo", "Tower", "Old"].map(without_filters));
        remember("", select("sort", "new"));
        remember("", select("type", "2"));
        remember("tower", select("type", "1"));
        remember("", select("type", "2"));
        assert_eq!(recent(), [without_filters("Manhwa"), with_manga("tower"), without_filters("Solo"), without_filters("Old")]);
        let latest = core.search_history(tracker()).unwrap().recent.remove(0);
        assert_eq!((latest.query.as_str(), &latest.filters), ("", &select("type", "2")));
        core.remove_recent_search(tracker(), Some(latest)).unwrap();
        assert_eq!(recent(), [with_manga("tower"), without_filters("Solo"), without_filters("Old")]);
        let sorted = |by: &str| [select("type", "2"), select("sort", by)].into_iter().flatten().collect::<HashMap<_, _>>();
        remember("", sorted("new"));
        remember("", sorted("old"));
        assert_eq!(recent(), [without_filters("Manhwa"), with_manga("tower"), without_filters("Solo"), without_filters("Old")], "both would look the same");
        assert_eq!(core.search_history(tracker()).unwrap().recent[0].filters, sorted("old"), "the last one counts");
        // Stored by a version that kept the same search twice.
        let twice = |by: &str| json!({ "title": "Manhwa", "query": "", "filters": { "sort": { "type": "select", "value": by } } });
        core.store.set_setting(&key("twice"), Some(&json!({ "recent": [twice("new"), twice("old")] }).to_string())).unwrap();
        assert_eq!(core.search_history("twice".into()).unwrap().recent.iter().map(|r| &r.filters).collect::<Vec<_>>(), [&select("sort", "new")]);
        let filters = HashMap::from([("sort".to_owned(), FilterValue::Select { value: "new".into() })]);
        for query in ["", "a"] {
            core.save_search(tracker(), SavedSearch { name: "Mine".into(), query: query.into(), filters: filters.clone(), notifies_new_series: false }).unwrap();
        }
        core.remove_recent_search(tracker(), None).unwrap();
        let history = core.search_history(tracker()).unwrap();
        assert_eq!((history.recent.len(), history.saved.len(), history.saved[0].query.as_str()), (0, 1, "a"));
        core.remove_saved_search(tracker(), "Mine".into()).unwrap();
        assert_eq!(core.search_history(tracker()).unwrap(), SearchHistory::default());
    }

    #[test]
    fn opens_with_the_default_search() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let default_query = || core.search_history(tracker()).unwrap().default_search().map(|s| s.query);
        core.save_search(tracker(), SavedSearch { name: "Mine".into(), query: "tower".into(), filters: HashMap::new(), notifies_new_series: false }).unwrap();
        assert_eq!(default_query(), None);
        core.set_default_search(tracker(), Some("Mine".into())).unwrap();
        assert_eq!(default_query().as_deref(), Some("tower"));
        // A deleted default search isn't restored by a new one with the same name.
        core.remove_saved_search(tracker(), "Mine".into()).unwrap();
        core.save_search(tracker(), SavedSearch { name: "Mine".into(), query: "sea".into(), filters: HashMap::new(), notifies_new_series: false }).unwrap();
        assert_eq!(default_query(), None);
    }
}
