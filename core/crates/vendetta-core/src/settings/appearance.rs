//! Resolves the tracker's theme and the user's settings into the colors and measures that both apps draw with.

use std::collections::HashMap;

use super::app::AppOptions;
use super::colors::{luminance, mix, parse_rgb, readable, readable_on, theme_color};
use super::options::CornerStyle;
use super::styles::{Style, resolve_style};
use crate::trackers::manifest::{Theme, ThemeVariant, Tracker};

#[derive(Debug, Clone, uniffi::Record)]
pub struct Appearance {
    /// `#rrggbb` or `#rrggbbaa` by name. Only `bar` and the colors of ranks can be missing. `mark` is `primary` where it is drawn on the
    /// background, such as for checkmarks and bars, and `onMark` is for text on it.
    pub colors: HashMap<String, String>,
    pub is_dark: bool,
    /// Whether the user selected this theme for both modes, so that it doesn't follow the device.
    pub is_user_selected: bool,
    pub corner_radius: f64,
    /// Width divided by height.
    pub cover_aspect: f64,
    /// Colors by the name of the genre. Empty if they are turned off.
    pub genres: HashMap<String, String>,
    /// The shapes and layouts of components.
    pub style: Style,
    /// Nothing is gray, see-through or in motion.
    pub is_eink: bool,
}

/// Most themes have no colors for statuses. These colors are used instead.
const STATUS_COLORS: [(&str, &str); 5] = [("reading", "link"), ("completed", "positive"), ("onHold", "star"), ("dropped", "destructive"), ("planned", "mutedText")];
const REQUIRED_COLORS: [&str; 13] = ["background", "card", "fill", "border", "text", "mutedText", "primary", "onPrimary", "link", "star", "positive", "destructive", "onBar"];

/// Android's dynamic colors, by the names in `ThemeVariant.colors`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DynamicColors {
    pub light: HashMap<String, String>,
    pub dark: HashMap<String, String>,
}

/// `is_dark` is the device's dark mode. `dynamic_colors` replace the tracker's.
#[uniffi::export]
pub fn resolve_appearance(tracker: &Tracker, options: &AppOptions, is_dark: bool, dynamic_colors: Option<DynamicColors>) -> Appearance {
    if options.is_eink() {
        return eink_appearance(Some(tracker.theme.clone()), options);
    }
    let theme = &tracker.theme;
    let id = tracker.theme_override.as_ref().unwrap_or(if is_dark { &theme.dark } else { &theme.light });
    let found = theme.variants.iter().find(|v| v.id == *id);
    let is_forced = tracker.theme_override.is_some() && found.is_some();
    let mut variant = found.cloned().unwrap_or(ThemeVariant { id: String::new(), name: String::new(), dark: is_dark, colors: HashMap::new() });
    if let Some(dynamic_colors) = dynamic_colors {
        variant.colors.extend(if variant.dark { dynamic_colors.dark } else { dynamic_colors.light });
    }
    remove_invalid_colors(&mut variant.colors);

    if options.black_background && variant.dark {
        variant.colors.insert("background".into(), "#000000".into());
    }
    if let Some(accent) = options.accent.as_ref().filter(|a| parse_rgb(a).is_some()) {
        let on = if luminance(accent) > 0.4 { "#000000" } else { "#ffffff" };
        let mut backgrounds = ["background", "card", "fill"].map(|part| theme_color(&variant, part)).to_vec();
        // Some styles tint what is selected.
        backgrounds.push(mix(&backgrounds[0], accent, 0.1));
        let mark = readable(accent, &backgrounds);
        variant.colors.extend([("primary", accent.as_str()), ("link", &mark), ("mark", &mark), ("onPrimary", on)].map(|(k, v)| (k.to_owned(), v.to_owned())));
    }
    let mut colors = variant.colors.clone();
    colors.extend(REQUIRED_COLORS.map(|part| (part.to_owned(), theme_color(&variant, part))));
    for (name, like) in STATUS_COLORS.into_iter().chain([("mark", "primary")]) {
        let color = colors[like].clone();
        colors.entry(name.into()).or_insert(color);
    }
    let on_mark = if parse_rgb(&colors["mark"]) == parse_rgb(&colors["primary"]) { colors["onPrimary"].clone() } else { readable_on(&colors["mark"]).to_owned() };
    colors.entry("onMark".into()).or_insert(on_mark);
    colors.insert("group".into(), colors[group_color(&colors)].clone());

    let mut genres = if options.shows_genre_colors { options.genre_colors.get(&tracker.id).cloned().unwrap_or_default() } else { HashMap::new() };
    remove_invalid_colors(&mut genres);
    Appearance {
        colors,
        is_dark: variant.dark,
        is_user_selected: is_forced,
        corner_radius: corner_radius(theme, options),
        cover_aspect: theme.cover_aspect,
        genres,
        style: resolve_style(vec![options.style.clone(), theme.style.clone()]),
        is_eink: false,
    }
}

