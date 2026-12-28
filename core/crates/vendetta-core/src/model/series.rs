//! A series in a list, with its badges, numbers and scores.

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
    #[serde(default, serialize_with = "serialize_sorted")]
    pub params: HashMap<String, String>,
}

/// Serializes the map in a fixed order, because the result is part of cache keys.
pub(super) fn serialize_sorted<S: serde::Serializer>(map: &HashMap<String, String>, s: S) -> Result<S::Ok, S::Error> {
    s.collect_map(map.iter().collect::<std::collections::BTreeMap<_, _>>())
}

/// The progress that the owner of a public list has with a series. It is not the progress of the user of this app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub status: Option<TrackingStatus>,
    #[serde(default)]
    pub chapter: Option<String>,
    /// The latest chapter that has been released.
    #[serde(default)]
    pub total: Option<String>,
    #[serde(default)]
    pub score: Option<String>,
    /// ISO 8601
    #[serde(default)]
    pub updated_at: Option<String>,
}

/// A badge. `accent` is the name of a theme color.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Badge {
    pub text: String,
    #[serde(default)]
    pub accent: Option<String>,
}

/// A number with a label. `icon` is one of the names in the SDK. Each platform maps it to its own symbols.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Stat {
    /// The formatted value. It can be missing if `amount` is enough.
    #[serde(default)]
    pub value: String,
    /// What the number counts, or the site that it comes from.
    #[serde(default, alias = "site")]
    pub label: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    /// A small square image, such as the icon of a site.
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    /// The distribution of the scores, shown when the user taps the number.
    #[serde(default)]
    pub scores: Option<Scores>,
    /// By how many places the rank went up, or down if it is negative.
    #[serde(default)]
    pub change: Option<i32>,
    /// The change as the site writes it, such as "+8.4%".
    #[serde(default)]
    pub growth: Option<String>,
    /// The value for bars. The largest value has the full length.
    #[serde(default)]
    pub amount: Option<f64>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub action: Option<Action>,
}

/// The line below a title. It is created together with the item, so that lists don't have to call the core while they scroll.
#[derive(Debug, Clone, Default, PartialEq, uniffi::Record)]
pub struct Caption {
    pub default_text: Option<String>,
    /// For styles with facts on the cover, where the default text would repeat them. These styles show the note separately.
    pub beside_facts: Option<String>,
}

impl SeriesItem {
    pub(crate) fn with_caption(self) -> Self {
        Self { caption: self.make_caption(), ..self }
    }
    pub(crate) fn make_caption(&self) -> Caption {
        // Below a cover there is only room for two facts, such as the kind and the status in "Manga · Seinen · 2006 · Ongoing".
        let short_subtitle = self.subtitle.as_ref().map(|subtitle| match subtitle.split(" · ").collect::<Vec<_>>()[..] {
            [first, .., last] if subtitle.matches(" · ").count() > 1 => format!("{first} · {last}"),
            _ => subtitle.clone(),
        });
        let text = self.note.as_ref().or(short_subtitle.as_ref());
        let join_relation = |text: Option<&String>| {
            let parts: Vec<_> = [self.relation.as_ref(), text].into_iter().flatten().map(String::as_str).collect();
            (!parts.is_empty()).then(|| parts.join(" · "))
        };
        Caption { default_text: join_relation(text), beside_facts: join_relation(text.filter(|_| self.kind.is_none())) }
    }
}

/// How the scores of a series are distributed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Scores {
    pub main: String,
    #[serde(default)]
    pub average: Option<String>,
    /// The number of ratings for each score, highest score first.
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
    /// The share of all ratings, from 0 to 1.
    pub share: f64,
    /// The length of the bar compared with the most frequent score, from 0 to 1.
    pub length: f64,
}

#[uniffi::export]
impl Scores {
    pub fn total(&self) -> u32 {
        self.counts.iter().map(|c| c.count).sum()
    }
    pub fn lines(&self) -> Vec<ScoreLine> {
        let fraction = |count: u32, whole: u32| f64::from(count) / f64::from(whole.max(1));
        let (total, highest_count) = (self.total(), self.counts.iter().map(|score| score.count).max().unwrap_or(0));
        self.counts.iter().map(|score| ScoreLine { label: score.label.clone(), count: score.count, share: fraction(score.count, total), length: fraction(score.count, highest_count) }).collect()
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
            Self::Cancelled => t::page::CANCELED.get(),
            Self::Upcoming => t::page::UPCOMING.get(),
        }
        .to_owned()
    }
    /// The color as `#rrggbb`. It is the same in every style.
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

