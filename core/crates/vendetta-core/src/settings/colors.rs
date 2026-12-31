//! The colors that can be chosen, and the contrast between them.

use crate::t;
use crate::trackers::manifest::ThemeVariant;

/// What WCAG asks for text.
const MIN_TEXT_CONTRAST: f64 = 4.5;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NamedColor {
    pub name: String,
    /// `#rrggbb`
    pub hex: String,
}

/// The colors that a genre can have.
#[uniffi::export]
pub fn genre_palette() -> Vec<NamedColor> {
    [
        (t::genres::RED, "#ef4444"),
        (t::genres::ORANGE, "#f97316"),
        (t::genres::AMBER, "#f59e0b"),
        (t::genres::YELLOW, "#facc15"),
        (t::genres::LIME, "#84cc16"),
        (t::genres::GREEN, "#22c55e"),
        (t::genres::TEAL, "#14b8a6"),
        (t::genres::CYAN, "#06b6d4"),
        (t::genres::BLUE, "#3b82f6"),
        (t::genres::INDIGO, "#6366f1"),
        (t::genres::PURPLE, "#a855f7"),
        (t::genres::PINK, "#ec4899"),
        (t::genres::BROWN, "#92400e"),
        (t::genres::GRAY, "#9ca3af"),
    ]
    .map(|(name, hex)| NamedColor { name: name.get().into(), hex: hex.into() })
    .into()
}

/// The color of a part of a theme, or the app's default if the theme has none.
#[uniffi::export]
pub fn theme_color(theme: &ThemeVariant, part: &str) -> String {
    if let Some(color) = theme.colors.get(part).filter(|c| parse_rgb(c).is_some()) {
        return color.clone();
    }
    // Bright colors have too little contrast on white.
    match (part, theme.dark) {
        ("background", true) | ("text", false) => "#000000",
        ("background", false) | ("text", true) | ("onPrimary" | "onMark" | "onBar", _) => "#ffffff",
        ("card", true) => "#1c1c1e",
        ("card", false) => "#f2f2f7",
        ("fill", true) => "#2c2c2e",
        ("fill", false) => "#e5e5ea",
        ("border", true) => "#38383a",
        ("border", false) => "#d1d1d6",
        ("mutedText", true) => "#9c9ca3",
        ("mutedText", false) => "#636368",
        ("star", true) => "#facc15",
        ("star", false) => "#a16207",
        ("positive", true) => "#22c55e",
        ("positive", false) => "#15803d",
        ("destructive", true) => "#ff6b6b",
        ("destructive", false) => "#dc2626",
        ("link", true) => "#60a5fa",
        ("link", false) if theme.colors.contains_key("primary") => return theme_color(theme, "primary"),
        // Links are also shown on gray boxes, where the blue of buttons is too bright.
        ("link", false) => "#1d4ed8",
        _ => "#2563eb",
    }
    .into()
}

/// A warning when a theme has too little contrast.
#[uniffi::export]
pub fn theme_contrast_warning(theme: &ThemeVariant) -> Option<String> {
    let contrast = |a: &str, b: &str| contrast(&theme_color(theme, a), &theme_color(theme, b));
    if contrast("text", "background").min(contrast("text", "card")) < MIN_TEXT_CONTRAST {
        return Some(t::theme::TEXT_MAY_BE_HARD_TO.get().into());
    }
    (contrast("onPrimary", "primary") < 3.0).then(|| t::theme::TEXT_ON_BUTTONS_MAY_BE.get().into())
}

/// Parses `#rrggbb` or `#rrggbbaa` into red, green and blue from 0 to 1.
pub(crate) fn parse_rgb(hex: &str) -> Option<[f64; 3]> {
    let digits = hex.strip_prefix('#').filter(|d| matches!(d.len(), 6 | 8) && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let part = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map(|v| f64::from(v) / 255.0).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// Mixes two colors. `share` is the part of the second one, from 0 to 1.
pub(crate) fn mix(a: &str, b: &str, share: f64) -> String {
    let (a, b) = (parse_rgb(a).unwrap_or_default(), parse_rgb(b).unwrap_or_default());
    let part = |i: usize| ((a[i] + (b[i] - a[i]) * share) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", part(0), part(1), part(2))
}

/// The color itself if it is readable on all backgrounds, otherwise the closest lighter or darker one that is.
pub(crate) fn readable(color: &str, backgrounds: &[String]) -> String {
    let lowest_contrast = |color: &str| backgrounds.iter().map(|b| contrast(color, b)).fold(f64::INFINITY, f64::min);
    let end = if lowest_contrast("#ffffff") > lowest_contrast("#000000") { "#ffffff" } else { "#000000" };
    let color = mix(color, color, 0.0);
    (0..20).map(|step| mix(&color, end, f64::from(step) / 20.0)).find(|c| lowest_contrast(c) >= MIN_TEXT_CONTRAST).unwrap_or_else(|| end.into())
}

/// Black or white, whichever is easier to read on `color`.
pub(crate) fn readable_on(color: &str) -> &'static str {
    if contrast(color, "#ffffff") > contrast(color, "#000000") { "#ffffff" } else { "#000000" }
}

/// The relative luminance of WCAG, from 0 to 1.
pub(crate) fn luminance(hex: &str) -> f64 {
    let linear = parse_rgb(hex).unwrap_or_default().map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

/// The contrast ratio of WCAG, from 1 to 21.
pub(crate) fn contrast(a: &str, b: &str) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_of_what_cannot_be_read() {
        let theme = |colors: &[(&str, &str)]| ThemeVariant { id: String::new(), name: String::new(), dark: true, colors: colors.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect() };
        assert_eq!(theme_contrast_warning(&theme(&[])), None);
        assert_eq!(theme_contrast_warning(&theme(&[("card", "#eeeeee")])).as_deref(), Some(t::theme::TEXT_MAY_BE_HARD_TO.get()));
        assert_eq!(theme_contrast_warning(&theme(&[("primary", "#ffff00")])).as_deref(), Some(t::theme::TEXT_ON_BUTTONS_MAY_BE.get()));
        assert!((contrast("#ffffff", "#000000") - 21.0).abs() < 0.001);
        assert_eq!(theme_color(&theme(&[("text", "red")]), "text"), "#ffffff");
    }

    #[test]
    fn colors_become_readable() {
        let (dark, light) = (["#000000", "#2c2c2e"].map(String::from), ["#ffffff", "#e5e5ea"].map(String::from));
        assert_eq!((readable("#facc15", &dark).as_str(), readable("#1d4ed8ff", &light).as_str()), ("#facc15", "#1d4ed8"), "they were readable");
        for (color, backgrounds) in [("#000000", &dark), ("#92400e", &dark), ("#ffffff", &light), ("#facc15", &light)] {
            let found = readable(color, backgrounds);
            assert!(backgrounds.iter().all(|b| contrast(&found, b) >= 4.5) && backgrounds.iter().any(|b| contrast(&found, b) < 8.0), "{color} became {found}");
        }
    }
}
