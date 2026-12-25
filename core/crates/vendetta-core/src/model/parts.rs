//! What components are filled with.

use serde::{Deserialize, Serialize};

use crate::t;
use super::*;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Chip {
    pub text: String,
    #[serde(default)]
    pub icon: Option<String>,
    /// A small square picture, such as a site's icon.
    #[serde(default)]
    pub image: Option<String>,
    /// Two letters for a country.
    #[serde(default)]
    pub flag: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    /// Smaller, before the text, such as what the tag belongs to.
    #[serde(default)]
    pub detail: Option<String>,
    /// How much it matters, from 1 to 3.
    #[serde(default)]
    pub weight: Option<u8>,
    /// How many there are, after the text.
    #[serde(default)]
    pub count: Option<String>,
    #[serde(default)]
    pub action: Option<Action>,
}

/// Chips under a heading of their own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ChipGroup {
    #[serde(default)]
    pub title: Option<String>,
    pub chips: Vec<Chip>,
}

/// Something made of several series, such as a reader's list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Collection {
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    /// Such as "16 series".
    #[serde(default)]
    pub note: Option<String>,
    /// The first few are drawn.
    #[serde(default)]
    pub covers: Vec<String>,
    /// Whether one of them is of a series for adults only.
    #[serde(default)]
    pub mature: bool,
    /// Who made it. This and the next four are for lists.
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

/// A place to go to: a line, a picture or an article, by what it has.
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
    /// On the right, such as a count.
    #[serde(default)]
    pub note: Option<String>,
    /// How it begins.
    #[serde(default)]
    pub text: Option<String>,
    /// Who published it.
    #[serde(default)]
    pub source: Option<String>,
    /// ISO 8601
    #[serde(default)]
    pub created_at: Option<String>,
    /// The image is of something for adults only.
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
    /// Two letters for a country.
    #[serde(default)]
    pub flag: Option<String>,
    /// The same picture as large as there is. Tapping one with this opens it and its neighbours; otherwise the covers open.
    #[serde(default)]
    pub full: Option<String>,
}

/// Some of the series under a heading of their own, such as those of a day.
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

/// Either plain text or chips.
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

/// Texts hide what gives something away between `||`. Every other part is hidden, and shows once it is tapped.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TextPart {
    pub text: String,
    pub is_spoiler: bool,
}

#[uniffi::export]
pub fn text_parts(text: String) -> Vec<TextPart> {
    let pieces: Vec<&str> = text.split("||").collect();
    // One that never ends isn't one.
    let whole = if pieces.len() % 2 == 1 { pieces.len() } else { pieces.len() - 1 };
    let mut parts: Vec<_> = pieces[..whole].iter().enumerate().map(|(i, t)| TextPart { text: (*t).to_owned(), is_spoiler: i % 2 == 1 }).collect();
    if let Some(rest) = pieces.get(whole) {
        parts.push(TextPart { text: format!("||{rest}"), is_spoiler: false });
    }
    parts.retain(|p| !p.text.is_empty());
    parts
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ReviewPart {
    pub label: String,
    pub value: String,
}

/// An author, or someone in the story.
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
    /// Width divided by height, so that nothing moves when the picture comes in.
    #[serde(default)]
    pub aspect: Option<f64>,
}

/// What someone wrote: a comment, an answer to one, or a review.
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
    /// Already formatted, such as "8/10".
    #[serde(default)]
    pub score: Option<String>,
    /// Scores for parts of it, such as "Drawing" and "9".
    #[serde(default)]
    pub parts: Vec<ReviewPart>,
    #[serde(default, deserialize_with = "known")]
    pub opinion: Option<Opinion>,
    /// The site's own word for it.
    #[serde(default)]
    pub opinion_text: Option<String>,
    /// How far the writer is, such as "Completed".
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub likes: Option<i64>,
    /// Instead of `likes`, for sites that count both.
    #[serde(default)]
    pub upvotes: Option<u32>,
    #[serde(default)]
    pub downvotes: Option<u32>,
    /// How many answered.
    #[serde(default)]
    pub replies: Option<u32>,
    #[serde(default)]
    pub images: Vec<CommentImage>,
    /// How far down it answers another: 0 starts a thread, and its answers follow it.
    #[serde(default)]
    pub depth: u32,
    /// What it is about, when the list mixes several.
    #[serde(default)]
    pub series: Option<SeriesItem>,
}

/// From the two letters of a country.
#[uniffi::export]
pub fn flag_emoji(country: &str) -> Option<String> {
    let letters = country.trim().to_ascii_uppercase();
    let is_country = letters.len() == 2 && letters.bytes().all(|b| b.is_ascii_uppercase());
    is_country.then(|| letters.bytes().filter_map(|b| char::from_u32(0x1F1E6 + u32::from(b - b'A'))).collect())
}
