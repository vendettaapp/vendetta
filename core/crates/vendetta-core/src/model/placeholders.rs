//! The placeholder of a section, which is shown until its content is loaded: an empty component, or one of a few names.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::*;

pub(super) fn default_placeholder() -> Option<Component> {
    Some(Component::series(SeriesLayout::Rail, vec![]))
}
pub(super) fn serialize<S: Serializer>(placeholder: &Option<Component>, serializer: S) -> Result<S::Ok, S::Error> {
    match placeholder {
        Some(placeholder) => Serialize::serialize(placeholder, serializer),
        None => "none".serialize(serializer),
    }
}
pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Component>, D::Error> {
    let layout = match Value::deserialize(d)? {
        Value::String(name) => match name.as_str() {
            "none" => return Ok(None),
            "hero" => SeriesLayout::Large,
            "grid" => SeriesLayout::Grid,
            "list" => SeriesLayout::Compact,
            _ => default_if_unknown(serde_json::Value::String(name)).unwrap_or_default(),
        },
        // An unknown component gets the default placeholder.
        value @ Value::Object(_) => return Ok(serde_json::from_value(value).ok().filter(|component| !matches!(component, Component::Unsupported { .. })).or_else(default_placeholder)),
        _ => SeriesLayout::Rail,
    };
    Ok(Some(Component::series(layout, vec![])))
}

#[uniffi::export]
impl Component {
    /// Returns the component filled with sample content. The apps draw gray bars instead of the texts, so that a section that is loading has
    /// its final layout in every style.
    pub fn sample(&self) -> Component {
        let mut filled = self.clone();
        // These texts have the usual length of titles and are never readable.
        let sample_title = |i: usize| ["A title of a series", "One with a longer title to it", "A short one", "The title of another"][i % 4].to_owned();
        let to_option = |text: &str| Some(text.to_owned());
        let series = |count: usize| (0..count).map(|i| SeriesItem { id: format!("sample {i}"), title: sample_title(i), subtitle: to_option("What it is"), kind: to_option("Kind"), ..Default::default() }.with_caption()).collect::<Vec<_>>();
        let paragraph = "What stands here is a text about it that goes on for a few lines, as long as most of them are. ".repeat(3);
        let action = || Action::OpenSources;
        match &mut filled {
            Self::Series(s) if s.items.is_empty() && s.groups.is_empty() => {
                s.items = series(match s.layout {
                    SeriesLayout::Large | SeriesLayout::Full => 1,
                    SeriesLayout::Focus => 3,
                    SeriesLayout::Rail | SeriesLayout::Compact | SeriesLayout::Rows | SeriesLayout::Ranking | SeriesLayout::Updates => 6,
                    SeriesLayout::Grid => 12,
                    SeriesLayout::Columns => s.rows.max(1) as usize * 2,
                });
                for (i, item) in s.items.iter_mut().enumerate() {
                    match s.layout {
                        SeriesLayout::Rows => item.description = Some(paragraph.clone()),
                        SeriesLayout::Updates => item.chapter = Some(format!("Chapter {}", 10 + i)),
                        _ => {}
                    }
                }
            }
            Self::Collections(c) if c.items.is_empty() => {
                let is_list = c.layout == CollectionLayout::List;
                let count = if c.layout == CollectionLayout::Tiles { 3 } else { 4 };
                c.items = (0..count).map(|i| Collection {
                    title: sample_title(i),
                    subtitle: to_option("What is in it"),
                    note: None,
                    mature: false,
                    covers: vec![String::new(); if c.layout == CollectionLayout::Tiles { 5 } else { 3 }],
                    author: to_option("Its author").filter(|_| is_list),
                    avatar: None,
                    text: None,
                    created_at: None,
                    stats: vec![],
                    accent: None,
                    action: action(),
                }).collect();
            }
            Self::Links(l) if l.groups.is_empty() => {
                let is_article = l.layout == LinkLayout::Articles;
                let links = (0..5).map(|i| LinkRow {
                    title: sample_title(i),
                    subtitle: to_option("Where it goes"),
                    icon: None,
                    image: None,
                    note: None,
                    text: Some(paragraph.clone()).filter(|_| is_article),
                    source: to_option("Who wrote it").filter(|_| is_article),
                    created_at: None,
                    mature: false,
                    action: action(),
                }).collect();
                l.groups = vec![LinkGroup { title: None, links }];
            }
            Self::Chips(c) if c.groups.is_empty() => {
                let chips = (0..10).map(|i| Chip { text: ["Something", "Other", "A longer one", "Short", "A thing"][i % 5].into(), ..Default::default() }).collect();
                c.groups = vec![ChipGroup { chips, ..Default::default() }];
            }
            Self::People(p) if p.items.is_empty() => p.items = (0..6).map(|_| Person { name: "Somebody".into(), detail: to_option("Who"), ..Default::default() }).collect(),
            Self::Numbers(n) if n.items.is_empty() => {
                let count = if n.layout == NumberLayout::Columns { 10 } else { 4 };
                n.items = (0..count).map(|i| Stat { value: "123".into(), label: to_option("Some"), amount: Some([4.0, 7.0, 9.0, 6.0][i % 4]), accent: to_option("fill"), ..Default::default() }).collect();
            }
            Self::Facts(f) if f.rows.is_empty() => f.rows = (0..5).map(|_| MetadataRow { label: "What".into(), value: to_option("What it is"), chips: vec![] }).collect(),
            Self::Text(text) if text.text.is_empty() => {
                if text.layout == TextLayout::Intro {
                    (text.title, text.image, text.note) = (Some(sample_title(0)), Some(String::new()), to_option("What is in it"));
                    text.by = vec![Chip { text: "Its author".into(), ..Default::default() }];
                }
                text.text = paragraph;
            }
            Self::Comments(c) if c.items.is_empty() => {
                let sample_series = |i: usize| series(4).into_iter().nth(i).filter(|_| matches!(c.layout, CommentLayout::Cards | CommentLayout::Reviews));
                c.items = (0..4).map(|i| Comment { author: "Somebody".into(), text: paragraph.clone(), series: sample_series(i), ..Default::default() }).collect();
            }
            Self::Images(p) if p.items.is_empty() => p.items = (0..6).map(|_| GalleryItem { image: String::new(), caption: to_option("Which"), flag: None, full: None }).collect(),
            Self::Chapters(_) => return Self::series(SeriesLayout::Compact, vec![]).sample(),
            _ => {}
        }
        filled
    }
}
