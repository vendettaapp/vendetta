//! What a section looks like before its content is there: a component without anything in it, or one of these words.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::*;

pub(super) fn usual() -> Option<Component> {
    Some(Component::series(SeriesLayout::Rail, vec![]))
}
pub(super) fn serialize<S: Serializer>(shape: &Option<Component>, s: S) -> Result<S::Ok, S::Error> {
    match shape {
        Some(shape) => Serialize::serialize(shape, s),
        None => "none".serialize(s),
    }
}
pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Component>, D::Error> {
    let layout = match Value::deserialize(d)? {
        Value::String(word) => match word.as_str() {
            "none" => return Ok(None),
            "hero" => SeriesLayout::Large,
            "grid" => SeriesLayout::Grid,
            "list" => SeriesLayout::Compact,
            _ => known(serde_json::Value::String(word)).unwrap_or_default(),
        },
        // What the app doesn't know looks like most things do.
        value @ Value::Object(_) => return Ok(serde_json::from_value(value).ok().filter(|c| !matches!(c, Component::Unsupported { .. })).or_else(usual)),
        _ => SeriesLayout::Rail,
    };
    Ok(Some(Component::series(layout, vec![])))
}

#[uniffi::export]
impl Component {
    /// The same with something in it that only stands for content. Apps draw bars instead of its words, so what is loading
    /// already has the shape that it will have, in every style.
    pub fn sample(&self) -> Component {
        let mut filled = self.clone();
        // As long as titles are. Nobody reads it.
        let words = |i: usize| ["A title of a series", "One with a longer title to it", "A short one", "The title of another"][i % 4].to_owned();
        let some = |text: &str| Some(text.to_owned());
        let series = |count: usize| (0..count).map(|i| SeriesItem { id: format!("sample {i}"), title: words(i), subtitle: some("What it is"), kind: some("Kind"), ..Default::default() }).collect::<Vec<_>>();
        let lines = "What stands here is a text about it that goes on for a few lines, as long as most of them are. ".repeat(3);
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
                        SeriesLayout::Rows => item.description = Some(lines.clone()),
                        SeriesLayout::Updates => item.chapter = Some(format!("Chapter {}", 10 + i)),
                        _ => {}
                    }
                }
            }
            Self::Collections(c) if c.items.is_empty() => {
                let is_list = c.layout == CollectionLayout::List;
                let count = if c.layout == CollectionLayout::Tiles { 3 } else { 4 };
                c.items = (0..count).map(|i| Collection {
                    title: words(i),
                    subtitle: some("What is in it"),
                    note: None,
                    mature: false,
                    covers: vec![String::new(); if c.layout == CollectionLayout::Tiles { 5 } else { 3 }],
                    author: some("Its author").filter(|_| is_list),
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
                    title: words(i),
                    subtitle: some("Where it goes"),
                    icon: None,
                    image: None,
                    note: None,
                    text: Some(lines.clone()).filter(|_| is_article),
                    source: some("Who wrote it").filter(|_| is_article),
                    created_at: None,
                    mature: false,
                    action: action(),
                }).collect();
                l.groups = vec![LinkGroup { title: None, links }];
            }
            Self::Chips(c) if c.groups.is_empty() => {
                let chips = (0..10).map(|i| Chip { text: ["Something", "Other", "A longer one", "Short", "A thing"][i % 5].into(), ..Default::default() }).collect();
                c.groups = vec![ChipGroup { title: None, chips }];
            }
            Self::People(p) if p.items.is_empty() => p.items = (0..6).map(|_| Person { name: "Somebody".into(), detail: some("Who"), ..Default::default() }).collect(),
            Self::Numbers(n) if n.items.is_empty() => {
                let count = if n.layout == NumberLayout::Columns { 10 } else { 4 };
                n.items = (0..count).map(|i| Stat { value: "123".into(), label: some("Some"), amount: Some([4.0, 7.0, 9.0, 6.0][i % 4]), accent: some("fill"), ..Default::default() }).collect();
            }
            Self::Facts(f) if f.rows.is_empty() => f.rows = (0..5).map(|_| MetadataRow { label: "What".into(), value: some("What it is"), chips: vec![] }).collect(),
            Self::Text(text) if text.text.is_empty() => {
                if text.layout == TextLayout::Intro {
                    (text.title, text.image, text.note) = (Some(words(0)), Some(String::new()), some("What is in it"));
                    text.by = vec![Chip { text: "Its author".into(), ..Default::default() }];
                }
                text.text = lines;
            }
            Self::Comments(c) if c.items.is_empty() => {
                let about = |i: usize| series(4).into_iter().nth(i).filter(|_| matches!(c.layout, CommentLayout::Cards | CommentLayout::Reviews));
                c.items = (0..4).map(|i| Comment { author: "Somebody".into(), text: lines.clone(), series: about(i), ..Default::default() }).collect();
            }
            Self::Pictures(p) if p.items.is_empty() => p.items = (0..6).map(|_| GalleryItem { image: String::new(), caption: some("Which"), flag: None, full: None }).collect(),
            Self::Chapters(_) => return Self::series(SeriesLayout::Compact, vec![]).sample(),
            _ => {}
        }
        filled
    }
}
