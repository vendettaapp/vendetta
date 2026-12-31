//! The sources of the demo. They exist only here, answer without a request, and between them show everything that sources can do or get wrong. All
//! chapters have the pages of one comic, whose images come from its website.

use std::sync::Arc;
use std::time::Duration;

use futures_timer::Delay;

use crate::error::{CoreError, FailedSource, Result, SourceFault};
use crate::jobs::lane_name;
use crate::model::SeriesItem;
use crate::series::chapter_numbers::CHAPTER_NUMBER_LIMIT;
use crate::series::chapters::Chapter;
use crate::sources::catalog::{FilterChange, SourceDetails, SourceFilter, SourceListing};
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, comparison_key};
use crate::sources::extensions::SCHEME;
use crate::sources::locked_chapters::LOCK_SIGNS;
use crate::sources::{ChapterLookup, Extension, ReadingSource, SourceBackend, SourceLink, SourceManga, SourceProvider, SourceResults};
use crate::store::{Store, now};
use crate::{dates, t};
use super::{DAY, weekly_releases};

/// The id of the source that every series without a link has. It isn't in the list of sources.
pub(super) const SAMPLE_CHAPTERS: &str = "demo";
/// The tracker whose series are linked to several sources.
pub(super) const SAMPLE_TRACKER: &str = "co.anilist";

/// How a source of the demo behaves.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Behavior {
    Complete,
    /// Has no chapters of the last weeks unless the series is finished, lacks one, and leaves out the first page of each.
    Behind,
    Slow,
    Broken,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DemoSource {
    id: &'static str,
    pub(super) name: &'static str,
    behavior: Behavior,
}
pub(super) const EXAMPLE: DemoSource = DemoSource { id: "example", name: "Example Source", behavior: Behavior::Complete };
const SECOND: DemoSource = DemoSource { id: "second-example", name: "Second Example", behavior: Behavior::Behind };
/// Linked to nothing, because everything would have to wait for it.
const SLOW: DemoSource = DemoSource { id: "slow-example", name: "Slow Example", behavior: Behavior::Slow };
pub(super) const BROKEN: DemoSource = DemoSource { id: "broken-example", name: "Broken Example", behavior: Behavior::Broken };
const SOURCES: [DemoSource; 4] = [EXAMPLE, SECOND, SLOW, BROKEN];
/// Longer than what counts as slow.
const SLOW_ANSWER: Duration = if cfg!(test) { Duration::from_millis(5) } else { Duration::from_secs(7) };
/// How many chapters the second source is behind.
const CHAPTERS_BEHIND: i64 = 2;
/// How many of the newest chapters of a series are locked.
const LOCKED_CHAPTERS: i64 = 2;
const CHAPTERS_PER_VOLUME: i64 = 8;
/// If nothing says how many chapters a series has.
const DEFAULT_CHAPTER_COUNT: u32 = 30;
/// Every chapter whose number is a multiple of this was released by two groups.
const TWO_RELEASES_EVERY: i64 = 5;
const GROUPS: [&str; 2] = ["First Example Group", "Second Example Group"];
const RESULTS_PER_PAGE: usize = 20;

/// What there is to see in a series.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum SampleKind {
    Usual,
    /// Its last chapter came out long ago, so every source has it. The sources can be compared there.
    Finished,
    /// The first source doesn't have the series anymore.
    Lost,
    /// The newest chapters are locked.
    Locked,
    /// Chapters have the day of their release as their number.
    Dates,
    /// The numbers start again in every volume.
    Volumes,
    /// One page of this chapter never loads, so its download has failed.
    BrokenPage(u32),
    /// The download of this chapter waits until its source works again.
    Waiting(u32),
}
pub(super) struct Sample {
    /// The id at `SAMPLE_TRACKER`.
    pub(super) series: &'static str,
    /// The preferred one first.
    pub(super) sources: &'static [DemoSource],
    pub(super) kind: SampleKind,
}
/// The first one is the series that the demo continues with.
pub(super) const SAMPLES: [Sample; 9] = [
    Sample { series: "101517", sources: &[EXAMPLE, SECOND, BROKEN], kind: SampleKind::Finished },
    Sample { series: "30013", sources: &[EXAMPLE, SECOND], kind: SampleKind::Usual },
    Sample { series: "108556", sources: &[SECOND, EXAMPLE], kind: SampleKind::Usual },
    Sample { series: "86635", sources: &[EXAMPLE, SECOND], kind: SampleKind::Lost },
    Sample { series: "74347", sources: &[EXAMPLE, SECOND], kind: SampleKind::Locked },
    Sample { series: "106130", sources: &[EXAMPLE], kind: SampleKind::Dates },
    Sample { series: "132029", sources: &[EXAMPLE], kind: SampleKind::Volumes },
    Sample { series: "105778", sources: &[EXAMPLE], kind: SampleKind::BrokenPage(222) },
    Sample { series: "30642", sources: &[BROKEN, EXAMPLE], kind: SampleKind::Waiting(224) },
];

