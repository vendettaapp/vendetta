//! Opens a chapter from this device, or from the first of its sources that has it.

use std::time::Instant;

use serde::{Deserialize, Serialize};
use crate::log::{LogArea, mark_title};
use crate::reader::session::ReadingPosition;
use crate::trackers::install::sha256;

use crate::awaited::run_awaited;
use crate::library::LibraryEntry;
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, releases_of_chapter};
use crate::sources::locked_chapters::{is_caused_by_lock, locked_error};
use crate::sources::{ChapterLookup, SourceLink, SourceBackend};
use crate::t;
use crate::{Chapter, CoreError, Result, Vendetta};

/// How many pages are loaded in advance while the page of a series is open.
const PRELOADED_PAGES: usize = 3;

/// The image of a page and where to load it from.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageImage {
    pub url: String,
    /// The file name in the page cache. The url can't be used, as it may change with every visit or be reused for other chapters.
    pub cache_name: String,
    /// The image comes directly from its site and not through a server, so it usually arrives quickly.
    pub is_direct: bool,
}

/// A chapter that can be opened without a request.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum OfflineChapter {
    /// `files` are the paths of the page images.
    Downloaded { link: SourceLink, source: SourceChapter, files: Vec<String> },
    /// The chapter was open before, so its pages may still be in the cache. Their urls may have expired.
    Cached { link: SourceLink, source: SourceChapter, pages: Vec<PageImage> },
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum OpenedChapter {
    /// `index` is the position of the chapter in `lookup`. `releases` are all its versions on the source if there are several.
    Found { link: SourceLink, lookup: ChapterLookup, index: u32, pages: Vec<PageImage>, releases: Vec<SourceChapter> },
    /// No source has the chapter, but a part of it was downloaded. `files` are the paths of these pages.
    Partial { link: SourceLink, source: SourceChapter, files: Vec<String> },
    /// No source has an obvious match, so the user has to pick one.
    Unmatched { link: SourceLink, lookup: ChapterLookup },
}

/// The stored form of a chapter that was open.
#[derive(Serialize, Deserialize)]
struct CachedChapter {
    link: SourceLink,
    source: SourceChapter,
    pages: Vec<String>,
}

/// The page of another source's version of a chapter that shows about the same as `position`.
// Sources add a page or two of their own, mostly at the end, so the number of the page stays. Long strips are cut into other pieces though.
#[uniffi::export]
pub fn matching_position(position: &ReadingPosition, page_count: u32) -> ReadingPosition {
    let (from, to) = (f64::from(position.page_count.max(1)), f64::from(page_count.max(1)));
    // Backups of other apps don't contain the page count.
    if position.page_count == 0 || from.max(to) <= from.min(to) * 1.5 {
        return ReadingPosition { page: position.page.min(page_count.saturating_sub(1)), page_count, page_offset: position.page_offset };
    }
    let place = ((f64::from(position.page) + position.page_offset) * to / from).clamp(0.0, to);
    let page = place.floor().min(to - 1.0);
    ReadingPosition { page: page as u32, page_count, page_offset: place - page }
}

/// Every version of a chapter gets its own cache names.
fn page_images(link: &SourceLink, chapter: &SourceChapter, urls: Vec<String>) -> Vec<PageImage> {
    let count = urls.len();
    let prefix = format!("{}\n{}\n{}\n{}\n{}\n{}", link.backend.stored_name(), link.source, link.manga, chapter.id, chapter.name, chapter.released_at.unwrap_or(0));
    urls.into_iter().enumerate().map(|(page, url)| {
        let cache_name = sha256(format!("{prefix}\n{page}\n{count}").as_bytes());
        PageImage { url, cache_name, is_direct: link.backend == SourceBackend::Device }
    }).collect()
}

