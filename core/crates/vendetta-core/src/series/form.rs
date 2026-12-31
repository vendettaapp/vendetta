//! Builds the page of a series from the data that a tracker provides. The app decides which component shows which data, under which heading
//! and in which tab, so that all trackers look the same. A tracker can still change the order and the headings and add sections of its own.

use std::collections::HashMap;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::all_sources::empty_section;
use crate::library::TrackingStatus;
use crate::model::*;
use crate::t;
use crate::texts::with_language;

/// The data that a tracker provides about a series. Nearly all fields are optional, and missing data takes no space on the page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SeriesForm {
    #[serde(flatten)]
    pub info: SeriesInfo,
    /// The language of the headings, if the data isn't in the language of the app.
    #[serde(default)]
    pub language: Option<String>,

    // The header
    /// The title in the original language, or another title.
    #[serde(default)]
    pub other_title: Option<String>,
    /// The country code of `other_title` (two letters).
    #[serde(default)]
    pub flag: Option<String>,
    /// All titles, grouped by language.
    #[serde(default)]
    pub names: Vec<ChipGroup>,
    /// The address of a wide image.
    #[serde(default)]
    pub art: Option<String>,
    /// The type, such as "Manhwa".
    #[serde(default)]
    pub kind: Option<Chip>,
    /// The target audience, such as "Seinen".
    #[serde(default)]
    pub audience: Vec<Chip>,
    #[serde(default)]
    pub status: Option<Publication>,
    /// The site's own name for the status.
    #[serde(default)]
    pub status_text: Option<String>,
    /// The content rating, such as "erotica".
    #[serde(default)]
    pub warning: Option<String>,
    #[serde(default)]
    pub licensed: bool,
    /// The year of the first release.
    #[serde(default)]
    pub started: Option<String>,
    #[serde(default)]
    pub ended: Option<String>,
    /// Replaces the years, for example with exact dates.
    #[serde(default)]
    pub published: Option<String>,
    /// More facts for the header.
    #[serde(default)]
    pub highlights: Vec<Chip>,
    #[serde(default)]
    pub writers: Vec<Person>,
    #[serde(default)]
    pub artists: Vec<Person>,
    /// More buttons next to "Website" and "Share".
    #[serde(default)]
    pub buttons: Vec<ActionButton>,

    // Numbers
    #[serde(default)]
    pub score: Option<FormScore>,
    /// The scores on several sites.
    #[serde(default)]
    pub ratings: Vec<Stat>,
    #[serde(default)]
    pub rank: Option<u64>,
    #[serde(default)]
    pub readers: Option<u64>,
    /// The total number of chapters of a completed series.
    #[serde(default)]
    pub chapter_count: Option<u64>,
    #[serde(default)]
    pub volume_count: Option<u64>,
    /// The label of the last chapter, if it isn't simply the number of chapters, such as "Vol. 4, Ch. 12.5".
    #[serde(default)]
    pub final_chapter: Option<String>,
    #[serde(default)]
    pub final_volume: Option<String>,
    #[serde(default)]
    pub numbers: Vec<Stat>,
    /// How many users have the series on which of their lists.
    #[serde(default)]
    pub lists: Vec<FormList>,

    // The rest
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub genre_links: Vec<Chip>,
    /// More rows of facts for which there is no other field.
    #[serde(default)]
    pub details: Vec<MetadataRow>,
    #[serde(default)]
    pub tags: Vec<Chip>,
    /// Tags that are spoilers. They are separate so that no app shows them by mistake.
    #[serde(default)]
    pub spoiler_tags: Vec<Chip>,
    #[serde(default)]
    pub tag_groups: Vec<ChipGroup>,
    /// A few sample pages.
    #[serde(default)]
    pub samples: Vec<GalleryItem>,
    #[serde(default)]
    pub characters: Vec<Person>,
    #[serde(default)]
    pub links: Vec<MetadataRow>,
    #[serde(default)]
    pub link_groups: Vec<ChipGroup>,
    #[serde(default)]
    pub related: Vec<SeriesItem>,
    #[serde(default)]
    pub recommended: Vec<SeriesItem>,
    #[serde(default)]
    pub alike: Vec<SeriesItem>,
    #[serde(default)]
    pub reviews: Vec<Comment>,
    /// The languages in which the tracker has chapters.
    #[serde(default)]
    pub chapters: Option<Vec<String>>,

    /// Changes to single parts of the page, by their name. The content of a part with `load` is loaded later through `section`.
    #[serde(default)]
    pub parts: HashMap<String, FormPart>,
    /// Sections that only this tracker has. Their ids can also be used in `tabs`.
    #[serde(default, rename = "extras")]
    pub extra_sections: Vec<Section>,
    /// The parts above the tabs.
    #[serde(default, rename = "above")]
    pub sections_above_tabs: Option<Vec<String>>,
    #[serde(default)]
    pub tabs: Option<Vec<FormTab>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FormScore {
    pub value: String,
    /// The score with more digits, for the view with the distribution.
    #[serde(default)]
    exact: Option<String>,
    #[serde(default)]
    votes: Option<u64>,
    /// The unweighted average, if it differs.
    #[serde(default)]
    average: Option<String>,
    /// The number of ratings for each score, in display order.
    #[serde(default)]
    counts: Vec<ScoreCount>,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FormList {
    /// Missing if the list isn't one of the usual ones.
    #[serde(default)]
    status: Option<TrackingStatus>,
    #[serde(default)]
    title: Option<String>,
    count: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct FormPart {
    /// The id that is passed to the plugin's `section` function.
    pub load: Option<String>,
    title: Option<String>,
    count: Option<String>,
    subtitle: Option<String>,
    accent: Option<String>,
    selectors: Vec<Selector>,
    see_all: Option<Action>,
    /// Replaces the default layout of this part.
    #[serde(rename = "shows")]
    layout: Option<PartLayout>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PartLayout {
    Rail,
    Grid,
    List,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FormTab {
    id: String,
    #[serde(default)]
    title: Option<String>,
    parts: Vec<String>,
}

/// What the plugin's `series` function returns: either the data of the series or a complete page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum SeriesAnswer {
    Page(SeriesPage),
    Form(Box<SeriesForm>),
}
impl<'de> Deserialize<'de> for SeriesAnswer {
    /// Checks first which of the two it is, so that error messages name the actual problem.
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let answer = Value::deserialize(source)?;
        let parsed = if answer.get("page").is_some() { serde_json::from_value(answer).map(Self::Page) } else { serde_json::from_value(answer).map(Self::Form) };
        parsed.map_err(D::Error::custom)
    }
}
impl SeriesAnswer {
    pub fn info(&self) -> &SeriesInfo {
        match self {
            Self::Page(page) => &page.info,
            Self::Form(form) => &form.info,
        }
    }
    /// The publication status. A complete page doesn't contain it.
    pub fn status(&self) -> Option<Publication> {
        match self {
            Self::Page(_) => None,
            Self::Form(form) => form.status,
        }
    }
    /// Builds the page. `site` is the name of the tracker, used for the button that opens its website.
    pub fn page(self, site: &str) -> SeriesPage {
        match self {
            Self::Page(page) => page,
            Self::Form(form) => form.page(site),
        }
    }
}

/// The header that is shown while the page is loading, made from a list item.
#[uniffi::export]
pub fn series_preview(item: SeriesItem) -> Component {
    let form = json!({ "id": item.id, "title": item.title, "cover": item.cover, "otherTitle": item.original_title, "status": item.status, "kind": item.kind.map(|text| chip(text, Some("book"))) });
    let mut header = serde_json::from_value::<SeriesForm>(form).expect("a form with only known fields").header(false);
    if let Component::Header(header) = &mut header {
        header.details = item.subtitle.into_iter().collect();
    }
    header
}

const DEFAULT_ABOVE_TABS: &[&str] = &["numbers", "ratings"];
const DEFAULT_TABS: &[(&str, &[&str])] = &[
    ("chapters", &["chapters"]),
    ("about", &["description", "samples", "characters", "authors", "details", "tags", "lists", "links"]),
    ("releases", &["releases"]),
    ("covers", &["covers"]),
    ("similar", &["related", "recommended", "alike"]),
    ("reviews", &["reviews"]),
    ("comments", &["comments"]),
];

/// The title of a part of the page, such as "links".
pub(crate) fn part_title(part: &str) -> Option<&'static str> {
    Some(match part {
        "samples" => t::series_page::SAMPLES.get(),
        "characters" => t::series_page::CHARACTERS.get(),
        "authors" => t::series_page::AUTHORS.get(),
        "details" => t::series_page::INFORMATION.get(),
        "tags" => t::series_page::TAGS.get(),
        "scores" => t::series_page::RATING.get(),
        "lists" => t::series_page::ON_LISTS.get(),
        "friends" => t::series_page::PEOPLE_YOU_FOLLOW.get(),
        "links" => t::series_page::LINKS.get(),
        "releases" => t::series_page::RELEASES.get(),
        "covers" => t::series_page::COVERS.get(),
        "related" => t::series_page::RELATED.get(),
        "recommended" => t::series_page::RECOMMENDED.get(),
        "alike" => t::series_page::ALIKE.get(),
        "reviews" => t::series_page::REVIEWS.get(),
        "comments" => t::series_page::COMMENTS.get(),
        _ => return None,
    })
}
fn tab_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "chapters" => t::series_page::CHAPTERS.get(),
        "about" => t::series_page::ABOUT.get(),
        "similar" => t::series_page::SIMILAR.get(),
        _ => return part_title(id),
    })
}