/// How many chapters a series has if this is the number of its latest one. `None` if that is a date: such a series has no 20261224 chapters.
pub(super) fn chapter_count(latest: Option<&str>) -> Option<u32> {
    latest?.parse::<f64>().ok().filter(|number| (1.0..CHAPTER_NUMBER_LIMIT).contains(number)).map(|number| number as u32)
}

/// The id of a series at every source: its tracker and its id there.
fn manga_id(tracker: &str, series: &str) -> String {
    format!("{tracker} {series}")
}
fn kind_of(manga: &str) -> SampleKind {
    SAMPLES.iter().find(|sample| manga == manga_id(SAMPLE_TRACKER, sample.series)).map_or(SampleKind::Usual, |sample| sample.kind)
}

impl DemoSource {
    fn reading_source(&self) -> ReadingSource {
        ReadingSource {
            backend: SourceBackend::Device, id: self.id.into(), name: self.name.into(), language: "en".into(), icon: None, has_settings: false, is_mature: false, has_latest: true,
        }
    }
    fn manga(tracker: &str, item: &SeriesItem) -> SourceManga {
        SourceManga { id: manga_id(tracker, &item.id), title: item.title.clone(), cover: item.cover.clone(), detail: item.chapter.clone() }
    }
    pub(super) fn link(&self, tracker: &str, item: &SeriesItem) -> SourceLink {
        self.reading_source().link(Self::manga(tracker, item))
    }
    pub(super) fn lane(&self) -> String {
        lane_name(SourceBackend::Device, self.id)
    }
    fn fails_with(&self, fault: SourceFault) -> CoreError {
        let failed_source = FailedSource { backend: SourceBackend::Device, id: self.id.into(), name: self.name.into(), site: None };
        CoreError::Source { fault, failed_source: Some(failed_source), reason: None }
    }
    /// For what the source had once.
    pub(super) fn missing(&self) -> CoreError {
        self.fails_with(SourceFault::NotFound)
    }
    /// Why the broken source doesn't answer.
    pub(super) fn error(&self) -> CoreError {
        self.fails_with(SourceFault::Unreachable)
    }
    fn has(&self, manga: &str) -> bool {
        *self != EXAMPLE || kind_of(manga) != SampleKind::Lost
    }

    /// Newest first. `count` is that of the tracker.
    fn chapters(&self, manga: &str, count: i64) -> Vec<SourceChapter> {
        let kind = kind_of(manga);
        // The numbers that are dates mustn't move with the days, so these chapters come out on the same day of the week.
        let last_release = now() / (7 * DAY) * 7 * DAY;
        let releases: Vec<_> = match kind {
            SampleKind::Dates => (1..=count).rev().map(|number| (number, last_release - (count - number) * 7 * DAY)).collect(),
            _ => weekly_releases(manga.split_once(' ').map_or(manga, |(_, series)| series), count).collect(),
        };
        let is_behind = self.behavior == Behavior::Behind;
        let newest = if kind == SampleKind::Finished { count } else { (count - CHAPTERS_BEHIND).max(1) };
        let is_listed = |number: i64| !is_behind || number <= newest && (number != count / 2 || number == 1);
        let mut chapters = vec![];
        for (position, released_at) in releases.into_iter().filter(|(number, _)| is_listed(*number)) {
            let (volume, number) = match kind {
                SampleKind::Dates => (None, dates::format_iso(released_at)[..10].replace('-', "")),
                SampleKind::Volumes => (Some((position - 1) / CHAPTERS_PER_VOLUME + 1), ((position - 1) % CHAPTERS_PER_VOLUME + 1).to_string()),
                _ => (None, position.to_string()),
            };
            let is_locked = kind == SampleKind::Locked && self.behavior == Behavior::Complete && position > count - LOCKED_CHAPTERS;
            let name = t::chapters::chapter(&number);
            let groups = if position % TWO_RELEASES_EVERY == 0 && !is_behind { &GROUPS[..] } else { &GROUPS[usize::from(is_behind)..][..1] };
            chapters.extend(groups.iter().enumerate().map(|(release, group)| SourceChapter {
                id: if release == 0 { position.to_string() } else { format!("{position} {release}") },
                name: if is_locked { format!("{} {name}", LOCK_SIGNS[0]) } else { name.clone() },
                number: Some(number.clone()),
                volume: volume.map(|volume| volume.to_string()),
                group: Some((*group).to_owned()),
                released_at: Some(released_at),
                // The pages are requested without the series.
                detail: Some(manga.to_owned()),
            }));
        }
        chapters
    }
    fn pages(&self, chapter: &SourceChapter) -> Result<Vec<String>> {
        // What someone who hasn't paid gets.
        if chapter.is_locked() {
            return Err(self.missing());
        }
        let mut pages = pages(chapter);
        if self.behavior == Behavior::Behind {
            pages.remove(0);
        }
        let kind = kind_of(chapter.detail.as_deref().unwrap_or_default());
        if matches!(kind, SampleKind::BrokenPage(number) if chapter.number == Some(number.to_string())) {
            // `image_error` answers this one, so that nothing is requested.
            pages[2] = format!("{SCHEME}://{}/broken-page", self.id);
        }
        Ok(pages)
    }
}

