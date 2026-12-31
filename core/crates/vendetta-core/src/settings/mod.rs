//! All settings, their screens, and the appearance of the app.

pub(crate) mod app;
pub(crate) mod buttons;
pub(crate) mod colors;
pub(crate) mod form;
pub(crate) mod layers;
pub(crate) mod licenses;
pub(crate) mod appearance;
pub(crate) mod menu;
pub(crate) mod options;
pub(crate) mod pages;
pub(crate) mod illustrations;
pub(crate) mod reader;
pub(crate) mod reader_pages;
pub(crate) mod styles;
pub(crate) mod tabs;
pub(crate) mod templates;
pub(crate) mod themes;

use crate::trackers::manifest::Theme;
use crate::{Result, Vendetta};

pub(crate) const MATURE_CONTENT: &str = "mature_content";

pub(crate) fn theme_key(tracker: &str) -> String {
    format!("theme:{tracker}")
}
/// The key of the theme for the device's light or dark mode, which is used while no theme is selected for both.
pub(crate) fn day_or_night_theme_key(tracker: &str, dark: bool) -> String {
    format!("{}:{}", theme_key(tracker), if dark { "dark" } else { "light" })
}

#[uniffi::export]
impl Vendetta {
    pub fn allows_mature_content(&self) -> Result<bool> {
        Ok(self.store.setting(MATURE_CONTENT)?.as_deref() == Some("true"))
    }

    pub fn clear_cache(&self) -> Result<()> {
        self.store.clear_cache(None)
    }
    /// The size of all cached responses in bytes.
    pub fn cache_size(&self) -> Result<i64> {
        self.store.cache_size()
    }
}

impl Vendetta {
    /// `None` follows the device's light or dark mode.
    pub fn set_theme(&self, tracker: String, variant: Option<String>) -> Result<()> {
        self.store.set_setting(&theme_key(&tracker), variant.as_deref())
    }

    /// Replaces the tracker's default light and dark variants with the selected ones. Returns the variant selected for both modes, if any.
    pub(crate) fn apply_selected_themes(&self, tracker: &str, theme: &mut Theme) -> Result<Option<String>> {
        let (light, dark) = (self.store.setting(&day_or_night_theme_key(tracker, false))?, self.store.setting(&day_or_night_theme_key(tracker, true))?);
        let exists = |id: &String, dark: bool| theme.variants.iter().any(|v| &v.id == id && v.dark == dark);
        let (light, dark) = (light.filter(|id| exists(id, false)), dark.filter(|id| exists(id, true)));
        theme.light = light.unwrap_or(std::mem::take(&mut theme.light));
        theme.dark = dark.unwrap_or(std::mem::take(&mut theme.dark));
        Ok(self.store.setting(&theme_key(tracker))?.filter(|id| theme.variants.iter().any(|v| &v.id == id)))
    }

    pub fn set_mature_content(&self, on: bool) -> Result<()> {
        self.store.set_setting(MATURE_CONTENT, Some(if on { "true" } else { "false" }))
    }
}