/// Shortens a number as sites do, such as "1.2k".
fn format_count(count: u64) -> String {
    let format_in = |unit: f64, suffix: &str, digits: usize| format!("{:.digits$}", count as f64 / unit).trim_end_matches(".0").to_owned() + suffix;
    match count {
        1_000_000.. => format_in(1e6, "M", 1),
        10_000.. => format_in(1e3, "k", 0),
        1_000.. => format_in(1e3, "k", 1),
        _ => count.to_string(),
    }
}
/// The number that decides the plural form of a shortened number: "8.7k" is read as thousands, whatever the exact number is.
fn plural_count(count: u64) -> u64 {
    if count < 1_000 { count } else { count / 1_000 * 1_000 }
}
fn status_icon(status: Publication) -> &'static str {
    match status {
        Publication::Releasing => "play",
        Publication::Hiatus => "pause",
        _ => "check",
    }
}
fn status_accent(status: Publication) -> &'static str {
    match status {
        Publication::Releasing => "positive",
        Publication::Cancelled => "destructive",
        Publication::Hiatus => "star",
        _ => "link",
    }
}
fn chip(text: impl Into<String>, icon: Option<&str>) -> Chip {
    Chip { text: text.into(), icon: icon.map(Into::into), ..Default::default() }
}
fn row(label: &str, value: Option<String>, chips: Vec<Chip>) -> MetadataRow {
    MetadataRow { label: label.into(), value, chips }
}

