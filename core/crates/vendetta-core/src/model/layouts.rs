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
    /// Long strip.
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LibraryRailKind {
    /// Series that the user is reading and that have unread chapters. The newest release comes first.
    #[default]
    NewChapters,
    /// The series that were read last.
    History,
    /// Series with unread chapters that the user hasn't read for some months, last read first.
    #[serde(rename = "leftAlone")]
    Inactive,
}

/// How a list of series is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SeriesLayout {
    /// A row of covers that scrolls horizontally.
    #[default]
    Rail,
    Grid,
    /// One large card at a time.
    Large,
    /// One card that is as wide as the screen, with a page counter.
    Full,
    /// A row of covers in which the middle one is larger and has its title below.
    Focus,
    /// Columns of a few rows that scroll horizontally.
    Columns,
    /// Rows with a small cover.
    Compact,
    /// Rows with a large cover and more details.
    Rows,
    /// Rows that start with the position.
    Ranking,
    /// Rows in which the chapter and its age come first.
    Updates,
}
impl SeriesLayout {
    /// Whether the list goes down the page. The others scroll horizontally.
    pub(crate) fn is_vertical(self) -> bool {
        match self {
            Self::Grid | Self::Compact | Self::Rows | Self::Ranking | Self::Updates => true,
            Self::Rail | Self::Large | Self::Full | Self::Focus | Self::Columns => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CollectionLayout {
    /// Cards that show a few covers, fanned out like a hand of cards.
    #[default]
    Rail,
    Grid,
    /// Rows with the author and the description.
    List,
    /// Tiles as wide as the page, for a small number of collections.
    Tiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LinkLayout {
    #[default]
    List,
    /// Images with the title on them.
    Cards,
    /// Low banners that are as wide as the page.
    Slim,
    /// Articles with the beginning of their text.
    Articles,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum ChipLayout {
    /// Chips wrap like words.
    #[default]
    Wrap,
    /// One row that scrolls horizontally.
    Row,
    /// Two columns.
    Columns,
}

/// Whether items are in a row that scrolls horizontally or in a grid.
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
    /// Next to each other in one box.
    #[default]
    Strip,
    /// Next to the icon of the site that each number comes from.
    Sites,
    /// Large numbers, each in its own box.
    Boxes,
    Bars,
    /// Vertical bars for up to twelve values in a fixed order, such as scores.
    Columns,
    /// One bar that is divided into parts, for numbers that add up to a whole.
    Stack,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum TextLayout {
    /// The first lines. A tap shows the whole text.
    #[default]
    Plain,
    /// A notice in a box.
    Box,
    /// In the middle of a page that is empty otherwise.
    Page,
    /// The introduction of a page, with an image, the authors and buttons.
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
    /// Short opinions with the number of votes in front.
    Votes,
    /// Every review is in its own box.
    Reviews,
    /// Cards in a row, each with the series that it is about.
    Cards,
}
