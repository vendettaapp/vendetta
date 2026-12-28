//! Demo mode: an account and a library that are made up, to look around or to show the app. It has a folder of its own, so nothing of the reader's is
//! in it. What trackers list is real. Nothing is ever sent to them, and nobody can sign in.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::backup::{self, BackupTables};
use crate::error::{CoreError, Result};
use crate::log::{LogArea, LogLevel};
use crate::net::{HttpRequest, HttpResponse, Platform};
use crate::series::chapters::{Chapter, Uploads};
use crate::series::form::SeriesAnswer;
use crate::sources::catalog::{FilterChange, SourceListing, SourceFilter, SourceDetails};
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter};
use crate::sources::{ChapterLookup, ReadingSource, SourceLink, SourceProvider, SourceResults};
use crate::store::now;
use crate::t;
use crate::{Account, Vendetta, dates};

/// A backup that `scripts/demo.ts` wrote.
const LIBRARY: &[u8] = include_bytes!("../demo.vendetta");
const DAY: i64 = 86400;
const SOURCE: &str = "demo";

/// Stands between the core and the device: logins stay in memory, and there are none.
pub(crate) struct DemoPlatform {
    device: Arc<dyn Platform>,
    secrets: Mutex<HashMap<String, String>>,
}
impl DemoPlatform {
    pub(crate) fn new(device: Arc<dyn Platform>) -> Self {
        Self { device, secrets: Default::default() }
    }
}
#[async_trait::async_trait]
impl Platform for DemoPlatform {
    async fn http(&self, request: HttpRequest) -> Result<HttpResponse, CoreError> {
        self.device.http(request).await
    }
    async fn authorize(&self, _url: String, _callback_scheme: String) -> Result<String, CoreError> {
        Err(CoreError::internal("nobody signs in to a demo"))
    }
    fn secret(&self, key: String) -> Option<String> {
        self.secrets.lock().unwrap().get(&key).cloned()
    }
    fn set_secret(&self, key: String, value: Option<String>) -> Result<(), CoreError> {
        let mut secrets = self.secrets.lock().unwrap();
        match value {
            Some(value) => secrets.insert(key, value),
            None => secrets.remove(&key),
        };
        Ok(())
    }
    fn log(&self, level: LogLevel, area: LogArea, message: String) {
        self.device.log(level, area, message);
    }
}

/// The library as if it was made just now. Whole days, so that evenings stay evenings.
fn library() -> Result<(Vec<String>, BackupTables)> {
    let backup::Backup { created_at, trackers, mut tables, .. } = backup::parse_backup(LIBRARY)?;
    let days = (now() - created_at).max(0) / DAY;
    let later = |date: &mut Option<String>| {
        if let Some(date) = date
            && let Some(day) = dates::parse_day(date)
        {
            let time = date.get(10..).unwrap_or_default();
            *date = format!("{}{time}", &dates::format_iso((day + days) * DAY)[..10]);
        }
    };
    for row in &mut tables.library {
        later(&mut row.entry.updated_at);
        later(&mut row.entry.read_at);
        later(&mut row.entry.added_at);
    }
    for row in &mut tables.history {
        row.reading.read_at += days * DAY;
        row.first_read_at += days * DAY;
    }
    tables.times.iter_mut().for_each(|t| t.hour += days * 24);
    tables.bookmarks.iter_mut().for_each(|b| b.bookmark.added_at += days * DAY);
    Ok((trackers.into_iter().map(|t| t.id).collect(), tables))
}

impl Vendetta {
    /// The first time that a demo opens.
    pub(crate) fn fill_demo(&self) -> Result<()> {
        if !self.store.trackers()?.is_empty() {
            return Ok(());
        }
        let (trackers, tables) = library()?;
        for id in &trackers {
            if let Err(e) = self.install_bundled(id) {
                self.platform.log_problem(LogArea::Trackers, format!("There is no {id} in the demo: {}", e.log_text()));
            }
        }
        self.store.reorder_trackers(&trackers)?;
        let here: HashSet<_> = self.store.trackers()?.into_iter().map(|t| t.id).collect();
        self.store.import_tables(&only(tables, |tracker| here.contains(tracker)), |_| true)?;
        for id in here {
            if self.manifest(&id)?.can_login() {
                self.store.save_account(&id, &account())?;
            }
        }
        Ok(())
    }