/// The answer for images that aren't on a website.
pub(crate) fn image_error(address: &str) -> CoreError {
    let source = SOURCES.iter().find(|source| address.starts_with(&format!("{SCHEME}://{}/", source.id)));
    source.map_or_else(|| CoreError::source_fault(SourceFault::NotFound), DemoSource::missing)
}

/// Whether a link is the one that series have without the user linking anything.
pub(crate) fn has_every_chapter(link: &SourceLink) -> bool {
    link.source == SAMPLE_CHAPTERS
}
/// Such a source has whatever chapter is asked for.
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
/// Its place among the episodes, counted from 1, with its folder and its number of pages.
fn episode(number: Option<&str>) -> (usize, &'static str, u32) {
    let number = number.and_then(|n| n.parse::<f64>().ok()).unwrap_or(1.0).max(1.0) as usize;
    let place = (number - 1) % EPISODES.len();
    (place + 1, EPISODES[place].0, EPISODES[place].1)
}
/// How many pages the chapter with this number has.
pub(super) fn page_count(number: &str) -> u32 {
    episode(Some(number)).2
}
fn pages(chapter: &SourceChapter) -> Vec<String> {
    let (number, folder, pages) = episode(chapter.number.as_deref());
    (1..=pages).map(|page| {
        let extension = if GIF_PAGES.contains(&(number, page)) { "gif" } else { "jpg" };
        format!("https://www.peppercarrot.com/0_sources/{folder}/low-res/en_Pepper-and-Carrot_by-David-Revoy_E{number:02}P{page:02}.{extension}")
    }).collect()
}

