//! Takes over a library from another app. The other apps know a series by its source; here it's found again on the tracker.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::all_sources::BUILT_IN;
use crate::backup::foreign::{self, Foreign, ForeignSeries};
use crate::backup::{BookmarkRow, CategoryRow, HistoryRow, LinkRow, Tables};
use crate::library::history::Reading;
use crate::library::shelf::Bookmark;
use crate::model::{Action, Component, FilterValue, SearchResults, SeriesItem, SeriesPage};
use crate::series::chapters::plain_number;
use crate::sources::matching::words;
use crate::sources::{SourceLink, SourcePlace, likeness};
use crate::store::now;
use crate::t;
use crate::{PluginKind, Result, Tracking, TrackingStatus, Vendetta};

/// Another app's backup, once it was read.
#[derive(Debug, uniffi::Object)]
pub struct ImportFile(Foreign);

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportSummary {
    pub app: String,
    /// Seconds since 1970. Not every app says.
    pub made_at: Option<i64>,
    pub series: u32,
    pub chapters: u32,
    pub categories: u32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportRow {
    pub index: u32,
    pub title: String,
    /// From the source, which may no longer have it.
    pub cover: Option<String>,
    /// Such as "Reading · Chapter 45 · Some Scans".
    pub detail: String,
}

/// What a series could be on the tracker.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportMatch {
    /// The first one is it. Otherwise the reader has to say.
    pub is_certain: bool,
    /// Best guess first. Empty when nothing was found.
    pub candidates: Vec<SeriesItem>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportPick {
    pub index: u32,
    pub item: SeriesItem,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportReport {
    pub series: u32,
    pub chapters: u32,
    /// Sources that series were linked to, but whose extensions aren't installed.
    pub missing_sources: Vec<String>,
}

#[uniffi::export]
impl ImportFile {
    pub fn summary(&self) -> ImportSummary {
        let f = &self.0;
        ImportSummary {
            app: f.app.to_owned(),
            made_at: f.made_at,
            series: f.series.len() as u32,
            chapters: f.series.iter().flat_map(|s| &s.chapters).filter(|c| c.read).count() as u32,
            categories: f.categories.len() as u32,
        }
    }
    pub fn series(&self) -> Vec<ImportRow> {
        self.0.series.iter().enumerate().map(|(index, s)| {
            let t = tracking(s);
            let parts = [Some(t.status.label()), t.chapter.map(t::chapters::chapter), s.source.as_ref().map(|s| s.name.clone()).filter(|n| !n.is_empty())];
            ImportRow { index: index as u32, title: s.title.clone(), cover: s.cover.clone(), detail: parts.into_iter().flatten().collect::<Vec<_>>().join(" · ") }
        }).collect()
    }
}

#[uniffi::export]
impl Vendetta {
    pub fn open_import(&self, data: Vec<u8>) -> Result<Arc<ImportFile>> {
        foreign::read(&data).map(|f| Arc::new(ImportFile(f)))
    }

    /// Looks for one of the series on the tracker.
    pub async fn match_import(&self, tracker: String, file: Arc<ImportFile>, index: u32) -> Result<ImportMatch> {
        let Some(s) = file.0.series.get(index as usize) else { return Ok(ImportMatch { is_certain: false, candidates: vec![] }) };
        if tracker == BUILT_IN && let Some(item) = self.imported_item(s)? {
            return Ok(ImportMatch { is_certain: true, candidates: self.dressed(&tracker, vec![item])? });
        }
        let titles: Vec<_> = [&s.title].into_iter().chain(&s.other_titles).cloned().collect();
        self.find_series(&tracker, &titles, &s.pages).await
    }

    /// For picking by hand. Nothing is hidden, least of all what is in the library already.
    pub async fn search_for_import(&self, tracker: String, query: String) -> Result<Vec<SeriesItem>> {
        let found: SearchResults = self.call(&tracker, "search.query", (query, HashMap::<String, FilterValue>::new(), None::<String>)).await?;
        self.dressed(&tracker, found.items)
    }

    /// Adds what was picked to what is here already. Progress never goes back. Call `sync` afterwards.
    pub fn finish_import(&self, tracker: String, file: Arc<ImportFile>, picks: Vec<ImportPick>) -> Result<ImportReport> {
        let mut library: HashMap<_, _> = self.store.library(&tracker)?.into_iter().map(|e| (e.item.id, e.tracking)).collect();
        let linked = self.store.linked_sources(&tracker)?;
        let extensions = self.store.extensions()?;
        let made_at = file.0.made_at.unwrap_or_else(now);
        let mut tables = Tables::default();
        let mut categories: Vec<_> = file.0.categories.iter().map(|c| CategoryRow { tracker: tracker.clone(), name: c.clone(), series: vec![], rule: Default::default() }).collect();
        let (mut series, mut missing) = (HashSet::new(), BTreeSet::new());
        for pick in picks {
            let Some(s) = file.0.series.get(pick.index as usize) else { continue };
            let item = self.undressed(&tracker, pick.item)?;
            let wanted = merged(library.get(&item.id), tracking(s));
            if library.get(&item.id) != Some(&wanted) {
                self.set_tracking(tracker.clone(), item.clone(), Some(wanted.clone()))?;
                library.insert(item.id.clone(), wanted);
            }
            for c in categories.iter_mut().filter(|c| s.categories.contains(&c.name)) {
                c.series.push(item.id.clone());
            }
            // Some apps don't keep when a chapter was read. Then it wasn't after the last one they know of.
            let last_read = s.chapters.iter().filter_map(|c| c.read_at).max().unwrap_or(made_at);
            for c in s.chapters.iter().filter(|c| c.number >= 0.0) {
                let label = plain_number(&c.number.to_string());
                let (chapter, name) = (format!("c{label}"), format!("Chapter {label}"));
                let read_at = c.read_at.unwrap_or(last_read);
                if c.bookmarked {
                    let bookmark = Bookmark { item: item.clone(), chapter: chapter.clone(), name: name.clone(), added_at: read_at };
                    tables.bookmarks.push(BookmarkRow { tracker: tracker.clone(), bookmark });
                }
                if c.read || c.page > 0 {
                    let reading = Reading { chapter, name, page: c.page, offset: 0.0, pages: c.pages, finished: c.read, read_at };
                    tables.history.push(HistoryRow { tracker: tracker.clone(), item: item.clone(), reading, seconds: c.seconds, first_read_at: read_at });
                }
            }
            if let Some((source, id)) = s.source.as_ref().and_then(|s| Some((s, s.id?.to_string()))).filter(|_| self.runs_extensions()) {
                if !extensions.iter().any(|e| e.has(&id)) && !source.name.is_empty() {
                    missing.insert(source.name.clone());
                }
                // The reader's own links stay the preferred ones.
                if !linked.contains_key(&item.id) && !source.name.is_empty() {
                    let detail = serde_json::json!({ "url": source.manga, "title": s.title }).to_string();
                    let link = SourceLink {
                        place: SourcePlace::Device, source: id, source_name: source.name.clone(), manga: source.manga.clone(),
                        title: s.title.clone(), cover: None, detail: Some(detail),
                    };
                    tables.links.push(LinkRow { tracker: tracker.clone(), series: item.id.clone(), link });
                }
            }
            series.insert(item.id);
        }
        tables.categories = categories.into_iter().filter(|c| !c.series.is_empty()).collect();
        self.store.merge(&tables, |_| false)?;
        let chapters = tables.history.iter().filter(|h| h.reading.finished).map(|h| (&h.item.id, &h.reading.chapter)).collect::<HashSet<_>>().len();
        Ok(ImportReport { series: series.len() as u32, chapters: chapters as u32, missing_sources: missing.into_iter().collect() })
    }
}

impl Vendetta {
    /// `titles` are all its names, the main one first. `pages` are what is known about it elsewhere.
    pub(crate) async fn find_series(&self, tracker: &str, titles: &[String], pages: &[String]) -> Result<ImportMatch> {
        let name = titles.first().map(|t| words(t)).unwrap_or_default();
        let mut found: Vec<SeriesItem> = vec![];
        for query in queries(titles) {
            let items = self.series_named(tracker, query).await?;
            found.extend(items.into_iter().filter(|m| !found.iter().any(|f| f.id == m.id)).collect::<Vec<_>>());
            if found.iter().any(|m| fit(m, titles) == 1000) {
                break;
            }
        }
        found.sort_by_key(|m| std::cmp::Reverse((fit(m, titles), words(&m.title) == name)));
        found.truncate(8);
        let same = found.iter().filter(|m| fit(m, titles) == 1000).count();
        let same_name = found.iter().take(same).filter(|m| words(&m.title) == name).count();
        let mut is_certain = same == 1 || same_name == 1;
        if !is_certain && !pages.is_empty() {
            // Trackers link to each other, which settles it.
            let likely = found.iter().take(3).filter(|m| fit(m, titles) >= LIKELY).count();
            for i in 0..likely {
                if self.other_pages(tracker, &found[i].id).await?.iter().any(|l| address(l).is_some_and(|l| pages.iter().any(|p| address(p).as_ref() == Some(&l)))) {
                    let it = found.remove(i);
                    found.insert(0, it);
                    is_certain = true;
                    break;
                }
            }
        }
        Ok(ImportMatch { is_certain, candidates: self.dressed(tracker, found)? })
    }
    fn has_comments(&self, plugin: &str) -> bool {
        self.manifest(plugin).is_ok_and(|m| m.kind == PluginKind::Comments)
    }
    /// What a tracker or a provider of comments finds.
    pub(crate) async fn series_named(&self, plugin: &str, query: String) -> Result<Vec<SeriesItem>> {
        if self.has_comments(plugin) {
            return self.call(plugin, "search", (query,)).await;
        }
        // Not through `search`: nothing may be hidden here, least of all what is in the library already.
        let r: SearchResults = self.call(plugin, "search.query", (query, HashMap::<String, FilterValue>::new(), None::<String>)).await?;
        Ok(r.items)
    }
    /// Where else a series is.
    async fn other_pages(&self, plugin: &str, series: &str) -> Result<Vec<String>> {
        if self.has_comments(plugin) {
            return self.call(plugin, "links?", (series,)).await.map(Option::unwrap_or_default);
        }
        Ok(links(&self.series(plugin.to_owned(), series.to_owned()).await?).into_iter().map(str::to_owned).collect())
    }
}

/// What to search for, best first.
fn queries(titles: &[String]) -> Vec<String> {
    let bare = |title: &String| {
        // Sources add things like "(Official)" and "[Season 2]", and some write dashes for spaces.
        let mut depth = 0;
        let kept: String = title.chars().filter(|c| {
            depth += i32::from(matches!(c, '(' | '['));
            let keep = depth == 0;
            depth -= i32::from(matches!(c, ')' | ']') && depth > 0);
            keep
        }).collect();
        kept.replace(['-', '_'], " ").trim().to_owned()
    };
    let mut known = HashSet::new();
    let first = titles.first().into_iter().flat_map(|t| [t.trim().to_owned(), bare(t)]);
    let others = titles.iter().skip(1).filter(|t| t.is_ascii()).cloned();
    first.chain(others).filter(|t| !t.is_empty() && known.insert(t.to_lowercase())).take(3).collect()
}

/// How well `fit` has to say that names match before a series is worth asking about.
pub(crate) const LIKELY: u32 = 500;

/// From 0 to 1000, by all the names of both.
pub(crate) fn fit(item: &SeriesItem, titles: &[String]) -> u32 {
    let all = [&item.title].into_iter().chain(&item.other_titles);
    all.filter(|t| !words(t).is_empty()).map(|t| likeness(t, titles)).max().unwrap_or(0)
}

pub(crate) fn links(page: &SeriesPage) -> Vec<&str> {
    let chips = page.page.sections.iter().flat_map(|s| match &s.component {
        Some(Component::Facts(f)) => f.rows.iter().flat_map(|r| &r.chips).collect::<Vec<_>>(),
        Some(Component::Chips(c)) => c.groups.iter().flat_map(|g| &g.chips).collect(),
        _ => vec![],
    });
    chips.filter_map(|c| match &c.action {
        Some(Action::OpenUrl { url }) => Some(url.as_str()),
        _ => None,
    }).collect()
}

/// What matters of a page's address: "anilist.co/manga/11" for all the ways to write it.
fn address(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?.trim_start_matches("www.").replace("kitsu.io", "kitsu.app");
    let path: Vec<_> = url.path_segments()?.filter(|p| !p.is_empty()).take(2).collect();
    let query = url.query().filter(|_| url.path().ends_with(".html")).unwrap_or_default();
    (!path.is_empty()).then(|| format!("{host}/{}?{query}", path.join("/")).to_lowercase())
}

/// How far the reader is, in the tracker's terms.
fn tracking(s: &ForeignSeries) -> Tracking {
    let read = s.chapters.iter().filter(|c| c.read && c.number >= 0.0).map(|c| c.number);
    let last = read.chain(s.tracked).reduce(f64::max);
    let status = s.status.unwrap_or_else(|| {
        if last.is_none() {
            TrackingStatus::Planned
        } else if s.is_complete && !s.chapters.is_empty() && s.chapters.iter().all(|c| c.read) {
            TrackingStatus::Completed
        } else {
            TrackingStatus::Reading
        }
    });
    Tracking { status, chapter: last.map(|n| plain_number(&n.to_string())), volume: None, score: s.score }
}

/// What the tracker has wins, except where the other app is further.
pub(crate) fn merged(here: Option<&Tracking>, new: Tracking) -> Tracking {
    let Some(here) = here else { return new };
    let value = |t: &Tracking| t.chapter.as_deref().and_then(|c| c.parse::<f64>().ok());
    let is_further = value(&new) > value(here) && (here.chapter.is_none() || value(here).is_some());
    Tracking {
        status: if here.status == TrackingStatus::Planned { new.status } else { here.status },
        chapter: if is_further { new.chapter } else { here.chapter.clone() },
        volume: if is_further { None } else { here.volume.clone() },
        score: here.score.or(new.score),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::foreign::tests::mihon_file;
    use crate::tests::{Fixture, package_with, publish};
    use futures::executor::block_on;
    use serde_json::json;

    fn item(id: &str, title: &str) -> SeriesItem {
        serde_json::from_value(json!({ "id": id, "title": title })).unwrap()
    }

    /// "One" is on the tracker twice, and only one of them links to AniList's page.
    const PLUGIN: &str = r#"
export default {
  search: { query: (text) => ({ items: text === "One"
    ? [{ id: "x", title: "One Two" }, { id: "a", title: "One" }, { id: "b", title: "ONE!" }]
    : [{ id: "c", title: "Zwei", otherTitles: ["two"] }], cursor: null }) },
  series: (id) => ({ info: { id, title: id }, page: { sections: [{ id: "l", component: { type: "metadataList", rows: [
    { label: "Trackers", chips: id === "b" ? [{ text: "AniList", action: { type: "openUrl", url: "https://www.anilist.co/manga/11/One" } }] : [] }] } }] } }),
};"#;

    #[test]
    fn a_library_moves_in() {
        let f = Fixture::new();
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", PLUGIN, json!({})));
        let (core, t) = (f.open(), || "test".to_owned());
        block_on(core.install_tracker(t(), None)).unwrap();
        let file = core.open_import(mihon_file()).unwrap();
        let summary = file.summary();
        assert_eq!((summary.app.as_str(), summary.series, summary.chapters), ("Mihon", 2, 3));
        let rows = file.series();
        assert_eq!((rows[0].detail.as_str(), rows[1].detail.as_str()), ("On hold · Chapter 2.1 · Some Scans", "Completed · Chapter 1"));

        let look = |i| block_on(core.match_import(t(), file.clone(), i)).unwrap();
        let (one, two) = (look(0), look(1));
        assert_eq!((one.is_certain, one.candidates[0].id.as_str(), one.candidates.len()), (true, "b", 3));
        assert_eq!((two.is_certain, two.candidates[0].id.as_str()), (true, "c"));

        core.set_tracking(t(), item("c", "Zwei"), Some(Tracking { status: TrackingStatus::Dropped, chapter: Some("9".into()), volume: None, score: None })).unwrap();
        let picks = vec![ImportPick { index: 0, item: one.candidates[0].clone() }, ImportPick { index: 1, item: two.candidates[0].clone() }];
        for _ in 0..2 {
            let report = core.finish_import(t(), file.clone(), picks.clone()).unwrap();
            assert_eq!((report.series, report.chapters), (2, 3));
        }
        let library: HashMap<_, _> = core.library(t()).unwrap().into_iter().map(|e| (e.item.id, e.tracking)).collect();
        assert_eq!(library["b"], Tracking { status: TrackingStatus::OnHold, chapter: Some("2.1".into()), volume: None, score: Some(8.5) });
        assert_eq!((library["c"].status, library["c"].chapter.as_deref()), (TrackingStatus::Dropped, Some("9")), "it was further here");
        let history = core.series_history(t(), "b".into()).unwrap();
        assert_eq!(history.len(), 3);
        assert!(history.iter().any(|r| r.chapter == "c3" && !r.finished && r.page == 6));
        assert_eq!(core.categories(t()).unwrap().iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Favourites", "Later"]);
        assert_eq!(core.bookmarks(t(), Some("b".into())).unwrap().len(), 1);
    }

    #[test]
    fn titles_are_searched_without_additions() {
        let titles = ["One (Official) [HQ]".to_owned(), "One".to_owned(), "一".to_owned(), "Uno".to_owned()];
        assert_eq!(queries(&titles), ["One (Official) [HQ]", "One", "Uno"]);
        assert_eq!(queries(&["(G)I-DLE".to_owned()]), ["(G)I-DLE", "I DLE"]);
        assert_eq!(address("https://www.mangaupdates.com/series.html?id=5"), Some("mangaupdates.com/series.html?id=5".into()));
        assert_eq!(address("https://kitsu.io/manga/5/"), address("https://kitsu.app/manga/5"));
        assert_eq!(address("https://anilist.co/"), None);
    }

    #[test]
    fn review_match_import_treats_two_unparseable_links_as_certain_match() {
        const ROOT_LINK_PLUGIN: &str = r#"
export default {
  search: { query: () => ({ items: [{ id: "wrong", title: "One" }, { id: "right", title: "ONE!" }], cursor: null }) },
  series: (id) => ({ info: { id, title: id }, page: { sections: [{ id: "l", component: { type: "metadataList", rows: [
    { label: "Official", chips: id === "wrong" ? [{ text: "Site", action: { type: "openUrl", url: "https://publisher.example/" } }] : [] }] } }] } }),
};"#;
        let f = Fixture::new();
        publish(&f.repository(), "1.0.0", &package_with("1.0.0", ROOT_LINK_PLUGIN, json!({})));
        let (core, t) = (f.open(), || "test".to_owned());
        block_on(core.install_tracker(t(), None)).unwrap();
        let file = Arc::new(ImportFile(Foreign {
            app: "Mihon",
            made_at: None,
            series: vec![ForeignSeries {
                title: "One".into(),
                pages: vec!["https://anilist.co/".into()],
                ..Default::default()
            }],
            categories: vec![],
        }));
        let m = block_on(core.match_import(t(), file, 0)).unwrap();
        assert!(!m.is_certain, "root URLs with address() == None must not auto-match a wrong series");
    }

    #[test]
    fn review_mihon_fractional_tracked_chapter_and_empty_complete_series() {
        let mut bytes = vec![];
        // Build a minimal Mihon Backup proto with one completed manga having no chapters and tracked chapter 12.1 (f32).
        let mut track = vec![];
        prost::encoding::int32::encode(1, &99, &mut track); // unknown service -> status None
        prost::encoding::float::encode(6, &12.1_f32, &mut track);
        let mut manga = vec![];
        prost::encoding::string::encode(3, &"One".to_owned(), &mut manga);
        prost::encoding::int32::encode(8, &2, &mut manga); // status == 2 (completed)
        prost::encoding::bytes::encode(18, &track, &mut manga);
        let mut backup = vec![];
        prost::encoding::bytes::encode(1, &manga, &mut backup);
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        std::io::Write::write_all(&mut gz, &backup).unwrap();
        bytes.extend(gz.finish().unwrap());

        let foreign = foreign::read(&bytes).unwrap();
        let t = tracking(&foreign.series[0]);
        assert_eq!((t.status, t.chapter.as_deref()), (TrackingStatus::Reading, Some("12.1")),
            "expected Reading at 12.1; got {:?} at {:?}", t.status, t.chapter);
    }
}
