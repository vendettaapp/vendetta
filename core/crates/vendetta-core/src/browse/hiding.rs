//! Leaves out what the reader doesn't want to see where trackers list series.

use std::collections::{HashMap, HashSet};

use crate::model::{Component, FilterValue, Page, SearchResults, SectionContent, SeriesItem, SeriesPage};
use crate::series::covers::Dress;
use crate::{CachedPage, CachedSection, CachedSeries, Result, Vendetta};

pub(crate) struct Hidden {
    genres: HashSet<String>,
    /// That the reader isn't interested in.
    unwanted: HashSet<String>,
    /// These stay, whatever their genres.
    library: HashSet<String>,
    hides_library: bool,
}
impl Hidden {
    fn has(&self, item: &SeriesItem) -> bool {
        if self.library.contains(&item.id) {
            return self.hides_library;
        }
        if self.unwanted.contains(&item.id) {
            return true;
        }
        item.genres.iter().any(|g| self.genres.contains(&genre_key(g)))
    }
}

/// Filters name genres by an id such as "slice-of-life".
fn genre_key(genre: &str) -> String {
    genre.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Vendetta {
    /// As the reader wants to see it.
    pub(crate) fn shown<T: Dress + Screen>(&self, tracker: &str, value: T) -> Result<T> {
        let mut value = self.dressed(tracker, value)?;
        if let Some(hidden) = self.hidden(tracker, false, &HashMap::new())? {
            value.screen(&hidden);
        }
        Ok(value)
    }
    pub(crate) fn hidden(&self, tracker: &str, is_search: bool, filters: &HashMap<String, FilterValue>) -> Result<Option<Hidden>> {
        let options = self.app_options()?;
        let hides_library = is_search && options.hides_library;
        let mut genres: HashSet<_> = options.hidden_genres.get(tracker).into_iter().flatten().map(|g| genre_key(g)).collect();
        // Whoever looks for one wants to see it.
        for value in filters.values() {
            if let FilterValue::MultiSelect { include, .. } = value {
                let wanted: HashSet<_> = include.iter().map(|g| genre_key(g)).collect();
                genres.retain(|g| !wanted.contains(g));
            }
        }
        let unwanted: HashSet<_> = self.unwanted_ids(tracker)?;
        if genres.is_empty() && unwanted.is_empty() && !hides_library {
            return Ok(None);
        }
        let library = self.store.library(tracker)?.into_iter().map(|e| e.item.id).collect();
        Ok(Some(Hidden { genres, unwanted, library, hides_library }))
    }
}

pub(crate) trait Screen {
    fn screen(&mut self, hidden: &Hidden);
}
impl Screen for Vec<SeriesItem> {
    fn screen(&mut self, hidden: &Hidden) {
        self.retain(|item| !hidden.has(item));
    }
}
impl Screen for Component {
    fn screen(&mut self, hidden: &Hidden) {
        self.lists_mut().into_iter().for_each(|items| items.screen(hidden));
    }
}
impl Screen for Page {
    fn screen(&mut self, hidden: &Hidden) {
        self.sections.iter_mut().filter_map(|s| s.component.as_mut()).for_each(|c| c.screen(hidden));
    }
}
macro_rules! screen {
    ($($type:ident . $field:ident),+) => {$(
        impl Screen for $type {
            fn screen(&mut self, hidden: &Hidden) {
                self.$field.screen(hidden);
            }
        }
    )+};
}
screen!(SectionContent.component, SearchResults.items, SeriesPage.page, CachedPage.value, CachedSection.value, CachedSeries.value);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppOptions;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn hides_genres_but_not_what_is_being_read() {
        let (fixture, t) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let list = || serde_json::from_value::<SearchResults>(json!({ "items": [
            { "id": "a", "title": "A", "genres": ["Slice of Life"] },
            { "id": "b", "title": "B", "genres": ["Slice of Life", "Drama"] },
            { "id": "c", "title": "C", "genres": ["Drama"] },
        ] })).unwrap();
        let ids = |r: SearchResults| r.items.into_iter().map(|i| i.id).collect::<String>();
        let tracking = serde_json::from_value(json!({ "status": "reading" })).unwrap();
        core.set_tracking(t(), list().items.remove(1), Some(tracking)).unwrap();
        assert_eq!(ids(core.shown("test", list()).unwrap()), "abc");

        let hidden_genres = HashMap::from([(t(), vec!["Slice of Life".to_owned()])]);
        core.set_app_options(AppOptions { hidden_genres, hides_library: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!(ids(core.shown("test", list()).unwrap()), "bc", "pages keep the library's");
        core.set_unwanted(t(), list().items.remove(2), true).unwrap();
        assert_eq!(ids(core.shown("test", list()).unwrap()), "b");
        assert_eq!(core.unwanted_series(t()).unwrap().len(), 1);
        core.set_unwanted(t(), list().items.remove(2), false).unwrap();
        let search = |include: &[&str]| {
            let filters = HashMap::from([("g".to_owned(), FilterValue::MultiSelect { include: include.iter().map(|s| (*s).to_owned()).collect(), exclude: vec![] })]);
            let mut found = list();
            found.screen(&core.hidden("test", true, &filters).unwrap().unwrap());
            ids(found)
        };
        assert_eq!((search(&[]), search(&["slice-of-life"])), ("c".to_owned(), "ac".to_owned()));
    }
}