    /// Signing in brings the library back.
    pub(crate) async fn demo_login(&self, tracker: &str) -> Result<Account> {
        let _turn = self.sync_lock.lock().await;
        if self.store.cached_library(tracker)?.entries.is_empty() {
            let (_, tables) = library()?;
            self.store.import_tables(&BackupTables { library: only(tables, |t| t == tracker).library, ..Default::default() }, |_| true)?;
        }
        self.store.save_account(tracker, &account())?;
        Ok(account())
    }

    /// The tracker agrees with everything.
    pub(crate) fn settle_demo(&self, tracker: &str) -> Result<()> {
        self.store.pending_edits(tracker)?.iter().try_for_each(|edit| self.store.complete_edit(tracker, edit, edit.desired.as_ref()))
    }

    /// Every series can be read, and has the same pages.
    pub(crate) fn demo_link(&self, tracker: &str, series: &str) -> Result<SourceLink> {
        let count = |chapter: Option<String>| chapter.and_then(|c| c.parse::<f64>().ok()).map(|n| n as u32).filter(|n| *n > 0);
        let known = self.store.entry(tracker, series)?.map(|e| (e.item.title, e.item.chapter));
        // `cached_series` can't be used here, because it adds the chapters of the linked source to the page and so needs this link.
        let page = || self.cached::<SeriesAnswer>(tracker, "series", (series,)).map(|(answer, _)| answer.page(&self.site_name(tracker)).info).map(|info| (info.title, info.latest_chapter));
        let (title, latest) = known.filter(|(_, chapter)| count(chapter.clone()).is_some()).or_else(page).unwrap_or_default();
        let chapters = count(latest).unwrap_or_else(|| 30 + series.bytes().map(u32::from).sum::<u32>() % 90);
        Ok(SourceLink {
            backend: Default::default(),
            source: SOURCE.into(),
            source_name: t::demo::SAMPLE_CHAPTERS.get().into(),
            manga: format!("{tracker} {series}"),
            title,
            cover: None,
            detail: Some(chapters.to_string()),
        })
    }
    pub(crate) fn demo_links(&self, tracker: &str) -> Result<HashMap<String, HashSet<String>>> {
        let name = t::demo::SAMPLE_CHAPTERS.get();
        Ok(self.store.library(tracker)?.into_iter().map(|e| (e.item.id, HashSet::from([name.to_owned()]))).collect())
    }
}

fn account() -> Account {
    Account { id: "demo".into(), name: "Vendetta".into(), avatar: None }
}

fn only(mut tables: BackupTables, wanted: impl Fn(&str) -> bool) -> BackupTables {
    tables.library.retain(|r| wanted(&r.tracker));
    tables.history.retain(|r| wanted(&r.tracker));
    tables.categories.retain(|r| wanted(&r.tracker));
    tables.bookmarks.retain(|r| wanted(&r.tracker));
    tables.times.retain(|r| wanted(&r.tracker));
    tables
}

/// Who released a chapter, and where, isn't for a demo.
pub(crate) fn nameless(mut list: Uploads) -> Uploads {
    for upload in &mut list.uploads {
        upload.groups.clear();
        upload.url = None;
    }
    list
}

/// A source has whatever chapter is asked for.
pub(crate) fn lookup(chapter: Chapter) -> ChapterLookup {
    let own = SourceChapter { id: chapter.id, name: chapter.name, number: chapter.number, volume: chapter.volume, group: None, released_at: None, detail: None };
    ChapterLookup { result: ChapterMatch::Found { index: 0 }, chapters: vec![own] }
}

