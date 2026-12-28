//! The components that a page can be made of, and the data that each of them shows.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::t;
use super::*;

pub(super) fn default_rows() -> u32 {
    3
}

/// A list of series. `layout` says how it is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct SeriesSet {
    #[serde(default)]
    pub items: Vec<SeriesItem>,
    /// Used instead of `items`. Every group has a heading.
    #[serde(default)]
    pub groups: Vec<SeriesGroup>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: SeriesLayout,
    /// The size of the covers in a rail.
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub size: CoverSize,
    /// Whether the covers of a rail show their position as a number.
    #[serde(default)]
    pub ranked: bool,
    /// The number of series in each column of `SeriesLayout::Columns`.
    #[serde(default = "default_rows")]
    pub rows: u32,
    /// Whether `SeriesLayout::Updates` has a heading for each day.
    #[serde(default)]
    pub days: bool,
    /// The app fills this component with series from the user's library. It is hidden when there are none.
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub library: Option<LibraryRailKind>,
}

impl Default for SeriesSet {
    fn default() -> Self {
        Self { items: vec![], groups: vec![], layout: SeriesLayout::default(), size: CoverSize::default(), ranked: false, rows: default_rows(), days: false, library: None }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct CollectionSet {
    #[serde(default)]
    pub items: Vec<Collection>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: CollectionLayout,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct LinkSet {
    #[serde(default)]
    pub groups: Vec<LinkGroup>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: LinkLayout,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ChipSet {
    #[serde(default)]
    pub groups: Vec<ChipGroup>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: ChipLayout,
    /// How many chips of each group are visible before "+N".
    #[serde(default)]
    pub limit: Option<u32>,
}

/// The top of a series page.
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
    /// For styles that show facts next to the cover. Other styles show `badges` and `details`.
    #[serde(default)]
    pub facts: Vec<Chip>,
    #[serde(default)]
    pub people: Vec<Chip>,
    /// The country code (two letters) that belongs to `subtitle`.
    #[serde(default)]
    pub flag: Option<String>,
    /// All titles of the series, grouped by language.
    #[serde(default)]
    pub titles: Vec<ChipGroup>,
    /// A wide image for styles that show one across the page. Other styles use the cover.
    #[serde(default)]
    pub art: Option<String>,
}

/// Characters and authors with their images.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct PeopleSet {
    #[serde(default)]
    pub items: Vec<Person>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: Flow,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct NumberSet {
    #[serde(default)]
    pub items: Vec<Stat>,
    #[serde(default, deserialize_with = "default_if_unknown")]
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
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub tone: NoticeTone,
    #[serde(default)]
    pub button: Option<ActionButton>,
    /// This and the following fields are only shown by `TextLayout::Intro`.
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub mature: bool,
    /// The authors.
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
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: TextLayout,
}

/// Comments in reading order: every comment is followed by its replies.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct CommentSet {
    #[serde(default)]
    pub items: Vec<Comment>,
    /// The plugin that provides the comments. Its icon is shown with them. Trackers leave this out.
    #[serde(default)]
    pub provider: Option<String>,
    /// The heading that names the provider, if the comments come from one.
    #[serde(default)]
    pub heading: Option<String>,
    /// A message that is shown instead of comments.
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub buttons: Vec<ActionButton>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: CommentLayout,
}

/// Covers and other images of one series.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ImageSet {
    #[serde(default)]
    pub items: Vec<GalleryItem>,
    #[serde(default, deserialize_with = "default_if_unknown")]
    pub layout: Flow,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ButtonSet {
    #[serde(default)]
    pub buttons: Vec<ActionButton>,
}

/// The chapter list. The app fills it with what the plugin's `chapters` function returns.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, uniffi::Record)]
pub struct ChapterSet {
    #[serde(default)]
    pub series: String,
    /// The codes of the languages that have chapters.
    #[serde(default)]
    pub languages: Vec<String>,
}

/// A component of a page. Its fields contain the data, `layout` says how the data is arranged, and the style says what it looks like. New
/// fields are always optional, and missing data isn't drawn.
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
    #[serde(rename = "pictures")]
    Images(ImageSet),
    Buttons(ButtonSet),
    Chapters(ChapterSet),
    /// A component that this version of the app doesn't know and that has no fallback. The apps skip it.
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

    /// All lists of series in this component.
    pub(crate) fn series_lists_mut(&mut self) -> Vec<&mut Vec<SeriesItem>> {
        match self {
            Self::Series(set) => std::iter::once(&mut set.items).chain(set.groups.iter_mut().map(|group| &mut group.items)).collect(),
            _ => vec![],
        }
    }
    pub(crate) fn series_count(&mut self) -> usize {
        self.series_lists_mut().iter().map(|items| items.len()).sum()
    }
    /// The default title for a section that has none, used where the user changes the sections of a page.
    pub(crate) fn default_title(&self) -> &'static str {
        match self {
            Self::Text(_) => t::page::NOTICE.get(),
            Self::Buttons(_) => t::page::BUTTONS.get(),
            Self::Links(links) => match links.layout {
                LinkLayout::Cards | LinkLayout::Slim => t::page::BANNER.get(),
                LinkLayout::Articles => t::page::ARTICLES.get(),
                LinkLayout::List => t::page::LINKS.get(),
            },
            Self::Chips(_) => t::page::LINKS.get(),
            Self::People(_) => t::page::PEOPLE.get(),
            Self::Comments(comments) if matches!(comments.layout, CommentLayout::Reviews | CommentLayout::Cards) => t::page::REVIEWS.get(),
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
    /// Unknown components are replaced by the fallback that their plugin suggests, or by `Unsupported` if there is none.
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut value = upgrade_component(Value::deserialize(d)?);
        loop {
            let name = value.get("type").and_then(Value::as_str).ok_or_else(|| D::Error::missing_field("type"))?;
            if COMPONENTS.contains(&name) {
                return Component::deserialize(value).map_err(D::Error::custom);
            }
            let name = name.to_owned();
            match value.get_mut("fallback").map(Value::take) {
                Some(fallback) if fallback.is_object() => value = upgrade_component(fallback),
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
        let component: Component = serde_json::from_value(json!({
            "type": "hologram",
            "fallback": { "type": "future", "fallback": { "type": "expandableText", "text": "hi" } }
        }))
        .unwrap();
        assert_eq!(component, Component::text("hi"));
        let component: Component = serde_json::from_value(json!({ "type": "hologram" })).unwrap();
        assert_eq!(component, Component::Unsupported { name: "hologram".into() });
    }

    #[test]
    fn component_names_match_the_enum() {
        for name in COMPONENTS {
            let component = serde_json::from_value::<Component>(json!({ "type": name })).unwrap();
            assert_eq!(serde_json::to_value(&component).unwrap()["type"], *name);
            // Everything that is loaded has a placeholder until then. A header is made from data that is already there, and buttons need no
            // loading.
            assert!(["header", "buttons"].contains(name) || component.sample() != component, "{name}");
        }
    }

    #[test]
    fn legacy_components_are_upgraded() {
        let upgraded = |legacy: Value| serde_json::to_value(serde_json::from_value::<Component>(legacy).unwrap()).unwrap();
        let assert_upgrades_to = |legacy: Value, expected: Value| {
            let upgraded = upgraded(legacy);
            for (key, value) in expected.as_object().unwrap() {
                assert_eq!(upgraded[key], *value, "{key} of {upgraded}");
            }
        };
        let items = json!([{ "id": "a", "title": "A" }]);
        assert_upgrades_to(json!({ "type": "heroCarousel", "items": items }), json!({ "type": "series", "layout": "large" }));
        assert_upgrades_to(json!({ "type": "heroCarousel", "items": items, "layout": "focus" }), json!({ "layout": "focus" }));
        assert_upgrades_to(json!({ "type": "coverRail", "items": items, "size": "large", "ranked": true }), json!({ "layout": "rail", "size": "large", "ranked": true }));
        assert_upgrades_to(json!({ "type": "seriesList", "items": items }), json!({ "layout": "rows" }));
        assert_upgrades_to(json!({ "type": "seriesList", "items": items, "style": "updates", "days": true }), json!({ "layout": "updates", "days": true }));
        assert_upgrades_to(json!({ "type": "rankedColumns", "items": items, "rows": 5 }), json!({ "layout": "columns", "rows": 5 }));
        assert_upgrades_to(json!({ "type": "libraryRail", "show": "history" }), json!({ "type": "series", "library": "history" }));
        assert_upgrades_to(json!({ "type": "categories", "items": [] }), json!({ "type": "collections", "layout": "tiles" }));
        assert_upgrades_to(json!({ "type": "collections", "items": [], "flow": "list" }), json!({ "layout": "list" }));
        assert_upgrades_to(json!({ "type": "message", "title": "Nothing" }), json!({ "type": "text", "title": "Nothing", "layout": "page" }));
        assert_upgrades_to(json!({ "type": "notice", "text": "Hello", "tone": "good" }), json!({ "type": "text", "tone": "good", "layout": "box" }));
        assert_upgrades_to(json!({ "type": "gallery", "items": [] }), json!({ "type": "pictures", "layout": "grid" }));

        let parse = |legacy: Value| serde_json::from_value::<Component>(legacy).unwrap();
        let Component::Series(series_set) = parse(json!({ "type": "schedule", "days": [{ "title": "Friday", "items": items }] })) else { panic!() };
        assert_eq!((series_set.groups[0].title.as_str(), series_set.groups[0].items.len(), series_set.size), ("Friday", 1, CoverSize::Small));
        let link = json!({ "title": "A", "action": { "type": "openUrl", "url": "https://a.example" } });
        for (name, layout) in [("banner", LinkLayout::Cards), ("articles", LinkLayout::Articles)] {
            let Component::Links(link_set) = parse(json!({ "type": name, "items": [link] })) else { panic!() };
            assert_eq!((link_set.groups[0].links[0].title.as_str(), link_set.layout), ("A", layout));
        }
        let Component::Chips(chip_set) = parse(json!({ "type": "tagGroup", "chips": [{ "text": "Sea" }], "limit": 4 })) else { panic!() };
        assert_eq!((chip_set.groups[0].chips[0].text.as_str(), chip_set.limit, chip_set.layout), ("Sea", Some(4), ChipLayout::Wrap));
        let numbers = |legacy: Value| if let Component::Numbers(number_set) = parse(legacy) { number_set } else { panic!() };
        let number_set = numbers(json!({ "type": "ratings", "items": [{ "site": "A", "value": "8" }] }));
        assert_eq!((number_set.items[0].label.as_deref(), number_set.layout), (Some("A"), NumberLayout::Sites));
        let number_set = numbers(json!({ "type": "barList", "items": [{ "label": "10", "value": 5, "note": "five" }, { "label": "9", "value": 2.5 }] }));
        assert_eq!((number_set.items[0].amount, number_set.items[0].value.as_str(), number_set.items[1].value.as_str(), number_set.layout), (Some(5.0), "five", "", NumberLayout::Bars));
        let number_set = numbers(json!({ "type": "figures", "items": [{ "label": "A", "value": "1", "change": "8%", "trend": "down" }, { "label": "B", "value": "1", "change": "+2%", "trend": "up" }] }));
        assert_eq!([number_set.items[0].growth.as_deref(), number_set.items[1].growth.as_deref()], [Some("−8%"), Some("+2%")]);
        let Component::Comments(comment_set) = parse(json!({ "type": "reviewList", "reviews": [{ "author": "A", "text": "Good", "opinion": "positive" }] })) else { panic!() };
        assert_eq!((comment_set.items[0].opinion, comment_set.layout), (Some(Opinion::Positive), CommentLayout::Reviews));
    }

    #[test]
    fn placeholders_are_read_from_names_and_components() {
        let placeholder_of = |section: Value| serde_json::from_value::<Section>(section).unwrap().placeholder;
        assert_eq!(placeholder_of(json!({ "id": "a" })), Some(Component::series(SeriesLayout::Rail, vec![])));
        assert_eq!(placeholder_of(json!({ "id": "a", "placeholder": "hero" })), Some(Component::series(SeriesLayout::Large, vec![])));
        assert_eq!(placeholder_of(json!({ "id": "a", "placeholder": "none" })), None);
        assert_eq!(placeholder_of(json!({ "id": "a", "placeholder": "updates" })), Some(Component::series(SeriesLayout::Updates, vec![])));
        assert_eq!(placeholder_of(json!({ "id": "a", "placeholder": "spiral" })), Some(Component::series(SeriesLayout::Rail, vec![])));
        let tiles = placeholder_of(json!({ "id": "a", "placeholder": { "type": "collections", "layout": "tiles" } }));
        assert_eq!(tiles, Some(Component::Collections(CollectionSet { items: vec![], layout: CollectionLayout::Tiles })));
        for section in [Section { placeholder: tiles, ..Default::default() }, Section::default()] {
            assert_eq!(serde_json::from_value::<Section>(serde_json::to_value(&section).unwrap()).unwrap(), section);
        }
        let Component::Series(sample) = Component::series(SeriesLayout::Grid, vec![]).sample() else { panic!() };
        assert_eq!(sample.items.len(), 12);
    }

    #[test]
    fn an_unknown_value_keeps_the_rest_of_the_component() {
        let component: Component = serde_json::from_value(json!({
            "type": "heroCarousel", "layout": "sphere", "items": [{ "id": "a", "title": "A", "status": "paused" }],
        }))
        .unwrap();
        let Component::Series(series_set) = component else { panic!() };
        assert_eq!((series_set.layout, series_set.items[0].status), (SeriesLayout::Large, None));
    }

    #[test]
    fn an_unknown_layout_becomes_the_default() {
        let component: Component = serde_json::from_value(json!({ "type": "comments", "items": [{ "author": "A", "title": "Good", "score": "8/10" }], "layout": "spiral" })).unwrap();
        assert!(matches!(&component, Component::Comments(CommentSet { items, layout: CommentLayout::Thread, .. }) if items[0].score.as_deref() == Some("8/10")));
        let component: Component = serde_json::from_value(json!({ "type": "people", "items": [{ "name": "A" }] })).unwrap();
        assert!(matches!(component, Component::People(PeopleSet { layout: Flow::Rail, .. })));
    }

    #[test]
    fn spoilers_are_separate_parts_of_a_text() {
        let parts = |text: &str| split_spoilers(text.into()).into_iter().map(|p| (p.text, p.is_spoiler)).collect::<Vec<_>>();
        assert_eq!(parts("He ||dies|| here"), [("He ".into(), false), ("dies".into(), true), (" here".into(), false)]);
        assert_eq!(parts("||all||"), [("all".into(), true)]);
        assert_eq!(parts("a || b"), [("a ".into(), false), ("|| b".into(), false)]);
        assert_eq!(parts(""), []);
    }

    #[test]
    fn cached_components_stay_the_same() {
        let component = Component::Series(SeriesSet { layout: SeriesLayout::Columns, rows: 4, ..Default::default() });
        let text = serde_json::to_string(&SectionContent::new(component.clone(), None)).unwrap();
        assert_eq!(serde_json::from_str::<SectionContent>(&text).unwrap().component, component);
    }
}
