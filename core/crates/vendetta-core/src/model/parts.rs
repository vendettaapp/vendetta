//! The parts that components consist of.

use serde::{Deserialize, Serialize};

use crate::t;
use super::*;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Chip {
    pub text: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// A small square image, such as the icon of a site.
    #[serde(default)]
    pub image: Option<String>,
    /// A country code (two letters).
    #[serde(default)]
    pub flag: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    /// A smaller text before the main one, such as the category of a tag.
    #[serde(default)]
    pub detail: Option<String>,
    /// The importance, from 1 to 3.
    #[serde(default)]
    pub weight: Option<u8>,
    /// A count that is shown after the text.
    #[serde(default)]
    pub count: Option<String>,
    #[serde(default)]
    pub action: Option<Action>,
}

/// Chips with a heading.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ChipGroup {
    #[serde(default)]
    pub title: Option<String>,
    pub chips: Vec<Chip>,
    /// Chips that contain spoilers. They are hidden until the user taps.
    #[serde(default)]
    pub spoilers: Vec<Chip>,
}

/// A collection of series, such as a list that a user of the site made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Collection {
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    /// Such as "16 series".
    #[serde(default)]
    pub note: Option<String>,
    /// The covers of the series. Only the first few are drawn.
    #[serde(default)]
    pub covers: Vec<String>,
    /// Whether it contains a series for adults only.
    #[serde(default)]
    pub mature: bool,
    /// The creator. This and the next four fields are for lists.
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default, rename = "createdAt")]
    pub created_at: Option<String>,
    #[serde(default)]
    pub stats: Vec<Stat>,
    #[serde(default)]
    pub accent: Option<String>,
    pub action: Action,
}

/// A link. It is drawn as a row, an image or an article, depending on its data and the layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinkRow {
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    /// A text on the right, such as a count.
    #[serde(default)]
    pub note: Option<String>,
    /// The beginning of the text.
    #[serde(default)]
    pub text: Option<String>,
    /// The publisher.
    #[serde(default)]
    pub source: Option<String>,
    /// ISO 8601
    #[serde(default)]
    pub created_at: Option<String>,
    /// Whether the image is for adults only.
    #[serde(default)]
    pub mature: bool,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct LinkGroup {
    #[serde(default)]
    pub title: Option<String>,
    pub links: Vec<LinkRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct GalleryItem {
    pub image: String,
    #[serde(default)]
    pub caption: Option<String>,
    /// A country code (two letters).
    #[serde(default)]
    pub flag: Option<String>,
    /// The address of the full-size image. Tapping an item that has one opens the images of the gallery. Tapping any other item opens the
    /// covers.
    #[serde(default)]
    pub full: Option<String>,
}

/// Series with a heading, such as the releases of one day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesGroup {
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    pub items: Vec<SeriesItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ActionButton {
    pub title: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub prominent: bool,
    pub action: Action,
}

/// A label with either a text or chips.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct MetadataRow {
    pub label: String,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub chips: Vec<Chip>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum Opinion {
    Positive,
    Neutral,
    Negative,
}

#[uniffi::export]
impl Opinion {
    pub fn label(&self) -> String {
        match self {
            Self::Positive => t::page::POSITIVE.get(),
            Self::Neutral => t::page::MIXED.get(),
            Self::Negative => t::page::NEGATIVE.get(),
        }
        .to_owned()
    }
}

/// A part of a text that contains spoilers between `||`. Spoilers are hidden until the user taps them.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TextPart {
    pub text: String,
    pub is_spoiler: bool,
}

#[uniffi::export]
pub fn split_spoilers(text: String) -> Vec<TextPart> {
    let segments: Vec<&str> = text.split("||").collect();
    // An opening `||` without a closing one is normal text.
    let closed_count = if segments.len() % 2 == 1 { segments.len() } else { segments.len() - 1 };
    let mut parts: Vec<_> = segments[..closed_count].iter().enumerate().map(|(index, segment)| TextPart { text: (*segment).to_owned(), is_spoiler: index % 2 == 1 }).collect();
    if let Some(rest) = segments.get(closed_count) {
        parts.push(TextPart { text: format!("||{rest}"), is_spoiler: false });
    }
    parts.retain(|part| !part.text.is_empty());
    parts
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ReviewPart {
    pub label: String,
    pub value: String,
}

/// An author or a character.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Person {
    pub name: String,
    #[serde(default)]
    pub image: Option<String>,
    /// Such as "Main" or "Story & Art".
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub action: Option<Action>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct CommentImage {
    pub url: String,
    /// Width divided by height, so that the layout doesn't change when the image is loaded.
    #[serde(default)]
    pub aspect: Option<f64>,
}

/// A comment, a reply or a review.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Comment {
    pub author: String,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub text: String,
    /// The formatted score, such as "8/10".
    #[serde(default)]
    pub score: Option<String>,
    /// Scores for separate aspects, such as "Drawing" and "9".
    #[serde(default)]
    pub parts: Vec<ReviewPart>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub opinion: Option<Opinion>,
    /// The site's own name for the opinion.
    #[serde(default)]
    pub opinion_text: Option<String>,
    /// The author's reading status, such as "Completed".
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub likes: Option<i64>,
    /// Used instead of `likes` by sites that count upvotes and downvotes separately.
    #[serde(default)]
    pub upvotes: Option<u32>,
    #[serde(default)]
    pub downvotes: Option<u32>,
    /// The number of replies.
    #[serde(default)]
    pub replies: Option<u32>,
    #[serde(default)]
    pub images: Vec<CommentImage>,
    /// The nesting level. 0 starts a thread, and its replies follow it.
    #[serde(default)]
    pub depth: u32,
    /// The series that it is about, if a list contains comments on several series.
    #[serde(default)]
    pub series: Option<SeriesItem>,
}

/// The flag of a country code (two letters).
#[uniffi::export]
pub fn flag_emoji(country: &str) -> Option<String> {
    let letters = country.trim().to_ascii_uppercase();
    let is_country = letters.len() == 2 && letters.bytes().all(|b| b.is_ascii_uppercase());
    is_country.then(|| letters.bytes().filter_map(|b| char::from_u32(0x1F1E6 + u32::from(b - b'A'))).collect())
}
