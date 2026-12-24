//! Themes that the reader makes. They stand next to those of every tracker.

use std::collections::HashMap;

use serde_json::json;

use crate::settings::colors::channels;
use crate::t;
use crate::trackers::manifest::ThemeVariant;
use crate::{CoreError, Result, Vendetta};

pub(crate) const THEMES: &str = "themes";
const PREFIX: &str = "own:";

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ThemePart {
    /// Its name in `ThemeVariant.colors`.
    pub id: String,
    pub label: String,
}

const PARTS: &[(&str, crate::texts::Text)] = &[
    ("background", t::theme::BACKGROUND),
    ("card", t::theme::CARDS),
    ("fill", t::theme::CONTROLS),
    ("border", t::theme::LINES),
    ("text", t::theme::TEXT),
    ("mutedText", t::theme::QUIET_TEXT),
    ("primary", t::theme::ACCENT),
    ("onPrimary", t::theme::TEXT_ON_ACCENT),
    ("link", t::theme::LINKS),
    ("star", t::theme::STARS),
    ("bar", t::theme::TOP_OF_PAGES),
    ("onBar", t::theme::TEXT_AT_THE_TOP),
];

fn is_color(text: &str) -> bool {
    channels(text).is_some()
}

/// The colours that can be changed, in the order to show them.
#[uniffi::export]
pub fn theme_parts() -> Vec<ThemePart> {
    PARTS.iter().map(|(id, label)| ThemePart { id: (*id).into(), label: label.get().into() }).collect()
}

/// To pass on. `read_theme` understands it.
#[uniffi::export]
pub fn theme_text(theme: ThemeVariant) -> String {
    json!({ "vendettaTheme": 1, "name": theme.name, "dark": theme.dark, "colors": theme.colors }).to_string()
}

/// A theme that someone passed on. It isn't kept yet.
#[uniffi::export]
pub fn read_theme(text: String) -> Result<ThemeVariant> {
    let bad = || CoreError::internal(t::theme::THAT_ISNT_A_VENDETTA_THEME.get());
    let all: serde_json::Value = serde_json::from_str(text.trim()).map_err(|_| bad())?;
    let colors: HashMap<String, String> = serde_json::from_value(all["colors"].clone()).map_err(|_| bad())?;
    let colors: HashMap<_, _> = colors.into_iter().filter(|(name, color)| name.len() < 40 && is_color(color)).collect();
    if all["vendettaTheme"] != 1 || colors.is_empty() {
        return Err(bad());
    }
    let name = all["name"].as_str().unwrap_or_default().chars().take(40).collect();
    Ok(ThemeVariant { id: String::new(), name, dark: all["dark"] == true, colors })
}

#[uniffi::export]
impl Vendetta {
    pub fn own_themes(&self) -> Result<Vec<ThemeVariant>> {
        Ok(self.store.setting(THEMES)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default())
    }
    /// Without one of its own ids, it becomes a new one. Returns the id.
    pub fn save_theme(&self, theme: ThemeVariant) -> Result<String> {
        let mut all = self.own_themes()?;
        let name = Some(theme.name.trim()).filter(|n| !n.is_empty()).unwrap_or(t::theme::MY_THEME.get()).to_owned();
        let colors = theme.colors.into_iter().filter(|(_, color)| is_color(color)).collect();
        let place = all.iter().position(|t| t.id == theme.id);
        let next = all.iter().filter_map(|t| t.id.strip_prefix(PREFIX)?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        let theme = ThemeVariant { id: place.map_or_else(|| format!("{PREFIX}{next}"), |_| theme.id), name, colors, ..theme };
        let id = theme.id.clone();
        match place {
            Some(place) => all[place] = theme,
            None => all.push(theme),
        }
        self.keep_themes(&all)?;
        Ok(id)
    }
    /// Trackers that use it go back to their own.
    pub fn remove_theme(&self, id: String) -> Result<()> {
        let mut all = self.own_themes()?;
        all.retain(|t| t.id != id);
        self.keep_themes(&all)
    }
}

impl Vendetta {
    fn keep_themes(&self, all: &[ThemeVariant]) -> Result<()> {
        self.store.set_setting(THEMES, Some(&serde_json::to_string(all).map_err(CoreError::internal)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::all_sources::BUILT_IN;
    use crate::tests::Fixture;

    #[test]
    fn own_themes_can_be_used_and_passed_on() {
        let fixture = Fixture::new();
        let core = fixture.open();
        let made = ThemeVariant { id: "dark".into(), name: " ".into(), dark: true, colors: [("text".into(), "#ffffff".into()), ("card".into(), "red".into())].into() };
        let id = core.save_theme(made).unwrap();
        core.set_theme(BUILT_IN.into(), Some(id.clone())).unwrap();
        let tracker = || core.trackers().unwrap().into_iter().find(|t| t.id == BUILT_IN).unwrap();
        assert_eq!(tracker().theme_override.as_deref(), Some(id.as_str()));
        let mut theme = core.own_themes().unwrap().remove(0);
        assert_eq!((theme.name.as_str(), theme.colors.len()), ("My Theme", 1));
        theme.name = "Night".into();
        assert_eq!(core.save_theme(theme.clone()).unwrap(), id);
        let read = read_theme(theme_text(theme.clone())).unwrap();
        assert_eq!((&read.name, &read.colors, read.dark), (&theme.name, &theme.colors, true));
        assert!(read_theme("{}".into()).is_err() && read_theme("hello".into()).is_err());
        core.remove_theme(id).unwrap();
        assert_eq!(tracker().theme_override, None);
    }
}
