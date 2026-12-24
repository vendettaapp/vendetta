//! Chapters kept on this device, to read without a connection. The app only has to ask for the next step, over and over.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::all_sources::{BUILT_IN, empty, listed_id};
use crate::error::{CoreError, Result};
use crate::library::searching::number;
use crate::model::{ChapterSet, Component, HeaderSet, Page, Section, SeriesInfo, SeriesItem, SeriesPage};
use crate::net::HttpRequest;
use crate::reader::leaves::direction_of;
use crate::series::chapters::Chapter;
use crate::sources::{SourceLink, SourcePlace};
use crate::sources::extensions::SCHEME;
use crate::sources::matching::{ChapterMatch, SourceChapter, match_chapter};
use crate::t;
use crate::{ChapterFilter, Vendetta};

/// Pages that are fetched at the same time.
const TOGETHER: usize = 3;

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DownloadState {
    Waiting,
    /// The one that is being fetched. How many of its pages are here.
    Loading { done: u32, pages: u32 },
    Done,
    Failed { reason: String },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Download {
    pub tracker: String,
    pub item: SeriesItem,
    /// The tracker's chapter.
    pub chapter: String,
    pub name: String,
    pub state: DownloadState,
    /// How many pages are here already.
    pub done: u32,
    /// 0 until the source was asked.
    pub pages: u32,
    /// In bytes, once it is done.
    pub size: u64,
}

/// A chapter that can be read without its source.
#[derive(Debug, PartialEq)]
pub(crate) struct DownloadedChapter {
    pub link: SourceLink,
    pub source: SourceChapter,
    /// Paths to the pages, in order.
    pub files: Vec<String>,
}

/// Chapters to get in one go.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DownloadBatch {
    /// Such as "Next 5".
    pub label: String,
    /// In the order to fetch them.
    pub chapters: Vec<String>,
}

const PAUSED: &str = "downloads_paused";

/// As it is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Wanted {
    pub tracker: String,
    pub item: SeriesItem,
    pub chapter: Chapter,
    /// Where it comes from, once that was found out.
    #[serde(default)]
    pub from: Option<(SourceLink, SourceChapter)>,
    #[serde(default)]
    pub pages: u32,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub is_done: bool,
    #[serde(default)]
    pub failure: Option<String>,
}

/// The addresses of the chapter that is being fetched. Sources give new ones each time, so they aren't worth storing.
#[derive(Default)]
pub struct Downloader {
    turn: async_lock::Mutex<()>,
    addresses: Mutex<Option<(PathBuf, Vec<String>)>>,
}

#[uniffi::export]
impl Vendetta {
    /// Those that are here or waiting already stay as they are. They come in the order given, after all others.
    pub fn download_chapters(&self, tracker: String, item: SeriesItem, chapters: Vec<Chapter>) -> Result<()> {
        let (tracker, item) = self.real_item(tracker, item);
        let item = self.undressed(&tracker, item)?;
        let asked = chapters.len();
        let chapters = self.without_own(&tracker, &item.id, chapters)?;
        if asked > 0 && chapters.is_empty() {
            return Err(CoreError::plugin(t::files::ALREADY_HERE.get()));
        }
        for chapter in chapters {
            self.store.add_download(&Wanted { tracker: tracker.clone(), item: item.clone(), chapter, from: None, pages: 0, size: 0, is_done: false, failure: None })?;
        }
        Ok(())
    }
    /// The chapters after this one that weren't read yet, as many as the reader wants to have ahead. `chapters` is newest first.
    pub fn download_ahead(&self, tracker: String, item: SeriesItem, chapters: Vec<Chapter>, current: String) -> Result<()> {
        let count = self.app_options()?.downloads_ahead as usize;
        if count == 0 {
            return Ok(());
        }
        let place = chapters.iter().position(|c| c.id == current).unwrap_or(0);
        let unread: HashSet<_> = self.chapter_view(tracker.clone(), item.id.clone(), chapters.clone(), ChapterFilter::All)?.unread.into_iter().collect();
        // Whoever reads it again wants the next ones, although they were read too.
        let reads_again = !unread.contains(&current);
        let next = chapters[..place].iter().rev().filter(|c| reads_again || unread.contains(&c.id)).take(count).cloned().collect();
        let (owner, own) = self.real(tracker.clone(), item.id.clone());
        self.download_chapters(tracker, item, self.without_own(&owner, &own, next)?)
    }

