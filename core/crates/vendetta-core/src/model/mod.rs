//! The components and other data that plugins return and the apps draw.

pub(crate) mod component;
pub(crate) mod layouts;
pub(crate) mod legacy_components;
pub(crate) mod page;
pub(crate) mod parts;
pub(crate) mod series;
pub(crate) mod placeholders;

pub use self::component::*;
pub use self::layouts::*;
use self::legacy_components::upgrade_component;

pub use self::page::*;
pub use self::parts::*;
pub use self::series::*;

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Values that the app doesn't know yet, such as those of a newer plugin, become the default instead of making the whole response unreadable.
pub(crate) fn default_if_unknown<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}

/// What happens when the user taps something.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Action {
    OpenSeries { id: String },
    OpenPage { page: PageRef },
    OpenSearch {
        #[serde(default)]
        query: String,
        #[serde(default)]
        filters: HashMap<String, FilterValue>,
    },
    OpenUrl { url: String },
    Share { url: String },
    // The following actions are listed in `APP_ONLY`.
    /// Opens the app's list of trackers that can be added.
    AddTracker,
    /// Opens the app's settings for reading sources.
    OpenSources,
    /// Opens the app's general settings at the switch for mature content.
    OpenMatureContentSetting,
    /// Lets the user choose which series on the provider's site the comments come from.
    ChooseCommentSeries { provider: String, series: String },
}
impl Action {
    /// Actions that plugins may not use. They are deserialized like the others because the app stores its own pages too.
    pub(crate) const APP_ONLY: [&str; 4] = ["addTracker", "openSources", "openMatureContentSetting", "chooseCommentSeries"];
}

