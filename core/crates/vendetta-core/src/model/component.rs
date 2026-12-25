//! Everything a page can be made of.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::t;
use super::*;

pub(super) fn three() -> u32 {
    3
}

/// Series, in whatever way they are listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesSet {
    #[serde(default)]
    pub items: Vec<SeriesItem>,
    /// Instead of `items`, each with a heading.
    #[serde(default)]
    pub groups: Vec<SeriesGroup>,
    #[serde(default, deserialize_with = "known")]
    pub layout: SeriesLayout,
    /// Of the covers in a rail.
    #[serde(default, deserialize_with = "known")]
    pub size: CoverSize,
    /// Numbers on the covers of a rail.
    #[serde(default)]
    pub ranked: bool,
    /// How many are in one of the `Columns`.
    #[serde(default = "three")]
    pub rows: u32,
    /// A heading for each day of `Updates`.
    #[serde(default)]
    pub days: bool,
    /// The app fills it in from the reader's library, and hides it while that is empty.
    #[serde(default, deserialize_with = "known")]
    pub library: Option<LibraryRailKind>,
}

impl Default for SeriesSet {
    fn default() -> Self {
        Self { items: vec![], groups: vec![], layout: SeriesLayout::default(), size: CoverSize::default(), ranked: false, rows: three(), days: false, library: None }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct CollectionSet {
    #[serde(default)]
    pub items: Vec<Collection>,
    #[serde(default, deserialize_with = "known")]
    pub layout: CollectionLayout,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct LinkSet {
    #[serde(default)]
    pub groups: Vec<LinkGroup>,
    #[serde(default, deserialize_with = "known")]
    pub layout: LinkLayout,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ChipSet {
    #[serde(default)]
    pub groups: Vec<ChipGroup>,
    #[serde(default, deserialize_with = "known")]
    pub layout: ChipLayout,
    /// Show this many of each group before "+N".
    #[serde(default)]
    pub limit: Option<u32>,
}

/// The top of the page of a series.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct HeaderSet {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub badges: Vec<Badge>,
    #[serde(default)]
    pub details: Vec<String>,
    /// For styles that put facts next to the cover. Others show `badges` and `details`.
    #[serde(default)]
    pub facts: Vec<Chip>,
    #[serde(default)]
    pub people: Vec<Chip>,
    /// The country of `subtitle`: two letters.
    #[serde(default)]
    pub flag: Option<String>,
    /// All its names, by language.
    #[serde(default)]
    pub titles: Vec<ChipGroup>,
    /// Wide, for styles that have a picture across the page. Others use the cover.
    #[serde(default)]
    pub art: Option<String>,
}

/// Cast and authors, with their pictures.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct PeopleSet {
    #[serde(default)]
    pub items: Vec<Person>,
    #[serde(default, deserialize_with = "known")]
    pub layout: Flow,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct NumberSet {
    #[serde(default)]
    pub items: Vec<Stat>,
    #[serde(default, deserialize_with = "known")]
    pub layout: NumberLayout,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct FactSet {
    #[serde(default)]
    pub rows: Vec<MetadataRow>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct TextSet {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default, deserialize_with = "known")]
    pub tone: NoticeTone,
    #[serde(default)]
    pub button: Option<ActionButton>,
    /// From here on, only `intro` shows them.
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub mature: bool,
    /// Who made it.
    #[serde(default)]
    pub by: Vec<Chip>,
    /// Such as "16 series · 4 followers".
    #[serde(default)]
    pub note: Option<String>,
    /// ISO 8601
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub buttons: Vec<ActionButton>,
    #[serde(default, deserialize_with = "known")]
    pub layout: TextLayout,
}

/// In reading order: every comment, then its answers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct CommentSet {
    #[serde(default)]
    pub items: Vec<Comment>,
    /// The plugin they come from, whose icon stands with them. Trackers leave it out.
    #[serde(default)]
    pub provider: Option<String>,
    /// Whose they are, for those that come from a provider.
    #[serde(default)]
    pub heading: Option<String>,
    /// Instead of comments.
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub buttons: Vec<ActionButton>,
    #[serde(default, deserialize_with = "known")]
    pub layout: CommentLayout,
}

/// Covers and other pictures of one series.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct PictureSet {
    #[serde(default)]
    pub items: Vec<GalleryItem>,
    #[serde(default, deserialize_with = "known")]
    pub layout: Flow,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ButtonSet {
    #[serde(default)]
    pub buttons: Vec<ActionButton>,
}

/// Filled in by the app from the plugin's `chapters` function.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ChapterSet {
    #[serde(default)]
    pub series: String,
    /// Language codes that have chapters.
    #[serde(default)]
    pub languages: Vec<String>,
}

/// Everything a page can be made of. Each says what is in it, and `layout` how it is laid out; the look comes from the style.
/// A new field is always optional, and what isn't given isn't drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Enum)]
#[serde(remote = "Self", tag = "type", rename_all = "camelCase")]
pub enum Component {
    Series(SeriesSet),
    Collections(CollectionSet),
    Links(LinkSet),
    Chips(ChipSet),
    Header(HeaderSet),
    People(PeopleSet),
    Numbers(NumberSet),
    Facts(FactSet),
    Text(TextSet),
    Comments(CommentSet),
    Pictures(PictureSet),
    Buttons(ButtonSet),
    Chapters(ChapterSet),
    /// A component this app version doesn't know, without a fallback. UIs skip it.
    #[serde(skip_deserializing)]
    Unsupported { name: String },
}

pub(super) const COMPONENTS: &[&str] = &["series", "collections", "links", "chips", "header", "people", "numbers", "facts", "text", "comments", "pictures", "buttons", "chapters"];

impl Component {
    pub(crate) fn series(layout: SeriesLayout, items: Vec<SeriesItem>) -> Self {
        Self::Series(SeriesSet { layout, items, ..Default::default() })
    }
    pub(crate) fn library(kind: LibraryRailKind) -> Self {
        Self::Series(SeriesSet { library: Some(kind), ..Default::default() })
    }
    pub(crate) fn text(text: impl Into<String>) -> Self {
        Self::Text(TextSet { text: text.into(), ..Default::default() })
    }
    pub(crate) fn buttons(buttons: Vec<ActionButton>) -> Self {
        Self::Buttons(ButtonSet { buttons })
    }

