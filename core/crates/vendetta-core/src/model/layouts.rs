//! The ways to lay out each kind of component.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CoverSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum ReadingDirection {
    RightToLeft,
    LeftToRight,
    /// One long strip.
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LibraryRailKind {
    /// Series being read that have chapters left, newest release first.
    #[default]
    NewChapters,
    /// Most recently read first.
    History,
}

/// How the series of a list are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SeriesLayout {
    /// Covers in a row that goes sideways.
    #[default]
    Rail,
    Grid,
    /// One large card at a time.
    Large,
    /// From edge to edge, with a counter.
    Full,
    /// Covers in a row, with the one in the middle larger and its title below.
    Focus,
    /// Columns of a few rows, which go sideways.
    Columns,
    /// Rows with a small cover.
    Compact,
    /// Rows with a large cover, and more about each series.
    Rows,
    /// Rows with a number in front.
    Ranking,
    /// Rows that lead with the chapter and its age.
    Updates,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CollectionLayout {
    /// Each shows a few of its covers like a hand of cards.
    #[default]
    Rail,
    Grid,
    /// One below the other, with who made it and what they say about it.
    List,
    /// As wide as the page, for a few things to browse by.
    Tiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LinkLayout {
    #[default]
    List,
    /// Pictures with the title on them.
    Cards,
    /// Low, and as wide as the page.
    Slim,
    /// With how they begin.
    Articles,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum ChipLayout {
    /// In lines, like words.
    #[default]
    Wrap,
    /// In one row that goes sideways.
    Row,
    /// Two next to each other.
    Columns,
}

/// In a row that goes sideways, or down the page.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum Flow {
    #[default]
    Rail,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum NumberLayout {
    /// Next to each other, in one box.
    #[default]
    Strip,
    /// By the icons of the sites they are from.
    Sites,
    /// Large ones, each in a box.
    Boxes,
    Bars,
    /// Upright ones, for up to twelve in an order, such as scores.
    Columns,
    /// One bar in parts, for what adds up to a whole.
    Stack,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum TextLayout {
    /// The first lines, and all of it on a tap.
    #[default]
    Plain,
    /// Something to know, next to what the page is about.
    Box,
    /// In the middle of what would be empty otherwise.
    Page,
    /// At the top of a page: what it is about, with a picture, who made it and buttons.
    Intro,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum NoticeTone {
    #[default]
    Plain,
    Info,
    Good,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CommentLayout {
    #[default]
    Thread,
    /// Opinions of a sentence, with how many agree in front.
    Votes,
    /// Each in a box.
    Reviews,
    /// Next to each other, with the series that each is about and leads to.
    Cards,
}
