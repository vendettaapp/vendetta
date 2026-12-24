//! What was looked for before, and searches that were kept under a name.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::model::FilterValue;
use crate::{CoreError, Result, Vendetta};

const RECENT: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SavedSearch {
    pub name: String,
    pub query: String,
    #[serde(default)]
    pub filters: HashMap<String, FilterValue>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(default)]
pub struct Searches {
    /// Newest first.
    pub recent: Vec<String>,
    /// In the order they were saved.
    pub saved: Vec<SavedSearch>,
}

pub(crate) fn key(tracker: &str) -> String {
    format!("searches:{tracker}")
}

#[uniffi::export]
impl Vendetta {
    pub fn searches(&self, tracker: String) -> Result<Searches> {
        Ok(self.store.setting(&key(&tracker))?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    /// For a search that led somewhere. Private reading leaves none.
    pub fn remember_search(&self, tracker: String, query: String) -> Result<()> {
        let query = query.trim();
        if query.is_empty() || self.app_options()?.is_private {
            return Ok(());
        }
        self.change_searches(&tracker, |s| {
            s.recent.retain(|q| q.to_lowercase() != query.to_lowercase());
            s.recent.insert(0, query.to_owned());
            s.recent.truncate(RECENT);
        })
    }
    /// Without a query, all recent ones.
    pub fn forget_search(&self, tracker: String, query: Option<String>) -> Result<()> {
        self.change_searches(&tracker, |s| s.recent.retain(|q| query.as_ref().is_some_and(|query| q != query)))
    }
    /// Replaces one of the same name.
    pub fn save_search(&self, tracker: String, search: SavedSearch) -> Result<()> {
        self.change_searches(&tracker, |s| match s.saved.iter_mut().find(|known| known.name == search.name) {
            Some(known) => *known = search,
            None => s.saved.push(search),
        })
    }
    pub fn remove_saved_search(&self, tracker: String, name: String) -> Result<()> {
        self.change_searches(&tracker, |s| s.saved.retain(|known| known.name != name))
    }
}
impl Vendetta {
    fn change_searches(&self, tracker: &str, change: impl FnOnce(&mut Searches)) -> Result<()> {
        let mut searches = self.searches(tracker.to_owned())?;
        change(&mut searches);
        self.store.set_setting(&key(tracker), Some(&serde_json::to_string(&searches).map_err(CoreError::internal)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    #[test]
    fn remembers_searches() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        for query in ["solo", " ", "Tower", "Solo "] {
            core.remember_search(t(), query.into()).unwrap();
        }
        assert_eq!(core.searches(t()).unwrap().recent, ["Solo", "Tower"]);
        core.forget_search(t(), Some("Solo".into())).unwrap();
        assert_eq!(core.searches(t()).unwrap().recent, ["Tower"]);
        let filters = HashMap::from([("sort".to_owned(), FilterValue::Select { value: "new".into() })]);
        for query in ["", "a"] {
            core.save_search(t(), SavedSearch { name: "Mine".into(), query: query.into(), filters: filters.clone() }).unwrap();
        }
        core.forget_search(t(), None).unwrap();
        let now = core.searches(t()).unwrap();
        assert_eq!((now.recent.len(), now.saved.len(), now.saved[0].query.as_str()), (0, 1, "a"));
        core.remove_saved_search(t(), "Mine".into()).unwrap();
        assert_eq!(core.searches(t()).unwrap(), Searches::default());
    }
}