    /// What can be fetched of a series at once, without what is here or waiting. `chapters` are the tracker's, newest first.
    pub fn download_batches(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Result<Vec<DownloadBatch>> {
        let view = self.chapter_view(tracker.clone(), series.clone(), chapters, ChapterFilter::All)?;
        let here = self.download_states(tracker, series)?;
        let wanted = |ids: &[String]| ids.iter().rev().filter(|id| !here.contains_key(*id)).cloned().collect::<Vec<_>>();
        let place = view.resume.and_then(|r| view.readable.iter().position(|id| *id == r.id));
        // Without anything to go on with, nothing is next.
        let next = place.map(|p| wanted(&view.readable[..=p])).unwrap_or_default();
        let (unread, all) = (wanted(&view.unread), wanted(&view.readable));
        let mut batches = vec![];
        for (count, label) in [(1, t::downloads::NEXT_CHAPTER.get()), (5, t::downloads::NEXT_5.get()), (10, t::downloads::NEXT_10.get())] {
            if next.len() >= count {
                batches.push(DownloadBatch { label: label.to_owned(), chapters: next[..count].to_vec() });
            }
        }
        if unread.len() > 1 && unread.len() < all.len() {
            batches.push(DownloadBatch { label: t::downloads::all_unread(unread.len() as u64), chapters: unread });
        }
        if !all.is_empty() {
            batches.push(DownloadBatch { label: if all.len() == 1 { t::downloads::THE_ONLY_ONE_LEFT.get().to_owned() } else { t::downloads::all_count(all.len() as u64) }, chapters: all });
        }
        // The same chapters under two names say nothing.
        batches.dedup_by(|b, a| a.chapters == b.chapters);
        Ok(batches)
    }

    /// Until the reader goes on with them, `continue_downloads` has nothing to do.
    pub fn downloads_paused(&self) -> Result<bool> {
        Ok(self.store.setting(PAUSED)?.is_some())
    }
    pub fn pause_downloads(&self, paused: bool) -> Result<()> {
        self.store.set_setting(PAUSED, paused.then_some("1"))
    }
    /// Lets go of all that isn't here yet.
    pub fn cancel_downloads(&self) -> Result<()> {
        for w in self.store.downloads(None)?.into_iter().filter(|w| !w.is_done) {
            self.store.remove_download(&w)?;
            let _ = fs::remove_dir_all(self.folder(&w));
        }
        self.pause_downloads(false)
    }
    /// Before all others that wait.
    pub fn download_next(&self, tracker: String, series: String, chapter: String) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        self.store.download_first(&tracker, &series, &chapter)
    }
    /// Fetches what is missing of those series that should always have chapters here. For after the library was refreshed
    /// and after reading. Returns whether anything new waits now.
    pub async fn keep_ready(&self, tracker: String) -> Result<bool> {
        let mut found = false;
        for tracker in if tracker == BUILT_IN { self.all_trackers()? } else { vec![tracker] } {
            for (series, options) in self.store.series_options(&tracker)? {
                let Some(count) = options.ready.count() else { continue };
                // One that can't be asked now is asked the next time.
                found |= self.make_ready(&tracker, &series, count).await.unwrap_or(false);
            }
        }
        Ok(found)
    }

    /// In the order they were asked for.
    pub fn downloads(&self) -> Result<Vec<Download>> {
        let loading = self.loading();
        self.store.downloads(None)?.into_iter().map(|w| {
            let state = self.state(&w, loading.as_deref());
            Ok(Download {
                done: if w.is_done { w.pages } else { kept(&self.folder(&w)) },
                item: self.dressed(&w.tracker, w.item)?,
                tracker: w.tracker,
                chapter: w.chapter.id,
                name: w.chapter.name,
                state,
                pages: w.pages,
                size: w.size,
            })
        }).collect()
    }
    /// The id of a tracker's series in what `shown` lists, if it can show it.
    pub fn listed_series(&self, shown: String, tracker: String, series: String) -> Option<String> {
        if shown == tracker { Some(series) } else { (shown == BUILT_IN).then(|| listed_id(&tracker, &series)) }
    }
    /// Of one series, by chapter.
    pub fn download_states(&self, tracker: String, series: String) -> Result<HashMap<String, DownloadState>> {
        let (tracker, series) = self.real(tracker, series);
        let loading = self.loading();
        Ok(self.store.downloads(Some((&tracker, &series)))?.into_iter().map(|w| {
            let state = self.state(&w, loading.as_deref());
            (w.chapter.id, state)
        }).collect())
    }