impl SeriesForm {
    /// All writers and artists without duplicates, writers first.
    fn creators(&self) -> Vec<&Person> {
        let mut creators: Vec<&Person> = vec![];
        for person in self.writers.iter().chain(&self.artists) {
            if !creators.iter().any(|creator| creator.name == person.name) {
                creators.push(person);
            }
        }
        creators
    }
    fn status_label(&self) -> Option<(String, Publication)> {
        self.status.map(|status| (self.status_text.clone().unwrap_or_else(|| status.label()), status))
    }
    /// The years of publication, such as "1997–2004".
    fn publication_years(&self) -> Option<String> {
        let start = self.started.clone()?;
        Some(self.ended.as_ref().filter(|end| **end != start).map_or(start.clone(), |end| format!("{start}–{end}")))
    }

    /// Contains the facts twice, because some styles show a few badges and lines and others show all facts as chips.
    fn header(&self, shows_score: bool) -> Component {
        let mut badges = vec![];
        let mut facts: Vec<Chip> = self.kind.clone().into_iter().collect();
        if let Some((text, status)) = self.status_label() {
            badges.push(Badge { text: text.clone(), accent: Some(status_accent(status).into()) });
            facts.push(Chip { accent: Some(status_accent(status).into()), ..chip(text, Some(status_icon(status))) });
        }
        if let Some(text) = &self.warning {
            badges.push(Badge { text: text.clone(), accent: Some("destructive".into()) });
            facts.push(Chip { accent: Some("destructive".into()), ..chip(text, None) });
        }
        if let Some(score) = self.score.as_ref().filter(|_| shows_score) {
            facts.push(chip(&score.value, Some("star")));
        }
        facts.extend(self.licensed.then(|| chip(t::series_page::LICENSED.get(), Some("seal"))));
        facts.extend(self.info.latest_chapter.as_ref().map(|chapter| chip(t::series_page::ch(chapter), Some("list"))));
        facts.extend(self.started.as_ref().map(|year| chip(year, Some("calendar"))));
        facts.extend(self.highlights.iter().cloned());

        let creators = self.creators();
        let join = |parts: Vec<&str>, separator: &str| Some(parts.join(separator)).filter(|text| !text.is_empty());
        let kind_and_audience = self.kind.iter().chain(&self.audience).map(|chip| chip.text.as_str()).collect();
        Component::Header(HeaderSet {
            title: self.info.title.clone(),
            subtitle: self.other_title.clone(),
            cover: self.info.cover.clone(),
            badges,
            details: [join(kind_and_audience, " · "), self.started.clone(), join(creators.iter().take(2).map(|creator| creator.name.as_str()).collect(), ", ")].into_iter().flatten().collect(),
            facts,
            people: creators.iter().take(3).map(|creator| person_chip(creator)).collect(),
            flag: self.flag.clone(),
            titles: self.names.clone(),
            art: self.art.clone(),
        })
    }

