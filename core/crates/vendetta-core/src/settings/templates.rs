//! Color schemes that a new theme can start from.

use crate::settings::colors::{contrast, mix};
use crate::settings::themes::is_custom;
use crate::trackers::manifest::{ThemeVariant, Tracker};

/// The colors of background, cards, text, accent, and text on the accent.
type Scheme = [&'static str; 5];

/// The name, dark and light colors of each scheme. They come from Mihon (Apache 2.0). Names aren't translated.
const SCHEMES: &[(&str, Scheme, Scheme)] = &[
    ("Mihon", ["#1b1b1f", "#211f26", "#e3e2e6", "#b0c6ff", "#002d6e"], ["#fefbff", "#f3edf7", "#1b1b1f", "#0058ca", "#ffffff"]),
    ("Catppuccin", ["#181825", "#1e1e2e", "#cdd6f4", "#cba6f7", "#11111b"], ["#e6e9ef", "#eff1f5", "#4c4f69", "#8839ef", "#dce0e8"]),
    ("Green Apple", ["#0f1510", "#1c211c", "#dfe4db", "#7adb8f", "#003917"], ["#f6fbf2", "#eaefe6", "#181d18", "#005927", "#ffffff"]),
    ("Lavender", ["#111129", "#1d193b", "#e7e0ec", "#a177ff", "#3d0090"], ["#ede2ff", "#e4d5f8", "#1d1a22", "#6d41c8", "#ffffff"]),
    ("Midnight Dusk", ["#16151d", "#281624", "#e5e1e5", "#f02475", "#ffffff"], ["#fffbff", "#f9e6f1", "#1c1b1f", "#bb0054", "#ffffff"]),
    ("Monochrome", ["#000000", "#000000", "#ffffff", "#ffffff", "#000000"], ["#ffffff", "#ffffff", "#000000", "#000000", "#ffffff"]),
    ("Nord", ["#2e3440", "#414c5c", "#eceff4", "#88c0d0", "#2e3440"], ["#eceff4", "#dae0ea", "#2e3440", "#5e81ac", "#000000"]),
    ("Strawberry Daiquiri", ["#201a1a", "#322727", "#f7dcdd", "#ffb2b8", "#67001d"], ["#fafafa", "#f6eaed", "#261819", "#a10833", "#ffffff"]),
    ("Tako", ["#21212e", "#2a2a3c", "#e3e0f2", "#f3b375", "#38294e"], ["#f7f5ff", "#e8e0eb", "#1b1b22", "#66577e", "#f3b375"]),
    ("Teal & Turquoise", ["#202125", "#233133", "#dfdeda", "#40e0d0", "#000000"], ["#fafafa", "#ebf3f1", "#050505", "#008080", "#ffffff"]),
    ("Tidal Wave", ["#001c3b", "#082b4b", "#d5e3ff", "#5ed4fc", "#003544"], ["#fdfbff", "#e8eff5", "#001c3b", "#006780", "#ffffff"]),
    ("Tokyo Night", ["#222436", "#2d304b", "#c8d3f5", "#82aaff", "#1b1d2b"], ["#e1e2e7", "#c1c9df", "#3760bf", "#2e7de9", "#ffffff"]),
    ("Yin & Yang", ["#1e1e1e", "#313131", "#e6e6e6", "#ffffff", "#5a5a5a"], ["#fdfdfd", "#e8e8e8", "#222222", "#000000", "#ffffff"]),
    ("Yotsuba", ["#211a18", "#332723", "#ede0dd", "#ffb59d", "#5f1600"], ["#fcfcfc", "#f6ebe7", "#211a18", "#ae3200", "#ffffff"]),
];

/// What a new theme can start as: the themes that a tracker comes with, and well-known color schemes, which have no id.
#[uniffi::export]
pub fn theme_templates(tracker: &Tracker, dark: bool) -> Vec<ThemeVariant> {
    let included = tracker.theme.variants.iter().filter(|v| v.dark == dark && !is_custom(v)).cloned();
    included.chain(schemes(dark)).collect()
}

fn schemes(dark: bool) -> impl Iterator<Item = ThemeVariant> {
    SCHEMES.iter().map(move |(name, night, day)| template(name, dark, if dark { night } else { day }))
}

fn template(name: &str, dark: bool, [background, card, text, primary, on_primary]: &Scheme) -> ThemeVariant {
    // In some schemes, the text and the cards have too little contrast with the background.
    let card = &if card == background { mix(card, text, 0.07) } else { (*card).to_owned() };
    let text = &adjust_until_readable(text, if dark { "#ffffff" } else { "#000000" }, &[background, card]);
    // Links are thinner than buttons, so their color is moved from the accent towards the text until it is readable.
    let readable = |color: &str| adjust_until_readable(color, text, &[background, card]);
    let on_primary = [*on_primary, "#ffffff", "#000000"].into_iter().find(|c| contrast(c, primary) >= 3.0).unwrap_or("#000000");
    let colors = [
        ("background", (*background).into()),
        ("card", card.clone()),
        ("fill", mix(card, text, 0.08)),
        ("border", format!("{text}1f")),
        ("text", text.clone()),
        ("mutedText", readable(&mix(text, background, 0.4))),
        ("primary", (*primary).into()),
        ("onPrimary", on_primary.into()),
        ("link", readable(primary)),
        ("star", if dark { "#fbbf24" } else { "#d97706" }.into()),
        ("destructive", if dark { "#ff6961" } else { "#d70015" }.into()),
        ("positive", if dark { "#4ade80" } else { "#15803d" }.into()),
    ];
    ThemeVariant { id: String::new(), name: name.into(), dark, colors: colors.map(|(part, color)| (part.to_owned(), color)).into() }
}

/// Mixes as little of `towards` into a color as it takes to be readable on all backgrounds.
fn adjust_until_readable(color: &str, towards: &str, behind: &[&str]) -> String {
    let steps = (0..=10).map(|step| mix(color, towards, f64::from(step) / 10.0));
    steps.into_iter().find(|c| behind.iter().all(|b| contrast(c, b) >= 4.5)).unwrap_or_else(|| towards.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::colors::theme_contrast_warning;

    #[test]
    fn templates_can_be_read() {
        for theme in [true, false].into_iter().flat_map(schemes) {
            assert_eq!(theme_contrast_warning(&theme), None, "{} {}", theme.name, theme.dark);
            let color = |part: &str| theme.colors[part].as_str();
            for part in ["link", "mutedText"] {
                assert!(contrast(color(part), color("background")) >= 4.5, "{part} of {}", theme.name);
            }
            assert_eq!(contrast(color("background"), "#ffffff") > contrast(color("background"), "#000000"), theme.dark);
        }
    }
}
