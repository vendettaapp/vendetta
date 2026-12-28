//! The theme of the built-in tracker.

use crate::t;
use crate::trackers::manifest::{Theme, ThemeVariant};

/// Uses muted colors, so that the covers stand out.
pub(super) fn theme() -> Theme {
    let variant = |id: &str, name: &str, dark, colors: &[(&str, &str)]| ThemeVariant {
        id: id.into(), name: name.into(), dark, colors: colors.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect(),
    };
    let ranks = [("rank1", "#fb2c36"), ("rank2", "#fe6e00"), ("rank3", "#edb200"), ("hot", "#fb2c36"), ("new", "#00c758")];
    let with = |colors: &[(&'static str, &'static str)]| [colors, &ranks[..]].concat();
    let dark = |background, card, fill| with(&[
        ("background", background), ("card", card), ("fill", fill), ("border", "#ffffff1a"), ("text", "#f5f5f7"), ("mutedText", "#9b9ba2"),
        ("primary", "#5e5ce6"), ("onPrimary", "#ffffff"), ("link", "#9896ff"), ("destructive", "#ff6961"), ("positive", "#4ade80"), ("star", "#fbbf24"),
    ]);
    Theme {
        light: "light".into(),
        dark: "dark".into(),
        variants: vec![
            variant("light", t::everything::LIGHT.get(), false, &with(&[
                ("background", "#ffffff"), ("card", "#f7f7f9"), ("fill", "#eeeef2"), ("border", "#e2e2e8"), ("text", "#1c1c1e"), ("mutedText", "#6c6c72"),
                ("primary", "#5856d6"), ("onPrimary", "#ffffff"), ("link", "#4b49c4"), ("destructive", "#d70015"), ("positive", "#15803d"), ("star", "#c76a05"),
            ])),
            variant("dark", t::everything::DARK.get(), true, &dark("#1c1c1e", "#242427", "#323236")),
            variant("black", t::everything::BLACK.get(), true, &dark("#000000", "#131315", "#232327")),
        ],
        style: None,
        corner_radius: 10.0,
        cover_aspect: 2.0 / 3.0,
    }
}
