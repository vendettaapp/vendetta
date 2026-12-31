//! Pages, their sections, and filters.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Choice {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SelectorStyle {
    #[default]
    Tabs,
    Menu,
    /// Separate chips. Tapping the selected one selects the first option again, which isn't shown.
    Chips,
    /// The options are shown as the section's heading.
    Heading,
    /// A search field. The text in it is the selected value. The only option stands for an empty field, and its title is the hint in the
    /// field.
    Search,
}

/// Lets the user switch what a section shows, such as a time range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Selector {
    pub id: String,
    pub options: Vec<Choice>,
    /// The first option is selected if this is missing.
    #[serde(default)]
    pub selected: Option<String>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub style: SelectorStyle,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    /// A count that is shown after the title.
    #[serde(default)]
    pub count: Option<String>,
    /// A color of the theme, for styles that draw a bar in front of headings. Use it for one or two sections on a page.
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub selectors: Vec<Selector>,
    #[serde(default)]
    pub see_all: Option<Action>,
    /// The tab that this section belongs to. Without one, it is above the tabs.
    #[serde(default)]
    pub tab: Option<String>,
    /// An empty component that says what the content will look like. It is shown while the content loads.
    #[serde(default = "placeholders::default_placeholder", with = "placeholders")]
    pub placeholder: Option<Component>,
    /// Content that is already part of the page. Without it, the app calls the plugin's `section` function.
    #[serde(default)]
    pub component: Option<Component>,
    /// A style for this section instead of the page's style.
    #[serde(default)]
    pub style: Option<String>,
    /// Whether the section is hidden until the user adds it to the page.
    #[serde(default)]
    pub optional: bool,
    /// Whether the section loads more while the user scrolls. It has to be the last one.
    #[serde(default)]
    pub endless: bool,
    /// Identifies the user's code that creates this section, so that the section is loaded again when the code changes.
    #[serde(default, skip_deserializing)]
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Page {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub tabs: Vec<Choice>,
    pub sections: Vec<Section>,
    /// The section with all works of an author, on the author's page. It allows the user to follow the author.
    #[serde(default)]
    pub follow: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SectionContent {
    pub component: Component,
    /// Passed to the plugin to load the next page. Missing on the last page.
    #[serde(default)]
    pub cursor: Option<String>,
    /// The series that the user's settings hide, each with the reason as its note.
    #[serde(skip)]
    #[uniffi(default = [])]
    pub hidden: Vec<SeriesItem>,
}
impl SectionContent {
    pub(crate) fn new(component: Component, cursor: Option<String>) -> Self {
        Self { component, cursor, hidden: vec![] }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesPage {
    pub info: SeriesInfo,
    pub page: Page,
}

/// The data about a series that the app itself needs, for example for the library and for finding sources.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SeriesInfo {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub alt_titles: Vec<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    /// The number of the latest chapter.
    #[serde(default)]
    pub latest_chapter: Option<String>,
    /// The reading direction, if the tracker knows it.
    #[serde(default)]
    pub reading: Option<ReadingDirection>,
    #[serde(default)]
    pub mature: bool,
    #[serde(default)]
    pub genres: Vec<String>,
    /// The code of the country of origin (two letters).
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub titles: Option<Titles>,
    /// Copied from the data of the page, if the plugin returns that.
    #[serde(skip)]
    #[uniffi(default = None)]
    pub status: Option<Publication>,
}

#[uniffi::export]
impl SeriesInfo {
    /// Creates the item for lists and the library. `preview` is the item that the user tapped, whose facts are used where the page has none.
    pub fn item(&self, preview: Option<SeriesItem>) -> SeriesItem {
        let SeriesItem { subtitle, kind, status, score, facets, authors, .. } = preview.unwrap_or_default();
        SeriesItem {
            id: self.id.clone(),
            title: self.title.clone(),
            other_titles: self.alt_titles.clone(),
            cover: self.cover.clone(),
            genres: self.genres.clone(),
            authors: if self.authors.is_empty() { authors } else { self.authors.clone() },
            chapter: self.latest_chapter.clone(),
            country: self.country.clone(),
            titles: self.titles.clone(),
            mature: self.mature,
            subtitle,
            kind,
            status: self.status.or(status),
            score,
            facets,
            ..Default::default()
        }
        .with_caption()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct FilterOption {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Filter {
    Text { id: String, title: String },
    /// One option. The first option is the default and isn't sent to the plugin.
    Select { id: String, title: String, options: Vec<FilterOption> },
    MultiSelect {
        id: String,
        title: String,
        options: Vec<FilterOption>,
        #[serde(default)]
        can_exclude: bool,
    },
    Toggle { id: String, title: String },
    Range { id: String, title: String, min: f64, max: f64, #[serde(default = "default_step")] step: f64 },
    Note { text: String },
}

pub(super) fn default_step() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FilterValue {
    Text { value: String },
    Select { value: String },
    MultiSelect {
        #[serde(default)]
        include: Vec<String>,
        #[serde(default)]
        exclude: Vec<String>,
    },
    Toggle { value: bool },
    Range {
        #[serde(default)]
        min: Option<f64>,
        #[serde(default)]
        max: Option<f64>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SearchResults {
    pub items: Vec<SeriesItem>,
    #[serde(default)]
    pub cursor: Option<String>,
    /// A note about the results, for example which sources couldn't be searched.
    #[serde(default)]
    pub note: Option<String>,
    /// The sources that couldn't be searched because their site wants a check first.
    #[serde(default)]
    #[uniffi(default = None)]
    pub wanted_check: Option<WantedCheck>,
    /// The series that the user's settings hide, each with the reason as its note.
    #[serde(skip)]
    #[uniffi(default = [])]
    pub hidden: Vec<SeriesItem>,
    /// The results of each source for the items that several sources have, by the id of the item. Only in a search of several sources.
    #[serde(skip)]
    pub copies: HashMap<String, Vec<SeriesItem>>,
}

/// Site checks that didn't open by themselves, because the user wasn't waiting for these sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct WantedCheck {
    /// The names of the sources.
    pub sources: Vec<String>,
    /// The page with the first check. The others follow when the search is repeated.
    pub url: String,
}
impl WantedCheck {
    pub(crate) fn join(first: Option<Self>, second: Option<Self>) -> Option<Self> {
        let (Some(mut all), Some(more)) = (first.clone(), second.clone()) else { return first.or(second) };
        all.sources.extend(more.sources.into_iter().filter(|name| !first.iter().any(|f| f.sources.contains(name))));
        Some(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_item_is_created_from_the_page_and_the_preview() {
        let info: SeriesInfo = serde_json::from_value(json!({ "id": "a", "title": "New", "altTitles": ["Other"], "latestChapter": "9", "country": "kr", "mature": true, "authors": ["Aoi"] })).unwrap();
        let preview = SeriesItem { id: "b".into(), title: "Old".into(), subtitle: Some("By someone".into()), kind: Some("Manhwa".into()), note: Some("In a list".into()), authors: vec!["Mori".into()], ..Default::default() };
        let item = info.item(Some(preview.clone()));
        assert_eq!((&item.authors, SeriesInfo { authors: vec![], ..info.clone() }.item(Some(preview)).authors), (&vec!["Aoi".to_owned()], vec!["Mori".to_owned()]), "statistics need them");
        assert_eq!((item.id.as_str(), item.title.as_str(), item.chapter.as_deref(), item.mature), ("a", "New", Some("9"), true));
        assert_eq!((item.subtitle.as_deref(), item.kind.as_deref(), item.note), (Some("By someone"), Some("Manhwa"), None), "the note only belongs to the list");
        assert_eq!(info.item(None).other_titles, ["Other"]);
    }
}