    /// Without chapters all of the series, without a series all of the tracker, and without a tracker all there are.
    pub fn remove_downloads(&self, tracker: Option<String>, series: Option<String>, chapters: Vec<String>) -> Result<()> {
        let (tracker, series) = match (tracker, series) {
            (Some(tracker), Some(series)) => { let (t, s) = self.real(tracker, series); (Some(t), Some(s)) }
            other => other,
        };
        let of = tracker.as_deref().zip(series.as_deref());
        for w in self.store.downloads(of)? {
            if tracker.as_ref().is_none_or(|t| *t == w.tracker) && (chapters.is_empty() || chapters.contains(&w.chapter.id)) {
                self.store.remove_download(&w)?;
                let _ = fs::remove_dir_all(self.folder(&w));
            }
        }
        Ok(())
    }
    /// For when a chapter was closed: lets go of those that were read, if the reader wants that.
    pub fn remove_read_downloads(&self, tracker: String, series: String) -> Result<()> {
        let (tracker, series) = self.real(tracker, series);
        let options = self.app_options()?;
        let Some(kept) = options.after_reading.kept() else { return Ok(()) };
        let here: HashSet<_> = self.downloaded_chapters(&tracker, &series)?.into_iter().map(|c| c.id).collect();
        let marked: HashSet<_> = match options.keeps_bookmarked {
            true => self.bookmarks(tracker.clone(), Some(series.clone()))?.into_iter().map(|b| b.chapter).collect(),
            false => HashSet::new(),
        };
        let read = self.series_history(tracker.clone(), series.clone())?.into_iter()
            .filter(|r| r.finished && here.contains(&r.chapter))
            .map(|r| r.chapter)
            .skip(kept)
            .filter(|c| !marked.contains(c))
            .collect::<Vec<_>>();
        if read.is_empty() { Ok(()) } else { self.remove_downloads(Some(tracker), Some(series), read) }
    }
    /// Those that failed wait again.
    pub fn retry_downloads(&self) -> Result<()> {
        for w in self.store.downloads(None)?.into_iter().filter(|w| w.failure.is_some()) {
            self.store.save_download(&Wanted { failure: None, ..w })?;
        }
        Ok(())
    }

    /// Does a little of what is waiting. Returns whether more is. Fails when there is no point in going on for now, such as without a connection.
    pub async fn continue_downloads(&self) -> Result<bool> {
        let _turn = self.downloader.turn.lock().await;
        if self.downloads_paused()? {
            return Ok(false);
        }
        let Some(mut w) = self.store.next_download()? else { return Ok(false) };
        match self.fetch_some(&mut w).await {
            Ok(()) => {}
            Err(e @ (CoreError::Network { offline: true, .. } | CoreError::Cancelled | CoreError::RateLimited { .. })) => return Err(e),
            Err(e) => {
                *self.downloader.addresses.lock().unwrap_or_else(|e| e.into_inner()) = None;
                w.failure = Some(e.to_string());
            }
        }
        // It may have been removed meanwhile, and must not come back.
        if !self.store.save_download(&w)? {
            let _ = fs::remove_dir_all(self.folder(&w));
        }
        Ok(true)
    }
}

