//! Pages, their sections, and filters.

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
    /// Loose ones, where none has to be on: tapping the chosen one again goes back to the first option, which isn't shown.
    Chips,
    /// They are the section's heading, and the reader switches between them.
    Heading,
    /// A field to type in. What was typed is the choice; its only option stands for nothing, with what to show in the empty field.
    Search,
}

/// Lets the reader switch what a section shows, such as a time range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Selector {
    pub id: String,
    pub options: Vec<Choice>,
    /// The first option when missing.
    #[serde(default)]
    pub selected: Option<String>,
    #[serde(default, deserialize_with = "known")]
    pub style: SelectorStyle,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    /// How many there are, after the title.
    #[serde(default)]
    pub count: Option<String>,
    /// A colour of the theme at the start of headings that are strips. For one or two on a page.
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub selectors: Vec<Selector>,
    #[serde(default)]
    pub see_all: Option<Action>,
    /// Which of the page's tabs this belongs to. Missing means above the tabs.
    #[serde(default)]
    pub tab: Option<String>,
    /// What its content will look like, with nothing in it. Stands there while it loads, unless this is missing.
    #[serde(default = "shapes::usual", with = "shapes")]
    pub placeholder: Option<Component>,
    /// Content known up front. Without it the app asks the plugin's `section` function.
    #[serde(default)]
    pub component: Option<Component>,
    /// One of the app's styles, instead of the page's.
    #[serde(default)]
    pub style: Option<String>,
    /// Not on the page until the reader adds it.
    #[serde(default)]
    pub optional: bool,
    /// It loads more for as long as someone scrolls, so it goes last.
    #[serde(default)]
    pub endless: bool,
    /// Names the reader's code that made it, so that it loads again when that changes.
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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SectionContent {
    pub component: Component,
    /// Passed back to get the next batch; missing at the end.
    #[serde(default)]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesPage {
    pub info: SeriesInfo,
    pub page: Page,
}

/// The facts the app itself needs about a series, for the library and for source linking.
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
    /// The newest one out, as a label.
    #[serde(default)]
    pub latest_chapter: Option<String>,
    /// How its pages are meant to be read, if the tracker can tell.
    #[serde(default)]
    pub reading: Option<ReadingDirection>,
    #[serde(default)]
    pub mature: bool,
    #[serde(default)]
    pub genres: Vec<String>,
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
    /// One choice. The first option is the default, and is not sent to the plugin.
    Select { id: String, title: String, options: Vec<FilterOption> },
    MultiSelect {
        id: String,
        title: String,
        options: Vec<FilterOption>,
        #[serde(default)]
        can_exclude: bool,
    },
    Toggle { id: String, title: String },
    Range { id: String, title: String, min: f64, max: f64, #[serde(default = "one")] step: f64 },
    Note { text: String },
}

pub(super) fn one() -> f64 {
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SearchResults {
    pub items: Vec<SeriesItem>,
    #[serde(default)]
    pub cursor: Option<String>,
    /// What to know about these, such as which sources couldn't be searched.
    #[serde(default)]
    pub note: Option<String>,
}