    fn numbers(&self) -> Vec<Stat> {
        let stat = |icon: &str, value: String, label: String| Stat { value, label: Some(label), icon: Some(icon.into()), ..Default::default() };
        let mut stats = vec![];
        if let Some(score) = &self.score {
            let scores = (!score.counts.is_empty()).then(|| Scores { main: score.exact.clone().unwrap_or_else(|| score.value.clone()), average: score.average.clone(), counts: score.counts.clone(), note: score.note.clone() });
            let label = score.votes.map_or_else(|| t::series_page::RATING.get().to_owned(), |count| t::series_page::ratings(plural_count(count), format_count(count)));
            stats.push(Stat { scores, ..stat("star", score.value.clone(), label) });
        }
        stats.extend(self.rank.map(|rank| stat("trophy", format!("#{rank}"), t::series_page::RANK.get().into())));
        stats.extend(self.readers.map(|count| stat("person", format_count(count), t::series_page::readers(plural_count(count)))));
        stats.extend(self.numbers.iter().cloned());
        // More than four numbers wouldn't fit into one row.
        stats.extend(self.chapter_count.filter(|_| stats.len() < 4).map(|count| stat("book", count.to_string(), t::series_page::chapter_count(count))));
        stats
    }

    fn detail_rows(&self, shows_creators: bool) -> Vec<MetadataRow> {
        let person_chips = |people: &[Person]| if shows_creators { people.iter().map(person_chip).collect() } else { vec![] };
        // If the writers are also the artists, they are only named once.
        let artists = if self.writers.iter().map(|person| &person.name).eq(self.artists.iter().map(|person| &person.name)) { &[] } else { &self.artists[..] };
        let volume = self.final_volume.clone().or_else(|| self.volume_count.map(|count| count.to_string()));
        let last_chapter = self.final_chapter.clone().or_else(|| self.chapter_count.map(|count| count.to_string())).map(|chapter| match volume {
            Some(volume) => t::series_page::vol_ch(chapter, volume),
            None => t::series_page::ch(chapter),
        });
        let has_ended = self.status == Some(Publication::Completed);
        [row(t::series_page::AUTHORS.get(), None, person_chips(&self.writers)), row(t::series_page::ARTISTS.get(), None, person_chips(artists)),
            row(t::series_page::GENRES.get(), None, self.genre_links.clone()),
            row(t::series_page::AUDIENCE.get(), None, self.audience.iter().filter(|chip| chip.action.is_some()).cloned().collect())]
            .into_iter()
            .chain(self.details.iter().cloned())
            .chain([row(t::series_page::PUBLISHED.get(), self.published.clone().or_else(|| self.publication_years()), vec![]),
                row(if has_ended { t::series_page::FINAL_CHAPTER.get() } else { t::series_page::CHAPTERS.get() }, last_chapter, vec![])])
            .filter(|row| row.value.as_ref().is_some_and(|value| !value.is_empty()) || !row.chips.is_empty())
            .collect()
    }

    fn series(&self, part: &str, items: &[SeriesItem], default_layout: PartLayout) -> Option<Component> {
        let items = items.to_vec();
        (!items.is_empty()).then(|| match self.parts.get(part).and_then(|part_options| part_options.layout).unwrap_or(default_layout) {
            PartLayout::Rail => Component::series(SeriesLayout::Rail, items),
            PartLayout::Grid => Component::series(SeriesLayout::Grid, items),
            PartLayout::List => Component::series(SeriesLayout::Rows, items),
        })
    }
    fn people(&self, part: &str, items: Vec<Person>) -> Option<Component> {
        let layout = if self.parts.get(part).and_then(|part_options| part_options.layout) == Some(PartLayout::Grid) { Flow::Grid } else { Flow::Rail };
        (!items.is_empty()).then_some(Component::People(PeopleSet { items, layout }))
    }