impl Vendetta {
    pub(crate) fn downloaded_chapter(&self, tracker: String, series: String, chapter: String) -> Result<Option<DownloadedChapter>> {
        let (tracker, series) = self.real(tracker, series);
        let found = self.store.downloads(Some((&tracker, &series)))?.into_iter().find(|w| w.is_done && w.chapter.id == chapter);
        Ok(found.and_then(|w| {
            let folder = self.folder(&w);
            // Somebody may have cleaned up behind our back.
            if kept(&folder) != w.pages {
                return None;
            }
            let (link, source) = w.from?;
            Some(DownloadedChapter { link, source, files: (0..w.pages).map(|i| page(&folder, i as usize).to_string_lossy().into_owned()).collect() })
        }))
    }
    async fn make_ready(&self, tracker: &str, series: &str, count: usize) -> Result<bool> {
        let Some(next) = self.continue_reading(tracker.to_owned(), series.to_owned()).await? else { return Ok(false) };
        let place = next.chapters.iter().position(|c| c.id == next.chapter.id).map_or(0, |p| p + 1);
        let here = self.download_states(tracker.to_owned(), series.to_owned())?;
        let wanted = next.chapters[..place].iter().rev().take(count).filter(|c| !here.contains_key(&c.id)).cloned().collect();
        let wanted = self.without_own(tracker, series, wanted)?;
        if wanted.is_empty() {
            return Ok(false);
        }
        let item = match self.store.library(tracker)?.into_iter().find(|e| e.item.id == series) {
            Some(entry) => entry.item,
            None => next.info.item(),
        };
        self.download_chapters(tracker.to_owned(), item, wanted)?;
        Ok(true)
    }
    /// Files that are read from first need no copy.
    fn without_own(&self, tracker: &str, series: &str, mut chapters: Vec<Chapter>) -> Result<Vec<Chapter>> {
        let Some(link) = self.source_links(tracker.to_owned(), series.to_owned())?.into_iter().next().filter(|l| l.place == SourcePlace::Files) else { return Ok(chapters) };
        let own = self.files().listed(&link.manga)?;
        let (choices, rules) = (self.store.choices(tracker, series, &link)?, self.store.group_rules(tracker, Some(series))?);
        chapters.retain(|c| !matches!(match_chapter(c, &own, &choices, &rules), ChapterMatch::Found { .. }));
        Ok(chapters)
    }
    fn loading(&self) -> Option<PathBuf> {
        self.downloader.addresses.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(folder, _)| folder.clone())
    }
    fn state(&self, w: &Wanted, loading: Option<&Path>) -> DownloadState {
        let folder = self.folder(w);
        match &w.failure {
            Some(reason) => DownloadState::Failed { reason: reason.clone() },
            None if w.is_done => DownloadState::Done,
            None if loading == Some(folder.as_path()) => DownloadState::Loading { done: kept(&folder), pages: w.pages },
            None => DownloadState::Waiting,
        }
    }
    /// Newest first, as far as their numbers tell.
    pub(crate) fn downloaded_chapters(&self, tracker: &str, series: &str) -> Result<Vec<Chapter>> {
        let mut here: Vec<_> = self.store.downloads(Some((tracker, series)))?.into_iter().filter(|w| w.is_done).map(|w| w.chapter).collect();
        here.sort_by(|a, b| number(b.number.as_deref()).unwrap_or(-1.0).total_cmp(&number(a.number.as_deref()).unwrap_or(-1.0)));
        Ok(here)
    }
    /// What can be said about a series without a connection when its page isn't remembered: enough to read what is here.
    pub(crate) fn downloaded_series(&self, tracker: &str, series: &str) -> Result<Option<SeriesPage>> {
        let Some(w) = self.store.downloads(Some((tracker, series)))?.into_iter().find(|w| w.is_done) else { return Ok(None) };
        let item = w.item;
        let header = Component::Header(HeaderSet {
            title: item.title.clone(),
            subtitle: item.subtitle,
            cover: item.cover.clone(),
            badges: item.badges,
            details: vec![t::downloads::YOURE_OFFLINE_THESE_ARE_YOUR_DOWNLOADS.get().into()],
            ..Default::default()
        });
        let list = Component::Chapters(ChapterSet { series: item.id.clone(), languages: vec![] });
        let sections = [("header", header), ("downloads", list)].map(|(id, c)| Section { component: Some(c), ..empty(id) }).into();
        Ok(Some(SeriesPage {
            info: SeriesInfo {
                id: item.id,
                title: item.title,
                alt_titles: item.other_titles,
                authors: vec![],
                cover: item.cover,
                url: None,
                latest_chapter: item.chapter,
                reading: direction_of(&item.genres),
                mature: false,
                genres: item.genres,
            },
            page: Page { title: None, tabs: vec![], sections },
        }))
    }

    fn folder(&self, w: &Wanted) -> PathBuf {
        let key = Sha256::digest([w.tracker.as_str(), &w.item.id, &w.chapter.id].join("\n"));
        self.downloads_dir.join(key[..16].iter().map(|b| format!("{b:02x}")).collect::<String>())
    }

    async fn fetch_some(&self, w: &mut Wanted) -> Result<()> {
        let folder = self.folder(w);
        let known = self.downloader.addresses.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|(f, a)| *f == folder && w.from.is_some() && w.pages == a.len() as u32);
        let addresses = match known {
            Some((_, addresses)) => addresses,
            None => {
                let (link, source, addresses) = self.look_for(w).await?;
                // Pages of another version don't fit with these.
                if w.pages != addresses.len() as u32 || w.from.as_ref().is_none_or(|(l, c)| *l != link || c.id != source.id) {
                    let _ = fs::remove_dir_all(&folder);
                }
                (w.from, w.pages) = (Some((link, source)), addresses.len() as u32);
                *self.downloader.addresses.lock().unwrap_or_else(|e| e.into_inner()) = Some((folder.clone(), addresses.clone()));
                addresses
            }
        };
        fs::create_dir_all(&folder)?;
        let missing: Vec<_> = (0..addresses.len()).filter(|i| !page(&folder, *i).exists()).take(TOGETHER).collect();
        let results = futures_util::future::join_all(missing.iter().map(|i| self.fetch_page(&addresses[*i], page(&folder, *i)))).await;
        results.into_iter().collect::<Result<Vec<_>>>()?;
        if kept(&folder) == w.pages {
            w.size = fs::read_dir(&folder)?.flatten().filter_map(|f| Some(f.metadata().ok()?.len())).sum();
            w.is_done = true;
            *self.downloader.addresses.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
        Ok(())
    }

    /// The first source that has the chapter, in the reader's order.
    async fn look_for(&self, w: &Wanted) -> Result<(SourceLink, SourceChapter, Vec<String>)> {
        let links = self.source_links(w.tracker.clone(), w.item.id.clone())?;
        let mut failure = CoreError::plugin(if links.is_empty() { t::downloads::NO_SOURCE_IS_LINKED.get() } else { t::downloads::THE_SOURCES_DONT_HAVE_THIS_CHAPTER.get() });
        for link in links {
            let found = async {
                let found = self.find_source_chapter(w.tracker.clone(), w.item.id.clone(), link.clone(), w.chapter.clone()).await?;
                let ChapterMatch::Found { index } = found.result else { return Ok(None) };
                let source = found.chapters[index as usize].clone();
                let pages = self.chapter_pages(link.clone(), source.clone()).await?;
                Ok(Some((source, pages)))
            };
            match found.await {
                Ok(Some((source, pages))) => return Ok((link, source, pages)),
                Ok(None) => {}
                Err(e @ CoreError::Network { offline: true, .. }) => return Err(e),
                Err(e) => failure = e,
            }
        }
        Err(failure)
    }

    async fn fetch_page(&self, address: &str, to: PathBuf) -> Result<()> {
        let data = if address.starts_with(SCHEME) {
            self.extension_image(address.to_owned()).await?
        } else {
            let login = self.source_logins()?.into_iter().find(|l| address.starts_with(&l.url));
            let request = HttpRequest {
                url: address.to_owned(),
                method: "GET".into(),
                headers: login.into_iter().map(|l| ("authorization".to_owned(), l.authorization)).collect(),
                body: None,
                allowed_hosts: vec![],
                cookies: false,
                timeout_seconds: 90,
            };
            self.platform.http(request).await?.check(address)?.body
        };
        // An error page, as some sites send it instead of the picture.
        if data.is_empty() || matches!(data.trim_ascii_start().first(), None | Some(b'<' | b'{')) {
            return Err(CoreError::plugin(t::downloads::THE_SOURCE_SENT_SOMETHING_THAT_ISNT.get()));
        }
        let draft = to.with_extension("part");
        fs::write(&draft, data)?;
        Ok(fs::rename(draft, to)?)
    }
}

fn page(folder: &Path, index: usize) -> PathBuf {
    folder.join(format!("{index:04}"))
}
/// How many whole pages are there.
fn kept(folder: &Path) -> u32 {
    fs::read_dir(folder).map_or(0, |files| files.flatten().filter(|f| Path::new(&f.file_name()).extension().is_none()).count() as u32)
}