/// Pepper&Carrot by David Revoy, whose pages anyone may show under CC BY 4.0. The last page of each episode says so, and who helped.
const EPISODES: [(&str, u32); 39] = [
    ("ep01_Potion-of-Flight", 4), ("ep02_Rainbow-potions", 6), ("ep03_The-secret-ingredients", 8), ("ep04_Stroke-of-genius", 8), ("ep05_Special-holiday-episode", 5),
    ("ep06_The-Potion-Contest", 10), ("ep07_The-Wish", 6), ("ep08_Pepper-s-Birthday-Party", 7), ("ep09_The-Remedy", 8), ("ep10_Summer-Special", 6),
    ("ep11_The-Witches-of-Chaosah", 7), ("ep12_Autumn-Clearout", 8), ("ep13_The-Pyjama-Party", 7), ("ep14_The-Dragon-s-Tooth", 7), ("ep15_The-Crystal-Ball", 9),
    ("ep16_The-Sage-of-the-Mountain", 7), ("ep17_A-Fresh-Start", 8), ("ep18_The-Encounter", 8), ("ep19_Pollution", 8), ("ep20_The-Picnic", 7),
    ("ep21_The-Magic-Contest", 8), ("ep22_The-Voting-System", 11), ("ep23_Take-a-Chance", 8), ("ep24_The-Unity-Tree", 8), ("ep25_There-are-no-Shortcuts", 10),
    ("ep26_Books-Are-Great", 7), ("ep27_Coriander-s-Invention", 7), ("ep28_The-Festivities", 10), ("ep29_Destroyer-of-Worlds", 9), ("ep30_Need-a-Hug", 7),
    ("ep31_The-Fight", 8), ("ep32_The-Battlefield", 8), ("ep33_Spell-of-War", 9), ("ep34_The-Knighting-of-Shichimi", 11), ("ep35_The-Reflection", 13),
    ("ep36_The-Surprise-Attack", 16), ("ep37_The-Tears-of-the-Phoenix", 9), ("ep38_The-Healer", 9), ("ep39_The-Tavern", 12),
];
/// The pages that are animated, by episode and number.
const GIF_PAGES: [(usize, u32); 3] = [(4, 5), (12, 6), (28, 2)];
fn episode(chapter: &SourceChapter) -> (usize, &'static str, u32) {
    let number = chapter.number.as_deref().and_then(|n| n.parse::<f64>().ok()).unwrap_or(1.0).max(1.0) as usize;
    let place = (number - 1) % EPISODES.len();
    (place + 1, EPISODES[place].0, EPISODES[place].1)
}

pub(crate) struct SampleSource;
#[async_trait::async_trait]
impl SourceProvider for SampleSource {
    async fn check_connection(&self) -> Result<()> {
        Ok(())
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        Ok(vec![])
    }
    async fn search_with_filters(&self, _source: &str, _query: &str, _filters: &[FilterChange], _page: u32) -> Result<SourceResults> {
        Ok(SourceResults { items: vec![], has_more: false })
    }
    async fn fetch_listing(&self, _source: &str, _listing: SourceListing, _page: u32) -> Result<SourceResults> {
        Ok(SourceResults { items: vec![], has_more: false })
    }
    async fn fetch_filters(&self, _source: &str) -> Result<Vec<SourceFilter>> {
        Ok(vec![])
    }
    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        Ok(SourceDetails { link: link.clone(), authors: vec![], description: None, genres: vec![], status: None, url: None, links: vec![], direction: None })
    }
    /// One a week, for trackers that don't list chapters.
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        let count: i64 = link.detail.as_deref().and_then(|d| d.parse().ok()).unwrap_or(30);
        let newest = now() / DAY * DAY - i64::from(link.manga.bytes().map(u32::from).sum::<u32>() % 6) * DAY;
        Ok((1..=count).rev().map(|n| SourceChapter {
            id: n.to_string(),
            name: t::chapters::chapter(n),
            number: Some(n.to_string()),
            volume: None,
            group: None,
            released_at: Some(newest - (count - n) * 7 * DAY),
            detail: None,
        }).collect())
    }
    async fn fetch_pages(&self, _source: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        let (number, folder, pages) = episode(chapter);
        Ok((1..=pages).map(|page| {
            let extension = if GIF_PAGES.contains(&(number, page)) { "gif" } else { "jpg" };
            format!("https://www.peppercarrot.com/0_sources/{folder}/low-res/en_Pepper-and-Carrot_by-David-Revoy_E{number:02}P{page:02}.{extension}")
        }).collect())
    }
    async fn chapter_url(&self, _link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(Some(format!("https://www.peppercarrot.com/en/webcomic/{}.html", episode(chapter).1)))
    }
}
