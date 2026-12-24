//! The looks that the app has. A style changes how components are drawn, never what is in them, so any tracker can ask for
//! any of them, and readers can pick another. Both apps draw from these values and know no style by name.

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
    /// A series in a rail or a grid.
    CardLook {
        /// The cover, with the title under it.
        Below,
        /// All of it in a box.
        Boxed,
        /// The title on the cover.
        OnCover,
    }
    RankLook { /** A small mark in the corner of the cover. */ Corner, /** A large number that the cover stands in front of. */ Large }
    ControlLook { Capsule, Square }
    PanelLook { Filled, Outlined, /** Nothing but its content. */ Plain }
    /// Where one of a few is picked.
    SelectorLook { Slider, /** Boxes that touch. */ Joined, Underline, /** A strip, in which the open one looks like the page below it. */ Folder }
    /// Wide ones to browse by.
    TileLook { /** Covers in leaning strips, with a large title on them. */ Slanted, /** A box with the title, and a few covers at its end. */ Boxed }
    MoreLook { /** An arrow behind the heading. */ Arrow, /** t::style::SEE_ALL.get() next to it. */ Link }
    HeaderLook {
        /// The cover with the title next to it.
        Beside,
        /// The title over everything, then the cover with facts next to it.
        Facts,
        Centered,
        /// The picture across the whole width, with the title on it.
        Art,
        /// The picture across the page, the title on it, and the cover standing over its lower edge. Series without one have their cover there, blurred.
        Overlap,
    }
    HeadingLook { Usual, Large, /** A strip from edge to edge. */ Strip }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub card: CardLook,
    /// Next to the usual width of a card.
    pub card_scale: f64,
    /// Type, status and score on the cover, for series that have them.
    pub shows_facts: bool,
    /// Only the score, in a corner of the cover.
    pub shows_score: bool,
    pub rank: RankLook,
    pub controls: ControlLook,
    /// Lines around boxes, chips and buttons.
    pub is_outlined: bool,
    /// What is chosen only gets a tint and a line of the accent.
    pub is_tinted: bool,
    pub panel: PanelLook,
    pub tiles: TileLook,
    /// Pictures of people are circles.
    pub has_round_faces: bool,
    /// For what a section shows.
    pub selector: SelectorLook,
    /// For the parts of a page.
    pub tabs: SelectorLook,
    pub more: MoreLook,
    pub header: HeaderLook,
    pub heading: HeadingLook,
    /// Every other row of a list has the colour of cards, with no lines between them.
    pub is_striped: bool,
    /// Lists of facts have the name and the value in one line.
    pub has_inline_facts: bool,
    /// A line leads from a comment to its answers.
    pub joins_answers: bool,
    /// The accent shines softly behind the top of a page.
    pub has_glow: bool,
}

pub(crate) const USUAL: &str = "round";

#[uniffi::export]
pub fn styles() -> Vec<Style> {
    let round = Style {
        id: USUAL.into(),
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
        heading: HeadingLook::Usual,
        is_striped: false,
        has_inline_facts: false,
        joins_answers: false,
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
        joins_answers: true,
        has_glow: true,
        ..round.clone()
    };
    vec![round, square, poster, soft, banner, index, outline]
}

/// The first of these that there is. Newer trackers can ask for one that this version doesn't have.
#[uniffi::export]
pub fn style_named(ids: Vec<Option<String>>) -> Style {
    let mut all = styles();
    let place = ids.iter().flatten().find_map(|id| all.iter().position(|s| s.id == *id)).unwrap_or(0);
    all.swap_remove(place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_styles_are_passed_over() {
        let named = |ids: &[Option<&str>]| style_named(ids.iter().map(|id| id.map(str::to_owned)).collect()).id;
        assert_eq!(named(&[None, Some("holographic"), Some("square")]), "square");
        assert_eq!(named(&[Some("poster"), Some("square")]), "poster");
        assert_eq!(named(&[]), USUAL);
    }
}