/// Such screens show grays as a pattern of dots, and everything dark leaves traces. So there is only black on white, whatever the theme is.
/// Without one, it is for screens that are no tracker's.
#[uniffi::export]
pub fn eink_appearance(theme: Option<Theme>, options: &AppOptions) -> Appearance {
    let theme = theme.unwrap_or_default();
    let white = ["background", "card", "fill", "group", "onPrimary", "onMark"].map(|part| (part, "#ffffff"));
    let black = ["border", "text", "mutedText", "primary", "mark", "link", "star", "positive", "destructive", "onBar"].map(|part| (part, "#000000"));
    let statuses = STATUS_COLORS.map(|(status, _)| (status, "#000000"));
    Appearance {
        colors: white.into_iter().chain(black).chain(statuses).map(|(k, v)| (k.to_owned(), v.to_owned())).collect(),
        is_dark: false,
        is_user_selected: true,
        corner_radius: corner_radius(&theme, options),
        cover_aspect: theme.cover_aspect,
        genres: HashMap::new(),
        style: resolve_style(vec![options.style.clone(), theme.style]).on_eink(),
        is_eink: true,
    }
}

fn corner_radius(theme: &Theme, options: &AppOptions) -> f64 {
    match options.corners {
        CornerStyle::Tracker => theme.corner_radius,
        CornerStyle::Square => 0.0,
        CornerStyle::Small => 5.0,
        CornerStyle::Large => 14.0,
    }
}

fn remove_invalid_colors(colors: &mut HashMap<String, String>) {
    colors.retain(|_, c| parse_rgb(c).is_some());
}