    fn component(&self, part: &str) -> Option<Component> {
        let has_images = self.creators().iter().any(|creator| creator.image.is_some());
        match part {
            "numbers" => Some(self.numbers()).filter(|s| !s.is_empty()).map(|items| Component::Numbers(NumberSet { items, layout: NumberLayout::Strip })),
            "ratings" => (!self.ratings.is_empty()).then(|| Component::Numbers(NumberSet { items: self.ratings.clone(), layout: NumberLayout::Sites })),
            "description" => self.description.clone().filter(|d| !d.is_empty()).map(Component::text),
            "samples" => (!self.samples.is_empty()).then(|| Component::Images(ImageSet { items: self.samples.clone(), layout: Flow::Rail })),
            "characters" => self.people(part, self.characters.clone()),
            // If nobody has an image, the authors are shown as rows in the details instead.
            "authors" if has_images => self.people(part, self.creators().into_iter().cloned().collect()),
            "details" => Some(self.detail_rows(!has_images || !self.has_section("authors"))).filter(|r| !r.is_empty()).map(|rows| Component::Facts(FactSet { rows })),
            "tags" if !self.tag_groups.is_empty() => Some(Component::Chips(ChipSet { groups: self.tag_groups.clone(), layout: ChipLayout::Wrap, limit: Some(10) })),
            "tags" => (!self.tags.is_empty() || !self.spoiler_tags.is_empty()).then(|| Component::Chips(ChipSet { groups: vec![ChipGroup { title: None, chips: self.tags.clone(), spoilers: self.spoiler_tags.clone() }], layout: ChipLayout::Wrap, limit: Some(12) })),
            "links" if !self.link_groups.is_empty() => Some(Component::Chips(ChipSet { groups: self.link_groups.clone(), layout: ChipLayout::Columns, limit: Some(6) })),
            "links" => (!self.links.is_empty()).then(|| Component::Facts(FactSet { rows: self.links.clone() })),
            "scores" => self.score.as_ref().filter(|s| !s.counts.is_empty()).map(|s| Component::Numbers(NumberSet { items: score_bars(&s.counts), layout: NumberLayout::Columns })),
            "lists" => (!self.lists.is_empty()).then(|| Component::Numbers(NumberSet {
                items: self.lists.iter().map(|list| Stat {
                    label: list.title.clone().or_else(|| list.status.map(|s| s.label())),
                    amount: Some(list.count as f64),
                    accent: Some(list.status.map_or("mutedText", list_accent).into()),
                    ..Default::default()
                }).collect(),
                layout: NumberLayout::Stack,
            })),
            "related" => self.series(part, &self.related, PartLayout::Rail),
            "recommended" => self.series(part, &self.recommended, PartLayout::Grid),
            "alike" => self.series(part, &self.alike, PartLayout::Rail),
            "reviews" => (!self.reviews.is_empty()).then(|| Component::Comments(CommentSet { items: self.reviews.clone(), layout: CommentLayout::Reviews, ..Default::default() })),
            "chapters" => self.chapters.clone().map(|languages| Component::Chapters(ChapterSet { series: self.info.id.clone(), languages })),
            _ => None,
        }
    }

    fn section(&self, part: &str) -> Option<Section> {
        if let Some(section) = self.extra_sections.iter().find(|section| section.id == part) {
            return Some(section.clone());
        }
        let part_options = self.parts.get(part).cloned().unwrap_or_default();
        let component = self.component(part);
        if component.is_none() && part_options.load.is_none() {
            return None;
        }
        let (count, subtitle) = match (part, &self.score) {
            // The heading of the distribution contains the average.
            ("scores", Some(score)) => (part_options.count.or_else(|| score.exact.clone().or_else(|| Some(score.value.clone()))), part_options.subtitle.or_else(|| score.votes.map(|votes| t::series_page::from_readers(plural_count(votes), format_count(votes))))),
            _ => (part_options.count, part_options.subtitle),
        };
        Some(Section {
            title: part_options.title.or_else(|| part_title(part).map(Into::into)),
            count,
            subtitle,
            accent: part_options.accent,
            selectors: part_options.selectors,
            see_all: part_options.see_all,
            placeholder: placeholder(part, part_options.layout),
            component,
            ..empty_section(part_options.load.as_deref().unwrap_or(part))
        })
    }

