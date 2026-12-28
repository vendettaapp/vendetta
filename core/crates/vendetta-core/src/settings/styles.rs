//! The styles of the app. A style changes how components are drawn, never their content, so any tracker can request
//! any style, and the user can select another. Both apps only use these values and never check the name of a style.

use serde::{Deserialize, Serialize};

use crate::t;

macro_rules! looks {
    ($($(#[$doc:meta])* $name:ident { $($(#[$variant_doc:meta])* $variant:ident),+ $(,)? })+) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
        pub enum $name { $($(#[$variant_doc])* $variant),+ }
    )+};
}
looks! {
    /// The card of a series in a rail or a grid.
    CardLook {
        /// The cover with the title below it.
        Below,
        /// Cover and title in a box.
        Boxed,
        /// The title on the cover.
        OnCover,
    }
    RankLook { /** A small mark in the corner of the cover. */ Corner, /** A large number that the cover stands in front of. */ Large }
    ControlLook { Capsule, Square }
    PanelLook { Filled, Outlined, /** Nothing but its content. */ Plain }
    /// A control that selects one of a few options.
    SelectorLook { Slider, /** Boxes that touch. */ Joined, Underline, /** A strip, in which the open one looks like the page below it. */ Folder }
    /// Wide tiles for browsing.
    TileLook { /** Covers in leaning strips, with a large title on them. */ Slanted, /** A box with the title, and a few covers at its end. */ Boxed }
    MoreLook { /** An arrow behind the heading. */ Arrow, /** t::style::SEE_ALL.get() next to it. */ Link }
    HeaderLook {
        /// The cover, with the title next to it.
        Beside,
        /// The title at the top, and below it the cover with facts next to it.
        Facts,
        Centered,
        /// The banner across the whole width, with the title on it.
        Art,
        /// The banner with the title on it, and the cover overlapping its lower edge. Without a banner, the blurred cover is used.
        Overlap,
    }
    HeadingLook { #[serde(rename = "Usual")] Default, Large, /** A strip from edge to edge. */ Strip }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub card: CardLook,
    /// The width relative to the default card.
    pub card_scale: f64,
    /// Shows type, status and score on the cover, if the series has them.
    pub shows_facts: bool,
    /// Shows only the score in a corner of the cover.
    pub shows_score: bool,
    pub rank: RankLook,
    pub controls: ControlLook,
    /// Whether boxes, chips and buttons have an outline.
    pub is_outlined: bool,
    /// Whether selected items only have a tint and an outline in the accent color.
    pub is_tinted: bool,
    pub panel: PanelLook,
    pub tiles: TileLook,
    /// Whether portraits are circles.
    pub has_round_faces: bool,
    /// Selects the content of a section.
    pub selector: SelectorLook,
    /// Selects the part of a page.
    pub tabs: SelectorLook,
    pub more: MoreLook,
    pub header: HeaderLook,
    pub heading: HeadingLook,
    /// Whether every second row of a list has the color of cards, without separators.
    pub is_striped: bool,
    /// Whether facts show name and value in one line.
    pub has_inline_facts: bool,
    /// Whether a line connects a comment with its replies.
    pub connects_replies: bool,
    /// Whether the top of a page has a soft glow in the accent color.
    pub has_glow: bool,
}

impl Style {
    /// Black and white tell things apart by their edges only, and words can't stand on pictures.
    pub(crate) fn on_eink(self) -> Self {
        Self {
            card: if self.card == CardLook::OnCover { CardLook::Below } else { self.card },
            rank: RankLook::Corner,
            is_outlined: true,
            is_tinted: false,
            panel: if self.panel == PanelLook::Filled { PanelLook::Outlined } else { self.panel },
            tiles: TileLook::Boxed,
            header: if matches!(self.header, HeaderLook::Art | HeaderLook::Overlap) { HeaderLook::Beside } else { self.header },
            heading: if self.heading == HeadingLook::Strip { HeadingLook::Default } else { self.heading },
            is_striped: false,
            has_glow: false,
            // The chosen folder is only another shade.
            selector: if self.selector == SelectorLook::Folder { SelectorLook::Underline } else { self.selector },
            tabs: if self.tabs == SelectorLook::Folder { SelectorLook::Underline } else { self.tabs },
            ..self
        }
    }
}

pub(crate) const DEFAULT_STYLE: &str = "round";

#[uniffi::export]
pub fn styles() -> Vec<Style> {
    let round = Style {
        id: DEFAULT_STYLE.into(),
        name: t::style::ROUND.get().into(),
        card: CardLook::Below,
        card_scale: 1.0,
        shows_facts: false,
        shows_score: false,
        rank: RankLook::Corner,
        controls: ControlLook::Capsule,
        is_outlined: false,
        is_tinted: false,
        panel: PanelLook::Filled,
        tiles: TileLook::Boxed,
        has_round_faces: false,
        selector: SelectorLook::Slider,
        tabs: SelectorLook::Slider,
        more: MoreLook::Arrow,
        header: HeaderLook::Beside,
        heading: HeadingLook::Default,
        is_striped: false,
        has_inline_facts: false,
        connects_replies: false,
        has_glow: false,
    };
    let square = Style {
        id: "square".into(),
        name: t::style::SQUARE.get().into(),
        card: CardLook::Boxed,
        card_scale: 1.3,
        shows_facts: true,
        controls: ControlLook::Square,
        is_outlined: true,
        panel: PanelLook::Outlined,
        tiles: TileLook::Slanted,
        selector: SelectorLook::Joined,
        tabs: SelectorLook::Underline,
        more: MoreLook::Link,
        header: HeaderLook::Facts,
        ..round.clone()
    };
    let poster = Style {
        id: "poster".into(),
        name: t::style::POSTER.get().into(),
        card: CardLook::OnCover,
        card_scale: 1.2,
        rank: RankLook::Large,
        controls: ControlLook::Square,
        panel: PanelLook::Plain,
        tiles: TileLook::Slanted,
        selector: SelectorLook::Underline,
        tabs: SelectorLook::Underline,
        header: HeaderLook::Art,
        heading: HeadingLook::Large,
        ..round.clone()
    };
    let soft = Style {
        id: "soft".into(),
        name: t::style::SOFT.get().into(),
        card: CardLook::Boxed,
        card_scale: 1.1,
        header: HeaderLook::Centered,
        has_round_faces: true,
        heading: HeadingLook::Large,
        ..round.clone()
    };
    let banner = Style {
        id: "banner".into(),
        name: t::style::BANNER.get().into(),
        card_scale: 1.15,
        controls: ControlLook::Square,
        is_outlined: true,
        panel: PanelLook::Outlined,
        selector: SelectorLook::Underline,
        tabs: SelectorLook::Folder,
        more: MoreLook::Link,
        header: HeaderLook::Overlap,
        ..round.clone()
    };
    let index = Style {
        id: "index".into(),
        name: t::style::INDEX.get().into(),
        controls: ControlLook::Square,
        panel: PanelLook::Plain,
        selector: SelectorLook::Folder,
        tabs: SelectorLook::Folder,
        more: MoreLook::Link,
        header: HeaderLook::Facts,
        heading: HeadingLook::Strip,
        shows_score: true,
        is_striped: true,
        has_inline_facts: true,
        ..round.clone()
    };
    let outline = Style {
        id: "outline".into(),
        name: t::style::OUTLINE.get().into(),
        controls: ControlLook::Square,
        is_outlined: true,
        is_tinted: true,
        panel: PanelLook::Outlined,
        header: HeaderLook::Centered,
        has_round_faces: true,
        has_inline_facts: true,
        connects_replies: true,
        has_glow: true,
        ..round.clone()
    };
    vec![round, square, poster, soft, banner, index, outline]
}

/// The first style that exists. Newer trackers can request one that this version doesn't have.
#[uniffi::export]
pub fn resolve_style(ids: Vec<Option<String>>) -> Style {
    let mut all = styles();
    let place = ids.iter().flatten().find_map(|id| all.iter().position(|s| s.id == *id)).unwrap_or(0);
    all.swap_remove(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_styles_are_passed_over() {
        let named = |ids: &[Option<&str>]| resolve_style(ids.iter().map(|id| id.map(str::to_owned)).collect()).id;
        assert_eq!(named(&[None, Some("holographic"), Some("square")]), "square");
        assert_eq!(named(&[Some("poster"), Some("square")]), "poster");
        assert_eq!(named(&[]), DEFAULT_STYLE);
    }
}