impl Vendetta {
    /// Whether what was saved is another chapter by now, because a file on the user's server was renamed or is numbered differently.
    fn has_other_number(&self, link: &SourceLink, saved: &SourceChapter) -> Result<bool> {
        if link.backend != SourceBackend::MediaServer {
            return Ok(false);
        }
        let listed = self.cached_chapter_lists(std::slice::from_ref(link))?.into_iter().flat_map(|(_, chapters)| chapters).find(|c| c.id == saved.id);
        Ok(listed.is_some_and(|c| (c.number, c.volume) != (saved.number.clone(), saved.volume.clone())))
    }
}
#[uniffi::export]
impl Vendetta {
    /// The chapter from a download or the cache. `chosen` limits it to one source, and `ignores_download` is for a chapter that the user matched by hand.
    pub fn offline_chapter(&self, tracker: String, series: String, chapter: String, links: Vec<SourceLink>, picked_link: Option<SourceLink>, ignores_download: bool) -> Result<Option<OfflineChapter>> {
        let is_allowed = |link: &SourceLink| picked_link.as_ref().is_none_or(|c| c == link);
        if ignores_download {
            return Ok(None);
        }
        if let Ok(Some(download)) = self.downloaded_chapter(tracker.clone(), series.clone(), chapter.clone())
            && is_allowed(&download.link)
            && !self.has_other_number(&download.link, &download.source)?
        {
            return Ok(Some(OfflineChapter::Downloaded { link: download.link, source: download.source, files: download.files }));
        }
        let Some((cached, _)) = self.store.cached_page(&tracker, &cached_chapter_key(&series, &chapter))? else { return Ok(None) };
        let Some(cached) = serde_json::from_str::<CachedChapter>(&cached).ok().filter(|k| links.contains(&k.link) && is_allowed(&k.link)) else { return Ok(None) };
        // The user may have replaced the file by another one with the same series and number.
        if cached.link.backend == SourceBackend::LocalFiles && self.store.local_chapter(&cached.source.id)?.is_none() {
            return Ok(None);
        }
        if self.has_other_number(&cached.link, &cached.source)? {
            return Ok(None);
        }
        let pages = page_images(&cached.link, &cached.source, cached.pages);
        Ok(Some(OfflineChapter::Cached { link: cached.link, source: cached.source, pages }))
    }
    /// Whether the last opened chapter of the series was a long strip, which trackers often don't know.
    pub fn was_long_strip(&self, tracker: String, series: String) -> Result<bool> {
        Ok(self.store.cached_page(&tracker, &long_strip_key(&series))?.is_some_and(|(text, _)| text == "true"))
    }
    /// Saves whether the chapter is a long strip, so that the next one opens in the right mode.
    pub fn cache_long_strip(&self, tracker: String, series: String, is_long_strip: bool) -> Result<()> {
        self.store.cache_page(&tracker, &long_strip_key(&series), &is_long_strip.to_string())
    }
    /// Prepares the chapter that Continue would open while the page of its series is on the screen. Returns the first pages to load.
    /// Does nothing on a metered connection or for a series that wasn't begun, as the user may not want to read at all.
    pub async fn preload_chapter(&self, tracker: String, series: String, chapter: Chapter, links: Vec<SourceLink>, is_metered: bool) -> Result<Vec<PageImage>> {
        if links.is_empty() || is_metered {
            return Ok(vec![]);
        }
        let history = self.series_history(tracker.clone(), series.clone())?;
        let is_begun = |e: &LibraryEntry| e.item.id == series && e.last_read_chapter().is_some_and(|c| c != "0");
        if history.is_empty() && !self.library(tracker.clone())?.iter().any(is_begun) {
            return Ok(vec![]);
        }
        let is_private = self.is_reading_private(tracker.clone(), series.clone(), false)?;
        let first_page = history.iter().find(|r| r.chapter == chapter.id && !r.is_finished).map_or(0, |r| r.page as usize);
        let pages = match self.offline_chapter(tracker.clone(), series.clone(), chapter.id.clone(), links.clone(), None, false)? {
            Some(OfflineChapter::Downloaded { .. }) => return Ok(vec![]),
            Some(OfflineChapter::Cached { pages, .. }) => pages,
            None => match self.find_pages(tracker, series, chapter, links, None, is_private, false).await? {
                OpenedChapter::Found { pages, .. } => pages,
                OpenedChapter::Partial { .. } | OpenedChapter::Unmatched { .. } => return Ok(vec![]),
            },
        };
        Ok(pages.into_iter().skip(first_page).take(PRELOADED_PAGES).collect())
    }
    /// Tries `links` in their order. If several groups have released the chapter, the group `last` is preferred, as it was read before.
    /// A private chapter isn't added to the cache.
    pub async fn open_chapter(&self, tracker: String, series: String, chapter: Chapter, links: Vec<SourceLink>, last: Option<String>, is_private: bool) -> Result<OpenedChapter> {
        self.open_logged(tracker, series, chapter, links, last, is_private, false).await
    }
    /// The pages of a chapter at one source, to compare them. They leave no trace, and an incomplete download from another source is no answer.
    pub async fn open_chapter_to_compare(&self, tracker: String, series: String, chapter: Chapter, link: SourceLink, last: Option<String>) -> Result<OpenedChapter> {
        self.open_logged(tracker, series, chapter, vec![link], last, true, true).await
    }
}

