//! The component schema: what plugins return and what native UIs draw.
//!
//! Fields are only ever added, and always optional, so older plugins keep working. `plugins/sdk/vendetta.d.ts` is the
//! same schema for plugin authors; keep the two in step.

pub(crate) mod component;
pub(crate) mod layouts;
pub(crate) mod older;
pub(crate) mod page;
pub(crate) mod parts;
pub(crate) mod series;
pub(crate) mod shapes;

pub use self::component::*;
pub use self::layouts::*;
use self::older::renewed;

pub use self::page::*;
pub use self::parts::*;
pub use self::series::*;

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;


/// What a newer plugin may name before the app knows it counts as missing, and doesn't cost the whole answer.
fn known<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}

/// What happens on a tap.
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
    /// The app's list of trackers to add.
    AddTracker,
    /// The app's settings for reading sources.
    OpenSources,
    /// Which series it is where the comments come from.
    ChooseCommentSeries { provider: String, series: String },
}

