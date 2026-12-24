//! What colours there are to choose from, and whether they can be read on each other.

use crate::t;
use crate::trackers::manifest::ThemeVariant;

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NamedColor {
    pub name: String,
    /// `#rrggbb`
    pub hex: String,
}

/// Those that a genre can have, the same ones websites tend to offer.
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

/// The colour of a part in a theme, or what the app uses where the theme says nothing.
#[uniffi::export]
pub fn theme_color(theme: &ThemeVariant, part: &str) -> String {
    if let Some(color) = theme.colors.get(part).filter(|c| channels(c).is_some()) {
        return color.clone();
    }
    match (part, theme.dark) {
        ("background" | "card" | "fill" | "border", true) => "#1f1f1f",
        ("background" | "card" | "fill" | "border", false) => "#f2f2f2",
        ("text" | "mutedText", true) | ("onPrimary", _) => "#ffffff",
        ("text" | "mutedText", false) => "#000000",
        ("star", _) => "#ffcc00",
        _ => "#0a84ff",
    }
    .into()
}

/// What may be hard to read in a theme.
#[uniffi::export]
pub fn theme_warning(theme: &ThemeVariant) -> Option<String> {
    let contrast = |a: &str, b: &str| contrast(&theme_color(theme, a), &theme_color(theme, b));
    if contrast("text", "background").min(contrast("text", "card")) < 4.5 {
        return Some(t::theme::TEXT_MAY_BE_HARD_TO.get().into());
    }
    (contrast("onPrimary", "primary") < 3.0).then(|| t::theme::TEXT_ON_BUTTONS_MAY_BE.get().into())
}

/// Red, green and blue from 0 to 1, of `#rrggbb` or `#rrggbbaa`.
pub(crate) fn channels(hex: &str) -> Option<[f64; 3]> {
    let digits = hex.strip_prefix('#').filter(|d| matches!(d.len(), 6 | 8) && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let part = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map(|v| f64::from(v) / 255.0).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// `share` of the second colour in the first one, from 0 to 1.
pub(crate) fn mixed(a: &str, b: &str, share: f64) -> String {
    let (a, b) = (channels(a).unwrap_or_default(), channels(b).unwrap_or_default());
    let part = |i: usize| ((a[i] + (b[i] - a[i]) * share) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", part(0), part(1), part(2))
}

/// From 1 to 21, the way accessibility guidelines measure it.
pub(crate) fn contrast(a: &str, b: &str) -> f64 {
    let luminance = |hex: &str| {
        let linear = channels(hex).unwrap_or_default().map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_of_what_cannot_be_read() {
        let theme = |colors: &[(&str, &str)]| ThemeVariant { id: String::new(), name: String::new(), dark: true, colors: colors.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect() };
        assert_eq!(theme_warning(&theme(&[])), None);
        assert_eq!(theme_warning(&theme(&[("card", "#eeeeee")])).as_deref(), Some(t::theme::TEXT_MAY_BE_HARD_TO.get()));
        assert_eq!(theme_warning(&theme(&[("primary", "#ffff00")])).as_deref(), Some(t::theme::TEXT_ON_BUTTONS_MAY_BE.get()));
        assert!((contrast("#ffffff", "#000000") - 21.0).abs() < 0.001);
        assert_eq!(theme_color(&theme(&[("text", "red")]), "text"), "#ffffff");
    }
}
