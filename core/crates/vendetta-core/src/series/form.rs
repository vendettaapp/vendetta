//! What a tracker knows about a series, and the page the app makes of it. Trackers fill in what they have; which component
//! shows it, under which heading, in which tab and in what order is decided here, once for all of them. A tracker can still
//! give its own order and names, and add parts that only it has.

use std::collections::HashMap;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::all_sources::empty;
use crate::library::TrackingStatus;
use crate::model::*;
use crate::t;
use crate::texts::speaking;

/// Nearly everything is optional: what is missing takes no room.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SeriesForm {
    #[serde(flatten)]
    pub info: SeriesInfo,
    /// For the headings, when everything else is in another language than the app's.
    #[serde(default)]
    pub language: Option<String>,

    // The header
    /// In the language it was made in, or another name.
    #[serde(default)]
    pub other_title: Option<String>,
    /// The country of `other_title`: two letters.
    #[serde(default)]
    pub flag: Option<String>,
    /// All its names, by language.
    #[serde(default)]
    pub names: Vec<ChipGroup>,
    /// A wide picture.
    #[serde(default)]
    pub art: Option<String>,
    /// Such as "Manhwa".
    #[serde(default)]
    pub kind: Option<Chip>,
    /// Whom it is for, such as "Seinen".
    #[serde(default)]
    pub audience: Vec<Chip>,
    #[serde(default)]
    pub status: Option<Publication>,
    /// The site's own word for it.
    #[serde(default)]
    pub status_text: Option<String>,
    /// What it is rated, such as "erotica".
    #[serde(default)]
    pub warning: Option<String>,
    #[serde(default)]
    pub licensed: bool,
    /// Years.
    #[serde(default)]
    pub started: Option<String>,
    #[serde(default)]
    pub ended: Option<String>,
    /// Instead of the years, such as whole dates.
    #[serde(default)]
    pub published: Option<String>,
    /// More to know at first sight.
    #[serde(default)]
    pub highlights: Vec<Chip>,
    #[serde(default)]
    pub writers: Vec<Person>,
    #[serde(default)]
    pub artists: Vec<Person>,
    /// Next to those for the website and for sharing.
    #[serde(default)]
    pub buttons: Vec<ActionButton>,

    // Numbers
    #[serde(default)]
    pub score: Option<FormScore>,
    /// What several sites think of it.
    #[serde(default)]
    pub ratings: Vec<Stat>,
    #[serde(default)]
    pub rank: Option<u64>,
    #[serde(default)]
    pub readers: Option<u64>,
    /// All chapters there will be.
    #[serde(default)]
    pub chapter_count: Option<u64>,
    #[serde(default)]
    pub volume_count: Option<u64>,
    /// When it isn't just the number of them, such as "Vol. 4, Ch. 12.5".
    #[serde(default)]
    pub final_chapter: Option<String>,
    #[serde(default)]
    pub final_volume: Option<String>,
    #[serde(default)]
    pub numbers: Vec<Stat>,
    /// How many have it on which of their lists.
    #[serde(default)]
    pub lists: Vec<FormList>,

    // The rest
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub genre_links: Vec<Chip>,
    /// Rows of facts that nothing else here is for.
    #[serde(default)]
    pub details: Vec<MetadataRow>,
    #[serde(default)]
    pub tags: Vec<Chip>,
    #[serde(default)]
    pub tag_groups: Vec<ChipGroup>,
    /// A few pages, to see what it looks like.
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
    /// Languages that the tracker has chapters in.
    #[serde(default)]
    pub chapters: Option<Vec<String>>,

    /// What is different about some of the parts, by their names. One with `load` has its content later, from `section`.
    #[serde(default)]
    pub parts: HashMap<String, FormPart>,
    /// What only this tracker has, as sections. Their ids can stand in `tabs` as well.
    #[serde(default)]
    pub extras: Vec<Section>,
    /// Parts that stand above the tabs.
    #[serde(default)]
    pub above: Option<Vec<String>>,
    #[serde(default)]
    pub tabs: Option<Vec<FormTab>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FormScore {
    value: String,
    /// With more digits, for where it says how it came about.
    #[serde(default)]
    exact: Option<String>,
    #[serde(default)]
    votes: Option<u64>,
    /// Without weighting, if that is something else.
    #[serde(default)]
    average: Option<String>,
    /// In the order to show them in.
    #[serde(default)]
    counts: Vec<ScoreCount>,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FormList {
    /// Missing for something else than the usual lists.
    #[serde(default)]
    status: Option<TrackingStatus>,
    #[serde(default)]
    title: Option<String>,
    count: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct FormPart {
    /// The id that `section` is asked for.
    load: Option<String>,
    title: Option<String>,
    count: Option<String>,
    subtitle: Option<String>,
    accent: Option<String>,
    selectors: Vec<Selector>,
    see_all: Option<Action>,
    /// Instead of how it usually shows.
    shows: Option<Shows>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Shows {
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

/// What `series` of a plugin returns: a form, or a page that it put together itself.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum SeriesAnswer {
    Page(SeriesPage),
    Form(Box<SeriesForm>),
}
impl<'de> Deserialize<'de> for SeriesAnswer {
    /// Looks which of the two it is first, so that errors say what is wrong with it.
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let answer = Value::deserialize(source)?;
        let known = if answer.get("page").is_some() { serde_json::from_value(answer).map(Self::Page) } else { serde_json::from_value(answer).map(Self::Form) };
        known.map_err(D::Error::custom)
    }
}
impl SeriesAnswer {
    pub fn info(&self) -> &SeriesInfo {
        match self {
            Self::Page(page) => &page.info,
            Self::Form(form) => &form.info,
        }
    }
    /// `site` is the name of the tracker, for the button that opens its website.
    pub fn page(self, site: &str) -> SeriesPage {
        match self {
            Self::Page(page) => page,
            Self::Form(form) => form.page(site),
        }
    }
}

/// The header while the rest is loading, from what lists know about a series.
#[uniffi::export]
pub fn series_preview(item: SeriesItem) -> Component {
    let form = json!({ "id": item.id, "title": item.title, "cover": item.cover, "otherTitle": item.original_title, "status": item.status, "kind": item.kind.map(|text| chip(text, Some("book"))) });
    let mut header = serde_json::from_value::<SeriesForm>(form).expect("a form with only known fields").header(false);
    if let Component::Header(h) = &mut header {
        h.details = item.subtitle.into_iter().collect();
    }
    header
}

const ABOVE: &[&str] = &["numbers", "ratings"];
const TABS: &[(&str, &[&str])] = &[
    ("chapters", &["chapters"]),
    ("about", &["description", "samples", "characters", "authors", "details", "tags", "lists", "links"]),
    ("releases", &["releases"]),
    ("covers", &["covers"]),
    ("similar", &["related", "recommended", "alike"]),
    ("reviews", &["reviews"]),
    ("comments", &["comments"]),
];

fn heading(part: &str) -> Option<&'static str> {
    Some(match part {
        "samples" => t::series_page::SAMPLES.get(),
        "characters" => t::series_page::CHARACTERS.get(),
        "authors" => t::series_page::AUTHORS.get(),
        "details" => t::series_page::INFORMATION.get(),
        "tags" => t::series_page::TAGS.get(),
        "scores" => t::series_page::RATING.get(),
        "lists" => t::series_page::ON_LISTS.get(),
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
        _ => return heading(id),
    })
}

/// "1.2k", as sites write it.
fn short(n: u64) -> String {
    let of = |unit: f64, sign: &str, digits: usize| format!("{:.digits$}", n as f64 / unit).trim_end_matches(".0").to_owned() + sign;
    match n {
        1_000_000.. => of(1e6, "M", 1),
        10_000.. => of(1e3, "k", 0),
        1_000.. => of(1e3, "k", 1),
        _ => n.to_string(),
    }
}
/// Which form of a noun goes with a shortened number: "8.7k" is read as thousands, whatever the last digits were.
fn read_as(n: u64) -> u64 {
    if n < 1_000 { n } else { n / 1_000 * 1_000 }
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
    /// Everyone once, writers first.
    fn makers(&self) -> Vec<&Person> {
        let mut all: Vec<&Person> = vec![];
        for person in self.writers.iter().chain(&self.artists) {
            if !all.iter().any(|p| p.name == person.name) {
                all.push(person);
            }
        }
        all
    }
    fn state(&self) -> Option<(String, Publication)> {
        self.status.map(|s| (self.status_text.clone().unwrap_or_else(|| s.label()), s))
    }
    /// Years, as in "1997–2004".
    fn time(&self) -> Option<String> {
        let from = self.started.clone()?;
        Some(self.ended.as_ref().filter(|to| **to != from).map_or(from.clone(), |to| format!("{from}–{to}")))
    }

    /// Styles differ in what they show: a few badges and lines, or all facts as chips.
    fn header(&self, shows_score: bool) -> Component {
        let mut badges = vec![];
        let mut facts: Vec<Chip> = self.kind.clone().into_iter().collect();
        if let Some((text, status)) = self.state() {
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
        facts.extend(self.info.latest_chapter.as_ref().map(|c| chip(t::series_page::ch(c), Some("list"))));
        facts.extend(self.started.as_ref().map(|y| chip(y, Some("calendar"))));
        facts.extend(self.highlights.iter().cloned());

        let makers = self.makers();
        let line = |parts: Vec<&str>, with: &str| Some(parts.join(with)).filter(|l| !l.is_empty());
        let kinds = self.kind.iter().chain(&self.audience).map(|c| c.text.as_str()).collect();
        Component::Header(HeaderSet {
            title: self.info.title.clone(),
            subtitle: self.other_title.clone(),
            cover: self.info.cover.clone(),
            badges,
            details: [line(kinds, " · "), self.started.clone(), line(makers.iter().take(2).map(|p| p.name.as_str()).collect(), ", ")].into_iter().flatten().collect(),
            facts,
            people: makers.iter().take(3).map(|p| person_chip(p)).collect(),
            flag: self.flag.clone(),
            titles: self.names.clone(),
            art: self.art.clone(),
        })
    }

    fn numbers(&self) -> Vec<Stat> {
        let stat = |icon: &str, value: String, label: String| Stat { value, label: Some(label), icon: Some(icon.into()), ..Default::default() };
        let mut all = vec![];
        if let Some(s) = &self.score {
            let scores = (!s.counts.is_empty()).then(|| Scores { main: s.exact.clone().unwrap_or_else(|| s.value.clone()), average: s.average.clone(), counts: s.counts.clone(), note: s.note.clone() });
            let label = s.votes.map_or_else(|| t::series_page::RATING.get().to_owned(), |n| t::series_page::ratings(read_as(n), short(n)));
            all.push(Stat { scores, ..stat("star", s.value.clone(), label) });
        }
        all.extend(self.rank.map(|n| stat("trophy", format!("#{n}"), t::series_page::RANK.get().into())));
        all.extend(self.readers.map(|n| stat("person", short(n), t::series_page::readers(read_as(n)))));
        all.extend(self.numbers.iter().cloned());
        // More than one row is too much.
        all.extend(self.chapter_count.filter(|_| all.len() < 4).map(|n| stat("book", n.to_string(), t::series_page::chapter_count(n))));
        all
    }

    fn rows(&self, shows_makers: bool) -> Vec<MetadataRow> {
        let chips = |people: &[Person]| if shows_makers { people.iter().map(person_chip).collect() } else { vec![] };
        // Those who do everything aren't named twice.
        let artists = if self.writers.iter().map(|p| &p.name).eq(self.artists.iter().map(|p| &p.name)) { &[] } else { &self.artists[..] };
        let volume = self.final_volume.clone().or_else(|| self.volume_count.map(|v| v.to_string()));
        let last = self.final_chapter.clone().or_else(|| self.chapter_count.map(|c| c.to_string())).map(|chapter| match volume {
            Some(volume) => t::series_page::vol_ch(chapter, volume),
            None => t::series_page::ch(chapter),
        });
        let has_ended = self.status == Some(Publication::Completed);
        [row(t::series_page::AUTHORS.get(), None, chips(&self.writers)), row(t::series_page::ARTISTS.get(), None, chips(artists)),
            row(t::series_page::GENRES.get(), None, self.genre_links.clone()),
            row(t::series_page::AUDIENCE.get(), None, self.audience.iter().filter(|c| c.action.is_some()).cloned().collect())]
            .into_iter()
            .chain(self.details.iter().cloned())
            .chain([row(t::series_page::PUBLISHED.get(), self.published.clone().or_else(|| self.time()), vec![]),
                row(if has_ended { t::series_page::FINAL_CHAPTER.get() } else { t::series_page::CHAPTERS.get() }, last, vec![])])
            .filter(|r| r.value.as_ref().is_some_and(|v| !v.is_empty()) || !r.chips.is_empty())
            .collect()
    }

    fn series(&self, part: &str, items: &[SeriesItem], usual: Shows) -> Option<Component> {
        let items = items.to_vec();
        (!items.is_empty()).then(|| match self.parts.get(part).and_then(|p| p.shows).unwrap_or(usual) {
            Shows::Rail => Component::series(SeriesLayout::Rail, items),
            Shows::Grid => Component::series(SeriesLayout::Grid, items),
            Shows::List => Component::series(SeriesLayout::Rows, items),
        })
    }
    fn people(&self, part: &str, items: Vec<Person>) -> Option<Component> {
        let layout = if self.parts.get(part).and_then(|p| p.shows) == Some(Shows::Grid) { Flow::Grid } else { Flow::Rail };
        (!items.is_empty()).then_some(Component::People(PeopleSet { items, layout }))
    }

    fn component(&self, part: &str) -> Option<Component> {
        let has_faces = self.makers().iter().any(|p| p.image.is_some());
        match part {
            "numbers" => Some(self.numbers()).filter(|s| !s.is_empty()).map(|items| Component::Numbers(NumberSet { items, layout: NumberLayout::Strip })),
            "ratings" => (!self.ratings.is_empty()).then(|| Component::Numbers(NumberSet { items: self.ratings.clone(), layout: NumberLayout::Sites })),
            "description" => self.description.clone().filter(|d| !d.is_empty()).map(Component::text),
            "samples" => (!self.samples.is_empty()).then(|| Component::Pictures(PictureSet { items: self.samples.clone(), layout: Flow::Rail })),
            "characters" => self.people(part, self.characters.clone()),
            // Without any pictures, the rows of facts have them.
            "authors" if has_faces => self.people(part, self.makers().into_iter().cloned().collect()),
            "details" => Some(self.rows(!has_faces || !self.is_placed("authors"))).filter(|r| !r.is_empty()).map(|rows| Component::Facts(FactSet { rows })),
            "tags" if !self.tag_groups.is_empty() => Some(Component::Chips(ChipSet { groups: self.tag_groups.clone(), layout: ChipLayout::Wrap, limit: Some(10) })),
            "tags" => (!self.tags.is_empty()).then(|| Component::Chips(ChipSet { groups: vec![ChipGroup { title: None, chips: self.tags.clone() }], layout: ChipLayout::Wrap, limit: Some(12) })),
            "links" if !self.link_groups.is_empty() => Some(Component::Chips(ChipSet { groups: self.link_groups.clone(), layout: ChipLayout::Columns, limit: Some(6) })),
            "links" => (!self.links.is_empty()).then(|| Component::Facts(FactSet { rows: self.links.clone() })),
            "scores" => self.score.as_ref().filter(|s| !s.counts.is_empty()).map(|s| Component::Numbers(NumberSet { items: bars(&s.counts), layout: NumberLayout::Columns })),
            "lists" => (!self.lists.is_empty()).then(|| Component::Numbers(NumberSet {
                items: self.lists.iter().map(|l| Stat {
                    label: l.title.clone().or_else(|| l.status.map(|s| s.label())),
                    amount: Some(l.count as f64),
                    accent: Some(l.status.map_or("mutedText", list_accent).into()),
                    ..Default::default()
                }).collect(),
                layout: NumberLayout::Stack,
            })),
            "related" => self.series(part, &self.related, Shows::Rail),
            "recommended" => self.series(part, &self.recommended, Shows::Grid),
            "alike" => self.series(part, &self.alike, Shows::Rail),
            "reviews" => (!self.reviews.is_empty()).then(|| Component::Comments(CommentSet { items: self.reviews.clone(), layout: CommentLayout::Reviews, ..Default::default() })),
            "chapters" => self.chapters.clone().map(|languages| Component::Chapters(ChapterSet { series: self.info.id.clone(), languages })),
            _ => None,
        }
    }

    fn section(&self, part: &str) -> Option<Section> {
        if let Some(extra) = self.extras.iter().find(|s| s.id == part) {
            return Some(extra.clone());
        }
        let own = self.parts.get(part).cloned().unwrap_or_default();
        let component = self.component(part);
        if component.is_none() && own.load.is_none() {
            return None;
        }
        let (count, subtitle) = match (part, &self.score) {
            // The average stands next to the heading of how it came about.
            ("scores", Some(s)) => (own.count.or_else(|| s.exact.clone().or_else(|| Some(s.value.clone()))), own.subtitle.or_else(|| s.votes.map(|n| t::series_page::from_readers(read_as(n), short(n))))),
            _ => (own.count, own.subtitle),
        };
        Some(Section {
            title: own.title.or_else(|| heading(part).map(Into::into)),
            count,
            subtitle,
            accent: own.accent,
            selectors: own.selectors,
            see_all: own.see_all,
            placeholder: placeholder(part, own.shows),
            component,
            ..empty(own.load.as_deref().unwrap_or(part))
        })
    }

    fn places(&self) -> (Vec<String>, Vec<FormTab>) {
        let all = |parts: &[&str]| parts.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>();
        let above = self.above.clone().unwrap_or_else(|| all(ABOVE));
        let tabs = self.tabs.clone().unwrap_or_else(|| TABS.iter().map(|(id, parts)| FormTab { id: (*id).into(), title: None, parts: all(parts) }).collect());
        (above, tabs)
    }
    fn is_placed(&self, part: &str) -> bool {
        let (above, tabs) = self.places();
        above.iter().chain(tabs.iter().flat_map(|t| &t.parts)).any(|p| p == part)
    }

    /// `site` is the name of the button that opens its website.
    pub fn page(self, site: &str) -> SeriesPage {
        speaking(self.language.clone().as_deref(), || self.make(site))
    }
    fn make(self, site: &str) -> SeriesPage {
        let (above, mut tabs) = self.places();
        // What only this tracker has and no tab names goes where it says itself, or to the end of the first one.
        for extra in &self.extras {
            if !self.is_placed(&extra.id) && !tabs.is_empty() {
                let place = extra.tab.as_ref().and_then(|tab| tabs.iter().position(|t| t.id == *tab)).or_else(|| tabs.iter().position(|t| t.id == "about")).unwrap_or(0);
                tabs[place].parts.push(extra.id.clone());
            }
        }
        let mut buttons = self.buttons.clone();
        if let Some(url) = &self.info.url {
            buttons.push(ActionButton { title: site.into(), icon: Some("globe".into()), prominent: false, action: Action::OpenUrl { url: url.clone() } });
            buttons.push(ActionButton { title: t::series_page::SHARE.get().into(), icon: Some("share".into()), prominent: false, action: Action::Share { url: url.clone() } });
        }
        let shows_score = !self.is_placed("numbers");
        let mut sections = vec![Section { component: Some(self.header(shows_score)), ..empty("header") }];
        if !buttons.is_empty() {
            sections.push(Section { component: Some(Component::buttons(buttons)), ..empty("actions") });
        }
        sections.extend(above.iter().filter_map(|p| self.section(p)).map(|s| Section { tab: None, ..s }));

        let mut choices = vec![];
        let mut inside = vec![];
        for tab in tabs {
            let mut parts: Vec<_> = tab.parts.iter().filter_map(|p| self.section(p)).map(|s| Section { tab: Some(tab.id.clone()), ..s }).collect();
            let title = tab.title.clone().or_else(|| tab_name(&tab.id).map(Into::into)).unwrap_or_else(|| tab.id.clone());
            // The first one doesn't have to say again what the tab is called.
            if let Some(first) = parts.first_mut()
                && first.count.is_none() && first.see_all.is_none()
                && first.title.as_ref().is_some_and(|t| *t == title)
            {
                first.title = None;
            }
            if !parts.is_empty() {
                choices.push(Choice { id: tab.id, title });
                inside.extend(parts);
            }
        }
        if choices.len() < 2 {
            choices.clear();
            inside.iter_mut().for_each(|s| s.tab = None);
        }
        sections.extend(inside);
        SeriesPage { page: Page { title: Some(self.info.title.clone()), tabs: choices, sections }, info: self.info }
    }
}

fn person_chip(p: &Person) -> Chip {
    Chip { action: p.action.clone(), ..chip(&p.name, None) }
}
/// From red to green, wherever the site starts.
fn bars(counts: &[ScoreCount]) -> Vec<Stat> {
    let value = |c: &ScoreCount| c.label.trim_end_matches('%').parse::<f64>().unwrap_or(0.0);
    let highest = counts.iter().map(value).fold(1.0, f64::max);
    counts.iter().map(|c| Stat {
        label: Some(c.label.clone()),
        amount: Some(c.count.into()),
        accent: Some(format!("score{}", ((value(c) / highest * 5.0).ceil() as u8).clamp(1, 5))),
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
/// What stands there until the content is loaded has the shape of the content.
fn placeholder(part: &str, shows: Option<Shows>) -> Option<Component> {
    let people = |layout| Component::People(PeopleSet { layout, ..Default::default() });
    Some(match (part, shows) {
        ("characters" | "authors", Some(Shows::Grid)) => people(Flow::Grid),
        ("characters" | "authors", _) => people(Flow::Rail),
        (_, Some(Shows::Rail)) | ("related" | "alike", None) => Component::series(SeriesLayout::Rail, vec![]),
        (_, Some(Shows::Grid)) | ("recommended", None) => Component::series(SeriesLayout::Grid, vec![]),
        (_, Some(Shows::List)) => Component::series(SeriesLayout::Rows, vec![]),
        ("releases", None) => Component::series(SeriesLayout::Updates, vec![]),
        ("chapters", None) => Component::series(SeriesLayout::Compact, vec![]),
        ("covers", None) => Component::Pictures(PictureSet { layout: Flow::Grid, ..Default::default() }),
        ("reviews", None) => Component::Comments(CommentSet { layout: CommentLayout::Reviews, ..Default::default() }),
        ("comments", None) => Component::Comments(CommentSet::default()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(mut form: Value) -> Page {
        let all = form.as_object_mut().unwrap();
        all.entry("id").or_insert("1".into());
        all.entry("title").or_insert("One Piece".into());
        serde_json::from_value::<SeriesAnswer>(form).unwrap().page("Site").page
    }
    fn ids(page: &Page) -> Vec<&str> {
        page.sections.iter().map(|s| s.id.as_str()).collect()
    }
    fn tabs(page: &Page) -> Vec<&str> {
        page.tabs.iter().map(|t| t.id.as_str()).collect()
    }

    #[test]
    fn hardly_anything_is_needed() {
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
    fn a_tab_with_one_part_says_its_name_once() {
        let page = page(json!({ "description": "Pirates.", "reviews": [{ "text": "Good", "author": "Nami" }] }));
        assert_eq!(tabs(&page), ["about", "reviews"]);
        assert_eq!(page.sections[2].title, None);
    }

    #[test]
    fn one_tab_is_none() {
        let page = page(json!({ "description": "Pirates.", "tags": [{ "text": "Sea" }] }));
        assert!(page.tabs.is_empty());
        assert!(page.sections.iter().all(|s| s.tab.is_none()));
    }

    #[test]
    fn trackers_have_their_own_order_names_and_parts() {
        let page = page(json!({
            "description": "Pirates.", "tags": [{ "text": "Sea" }],
            "score": { "value": "8.9", "votes": 1204, "counts": [{ "label": "10", "count": 900 }, { "label": "1", "count": 304 }] },
            "above": [],
            "tabs": [{ "id": "about", "parts": ["tags", "scores", "description"] }, { "id": "news", "title": "News", "parts": ["news"] }],
            "parts": { "tags": { "title": "Categories" }, "news": { "load": "news:1" } },
            "extras": [{ "id": "activity", "title": "Activity", "component": { "type": "statStrip", "stats": [] } }],
        }));
        // What no tab names goes to the end of the first.
        assert_eq!(ids(&page), ["header", "tags", "scores", "description", "activity", "news:1"]);
        assert_eq!(page.sections[1].title.as_deref(), Some("Categories"));
        assert_eq!((page.sections[2].count.as_deref(), page.sections[2].subtitle.as_deref()), (Some("8.9"), Some("From 1.2k readers")));
        assert_eq!(page.tabs[1].title, "News");
        let Some(Component::Numbers(NumberSet { items, .. })) = &page.sections[2].component else { panic!() };
        assert_eq!(items.iter().map(|b| b.accent.as_deref().unwrap()).collect::<Vec<_>>(), ["score5", "score1"]);
        // Nowhere else, so the header has it.
        let Some(Component::Header(HeaderSet { facts, .. })) = &page.sections[0].component else { panic!() };
        assert_eq!(facts[0].text, "8.9");
    }

    #[test]
    fn people_with_pictures_get_their_own_part() {
        let with = |image: Option<&str>| page(json!({ "writers": [{ "name": "Oda", "image": image }], "artists": [{ "name": "Oda", "image": image }], "description": "Pirates." }));
        assert_eq!(ids(&with(Some("https://site.example/oda.jpg"))), ["header", "description", "authors"]);
        assert_eq!(ids(&with(None)), ["header", "description", "details"]);
    }

    #[test]
    fn numbers_are_short() {
        let all = [999, 1_000, 1_250, 12_345, 1_000_000, 2_340_000].map(short);
        assert_eq!(all, ["999", "1k", "1.2k", "12k", "1M", "2.3M"]);
        assert_eq!([4, 1_001, 8_704].map(read_as), [4, 1_000, 8_000]);
    }

    #[test]
    fn sites_can_speak_their_own_language() {
        let of = |language: Value| page(json!({ "language": language, "readers": 5, "tags": [{ "text": "Sea" }], "description": "Pirates." })).sections[3].title.clone().unwrap();
        assert_eq!([of("uk".into()), of("xx".into()), of(Value::Null)], ["Теги", "Tags", "Tags"]);
    }

    #[test]
    fn who_does_everything_is_named_once() {
        let rows = |artist: &str| match &page(json!({ "writers": [{ "name": "Oda" }], "artists": [{ "name": artist }], "status": "completed", "finalChapter": "12.5", "volumeCount": 2 })).sections[1].component {
            Some(Component::Facts(FactSet { rows })) => rows.iter().map(|r| (r.label.clone(), r.value.clone())).collect::<Vec<_>>(),
            _ => panic!(),
        };
        assert_eq!(rows("Oda").len(), 2);
        assert_eq!(rows("Boichi").len(), 3);
        assert_eq!(rows("Oda")[1], ("Final chapter".into(), Some("Vol. 2, Ch. 12.5".into())));
    }

    #[test]
    fn mistakes_are_named() {
        let wrong = serde_json::from_value::<SeriesAnswer>(json!({ "id": "1", "title": "A", "related": [{ "id": "2" }] }));
        assert!(wrong.unwrap_err().to_string().contains("title"));
    }

    #[test]
    fn whole_pages_still_work() {
        let answer: SeriesAnswer = serde_json::from_value(json!({ "info": { "id": "1", "title": "A" }, "page": { "sections": [{ "id": "own" }] } })).unwrap();
        assert_eq!(ids(&answer.page("Site").page), ["own"]);
    }
}
