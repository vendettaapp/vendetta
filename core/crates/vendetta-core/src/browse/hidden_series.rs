//! Removes the series that the user doesn't want to see from the lists of trackers.

use std::collections::{HashMap, HashSet};

use crate::comments::filters::{contains_word, normalize};
use crate::model::{Component, FilterValue, Page, PageRef, SearchResults, SectionContent, SeriesItem, SeriesPage};
use crate::series::custom_covers::ApplyDetails;
use crate::settings::layers::{SeriesKind, detect_kind};
use crate::settings::options::LibraryInLists;
use crate::{CachedPage, CachedSection, CachedSeries, Result, TrackingStatus, Vendetta, t};

pub(crate) struct HiddenSeries {
    genres: HashSet<String>,
    kinds: Vec<SeriesKind>,
    /// Each word as the user typed it, and in the form that is compared.
    words: Vec<(String, String)>,
    /// The series that the user marked as not interested.
    ignored: HashSet<String>,
    /// Whether each series of the library is hidden as well. Those that aren't hidden are shown whatever the other settings are.
    library: HashMap<String, bool>,
}
impl HiddenSeries {
    /// Why the series is hidden, or nothing if it is shown.
    fn reason(&self, item: &SeriesItem) -> Option<String> {
        if let Some(is_hidden) = self.library.get(&item.id) {
            return is_hidden.then(|| t::hiding::REASON_LIBRARY.get().into());
        }
        if self.ignored.contains(&item.id) {
            return Some(t::hiding::REASON_USER.get().into());
        }
        if let Some(kind) = self.kinds.iter().find(|kind| detect_kind(item) == Some(**kind)) {
            return Some(t::hiding::reason_kind(kind.label()));
        }
        if let Some(genre) = item.genres.iter().find(|genre| self.genres.contains(&genre_key(genre))) {
            return Some(t::hiding::reason_genre(genre));
        }
        if self.words.is_empty() {
            return None;
        }
        let titles = item.titles.iter().flat_map(|titles| [&titles.english, &titles.romanized, &titles.original]).flatten();
        let texts: Vec<_> = [&item.title].into_iter().chain(&item.original_title).chain(&item.other_titles).chain(titles).chain(&item.authors).map(|text| normalize(text)).collect();
        let (word, _) = self.words.iter().find(|(_, normalized)| texts.iter().any(|text| contains_word(text, normalized)))?;
        Some(t::hiding::reason_word(word))
    }
    /// Removes the hidden series from the list and returns them, each with the reason as its note.
    fn take_from(&self, items: &mut Vec<SeriesItem>) -> Vec<SeriesItem> {
        items.extract_if(.., |item| match self.reason(item) {
            Some(reason) => {
                item.note = Some(reason);
                true
            }
            None => false,
        }).map(SeriesItem::with_caption).collect()
    }
}

/// Where a list of series is shown, because different settings apply to different places.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ListContext {
    /// Lists that belong to a series or a person are always complete.
    WithSeries,
    OnPage,
    InSearch,
}
impl ListContext {
    pub fn on(page: &PageRef) -> Self {
        if ["series", "person", "character", "franchise"].contains(&page.id.as_str()) { Self::WithSeries } else { Self::OnPage }
    }
}

impl LibraryInLists {
    fn hides(self, status: TrackingStatus) -> bool {
        match self {
            Self::Shown => false,
            Self::NotDropped => status == TrackingStatus::Dropped,
            Self::NotFinished => matches!(status, TrackingStatus::Dropped | TrackingStatus::Completed),
            Self::Hidden => true,
        }
    }
}