    fn section_order(&self) -> (Vec<String>, Vec<FormTab>) {
        let to_names = |parts: &[&str]| parts.iter().map(|part| (*part).to_owned()).collect::<Vec<_>>();
        let above_tabs = self.sections_above_tabs.clone().unwrap_or_else(|| to_names(DEFAULT_ABOVE_TABS));
        let tabs = self.tabs.clone().unwrap_or_else(|| DEFAULT_TABS.iter().map(|(id, parts)| FormTab { id: (*id).into(), title: None, parts: to_names(parts) }).collect());
        (above_tabs, tabs)
    }
    fn has_section(&self, part: &str) -> bool {
        let (above_tabs, tabs) = self.section_order();
        above_tabs.iter().chain(tabs.iter().flat_map(|tab| &tab.parts)).any(|section| section == part)
    }

    /// Builds the page with headings in the language of the series data. `site` is the name of the button that opens the website.
    pub fn page(self, site: &str) -> SeriesPage {
        with_language(self.language.clone().as_deref(), || self.build_page(site))
    }
    fn build_page(self, site: &str) -> SeriesPage {
        let (above_tabs, mut tabs) = self.section_order();
        // Extra sections that no tab contains go to the tab that they name themselves, or to the end of "About" or the first tab.
        for extra in &self.extra_sections {
            if !self.has_section(&extra.id) && !tabs.is_empty() {
                let tab_index = extra.tab.as_ref().and_then(|tab| tabs.iter().position(|t| t.id == *tab)).or_else(|| tabs.iter().position(|t| t.id == "about")).unwrap_or(0);
                tabs[tab_index].parts.push(extra.id.clone());
            }
        }
        let mut buttons = self.buttons.clone();
        if let Some(url) = &self.info.url {
            buttons.push(ActionButton { title: site.into(), icon: Some("globe".into()), prominent: false, action: Action::OpenUrl { url: url.clone() } });
            buttons.push(ActionButton { title: t::series_page::SHARE.get().into(), icon: Some("share".into()), prominent: false, action: Action::Share { url: url.clone() } });
        }
        let shows_score = !self.has_section("numbers");
        let mut sections = vec![Section { component: Some(self.header(shows_score)), ..empty_section("header") }];
        if !buttons.is_empty() {
            sections.push(Section { component: Some(Component::buttons(buttons)), ..empty_section("actions") });
        }
        sections.extend(above_tabs.iter().filter_map(|part| self.section(part)).map(|section| Section { tab: None, ..section }));

        let mut tab_choices = vec![];
        let mut sections_in_tabs = vec![];
        for tab in tabs {
            let mut parts: Vec<_> = tab.parts.iter().filter_map(|part| self.section(part)).map(|section| Section { tab: Some(tab.id.clone()), ..section }).collect();
            let title = tab.title.clone().or_else(|| tab_name(&tab.id).map(Into::into)).unwrap_or_else(|| tab.id.clone());
            // The first section doesn't repeat the title of the tab.
            if let Some(first_section) = parts.first_mut()
                && first_section.count.is_none() && first_section.see_all.is_none()
                && first_section.title.as_ref().is_some_and(|t| *t == title)
            {
                first_section.title = None;
            }
            if !parts.is_empty() {
                tab_choices.push(Choice { id: tab.id, title });
                sections_in_tabs.extend(parts);
            }
        }
        if tab_choices.len() < 2 {
            tab_choices.clear();
            sections_in_tabs.iter_mut().for_each(|section| section.tab = None);
        }
        sections.extend(sections_in_tabs);
        SeriesPage { page: Page { title: Some(self.info.title.clone()), tabs: tab_choices, sections, follow: None }, info: SeriesInfo { status: self.status, ..self.info } }
    }
}