/// All sources of the demo. Their series are those of the first library that isn't empty.
pub(crate) struct DemoSources(pub(crate) Arc<Store>);
impl DemoSources {
    /// The source with this id, once it has answered. `None` for the sample chapters.
    async fn ask(&self, source: &str) -> Result<Option<DemoSource>> {
        if source == SAMPLE_CHAPTERS {
            return Ok(None);
        }
        let source = SOURCES.into_iter().find(|s| s.id == source).ok_or_else(|| CoreError::source_fault(SourceFault::NotInstalled))?;
        match source.behavior {
            Behavior::Broken => return Err(source.error()),
            Behavior::Slow => Delay::new(SLOW_ANSWER).await,
            Behavior::Complete | Behavior::Behind => {}
        }
        Ok(Some(source))
    }
    fn library(&self) -> Result<(String, Vec<SeriesItem>)> {
        for tracker in self.0.trackers()? {
            let library = self.0.library(&tracker.id)?;
            if !library.is_empty() {
                return Ok((tracker.id, library.into_iter().map(|e| e.item).collect()));
            }
        }
        Ok(Default::default())
    }
    /// How many chapters the series of a link has.
    fn chapter_count(&self, link: &SourceLink) -> Result<i64> {
        let mut count = chapter_count(link.detail.as_deref());
        if count.is_none() && let Some((tracker, series)) = link.manga.split_once(' ') {
            // Once a series with dates as numbers was opened, the count is only left in the link that it had from the start.
            count = self.0.source_links(tracker, series)?.iter().find_map(|other| chapter_count(other.detail.as_deref()));
        }
        Ok(count.unwrap_or(DEFAULT_CHAPTER_COUNT).into())
    }
    /// The series that `is_wanted` accepts, sorted by when a chapter was released if they are the latest ones.
    fn results(&self, source: DemoSource, page: u32, sorts_by_release: bool, is_wanted: impl Fn(&SeriesItem) -> bool) -> Result<SourceResults> {
        let (tracker, mut items) = self.library()?;
        items.retain(|item| source.has(&manga_id(&tracker, &item.id)) && is_wanted(item));
        if sorts_by_release {
            items.sort_by_key(|item| std::cmp::Reverse(weekly_releases(&item.id, 1).next().map(|(_, released_at)| released_at)));
        }
        let start = page.saturating_sub(1) as usize * RESULTS_PER_PAGE;
        let has_more = items.len() > start + RESULTS_PER_PAGE;
        Ok(SourceResults { items: items.iter().skip(start).take(RESULTS_PER_PAGE).map(|item| DemoSource::manga(&tracker, item)).collect(), has_more })
    }
}
#[async_trait::async_trait]
impl SourceProvider for DemoSources {
    async fn check_connection(&self) -> Result<()> {
        Ok(())
    }
    async fn sources(&self) -> Result<Vec<ReadingSource>> {
        Ok(SOURCES.iter().map(DemoSource::reading_source).collect())
    }
    async fn extensions(&self, _refresh: bool) -> Result<Vec<Extension>> {
        Ok(SOURCES.iter().map(|source| Extension {
            id: source.id.into(), name: source.name.into(), language: "en".into(), version: "1.0".into(), icon: None, is_installed: true, has_update: false, is_obsolete: false, is_mature: false,
        }).collect())
    }
    async fn search_with_filters(&self, source: &str, query: &str, _filters: &[FilterChange], page: u32) -> Result<SourceResults> {
        let Some(source) = self.ask(source).await? else { return Ok(SourceResults { items: vec![], has_more: false }) };
        let query = comparison_key(query);
        self.results(source, page, false, |item| std::iter::once(&item.title).chain(&item.other_titles).any(|title| comparison_key(title).contains(&query)))
    }
    async fn fetch_listing(&self, source: &str, listing: SourceListing, page: u32) -> Result<SourceResults> {
        let Some(source) = self.ask(source).await? else { return Ok(SourceResults { items: vec![], has_more: false }) };
        self.results(source, page, listing == SourceListing::Latest, |_| true)
    }
    async fn fetch_filters(&self, _source: &str) -> Result<Vec<SourceFilter>> {
        Ok(vec![])
    }
    async fn fetch_details(&self, link: &SourceLink) -> Result<SourceDetails> {
        let source = self.ask(&link.source).await?;
        if let Some(source) = source.filter(|source| !source.has(&link.manga)) {
            return Err(source.missing());
        }
        let item = match link.manga.split_once(' ') {
            Some((tracker, series)) => self.0.entry(tracker, series)?.map(|e| e.item).unwrap_or_default(),
            None => SeriesItem::default(),
        };
        Ok(SourceDetails { link: link.clone(), authors: item.authors, description: item.description, genres: item.genres, status: None, url: None, links: vec![], direction: None })
    }
    async fn fetch_chapters(&self, link: &SourceLink) -> Result<Vec<SourceChapter>> {
        let count = self.chapter_count(link)?;
        match self.ask(&link.source).await? {
            Some(source) if source.has(&link.manga) => Ok(source.chapters(&link.manga, count)),
            Some(source) => Err(source.missing()),
            // One a week, for trackers that don't list chapters.
            None => Ok(EXAMPLE.chapters(&link.manga, count).into_iter().filter(|c| !c.id.contains(' ')).map(|c| SourceChapter { group: None, detail: None, ..c }).collect()),
        }
    }
    async fn fetch_pages(&self, source: &str, chapter: &SourceChapter) -> Result<Vec<String>> {
        match self.ask(source).await? {
            Some(source) => source.pages(chapter),
            None => Ok(pages(chapter)),
        }
    }
    async fn chapter_url(&self, _link: &SourceLink, chapter: &SourceChapter) -> Result<Option<String>> {
        Ok(Some(format!("https://www.peppercarrot.com/en/webcomic/{}.html", episode(chapter.number.as_deref()).1)))
    }
}