/// Filters name genres by an id such as "slice-of-life", so genres are compared without spaces and case.
pub(super) fn genre_key(genre: &str) -> String {
    genre.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Vendetta {
    /// Applies the user's covers and titles, and removes the series that the user hides.
    pub(crate) fn prepare_for_display<T: ApplyDetails + RemoveHidden>(&self, tracker: &str, context: ListContext, value: T) -> Result<T> {
        let mut value = self.with_display_details(tracker, value)?;
        if let Some(hidden) = self.hidden_series(tracker, context, &HashMap::new())? {
            value.remove_hidden(&hidden);
        }
        Ok(value)
    }
    pub(crate) fn hidden_series(&self, tracker: &str, context: ListContext, filters: &HashMap<String, FilterValue>) -> Result<Option<HiddenSeries>> {
        let options = self.app_options()?;
        let hides_library = context == ListContext::InSearch && options.hides_library_in_search;
        // Search has a setting of its own.
        let library_filter = if context == ListContext::OnPage { options.library_in_lists } else { LibraryInLists::Shown };
        let mut genres: HashSet<_> = options.hidden_genres.get(tracker).into_iter().flatten().map(|g| genre_key(g)).collect();
        // A genre that the user searches for isn't hidden.
        for value in filters.values() {
            if let FilterValue::MultiSelect { include, .. } = value {
                let searched: HashSet<_> = include.iter().map(|g| genre_key(g)).collect();
                genres.retain(|g| !searched.contains(g));
            }
        }
        let words: Vec<_> = options.hidden_words.into_iter().map(|word| (word.clone(), normalize(&word))).collect();
        let kinds = options.hidden_kinds;
        let ignored: HashSet<_> = self.ignored_ids(tracker)?;
        if genres.is_empty() && kinds.is_empty() && words.is_empty() && ignored.is_empty() && !hides_library && library_filter == LibraryInLists::Shown {
            return Ok(None);
        }
        let library = self.store.cached_library(tracker)?.entries.iter().map(|e| (e.item.id.clone(), hides_library || library_filter.hides(e.tracking.status))).collect();
        Ok(Some(HiddenSeries { genres, kinds, words, ignored, library }))
    }
}

pub(crate) trait RemoveHidden {
    fn remove_hidden(&mut self, hidden: &HiddenSeries);
}
impl RemoveHidden for Vec<SeriesItem> {
    fn remove_hidden(&mut self, hidden: &HiddenSeries) {
        hidden.take_from(self);
    }
}
impl RemoveHidden for Component {
    fn remove_hidden(&mut self, hidden: &HiddenSeries) {
        self.series_lists_mut().into_iter().for_each(|items| drop(hidden.take_from(items)));
    }
}
impl RemoveHidden for SearchResults {
    fn remove_hidden(&mut self, hidden: &HiddenSeries) {
        self.hidden = hidden.take_from(&mut self.items);
    }
}
impl RemoveHidden for SectionContent {
    fn remove_hidden(&mut self, hidden: &HiddenSeries) {
        self.hidden = self.component.series_lists_mut().into_iter().flat_map(|items| hidden.take_from(items)).collect();
        // Below a row of covers there is no place to say how many are hidden.
        if !matches!(&self.component, Component::Series(set) if set.layout.is_vertical()) {
            self.hidden.clear();
        }
    }
}
impl RemoveHidden for Page {
    fn remove_hidden(&mut self, hidden: &HiddenSeries) {
        self.sections.iter_mut().filter_map(|s| s.component.as_mut()).for_each(|c| c.remove_hidden(hidden));
    }
}
macro_rules! screen {
    ($($type:ident . $field:ident),+) => {$(
        impl RemoveHidden for $type {
            fn remove_hidden(&mut self, hidden: &HiddenSeries) {
                self.$field.remove_hidden(hidden);
            }
        }
    )+};
}
screen!(SeriesPage.page, CachedPage.value, CachedSection.value, CachedSeries.value);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppOptions;
    use crate::model::SeriesLayout;
    use crate::tests::Fixture;
    use serde_json::json;

    #[test]
    fn hides_genres_except_for_series_in_the_library() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let list = || serde_json::from_value::<SearchResults>(json!({ "items": [
            { "id": "a", "title": "A", "genres": ["Slice of Life"] },
            { "id": "b", "title": "B", "genres": ["Slice of Life", "Drama"] },
            { "id": "c", "title": "C", "genres": ["Drama"] },
        ] })).unwrap();
        let ids = |r: SearchResults| r.items.into_iter().map(|i| i.id).collect::<String>();
        let tracking = serde_json::from_value(json!({ "status": "reading" })).unwrap();
        core.set_tracking(tracker(), list().items.remove(1), Some(tracking)).unwrap();
        assert_eq!(ids(core.prepare_for_display("test", ListContext::OnPage, list()).unwrap()), "abc");

        let hidden_genres = HashMap::from([(tracker(), vec!["Slice of Life".to_owned()])]);
        core.set_app_options(AppOptions { hidden_genres, hides_library_in_search: true, ..core.app_options().unwrap() }).unwrap();
        assert_eq!(ids(core.prepare_for_display("test", ListContext::OnPage, list()).unwrap()), "bc", "series of the library stay on pages");
        core.set_series_ignored(tracker(), list().items.remove(2), true).unwrap();
        assert_eq!(ids(core.prepare_for_display("test", ListContext::OnPage, list()).unwrap()), "b");
        assert_eq!(core.ignored_series(tracker()).unwrap().len(), 1);
        core.set_series_ignored(tracker(), list().items.remove(2), false).unwrap();
        let search = |include: &[&str]| {
            let filters = HashMap::from([("g".to_owned(), FilterValue::MultiSelect { include: include.iter().map(|s| (*s).to_owned()).collect(), exclude: vec![] })]);
            let mut found = list();
            found.remove_hidden(&core.hidden_series("test", ListContext::InSearch, &filters).unwrap().unwrap());
            ids(found)
        };
        assert_eq!((search(&[]), search(&["slice-of-life"])), ("c".to_owned(), "ac".to_owned()));
    }

    #[test]
    fn hides_kinds_and_words_and_says_why() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let list = || serde_json::from_value::<SearchResults>(json!({ "items": [
            { "id": "a", "title": "Blue Gate", "country": "KR", "note": "5 readers" },
            { "id": "b", "title": "Reborn", "kind": "Manhua" },
            { "id": "c", "title": "Gatekeeper", "otherTitles": ["Another World Chef"], "country": "JP" },
            { "id": "d", "title": "Cooking", "authors": ["Mori Aoi"], "country": "JP" },
            { "id": "e", "title": "Unknown" },
            { "id": "f", "title": "Kept World", "country": "KR" },
        ] })).unwrap();
        let tracking = serde_json::from_value(json!({ "status": "reading" })).unwrap();
        core.set_tracking(tracker(), list().items.remove(5), Some(tracking)).unwrap();
        let options = |hidden_kinds, words: &str| AppOptions { hidden_kinds, hidden_words: crate::comments::filters::split_words(words.into()), ..core.app_options().unwrap() };
        core.set_app_options(options(vec![SeriesKind::Manhwa, SeriesKind::Manhua], "gate, WORLD,, mori aoi")).unwrap();
        let results = core.prepare_for_display("test", ListContext::OnPage, list()).unwrap();
        assert_eq!(results.items.iter().map(|i| i.id.as_str()).collect::<String>(), "ef", "a series without a kind and one of the library stay");
        let reasons: Vec<_> = results.hidden.iter().map(|i| (i.id.as_str(), i.caption.default_text.as_deref().unwrap())).collect();
        assert_eq!(reasons, [("a", "Type: Manhwa"), ("b", "Type: Manhua"), ("c", "Blocked word: WORLD"), ("d", "Blocked word: mori aoi")]);
        let hidden_in = |layout| {
            let content = SectionContent::new(Component::series(layout, list().items), None);
            core.prepare_for_display("test", ListContext::OnPage, content).unwrap().hidden.len()
        };
        assert_eq!((hidden_in(SeriesLayout::Rail), hidden_in(SeriesLayout::Grid)), (0, 4));
        core.set_app_options(options(vec![], "")).unwrap();
        assert_eq!(core.prepare_for_display("test", ListContext::OnPage, list()).unwrap(), core.with_display_details("test", list()).unwrap());
    }

    #[test]
    fn hides_finished_series_except_on_series_pages() {
        let (fixture, tracker) = (Fixture::new(), || "test".to_owned());
        let core = fixture.open();
        let items = ["reading", "completed", "dropped", "new"].map(|id| json!({ "id": id, "title": id }));
        let list = || serde_json::from_value::<SearchResults>(json!({ "items": items })).unwrap();
        for item in list().items.into_iter().filter(|i| i.id != "new") {
            let tracking = serde_json::from_value(json!({ "status": item.id })).unwrap();
            core.set_tracking(tracker(), item, Some(tracking)).unwrap();
        }
        let ids = |library_in_lists, context| {
            core.set_app_options(AppOptions { library_in_lists, ..core.app_options().unwrap() }).unwrap();
            core.prepare_for_display("test", context, list()).unwrap().items.into_iter().map(|i| i.id).collect::<Vec<_>>()
        };
        assert_eq!(ids(LibraryInLists::Shown, ListContext::OnPage).len(), 4);
        assert_eq!(ids(LibraryInLists::NotDropped, ListContext::OnPage), ["reading", "completed", "new"]);
        assert_eq!(ids(LibraryInLists::NotFinished, ListContext::OnPage), ["reading", "new"]);
        assert_eq!(ids(LibraryInLists::Hidden, ListContext::OnPage), ["new"]);
        assert_eq!(ids(LibraryInLists::Hidden, ListContext::InSearch).len(), 4);
        for id in ["series", "person"] {
            assert_eq!(ids(LibraryInLists::Hidden, ListContext::on(&PageRef { id: id.into(), title: None, params: HashMap::new() })).len(), 4);
        }
    }
}