fn long_strip_key(series: &str) -> String {
    format!("strip/{series}")
}
fn cached_chapter_key(series: &str, chapter: &str) -> String {
    format!("kept/{series}/{chapter}")
}

impl Vendetta {
    #[allow(clippy::too_many_arguments)]
    async fn open_logged(&self, tracker: String, series: String, chapter: Chapter, links: Vec<SourceLink>, last: Option<String>, is_private: bool, is_comparison: bool) -> Result<OpenedChapter> {
        // Private reading leaves no trace here either.
        let name = if is_private { "a chapter in private".to_owned() } else { format!("chapter {} of {}", chapter.log_number(), mark_title(links.first().map_or(&series, |l| &l.title))) };
        let started_at = Instant::now();
        let result = run_awaited(true, self.find_pages(tracker, series, chapter, links, last, is_private, is_comparison)).await;
        let milliseconds = started_at.elapsed().as_millis();
        match &result {
            Ok(OpenedChapter::Found { link, pages, .. }) => self.platform.log_note(LogArea::Reader, format!("Found {name} at {} with {} pages in {milliseconds} ms", link.source_name, pages.len())),
            Ok(OpenedChapter::Partial { files, .. }) => self.platform.log_warning(LogArea::Reader, format!("Only {} downloaded pages of {name} are there", files.len())),
            Ok(OpenedChapter::Unmatched { link, lookup }) => self.platform.log_warning(LogArea::Reader, format!("It isn't clear which of the {} chapters at {} is {name}", lookup.chapters.len(), link.source_name)),
            Err(CoreError::Cancelled) => {}
            Err(e) => self.platform.log_problem(LogArea::Reader, format!("No pages of {name} after {milliseconds} ms: {}", e.log_text())),
        }
        result
    }
    #[allow(clippy::too_many_arguments)]
    async fn find_pages(&self, tracker: String, series: String, chapter: Chapter, links: Vec<SourceLink>, last: Option<String>, is_private: bool, is_comparison: bool) -> Result<OpenedChapter> {
        let compared = links.first().filter(|_| is_comparison).cloned();
        let no_chapters_text = links.first().map_or_else(|| t::reader::THE_SOURCE_HAS_NO_CHAPTERS.get().to_owned(), |l| t::reader::no_chapters(&l.source_name));
        // A source that has the chapter says more about why it doesn't open than another one that lacks it.
        let (mut unmatched, mut first_error, mut has_chapter) = (None, None, false);
        for (index, link) in links.into_iter().enumerate() {
            let error = match self.open_from_source(&tracker, &series, &link, &chapter, last.as_deref()).await {
                Ok((lookup, Some((index, Ok(urls))))) => {
                    let source = lookup.chapters[index as usize].clone();
                    if !is_private {
                        let cached = CachedChapter { link: link.clone(), source: source.clone(), pages: urls.clone() };
                        // The chapter opens even if it can't be cached.
                        let _ = serde_json::to_string(&cached).map(|k| self.store.cache_page(&tracker, &cached_chapter_key(&series, &chapter.id), &k));
                    }
                    let releases = releases_of_chapter(&lookup.chapters, index as usize);
                    return Ok(OpenedChapter::Found { pages: page_images(&link, &source, urls), link, lookup, index, releases });
                }
                Ok((_, Some((_, Err(e))))) => {
                    if !has_chapter {
                        first_error = None;
                    }
                    has_chapter = true;
                    e
                }
                Ok((lookup, None)) => {
                    if unmatched.is_none() && !lookup.chapters.is_empty() {
                        unmatched = Some((link, lookup));
                    }
                    continue;
                }
                Err(e) => e,
            };
            // The user can solve the site check of the preferred source, so the next source isn't tried.
            if index == 0 && matches!(error, CoreError::Challenge { .. }) {
                return Err(error);
            }
            first_error = first_error.or(Some(error));
        }
        let unmatched = unmatched.filter(|_| !has_chapter);
        // An incomplete download is better than an error, such as without a connection.
        if unmatched.is_none() && let Ok(Some(partial)) = self.partially_downloaded_chapter(&tracker, &series, &chapter.id)
            && compared.is_none_or(|link| (link.backend, &link.source, &link.manga) == (partial.link.backend, &partial.link.source, &partial.link.manga)) {
            return Ok(OpenedChapter::Partial { link: partial.link, source: partial.source, files: partial.files });
        }
        match (unmatched, first_error) {
            (Some((link, lookup)), _) => Ok(OpenedChapter::Unmatched { link, lookup }),
            (None, Some(e)) => Err(e),
            (None, None) => Err(CoreError::plugin(no_chapters_text)),
        }
    }
    /// The chapters of a source, and the place of the wanted one with its pages if the source has it.
    async fn open_from_source(&self, tracker: &str, series: &str, link: &SourceLink, chapter: &Chapter, last_group: Option<&str>) -> Result<(ChapterLookup, Option<(u32, Result<Vec<String>>)>)> {
        let lookup = self.match_source_chapter(tracker.to_owned(), series.to_owned(), link.clone(), chapter.clone(), last_group).await?;
        let ChapterMatch::Found { index } = lookup.result else { return Ok((lookup, None)) };
        let at_source = &lookup.chapters[index as usize];
        let pages = match self.fetch_chapter_pages(link.clone(), at_source.clone()).await {
            Err(e) if is_caused_by_lock(&e, at_source) => {
                let site = self.provider(link.backend)?.chapter_url(link, at_source).await.ok().flatten().filter(|site| site.starts_with("http"));
                Err(locked_error(link, site))
            }
            pages => pages,
        };
        Ok((lookup, Some((index, pages))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::history::ChapterProgress;
    use crate::SeriesItem;
    use crate::tests::Fixture;
    use futures::executor::block_on;
    use serde_json::json;

    #[test]
    fn other_versions_show_the_same_place() {
        let at = |page, page_count, page_offset| ReadingPosition { page, page_count, page_offset };
        assert_eq!(matching_position(&at(12, 20, 0.5), 22), at(12, 22, 0.5), "one source adds pages of its own");
        assert_eq!(matching_position(&at(21, 22, 0.5), 20), at(19, 20, 0.5), "and the other one has none there");
        assert_eq!(matching_position(&at(5, 10, 0.5), 20), at(11, 20, 0.0), "a strip cut into smaller pieces");
        assert_eq!(matching_position(&at(11, 20, 0.0), 10), at(5, 10, 0.5), "and back again");
        assert_eq!(matching_position(&at(9, 10, 1.0), 30), at(29, 30, 1.0), "the end stays the end");
        assert_eq!(matching_position(&at(3, 0, 0.0), 0).page, 0);
        assert_eq!(matching_position(&at(3, 0, 0.5), 20), at(3, 20, 0.5), "from when the number of pages wasn't known");
    }

    #[test]
    fn opened_chapters_are_cached() {
        let core = Fixture::new().open();
        let link: SourceLink = serde_json::from_value(json!({ "source": "s", "source_name": "S", "manga": "m", "title": "A", "place": "device" })).unwrap();
        let other = SourceLink { source: "o".into(), ..link.clone() };
        let source: SourceChapter = serde_json::from_value(json!({ "id": "7", "name": "Chapter 2" })).unwrap();
        let cached = CachedChapter { link: link.clone(), source: source.clone(), pages: vec!["https://site.example/1.png?key=old".into(), "https://site.example/2.png".into()] };
        core.store.cache_page("test", &cached_chapter_key("a", "c2"), &serde_json::to_string(&cached).unwrap()).unwrap();
        let offline = |links: Vec<SourceLink>, chosen, ignores| core.offline_chapter("test".into(), "a".into(), "c2".into(), links, chosen, ignores).unwrap();

        let Some(OfflineChapter::Cached { pages: found, .. }) = offline(vec![other.clone(), link.clone()], None, false) else { panic!() };
        assert_eq!(found[1].url, "https://site.example/2.png");
        let current = page_images(&link, &source, vec!["https://site.example/1.png?key=new".into(), String::new()]);
        assert_eq!(found[0].cache_name, current[0].cache_name, "independent of the url");
        assert_ne!(current[0].cache_name, current[1].cache_name);
        assert_ne!(page_images(&other, &source, vec![String::new(); 2])[0].cache_name, current[0].cache_name);
        assert!(offline(vec![other.clone()], None, false).is_none(), "the source is no longer linked");
        assert!(offline(vec![link.clone(), other.clone()], Some(other), false).is_none(), "another source is chosen");
        assert!(offline(vec![link], None, true).is_none(), "matched by hand");
    }

    #[test]
    fn the_shape_of_the_last_chapter_is_saved() {
        let core = Fixture::new().open();
        let was = |id: &str| core.was_long_strip("test".into(), id.into()).unwrap();
        core.cache_long_strip("test".into(), "a".into(), true).unwrap();
        assert_eq!((was("a"), was("b")), (true, false));
        core.cache_long_strip("test".into(), "a".into(), false).unwrap();
        assert!(!was("a"));
    }

    #[test]
    fn only_begun_series_are_preloaded() {
        let core = Fixture::new().open();
        let (t, a) = (|| "test".to_owned(), || "a".to_owned());
        let link: SourceLink = serde_json::from_value(json!({ "source": "s", "source_name": "S", "manga": "m", "title": "A", "place": "device" })).unwrap();
        let chapter = serde_json::from_value::<Chapter>(json!({ "id": "c2", "name": "Chapter 2", "uploads": [] })).unwrap();
        let preload = |is_metered| block_on(core.preload_chapter(t(), a(), chapter.clone(), vec![link.clone()], is_metered));
        assert_eq!(preload(false).unwrap(), [], "no request is sent");
        let reading = ChapterProgress { chapter: "c2".into(), name: "2".into(), page: 1, page_offset: 0.0, page_count: 6, is_finished: false, read_at: 0 };
        core.record_reading(t(), SeriesItem { id: a(), title: a(), ..Default::default() }, reading, 5).unwrap();
        assert!(preload(false).is_err(), "the source is asked, which doesn't exist");

        let source: SourceChapter = serde_json::from_value(json!({ "id": "7", "name": "Chapter 2" })).unwrap();
        let cached = CachedChapter { link: link.clone(), source, pages: (0..6).map(|n| format!("https://site.example/{n}.png")).collect() };
        core.store.cache_page("test", &cached_chapter_key("a", "c2"), &serde_json::to_string(&cached).unwrap()).unwrap();
        assert_eq!(preload(false).unwrap().iter().map(|p| p.url.as_str()).collect::<Vec<_>>(), ["https://site.example/1.png", "https://site.example/2.png", "https://site.example/3.png"], "from the saved position");
        assert_eq!(preload(true).unwrap(), [], "not on mobile data");
    }
}