/// The color of grouped rows. In some themes, cards have almost the same color as the background, so `fill` is used.
fn group_color(colors: &HashMap<String, String>) -> &'static str {
    let (card, behind) = (parse_rgb(&colors["card"]).unwrap_or_default(), parse_rgb(&colors["background"]).unwrap_or_default());
    if card.iter().zip(behind).all(|(a, b)| (a - b).abs() < 0.03) { "fill" } else { "card" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::colors::contrast;
    use crate::settings::styles::{CardLook, HeaderLook, SelectorLook};
    use crate::trackers::manifest::SignIn;

    fn tracker(colors: &[(&str, &str)]) -> Tracker {
        let variant = |id: &str, dark| ThemeVariant { id: id.into(), name: String::new(), dark, colors: colors.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect() };
        Tracker {
            id: "a".into(),
            name: String::new(),
            description: String::new(),
            version: String::new(),
            icon_path: None,
            tabs: vec![],
            search_placeholder: None,
            theme: Theme { light: "day".into(), dark: "night".into(), variants: vec![variant("day", false), variant("night", true)], ..Default::default() },
            can_login: false,
            sign_in: SignIn::Browser,
            account: None,
            tracking: None,
            theme_override: None,
            is_built_in: false,
            leading_filter: None,
        }
    }

    #[test]
    fn a_theme_is_filled_up() {
        let look = resolve_appearance(&tracker(&[("link", "#112233"), ("star", "gold"), ("completed", "#445566"), ("bar", "#000001")]), &AppOptions::default(), true, None);
        assert!(look.is_dark && !look.is_user_selected);
        assert_eq!((look.colors["background"].as_str(), look.colors["star"].as_str()), ("#000000", "#facc15"), "what can't be read counts as missing");
        assert_eq!((look.colors["reading"].as_str(), look.colors["completed"].as_str()), ("#112233", "#445566"));
        assert_eq!(look.colors["bar"], "#000001");
        assert!(!resolve_appearance(&tracker(&[]), &AppOptions::default(), true, None).colors.contains_key("bar"));
        let unknown = Tracker { theme: Theme::default(), ..tracker(&[]) };
        assert_eq!(resolve_appearance(&unknown, &AppOptions::default(), false, None).colors["background"], "#ffffff");
    }

    #[test]
    fn the_readers_wishes_come_last() {
        let options = AppOptions { accent: Some("#ffff00".into()), black_background: true, corners: CornerStyle::Small, ..Default::default() };
        let mut of = tracker(&[("background", "#222222"), ("primary", "#112233")]);
        let night = resolve_appearance(&of, &options, true, None);
        assert_eq!(["background", "primary", "link", "reading", "onPrimary"].map(|c| night.colors[c].as_str()), ["#000000", "#ffff00", "#ffff00", "#ffff00", "#000000"]);
        assert_eq!(night.corner_radius, 5.0);
        assert_eq!(resolve_appearance(&of, &options, false, None).colors["background"], "#222222", "only a dark one turns black");
        assert_eq!(resolve_appearance(&of, &AppOptions { accent: Some("#000080".into()), ..Default::default() }, true, None).colors["onPrimary"], "#ffffff");
        // Links stay readable, and what the user picked stays behind buttons.
        for (accent, is_dark) in [("#000000", true), ("#92400e", true), ("#ffffff", false), ("#facc15", false)] {
            let colors = resolve_appearance(&tracker(&[]), &AppOptions { accent: Some(accent.into()), ..Default::default() }, is_dark, None).colors;
            assert_eq!((colors["primary"].as_str(), &colors["mark"]), (accent, &colors["link"]));
            assert!(["background", "card", "fill"].iter().all(|part| contrast(&colors["link"], &colors[*part]) >= 4.5), "{accent}: {}", colors["link"]);
            assert!(contrast(&colors["mark"], &colors["onMark"]) >= 4.5, "{accent}: {} on {}", colors["onMark"], colors["mark"]);
        }
        assert_eq!(resolve_appearance(&of, &AppOptions::default(), true, None).colors["mark"], "#112233");
        assert_eq!(resolve_appearance(&tracker(&[("primary", "#ff8800"), ("onPrimary", "#ffeedd")]), &AppOptions::default(), true, None).colors["onMark"], "#ffeedd", "the theme has chosen it");
        let colors = |color: &str| [("background", color), ("primary", color)].map(|(k, v)| (k.to_owned(), v.to_owned())).into();
        let dynamic_colors = Some(DynamicColors { light: colors("#eeeeee"), dark: colors("#333333") });
        let of_phone = resolve_appearance(&of, &AppOptions::default(), true, dynamic_colors.clone()).colors;
        assert_eq!((of_phone["background"].as_str(), of_phone["primary"].as_str()), ("#333333", "#333333"));
        let wished = resolve_appearance(&of, &options, true, dynamic_colors).colors;
        assert_eq!((wished["background"].as_str(), wished["primary"].as_str()), ("#000000", "#ffff00"), "also before the phone's");
        of.theme_override = Some("day".into());
        let forced = resolve_appearance(&of, &AppOptions::default(), true, None);
        assert!(forced.is_user_selected && !forced.is_dark);
        assert_eq!(forced.corner_radius, of.theme.corner_radius);
    }

    #[test]
    fn eink_screens_get_black_on_white() {
        let options = AppOptions { uses_eink: Some(true), accent: Some("#ff0000".into()), black_background: true, shows_genre_colors: true, ..Default::default() };
        let mut tracker = tracker(&[("background", "#222222"), ("bar", "#112233"), ("rank1", "#445566")]);
        for style in crate::styles() {
            tracker.theme.style = Some(style.id);
            let look = resolve_appearance(&tracker, &options, true, None);
            assert!(look.is_eink && !look.is_dark && look.genres.is_empty());
            assert!(look.colors.values().all(|c| c == "#ffffff" || c == "#000000"), "{:?}", look.colors);
            assert!(REQUIRED_COLORS.iter().chain(STATUS_COLORS.iter().map(|(s, _)| s)).chain(&["group", "mark", "onMark"]).all(|part| look.colors.contains_key(*part)));
            let style = look.style;
            assert!(style.is_outlined && !style.is_tinted && !style.is_striped && !style.has_glow, "boxes need an edge, and nothing is tinted");
            assert!(style.tabs != SelectorLook::Folder && style.selector != SelectorLook::Folder, "the chosen one is more than another shade");
            assert!(!matches!(style.header, HeaderLook::Art | HeaderLook::Overlap) && style.card != CardLook::OnCover, "no words on pictures");
        }
        assert!(!resolve_appearance(&tracker, &AppOptions { uses_eink: Some(false), ..options }, true, None).is_eink);
    }

    #[test]
    fn rows_differ_from_what_is_behind_them() {
        let group = |card| resolve_appearance(&tracker(&[("background", "#202020"), ("card", card), ("fill", "#303030")]), &AppOptions::default(), true, None).colors["group"].clone();
        assert_eq!((group("#222222"), group("#282828")), ("#303030".into(), "#282828".into()));
    }

    #[test]
    fn genres_have_colours_only_where_they_are_wanted() {
        let mut options = AppOptions { shows_genre_colors: true, ..Default::default() };
        options.genre_colors.insert("a".into(), [("Drama", "#ff0000"), ("Horror", "red")].map(|(k, v)| (k.into(), v.into())).into());
        assert_eq!(resolve_appearance(&tracker(&[]), &options, true, None).genres, [("Drama".to_owned(), "#ff0000".to_owned())].into());
        options.shows_genre_colors = false;
        assert!(resolve_appearance(&tracker(&[]), &options, true, None).genres.is_empty());
    }
}