fn person_chip(person: &Person) -> Chip {
    Chip { action: person.action.clone(), ..chip(&person.name, None) }
}
/// Colors the bars from red to green, relative to the highest score of the site.
fn score_bars(counts: &[ScoreCount]) -> Vec<Stat> {
    let score_of = |score: &ScoreCount| score.label.trim_end_matches('%').parse::<f64>().unwrap_or(0.0);
    let highest = counts.iter().map(score_of).fold(1.0, f64::max);
    counts.iter().map(|score| Stat {
        label: Some(score.label.clone()),
        amount: Some(score.count.into()),
        accent: Some(format!("score{}", ((score_of(score) / highest * 5.0).ceil() as u8).clamp(1, 5))),
        ..Default::default()
    }).collect()
}
fn list_accent(status: TrackingStatus) -> &'static str {
    match status {
        TrackingStatus::Reading | TrackingStatus::Rereading => "reading",
        TrackingStatus::Completed => "completed",
        TrackingStatus::OnHold => "onHold",
        TrackingStatus::Dropped => "dropped",
        TrackingStatus::Planned => "planned",
    }
}
/// The placeholder of a part, which has the same layout as its content.
fn placeholder(part: &str, layout: Option<PartLayout>) -> Option<Component> {
    let people = |flow| Component::People(PeopleSet { layout: flow, ..Default::default() });
    Some(match (part, layout) {
        ("characters" | "authors", Some(PartLayout::Grid)) => people(Flow::Grid),
        ("characters" | "authors", _) => people(Flow::Rail),
        (_, Some(PartLayout::Rail)) | ("related" | "alike", None) => Component::series(SeriesLayout::Rail, vec![]),
        (_, Some(PartLayout::Grid)) | ("recommended", None) => Component::series(SeriesLayout::Grid, vec![]),
        (_, Some(PartLayout::List)) => Component::series(SeriesLayout::Rows, vec![]),
        ("releases", None) => Component::series(SeriesLayout::Updates, vec![]),
        ("chapters", None) => Component::series(SeriesLayout::Compact, vec![]),
        ("covers", None) => Component::Images(ImageSet { layout: Flow::Grid, ..Default::default() }),
        ("reviews", None) => Component::Comments(CommentSet { layout: CommentLayout::Reviews, ..Default::default() }),
        ("comments", None) => Component::Comments(CommentSet::default()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(mut form: Value) -> Page {
        let fields = form.as_object_mut().unwrap();
        fields.entry("id").or_insert("1".into());
        fields.entry("title").or_insert("One Piece".into());
        serde_json::from_value::<SeriesAnswer>(form).unwrap().page("Site").page
    }
    fn ids(page: &Page) -> Vec<&str> {
        page.sections.iter().map(|s| s.id.as_str()).collect()
    }
    fn tabs(page: &Page) -> Vec<&str> {
        page.tabs.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn only_the_id_and_the_title_are_required() {
        let page = page(json!({}));
        assert_eq!(ids(&page), ["header"]);
        assert!(page.tabs.is_empty());
    }

    #[test]
    fn parts_get_their_headings_and_tabs() {
        let page = page(json!({
            "url": "https://site.example/1", "description": "Pirates.", "tags": [{ "text": "Sea" }], "readers": 164_200,
            "related": [{ "id": "2", "title": "Wanted!" }], "links": [{ "label": "Read", "chips": [{ "text": "MANGA Plus" }] }],
        }));
        assert_eq!(ids(&page), ["header", "actions", "numbers", "description", "tags", "links", "related"]);
        assert_eq!(tabs(&page), ["about", "similar"]);
        assert_eq!(page.sections[4].title.as_deref(), Some("Tags"));
        assert_eq!(page.sections[4].tab.as_deref(), Some("about"));
        let Some(Component::Numbers(NumberSet { items: stats, .. })) = &page.sections[2].component else { panic!() };
        assert_eq!((stats[0].value.as_str(), stats[0].label.as_deref()), ("164k", Some("Readers")));
    }

    #[test]
    fn spoiler_tags_are_separate() {
        let page = page(json!({ "tags": [{ "text": "Sea" }], "spoilerTags": [{ "text": "Time Loop" }] }));
        let Some(Component::Chips(set)) = &page.sections[1].component else { panic!() };
        let names = |chips: &[Chip]| chips.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
        assert_eq!((names(&set.groups[0].chips), names(&set.groups[0].spoilers)), (vec!["Sea".to_owned()], vec!["Time Loop".to_owned()]));
    }

    #[test]
    fn the_first_section_doesnt_repeat_the_title_of_the_tab() {
        let page = page(json!({ "description": "Pirates.", "reviews": [{ "text": "Good", "author": "Nami" }] }));
        assert_eq!(tabs(&page), ["about", "reviews"]);
        assert_eq!(page.sections[2].title, None);
    }

    #[test]
    fn a_single_tab_is_left_out() {
        let page = page(json!({ "description": "Pirates.", "tags": [{ "text": "Sea" }] }));
        assert!(page.tabs.is_empty());
        assert!(page.sections.iter().all(|s| s.tab.is_none()));
    }

    #[test]
    fn trackers_can_change_the_order_and_headings_and_add_sections() {
        let page = page(json!({
            "description": "Pirates.", "tags": [{ "text": "Sea" }],
            "score": { "value": "8.9", "votes": 1204, "counts": [{ "label": "10", "count": 900 }, { "label": "1", "count": 304 }] },
            "above": [],
            "tabs": [{ "id": "about", "parts": ["tags", "scores", "description"] }, { "id": "news", "title": "News", "parts": ["news"] }],
            "parts": { "tags": { "title": "Categories" }, "news": { "load": "news:1" } },
            "extras": [{ "id": "activity", "title": "Activity", "component": { "type": "statStrip", "stats": [] } }],
        }));
        // An extra section that no tab contains is added to the end of "About".
        assert_eq!(ids(&page), ["header", "tags", "scores", "description", "activity", "news:1"]);
        assert_eq!(page.sections[1].title.as_deref(), Some("Categories"));
        assert_eq!((page.sections[2].count.as_deref(), page.sections[2].subtitle.as_deref()), (Some("8.9"), Some("From 1.2k readers")));
        assert_eq!(page.tabs[1].title, "News");
        let Some(Component::Numbers(NumberSet { items, .. })) = &page.sections[2].component else { panic!() };
        assert_eq!(items.iter().map(|b| b.accent.as_deref().unwrap()).collect::<Vec<_>>(), ["score5", "score1"]);
        // There is no numbers section, so the header shows the score.
        let Some(Component::Header(HeaderSet { facts, .. })) = &page.sections[0].component else { panic!() };
        assert_eq!(facts[0].text, "8.9");
    }

    #[test]
    fn authors_with_images_get_their_own_section() {
        let page_with_image = |image: Option<&str>| page(json!({ "writers": [{ "name": "Oda", "image": image }], "artists": [{ "name": "Oda", "image": image }], "description": "Pirates." }));
        assert_eq!(ids(&page_with_image(Some("https://site.example/oda.jpg"))), ["header", "description", "authors"]);
        assert_eq!(ids(&page_with_image(None)), ["header", "description", "details"]);
    }

    #[test]
    fn counts_are_shortened() {
        let formatted = [999, 1_000, 1_250, 12_345, 1_000_000, 2_340_000].map(format_count);
        assert_eq!(formatted, ["999", "1k", "1.2k", "12k", "1M", "2.3M"]);
        assert_eq!([4, 1_001, 8_704].map(plural_count), [4, 1_000, 8_000]);
    }

    #[test]
    fn headings_use_the_language_of_the_data() {
        let heading_in = |language: Value| page(json!({ "language": language, "readers": 5, "tags": [{ "text": "Sea" }], "description": "Pirates." })).sections[3].title.clone().unwrap();
        assert_eq!([heading_in("uk".into()), heading_in("xx".into()), heading_in(Value::Null)], ["Теги", "Tags", "Tags"]);
    }

    #[test]
    fn an_author_who_is_also_the_artist_is_named_once() {
        let labels_and_values = |artist: &str| match &page(json!({ "writers": [{ "name": "Oda" }], "artists": [{ "name": artist }], "status": "completed", "finalChapter": "12.5", "volumeCount": 2 })).sections[1].component {
            Some(Component::Facts(FactSet { rows })) => rows.iter().map(|r| (r.label.clone(), r.value.clone())).collect::<Vec<_>>(),
            _ => panic!(),
        };
        assert_eq!(labels_and_values("Oda").len(), 2);
        assert_eq!(labels_and_values("Boichi").len(), 3);
        assert_eq!(labels_and_values("Oda")[1], ("Final chapter".into(), Some("Vol. 2, Ch. 12.5".into())));
    }

    #[test]
    fn errors_name_the_missing_field() {
        let invalid = serde_json::from_value::<SeriesAnswer>(json!({ "id": "1", "title": "A", "related": [{ "id": "2" }] }));
        assert!(invalid.unwrap_err().to_string().contains("title"));
    }

    #[test]
    fn a_plugin_can_return_a_complete_page() {
        let answer: SeriesAnswer = serde_json::from_value(json!({ "info": { "id": "1", "title": "A" }, "page": { "sections": [{ "id": "own" }] } })).unwrap();
        assert_eq!(ids(&answer.page("Site").page), ["own"]);
    }
}