/// How a series is related to another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum RelationKind {
    Sequel,
    Prequel,
    SideStory,
    SpinOff,
    Parent,
    Alternative,
    Adaptation,
    Other,
}

/// The forms of a title that the user can choose from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct Titles {
    #[serde(default)]
    pub english: Option<String>,
    /// The title in Latin letters, such as "Sousou no Frieren".
    #[serde(default)]
    pub romanized: Option<String>,
    /// The title in the original script.
    #[serde(default)]
    pub original: Option<String>,
    /// The title that the tracker uses, if one of the other forms has replaced it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}

/// A series as it appears in lists. Components show the fields that they have room for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SeriesItem {
    pub id: String,
    pub title: String,
    /// The title in the original language, shown below the title of a row.
    #[serde(default)]
    pub original_title: Option<String>,
    /// Other titles that a search should find.
    #[serde(default)]
    pub other_titles: Vec<String>,
    /// The writers and artists, by whom the user can hide series.
    #[serde(default)]
    pub authors: Vec<String>,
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
    /// All genres, named as in the tracker's filter. The user can give each of them a color.
    #[serde(default)]
    pub genres: Vec<String>,
    /// The latest chapter, for lists of updates.
    #[serde(default)]
    pub chapter: Option<String>,
    /// The groups that released the chapter, for lists of updates.
    #[serde(default)]
    pub by: Vec<Chip>,
    /// ISO 8601. The apps show it as a relative time.
    #[serde(default)]
    pub updated_at: Option<String>,
    /// The type, such as "Manhwa". This and the next two fields are for styles that show facts on covers.
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub status: Option<Publication>,
    #[serde(default)]
    pub score: Option<String>,
    /// The reason why the series is in the list, such as "976 readers".
    #[serde(default)]
    pub note: Option<String>,
    /// By how many places it went up in a ranking, or down if it is negative.
    #[serde(default)]
    pub change: Option<i32>,
    /// The position in the tracker's ranking. Some positions can be missing from the list.
    #[serde(default)]
    pub rank: Option<u32>,
    /// The relation to the series whose page shows it, such as "Sequel".
    #[serde(default)]
    pub relation: Option<String>,
    /// The same relation in a form that the app can evaluate.
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub relation_kind: Option<RelationKind>,
    /// How many users recommend it to readers of another series.
    #[serde(default)]
    pub votes: Option<u32>,
    /// The code of the country of origin (two letters).
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub titles: Option<Titles>,
    /// Whether it is for adults only. The cover can be blurred in lists.
    #[serde(default)]
    pub mature: bool,
    /// The progress of the list's owner, in a list that a user of the site made.
    #[serde(default)]
    pub progress: Option<Progress>,
    /// Facts to filter the library by, such as "Type": "Manhwa".
    #[serde(default, serialize_with = "serialize_sorted")]
    pub facets: HashMap<String, String>,
    /// Created when the item is passed to the apps.
    #[serde(skip)]
    pub caption: Caption,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_combine_the_relation_with_the_note_or_the_subtitle() {
        let captions_of = |relation: Option<&str>, note: Option<&str>, kind: Option<&str>| {
            let to_option = |text: Option<&str>| text.map(str::to_owned);
            let caption = SeriesItem { subtitle: to_option(Some("By someone")), relation: to_option(relation), note: to_option(note), kind: to_option(kind), ..Default::default() }.with_caption().caption;
            (caption.default_text.unwrap_or_default(), caption.beside_facts.unwrap_or_default())
        };
        let both = |line: &str| (line.to_owned(), line.to_owned());
        assert_eq!(captions_of(None, None, None), both("By someone"));
        let detailed = SeriesItem { subtitle: Some("Manga · Seinen · 2006 · Ongoing".into()), ..Default::default() }.with_caption();
        assert_eq!(detailed.caption.default_text.as_deref(), Some("Manga · Ongoing"));
        assert_eq!(captions_of(Some("Sequel"), Some("Read it first"), None), both("Sequel · Read it first"));
        assert_eq!(captions_of(Some("Sequel"), None, Some("Manga")), ("Sequel · By someone".into(), "Sequel".into()), "the facts on the cover replace the subtitle");
    }
}