    /// Every list of series in it.
    pub(crate) fn lists_mut(&mut self) -> Vec<&mut Vec<SeriesItem>> {
        match self {
            Self::Series(s) => std::iter::once(&mut s.items).chain(s.groups.iter_mut().map(|g| &mut g.items)).collect(),
            _ => vec![],
        }
    }
    /// What the reader may call a section without a title.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Text(_) => t::page::NOTICE.get(),
            Self::Buttons(_) => t::page::BUTTONS.get(),
            Self::Links(l) => match l.layout {
                LinkLayout::Cards | LinkLayout::Slim => t::page::BANNER.get(),
                LinkLayout::Articles => t::page::ARTICLES.get(),
                LinkLayout::List => t::page::LINKS.get(),
            },
            Self::Chips(_) => t::page::LINKS.get(),
            Self::People(_) => t::page::PEOPLE.get(),
            Self::Comments(c) if matches!(c.layout, CommentLayout::Reviews | CommentLayout::Cards) => t::page::REVIEWS.get(),
            Self::Comments(_) => t::page::COMMENTS.get(),
            Self::Numbers(_) => t::page::NUMBERS.get(),
            _ => t::page::SERIES.get(),
        }
    }
}

impl Serialize for Component {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Component::serialize(self, s)
    }
}

