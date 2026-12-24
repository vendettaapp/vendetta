//! Every setting, how the app looks, and what stands where.

pub(crate) mod app;
pub(crate) mod buttons;
pub(crate) mod colors;
pub(crate) mod form;
pub(crate) mod licences;
pub(crate) mod menu;
pub(crate) mod options;
pub(crate) mod pages;
pub(crate) mod pictures;
pub(crate) mod reader;
pub(crate) mod styles;
pub(crate) mod tabs;
pub(crate) mod templates;
pub(crate) mod themes;

use crate::{Result, Vendetta};

pub(crate) const MATURE: &str = "mature_content";

pub(crate) fn theme_key(tracker: &str) -> String {
    format!("theme:{tracker}")
}

#[uniffi::export]
impl Vendetta {
    pub fn mature_content(&self) -> Result<bool> {
        Ok(self.store.setting(MATURE)?.as_deref() == Some("true"))
    }

    pub fn clear_cache(&self) -> Result<()> {
        self.store.clear_cache(None)
    }
    /// Of what trackers and sources answered, in bytes.
    pub fn cache_size(&self) -> Result<i64> {
        self.store.cache_size()
    }
}

impl Vendetta {
    /// `None` follows the device's light or dark mode.
    pub fn set_theme(&self, tracker: String, variant: Option<String>) -> Result<()> {
        self.store.set_setting(&theme_key(&tracker), variant.as_deref())
    }

    pub fn set_mature_content(&self, on: bool) -> Result<()> {
        self.store.set_setting(MATURE, Some(if on { "true" } else { "false" }))
    }
}
