//! A series as it stands in a list, with its badges, numbers and scores.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::library::TrackingStatus;
use crate::t;
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct PageRef {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, serialize_with = "sorted")]
    pub params: HashMap<String, String>,
}

/// Map order must not change cache keys.
pub(super) fn sorted<S: serde::Serializer>(map: &HashMap<String, String>, s: S) -> Result<S::Ok, S::Error> {
    s.collect_map(map.iter().collect::<std::collections::BTreeMap<_, _>>())
}

/// How far someone is with a series in their list, which is not the reader's own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(default, deserialize_with = "known")]
    pub status: Option<TrackingStatus>,
    #[serde(default)]
    pub chapter: Option<String>,
    /// The latest chapter there is.
    #[serde(default)]
    pub total: Option<String>,
    #[serde(default)]
    pub score: Option<String>,
    /// ISO 8601
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// `accent` names a theme colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Badge {
    pub text: String,
    #[serde(default)]
    pub accent: Option<String>,
}

/// A number and what it says. `icon` is one of the names in the SDK; each platform maps it to its own symbol set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Stat {
    /// As it is written. Missing where `amount` says it all.
    #[serde(default)]
    pub value: String,
    /// What it counts, or which site it is from.
    #[serde(default, alias = "site")]
    pub label: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    /// A small square picture, such as a site's icon.
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// Opens when the number is tapped.
    #[serde(default)]
    pub scores: Option<Scores>,
    /// How many places a rank moved up or, below 0, down.
    #[serde(default)]
    pub change: Option<i32>,
    /// How it moved in the site's own words, such as "+8.4%".
    #[serde(default)]
    pub growth: Option<String>,
    /// For bars, whose length is next to the largest.
    #[serde(default)]
    pub amount: Option<f64>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub action: Option<Action>,
}

#[uniffi::export]
impl SeriesItem {
    /// The line below its title. Styles with facts on the cover have already said what the usual one says, and the note has a place of its own there.
    pub fn caption(&self, shows_facts: bool) -> Option<String> {
        let line = if shows_facts && self.kind.is_some() { None } else { self.note.clone().or_else(|| self.subtitle.clone()) };
        let parts: Vec<_> = [self.relation.clone(), line].into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// How a rating came about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Scores {
    pub main: String,
    #[serde(default)]
    pub average: Option<String>,
    /// Highest first.
    pub counts: Vec<ScoreCount>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ScoreCount {
    pub label: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ScoreLine {
    pub label: String,
    pub count: u32,
    /// Of all ratings, from 0 to 1.
    pub share: f64,
    /// Next to the most frequent score, from 0 to 1.
    pub length: f64,
}

#[uniffi::export]
impl Scores {
    pub fn total(&self) -> u32 {
        self.counts.iter().map(|c| c.count).sum()
    }
    pub fn lines(&self) -> Vec<ScoreLine> {
        let of = |count: u32, all: u32| f64::from(count) / f64::from(all.max(1));
        let (total, most) = (self.total(), self.counts.iter().map(|c| c.count).max().unwrap_or(0));
        self.counts.iter().map(|c| ScoreLine { label: c.label.clone(), count: c.count, share: of(c.count, total), length: of(c.count, most) }).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum Publication {
    Releasing,
    Completed,
    Hiatus,
    Cancelled,
    Upcoming,
}

#[uniffi::export]
impl Publication {
    pub fn label(&self) -> String {
        match self {
            Self::Releasing => t::page::RELEASING.get(),
            Self::Completed => t::page::COMPLETED.get(),
            Self::Hiatus => t::page::ON_HIATUS.get(),
            Self::Cancelled => t::page::CANCELLED.get(),
            Self::Upcoming => t::page::UPCOMING.get(),
        }
        .to_owned()
    }
    /// `#rrggbb`, the same in every style.
    pub fn color(&self) -> String {
        match self {
            Self::Releasing => "#1f9d55",
            Self::Completed => "#2f7fd6",
            Self::Hiatus => "#b7791f",
            Self::Cancelled => "#c53030",
            Self::Upcoming => "#7c5cc4",
        }
        .to_owned()
    }
}

/// One series, wherever it is shown. Components use the parts they have room for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SeriesItem {
    pub id: String,
    pub title: String,
    /// In the language it was made in, below the title of a row.
    #[serde(default)]
    pub original_title: Option<String>,
    /// To find it by.
    #[serde(default)]
    pub other_titles: Vec<String>,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub badges: Vec<Badge>,
    #[serde(default)]
    pub stats: Vec<Stat>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// All of them, by the names in the tracker's filter. The reader can give each a colour.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Latest chapter, for update feeds.
    #[serde(default)]
    pub chapter: Option<String>,
    /// Who released it, for update feeds.
    #[serde(default)]
    pub by: Vec<Chip>,
    /// ISO 8601; the UI shows it as a relative time.
    #[serde(default)]
    pub updated_at: Option<String>,
    /// Such as "Manhwa". This and the next two are for styles that write facts on covers.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "known")]
    pub status: Option<Publication>,
    #[serde(default)]
    pub score: Option<String>,
    /// Why it is in the list, such as "976 readers".
    #[serde(default)]
    pub note: Option<String>,
    /// How many places it moved up or, below 0, down in a ranking.
    #[serde(default)]
    pub change: Option<i32>,
    /// Its place in the tracker's own ranking, which can leave some out.
    #[serde(default)]
    pub rank: Option<u32>,
    /// What it is to the series whose page it is on, such as "Sequel".
    #[serde(default)]
    pub relation: Option<String>,
    /// For adults only. Its cover can be blurred in lists.
    #[serde(default)]
    pub mature: bool,
    /// In a list that someone made: how far they are.
    #[serde(default)]
    pub progress: Option<Progress>,
    /// Facts to filter the library by, such as "Type": "Manhwa".
    #[serde(default, serialize_with = "sorted")]
    pub facets: HashMap<String, String>,
}