impl<'de> Deserialize<'de> for Component {
    /// Newer components fall back to whatever their plugin suggests, and otherwise to `Unsupported`.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut value = renewed(Value::deserialize(d)?);
        loop {
            let name = value.get("type").and_then(Value::as_str).ok_or_else(|| D::Error::missing_field("type"))?;
            if COMPONENTS.contains(&name) {
                return Component::deserialize(value).map_err(D::Error::custom);
            }
            let name = name.to_owned();
            match value.get_mut("fallback").map(Value::take) {
                Some(next) if next.is_object() => value = renewed(next),
                _ => return Ok(Self::Unsupported { name }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unknown_components_use_their_fallback() {
        let c: Component = serde_json::from_value(json!({
            "type": "hologram",
            "fallback": { "type": "future", "fallback": { "type": "expandableText", "text": "hi" } }
        }))
        .unwrap();
        assert_eq!(c, Component::text("hi"));
        let c: Component = serde_json::from_value(json!({ "type": "hologram" })).unwrap();
        assert_eq!(c, Component::Unsupported { name: "hologram".into() });
    }

    #[test]
    fn component_names_match_the_enum() {
        for name in COMPONENTS {
            let empty = serde_json::from_value::<Component>(json!({ "type": name })).unwrap();
            assert_eq!(serde_json::to_value(&empty).unwrap()["type"], *name);
            // Whatever loads has a shape until then. A header is made from what is known already, and buttons are there at once.
            assert!(["header", "buttons"].contains(name) || empty.sample() != empty, "{name}");
        }
    }

    #[test]
    fn older_names_are_the_same_components() {
        let now = |old: Value| serde_json::to_value(serde_json::from_value::<Component>(old).unwrap()).unwrap();
        let has = |old: Value, new: Value| {
            let now = now(old);
            for (key, value) in new.as_object().unwrap() {
                assert_eq!(now[key], *value, "{key} of {now}");
            }
        };
        let one = json!([{ "id": "a", "title": "A" }]);
        has(json!({ "type": "heroCarousel", "items": one }), json!({ "type": "series", "layout": "large" }));
        has(json!({ "type": "heroCarousel", "items": one, "layout": "focus" }), json!({ "layout": "focus" }));
        has(json!({ "type": "coverRail", "items": one, "size": "large", "ranked": true }), json!({ "layout": "rail", "size": "large", "ranked": true }));
        has(json!({ "type": "seriesList", "items": one }), json!({ "layout": "rows" }));
        has(json!({ "type": "seriesList", "items": one, "style": "updates", "days": true }), json!({ "layout": "updates", "days": true }));
        has(json!({ "type": "rankedColumns", "items": one, "rows": 5 }), json!({ "layout": "columns", "rows": 5 }));
        has(json!({ "type": "libraryRail", "show": "history" }), json!({ "type": "series", "library": "history" }));
        has(json!({ "type": "categories", "items": [] }), json!({ "type": "collections", "layout": "tiles" }));
        has(json!({ "type": "collections", "items": [], "flow": "list" }), json!({ "layout": "list" }));
        has(json!({ "type": "message", "title": "Nothing" }), json!({ "type": "text", "title": "Nothing", "layout": "page" }));
        has(json!({ "type": "notice", "text": "Hello", "tone": "good" }), json!({ "type": "text", "tone": "good", "layout": "box" }));
        has(json!({ "type": "gallery", "items": [] }), json!({ "type": "pictures", "layout": "grid" }));

        let read = |old: Value| serde_json::from_value::<Component>(old).unwrap();
        let Component::Series(s) = read(json!({ "type": "schedule", "days": [{ "title": "Friday", "items": one }] })) else { panic!() };
        assert_eq!((s.groups[0].title.as_str(), s.groups[0].items.len(), s.size), ("Friday", 1, CoverSize::Small));
        let link = json!({ "title": "A", "action": { "type": "openUrl", "url": "https://a.example" } });
        for (name, layout) in [("banner", LinkLayout::Cards), ("articles", LinkLayout::Articles)] {
            let Component::Links(l) = read(json!({ "type": name, "items": [link] })) else { panic!() };
            assert_eq!((l.groups[0].links[0].title.as_str(), l.layout), ("A", layout));
        }
        let Component::Chips(c) = read(json!({ "type": "tagGroup", "chips": [{ "text": "Sea" }], "limit": 4 })) else { panic!() };
        assert_eq!((c.groups[0].chips[0].text.as_str(), c.limit, c.layout), ("Sea", Some(4), ChipLayout::Wrap));
        let numbers = |old: Value| if let Component::Numbers(n) = read(old) { n } else { panic!() };
        let n = numbers(json!({ "type": "ratings", "items": [{ "site": "A", "value": "8" }] }));
        assert_eq!((n.items[0].label.as_deref(), n.layout), (Some("A"), NumberLayout::Sites));
        let n = numbers(json!({ "type": "barList", "items": [{ "label": "10", "value": 5, "note": "five" }, { "label": "9", "value": 2.5 }] }));
        assert_eq!((n.items[0].amount, n.items[0].value.as_str(), n.items[1].value.as_str(), n.layout), (Some(5.0), "five", "", NumberLayout::Bars));
        let n = numbers(json!({ "type": "figures", "items": [{ "label": "A", "value": "1", "change": "8%", "trend": "down" }, { "label": "B", "value": "1", "change": "+2%", "trend": "up" }] }));
        assert_eq!([n.items[0].growth.as_deref(), n.items[1].growth.as_deref()], [Some("−8%"), Some("+2%")]);
        let Component::Comments(c) = read(json!({ "type": "reviewList", "reviews": [{ "author": "A", "text": "Good", "opinion": "positive" }] })) else { panic!() };
        assert_eq!((c.items[0].opinion, c.layout), (Some(Opinion::Positive), CommentLayout::Reviews));
    }

    #[test]
    fn what_loads_has_the_shape_of_what_comes() {
        let shape = |given: Value| serde_json::from_value::<Section>(given).unwrap().placeholder;
        assert_eq!(shape(json!({ "id": "a" })), Some(Component::series(SeriesLayout::Rail, vec![])));
        assert_eq!(shape(json!({ "id": "a", "placeholder": "hero" })), Some(Component::series(SeriesLayout::Large, vec![])));
        assert_eq!(shape(json!({ "id": "a", "placeholder": "none" })), None);
        assert_eq!(shape(json!({ "id": "a", "placeholder": "updates" })), Some(Component::series(SeriesLayout::Updates, vec![])));
        assert_eq!(shape(json!({ "id": "a", "placeholder": "spiral" })), Some(Component::series(SeriesLayout::Rail, vec![])));
        let tiles = shape(json!({ "id": "a", "placeholder": { "type": "collections", "layout": "tiles" } }));
        assert_eq!(tiles, Some(Component::Collections(CollectionSet { items: vec![], layout: CollectionLayout::Tiles })));
        for section in [Section { placeholder: tiles, ..Default::default() }, Section::default()] {
            assert_eq!(serde_json::from_value::<Section>(serde_json::to_value(&section).unwrap()).unwrap(), section);
        }
        let Component::Series(filled) = Component::series(SeriesLayout::Grid, vec![]).sample() else { panic!() };
        assert_eq!(filled.items.len(), 12);
    }

    #[test]
    fn what_is_not_known_yet_costs_nothing_else() {
        let c: Component = serde_json::from_value(json!({
            "type": "heroCarousel", "layout": "sphere", "items": [{ "id": "a", "title": "A", "status": "paused" }],
        }))
        .unwrap();
        let Component::Series(s) = c else { panic!() };
        assert_eq!((s.layout, s.items[0].status), (SeriesLayout::Large, None));
    }

    #[test]
    fn newer_layouts_fall_back() {
        let c: Component = serde_json::from_value(json!({ "type": "comments", "items": [{ "author": "A", "title": "Good", "score": "8/10" }], "layout": "spiral" })).unwrap();
        assert!(matches!(&c, Component::Comments(CommentSet { items, layout: CommentLayout::Thread, .. }) if items[0].score.as_deref() == Some("8/10")));
        let c: Component = serde_json::from_value(json!({ "type": "people", "items": [{ "name": "A" }] })).unwrap();
        assert!(matches!(c, Component::People(PeopleSet { layout: Flow::Rail, .. })));
    }

    #[test]
    fn spoilers_are_parts_of_a_text() {
        let parts = |text: &str| text_parts(text.into()).into_iter().map(|p| (p.text, p.is_spoiler)).collect::<Vec<_>>();
        assert_eq!(parts("He ||dies|| here"), [("He ".into(), false), ("dies".into(), true), (" here".into(), false)]);
        assert_eq!(parts("||all||"), [("all".into(), true)]);
        assert_eq!(parts("a || b"), [("a ".into(), false), ("|| b".into(), false)]);
        assert_eq!(parts(""), []);
    }

    #[test]
    fn components_survive_the_cache() {
        let c = Component::Series(SeriesSet { layout: SeriesLayout::Columns, rows: 4, ..Default::default() });
        let text = serde_json::to_string(&SectionContent { component: c.clone(), cursor: None }).unwrap();
        assert_eq!(serde_json::from_str::<SectionContent>(&text).unwrap().component, c);
    }
}
