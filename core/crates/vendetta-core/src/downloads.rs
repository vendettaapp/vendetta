//! Chapters that are downloaded for reading offline. The downloads run as jobs, see `jobs`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::all_sources::{BUILT_IN, empty_section, listed_id};
use crate::error::{CoreError, Result};
use crate::jobs::{LaneStates, DeviceConditions, lock, source_lane};
use crate::library::text_search::parse_number;
use crate::log::{LogArea, LogOption, mark_title};
use crate::model::{ChapterSet, Component, HeaderSet, Page, Section, SeriesInfo, SeriesItem, SeriesPage};
use crate::net::HttpRequest;
use crate::reader::spreads::direction_from_genres;
use crate::series::chapters::Chapter;
use crate::series::resume::ReadingContinuation;
use crate::sources::{SourceLink, SourceBackend};
use crate::sources::extensions::SCHEME;
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, match_chapter};
use crate::store::{Job, JobKind, MovedDownload, NewJob};
use crate::settings::form::stored_name;
use crate::t;
use crate::{ErrorDetails, AutoDownload, LibraryEntry, Vendetta, describe_error};

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DownloadState {
    /// Has an error if one blocks the download.
    Queued { reason: Option<ErrorDetails> },
    /// Being downloaded.
    Downloading { downloaded_page_count: u32, page_count: u32 },
    Completed,
    Failed { reason: ErrorDetails },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Download {
    pub tracker: String,
    pub item: SeriesItem,
    /// The id of the chapter at the tracker.
    pub chapter: String,
    pub name: String,
    pub state: DownloadState,
    /// The number of downloaded pages.
    pub downloaded_page_count: u32,
    /// 0 until the source has returned the pages.
    pub page_count: u32,
    /// In bytes. 0 until the download is complete.
    pub size: u64,
}

/// Downloads that were read and can be removed.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ReadDownloads {
    pub chapter_count: u32,
    pub size: u64,
}

/// A chapter with its downloaded pages.
#[derive(Debug, PartialEq)]
pub(crate) struct DownloadedChapter {
    pub link: SourceLink,
    pub source: SourceChapter,
    /// Paths to the pages, in order.
    pub files: Vec<String>,
}

/// Chapters that can be downloaded with one tap.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DownloadBatch {
    /// Such as "Next 5".
    pub label: String,
    /// In the order of the downloads.
    pub chapters: Vec<String>,
}

/// With more pages than this that fail, the whole chapter is broken.
const MAX_FAILED_PAGES: usize = 5;
const PAUSED_KEY: &str = "downloads_paused";
/// Set if the user has allowed mobile data for the pending downloads, against the setting.
const MOBILE_DATA_ONCE_KEY: &str = "downloads_on_mobile_once";

/// A download as stored, both while it is pending and once it is complete.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub tracker: String,
    pub item: SeriesItem,
    pub chapter: Chapter,
    /// The source of the chapter, once it was found.
    #[serde(default, rename = "from")]
    pub source: Option<(SourceLink, SourceChapter)>,
    #[serde(default, rename = "pages")]
    pub page_count: u32,
    /// In bytes. 0 until the download is complete.
    #[serde(default, rename = "size")]
    pub total_bytes: u64,
    /// Whether the app has added the download by itself. These are also removed automatically.
    #[serde(default, rename = "by_itself")]
    pub is_automatic: bool,
}

impl DownloadRecord {
    fn log_name(&self) -> String {
        format!("chapter {} of {}", self.chapter.log_number(), mark_title(&self.item.title))
    }
}

#[uniffi::export]
impl Vendetta {
    /// Adds chapters to the end of the queue, in the given order. Those that are downloaded or queued already are skipped.
    pub fn download_chapters(&self, tracker: String, item: SeriesItem, chapters: Vec<Chapter>) -> Result<()> {
        self.add_downloads(tracker, item, chapters, false)
    }
    /// Downloads the next unread chapters after `current`, as many as set in the options. `chapters` is newest first.
    pub fn download_ahead(&self, tracker: String, item: SeriesItem, chapters: Vec<Chapter>, current: String) -> Result<()> {
        let count = self.app_options()?.download_ahead_count as usize;
        if count == 0 {
            return Ok(());
        }
        let index = chapters.iter().position(|c| c.id == current).unwrap_or(0);
        let unread: HashSet<_> = self.chapter_list(tracker.clone(), item.id.clone(), chapters.clone(), self.chapter_list_options(tracker.clone(), item.id.clone())?)?.unread_ids.into_iter().collect();
        // When rereading, the next chapters are downloaded even though they were read.
        let is_rereading = !unread.contains(&current);
        let next = chapters[..index].iter().rev().filter(|c| is_rereading || unread.contains(&c.id)).take(count).cloned().collect();
        let (owner, owner_series) = self.resolve_series(tracker.clone(), item.id.clone());
        self.add_downloads(tracker, item, self.without_local_chapters(&owner, &owner_series, next)?, true)
    }

    /// The choices for downloading several chapters of a series, without those downloaded or queued. `chapters` are the tracker's, newest
    /// first.
    pub fn download_batches(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Result<Vec<DownloadBatch>> {
        let options = self.chapter_list_options(tracker.clone(), series.clone())?;
        let view = self.chapter_list(tracker.clone(), series.clone(), chapters, options)?;
        let states = self.download_states(tracker, series)?;
        let missing = |ids: &[String]| ids.iter().rev().filter(|id| !states.contains_key(*id)).cloned().collect::<Vec<_>>();
        let index = view.resume.and_then(|r| view.readable_ids.iter().position(|id| *id == r.id));
        // Without a chapter to continue with, there are no next ones.
        let next = index.map(|p| missing(&view.readable_ids[..=p])).unwrap_or_default();
        let (unread, all) = (missing(&view.unread_ids), missing(&view.readable_ids));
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
        // Leaves out choices with the same chapters.
        batches.dedup_by(|b, a| a.chapters == b.chapters);
        Ok(batches)
    }

    /// Whether the user has paused all downloads.
    pub fn are_downloads_paused(&self) -> Result<bool> {
        Ok(self.store.setting(PAUSED_KEY)?.is_some())
    }
    pub fn set_downloads_paused(&self, paused: bool) -> Result<()> {
        self.platform.log_note(LogArea::Downloads, if paused { "The user paused downloads" } else { "Downloads aren't paused by the user" });
        self.store.set_setting(PAUSED_KEY, paused.then_some("1"))
    }
    /// Allows mobile data for the pending downloads, regardless of the setting.
    pub fn allow_mobile_data_once(&self) -> Result<()> {
        self.store.set_setting(MOBILE_DATA_ONCE_KEY, Some("1"))
    }
    /// Removes all downloads that aren't complete.
    pub fn cancel_downloads(&self) -> Result<()> {
        let pending = self.pending_downloads(None)?;
        self.platform.log_note(LogArea::Downloads, format!("The user canceled {} downloads", pending.len()));
        self.store.remove_jobs(self.store.jobs(None)?.into_iter().filter(|j| j.kind.is_download()).map(|j| j.id))?;
        pending.iter().for_each(|(_, download)| self.delete_folder(&self.download_folder(download)));
        self.clear_mobile_data_permission()?;
        self.set_downloads_paused(false)
    }
    /// Moves a download to the start of the queue.
    pub fn prioritize_download(&self, tracker: String, series: String, chapter: String) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        self.store.prioritize_job(&tracker, &series, &chapter)
    }
    /// Adds jobs for all series with auto-download. For after the library was refreshed and after reading.
    pub fn queue_auto_downloads(&self, tracker: String) -> Result<()> {
        let default = self.app_options()?.auto_download;
        let mut available: HashMap<(String, String), Vec<f64>> = HashMap::new();
        for download in self.store.downloads(None)?.into_iter().chain(self.pending_downloads(None)?.into_iter().map(|(_, download)| download)) {
            available.entry((download.tracker, download.item.id)).or_default().extend(parse_number(download.chapter.number.as_deref()));
        }
        let (mut jobs, series_numbers, mut handled) = (vec![], self.store.series_numbers()?, HashSet::new());
        for tracker in if tracker == BUILT_IN { self.library_tracker_ids()? } else { vec![tracker] } {
            let entries: HashMap<_, _> = self.store.library(&tracker)?.into_iter().map(|e| (e.item.id.clone(), e)).collect();
            let mut choices: HashMap<String, AutoDownload> = HashMap::new();
            if default.chapter_limit().is_some() {
                let linked: HashSet<_> = self.store.all_source_links(&tracker)?.into_iter().map(|(series, _)| series).collect();
                let is_active_series = |e: &&LibraryEntry| e.tracking.status.is_active() && (tracker == BUILT_IN || linked.contains(&e.item.id));
                choices.extend(entries.values().filter(is_active_series).map(|e| (e.item.id.clone(), default)));
            }
            choices.extend(self.store.all_series_options(&tracker)?.into_iter().filter(|(_, o)| o.auto_download != AutoDownload::Default).map(|(series, o)| (series, o.auto_download)));
            for (series, choice) in choices {
                let Some(count) = choice.chapter_limit() else { continue };
                // Series on several trackers are only downloaded once.
                if series_numbers.get(&(tracker.clone(), series.clone())).is_some_and(|number| !handled.insert(*number)) {
                    continue;
                }
                // Skips series that already have enough chapters, so that nothing is requested for them.
                let missing = entries.get(&series).and_then(|e| {
                    let read = parse_number(e.tracking.chapter.as_deref()).unwrap_or(0.0);
                    let downloaded = available.get(&(tracker.clone(), series.clone())).map_or(0, |all| all.iter().filter(|n| **n > read).count());
                    Some((e.tracking.unread_count(e.item.chapter.as_deref())? as usize).min(count).saturating_sub(downloaded))
                });
                if missing != Some(0) {
                    jobs.push(NewJob::new(&tracker, &series, "", &choice)?);
                }
            }
        }
        let added = self.store.add_jobs(JobKind::AutoDownload, &jobs)?;
        if added > 0 {
            self.platform.log_note(LogArea::Downloads, format!("Looks for chapters of {added} series to download automatically"));
        }
        Ok(())
    }
    /// Downloads the next or all unread chapters of several series.
    pub fn download_series(&self, tracker: String, series: Vec<String>, chapters: AutoDownload) -> Result<()> {
        let jobs = series.into_iter().map(|series| {
            let (tracker, series) = self.resolve_series(tracker.clone(), series);
            NewJob::new(&tracker, &series, &stored_name(&chapters), &chapters)
        }).collect::<Result<Vec<_>>>()?;
        self.store.add_jobs(JobKind::AutoDownload, &jobs).map(|_| ())
    }
    /// Whether it's worth looking for new chapters while the app is closed.
    pub fn should_check_in_background(&self) -> Result<bool> {
        let options = self.app_options()?;
        // A backup from an iPhone can have the badge turned on, which Android doesn't support.
        let shows_badge = options.shows_badge && !cfg!(target_os = "android");
        if options.notifies_new_chapters || shows_badge || options.auto_download.chapter_limit().is_some() {
            return Ok(true);
        }
        for tracker in self.library_tracker_ids()? {
            if self.store.all_series_options(&tracker)?.values().any(|o| o.auto_download.chapter_limit().is_some()) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// All complete downloads, followed by the queue in its order.
    pub fn downloads(&self) -> Result<Vec<Download>> {
        let lanes = self.lanes()?;
        let mut downloads = vec![];
        for download in self.store.downloads(None)? {
            downloads.push((DownloadState::Completed, download.page_count, download));
        }
        for job in self.store.jobs(None)? {
            match job.kind {
                JobKind::Download => {
                    let download: DownloadRecord = job.parse_data()?;
                    downloads.push((self.download_state(&job, &download, &lanes)?, downloaded_page_count(&self.download_folder(&download)), download));
                }
                // Shown as one entry until the chapters are known and replace it.
                JobKind::AutoDownload if !job.key.is_empty() => {
                    let Some(item) = self.store.entry(&job.tracker, &job.series)?.map(|e| e.item) else { continue };
                    let chapter = Chapter { id: job.key.clone(), name: job.parse_data::<AutoDownload>()?.label(), ..Default::default() };
                    let download = DownloadRecord { tracker: job.tracker.clone(), item, chapter, source: None, page_count: 0, total_bytes: 0, is_automatic: false };
                    downloads.push((self.download_state(&job, &download, &lanes)?, 0, download));
                }
                JobKind::AutoDownload | JobKind::Link | JobKind::ReportProgress => {}
            }
        }
        let items = self.with_display_details_for_all(downloads.iter().map(|(_, _, download)| (download.tracker.clone(), download.item.clone())).collect())?;
        Ok(downloads.into_iter().zip(items).map(|((state, downloaded, download), (tracker, item))| {
            Download { tracker, item, chapter: download.chapter.id, name: download.chapter.name, state, downloaded_page_count: downloaded, page_count: download.page_count, size: download.total_bytes }
        }).collect())
    }
    /// The id of a tracker's series in the library `shown`. `None` if that library doesn't have it.
    pub fn listed_series_id(&self, shown: String, tracker: String, series: String) -> Option<String> {
        if shown == tracker { Some(series) } else { (shown == BUILT_IN).then(|| listed_id(&tracker, &series)) }
    }
    /// The downloads of one series, by chapter.
    pub fn download_states(&self, tracker: String, series: String) -> Result<HashMap<String, DownloadState>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let key = Some((tracker.as_str(), series.as_str()));
        let lanes = self.lanes()?;
        let completed = self.store.downloads(key)?.into_iter().map(|download| Ok((download.chapter.id, DownloadState::Completed)));
        completed.chain(self.pending_downloads(key)?.into_iter().map(|(job, download)| Ok((job.key.clone(), self.download_state(&job, &download, &lanes)?)))).collect()
    }

    /// The number of downloaded chapters of these series.
    pub fn count_downloads(&self, tracker: String, series: Vec<String>) -> Result<u32> {
        let mut count = 0;
        for id in series {
            let (tracker, series) = self.resolve_series(tracker.clone(), id);
            count += self.store.downloads(Some((&tracker, &series)))?.len() as u32;
        }
        Ok(count)
    }
    /// Removes downloads, complete or not. Without chapters, all of the series; without a series, all of the tracker; without a tracker, all.
    pub fn remove_downloads(&self, tracker: Option<String>, series: Option<String>, chapters: Vec<String>) -> Result<()> {
        let (tracker, series) = match (tracker, series) {
            (Some(tracker), Some(series)) => { let (t, s) = self.resolve_series(tracker, series); (Some(t), Some(s)) }
            other => other,
        };
        let key = tracker.as_deref().zip(series.as_deref());
        let is_removed = |owner: &str, chapter: &String| tracker.as_ref().is_none_or(|t| t == owner) && (chapters.is_empty() || chapters.contains(chapter));
        let jobs: Vec<_> = self.store.jobs(key)?.into_iter().filter(|j| j.kind.is_download() && is_removed(&j.tracker, &j.key)).collect();
        self.store.remove_jobs(jobs.iter().map(|j| j.id))?;
        for job in jobs.iter().filter(|j| j.kind == JobKind::Download) {
            self.delete_folder(&self.download_folder(&job.parse_data()?));
        }
        for download in self.store.downloads(key)?.into_iter().filter(|download| is_removed(&download.tracker, &download.chapter.id)) {
            self.store.remove_download(&download)?;
            self.delete_folder(&self.download_folder(&download));
        }
        Ok(())
    }
    /// Must be called when a chapter was closed. Removes read downloads if the option is on. Automatic downloads are always removed, except for
    /// the last chapter read, so that the user can go back to it.
    pub fn clean_up_after_reading(&self, tracker: String, series: String) -> Result<()> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let read = self.removable_read_chapters(&tracker, &series, self.app_options()?.after_reading.kept_count())?;
        if read.is_empty() { Ok(()) } else { self.remove_downloads(Some(tracker), Some(series), read) }
    }
    /// The downloads that `remove_finished_downloads` would remove.
    pub fn finished_downloads(&self) -> Result<ReadDownloads> {
        let all = self.all_finished_downloads()?;
        Ok(ReadDownloads { chapter_count: all.len() as u32, size: all.iter().map(|download| download.total_bytes).sum() })
    }
    pub fn remove_finished_downloads(&self) -> Result<()> {
        for download in self.all_finished_downloads()? {
            self.store.remove_download(&download)?;
            let _ = fs::remove_dir_all(self.download_folder(&download));
        }
        Ok(())
    }
    /// Queues failed downloads again and clears the backoffs of all sources.
    pub fn retry_downloads(&self) -> Result<()> {
        self.platform.log_note(LogArea::Downloads, "Failed downloads are tried again");
        self.store.retry_jobs(None)?;
        self.retry_sources()
    }
}

impl Vendetta {
    /// The downloaded chapters of a series that were read and can be removed, last read first. `kept` is how many read chapters to keep, or
    /// `None` to keep all. Automatic downloads are always included, except for the last chapter read.
    fn removable_read_chapters(&self, tracker: &str, series: &str, kept: Option<usize>) -> Result<Vec<String>> {
        let downloaded: HashMap<_, _> = self.store.downloads(Some((tracker, series)))?.into_iter().map(|download| (download.chapter.id, download.is_automatic)).collect();
        if downloaded.is_empty() || kept.is_none() && !downloaded.values().any(|is_automatic| *is_automatic) {
            return Ok(vec![]);
        }
        // The option for bookmarked chapters is only visible if read downloads are removed, so otherwise they are always kept.
        let bookmarked: HashSet<_> = match self.app_options()?.keeps_bookmarked_downloads || kept.is_none() {
            true => self.bookmarks(tracker.to_owned(), Some(series.to_owned()))?.into_iter().map(|b| b.chapter).collect(),
            false => HashSet::new(),
        };
        Ok(self.series_history(tracker.to_owned(), series.to_owned())?.into_iter()
            .filter(|r| r.is_finished && downloaded.contains_key(&r.chapter))
            .map(|r| r.chapter)
            .enumerate()
            .filter(|(i, c)| (kept.is_some_and(|kept| *i >= kept) || downloaded[c] && *i > 0) && !bookmarked.contains(c))
            .map(|(_, c)| c)
            .collect())
    }
    fn all_finished_downloads(&self) -> Result<Vec<DownloadRecord>> {
        let mut downloads = self.store.downloads(None)?;
        let mut read = HashMap::new();
        for download in &downloads {
            let key = (download.tracker.clone(), download.item.id.clone());
            if !read.contains_key(&key) {
                let chapters: HashSet<_> = self.removable_read_chapters(&key.0, &key.1, Some(0))?.into_iter().collect();
                read.insert(key, chapters);
            }
        }
        downloads.retain(|download| read[&(download.tracker.clone(), download.item.id.clone())].contains(&download.chapter.id));
        Ok(downloads)
    }
    pub(crate) fn needs_wifi(&self, device: &DeviceConditions) -> Result<bool> {
        Ok(device.is_metered && !self.app_options()?.downloads_on_mobile_data && self.store.setting(MOBILE_DATA_ONCE_KEY)?.is_none())
    }
    /// Must be called once all downloads are finished.
    pub(crate) fn clear_mobile_data_permission(&self) -> Result<()> {
        if self.store.setting(MOBILE_DATA_ONCE_KEY)?.is_some() { self.store.set_setting(MOBILE_DATA_ONCE_KEY, None) } else { Ok(()) }
    }
    /// The downloaded pages of an incomplete chapter. `files` has the paths of all pages, also of those that are missing.
    pub(crate) fn partially_downloaded_chapter(&self, tracker: &str, series: &str, chapter: &str) -> Result<Option<DownloadedChapter>> {
        let (tracker, series) = self.resolve_series(tracker.to_owned(), series.to_owned());
        let Some((_, download)) = self.pending_downloads(Some((&tracker, &series)))?.into_iter().find(|(_, download)| download.chapter.id == chapter) else { return Ok(None) };
        let folder = self.download_folder(&download);
        let source = download.source.filter(|_| downloaded_page_count(&folder) > 0);
        Ok(source.map(|(link, source)| DownloadedChapter { link, source, files: page_paths(&folder, download.page_count) }))
    }
    fn add_downloads(&self, tracker: String, item: SeriesItem, chapters: Vec<Chapter>, is_automatic: bool) -> Result<()> {
        let (tracker, item) = self.resolve_item(tracker, item);
        let item = self.with_original_details(&tracker, item)?;
        let requested_count = chapters.len();
        let chapters = self.without_local_chapters(&tracker, &item.id, chapters)?;
        if requested_count > 0 && chapters.is_empty() {
            return Err(CoreError::plugin(t::files::ALREADY_HERE.get()));
        }
        if !is_automatic {
            // Downloads of these chapters no longer count as automatic, so they aren't removed automatically.
            self.store.mark_downloads_requested(&tracker, &item.id, &chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>())?;
        }
        let downloaded: HashSet<_> = self.store.downloads(Some((&tracker, &item.id)))?.into_iter().map(|download| download.chapter.id).collect();
        let jobs = chapters.into_iter().filter(|c| !downloaded.contains(&c.id)).map(|chapter| {
            let key = chapter.id.clone();
            NewJob::new(&tracker, &item.id, &key, &DownloadRecord { tracker: tracker.clone(), item: item.clone(), chapter, source: None, page_count: 0, total_bytes: 0, is_automatic })
        }).collect::<Result<Vec<_>>>()?;
        self.store.add_jobs(JobKind::Download, &jobs).map(|_| ())
    }
    pub(crate) fn downloaded_chapter(&self, tracker: String, series: String, chapter: String) -> Result<Option<DownloadedChapter>> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let found = self.store.downloads(Some((&tracker, &series)))?.into_iter().find(|download| download.chapter.id == chapter);
        Ok(found.and_then(|download| {
            let folder = self.download_folder(&download);
            // The system or the user may have deleted files.
            if downloaded_page_count(&folder) != download.page_count {
                return None;
            }
            let (link, source) = download.source?;
            Some(DownloadedChapter { link, source, files: page_paths(&folder, download.page_count) })
        }))
    }
    /// Finds the next chapters of a series and adds those that aren't downloaded.
    pub(crate) async fn run_auto_download(&self, job: &Job) -> Result<()> {
        let (tracker, series) = (job.tracker.as_str(), job.series.as_str());
        let count = job.parse_data::<AutoDownload>()?.chapter_limit().unwrap_or(0);
        let next = self.continue_reading(tracker.to_owned(), series.to_owned(), None, false).await?;
        // The user may have cancelled the job meanwhile.
        if !self.store.has_job(job.id)? {
            return Ok(());
        }
        if let Some(next) = next {
            self.queue_next_chapters(job, count, next)?;
        }
        self.store.remove_jobs([job.id])
    }
    fn queue_next_chapters(&self, job: &Job, count: usize, next: ReadingContinuation) -> Result<()> {
        let (tracker, series) = (job.tracker.as_str(), job.series.as_str());
        let end = next.chapters.iter().position(|c| c.id == next.chapter.id).map_or(0, |p| p + 1);
        let states = self.download_states(tracker.to_owned(), series.to_owned())?;
        let chapters: Vec<_> = next.chapters[..end].iter().rev().take(count).cloned().collect();
        let is_automatic = job.key.is_empty();
        if !is_automatic {
            // Automatic downloads of these chapters now count as requested by the user.
            self.store.mark_downloads_requested(tracker, series, &chapters.iter().map(|c| c.id.as_str()).collect::<Vec<_>>())?;
        }
        let chapters = chapters.into_iter().filter(|c| !states.contains_key(&c.id)).collect();
        let chapters = self.without_local_chapters(tracker, series, chapters)?;
        if chapters.is_empty() {
            return Ok(());
        }
        let item = match self.store.entry(tracker, series)? {
            Some(entry) => entry.item,
            None => next.info.item(None),
        };
        self.add_downloads(tracker.to_owned(), item, chapters, is_automatic)
    }
    /// Leaves out chapters that are read from local files, as these need no download.
    fn without_local_chapters(&self, tracker: &str, series: &str, mut chapters: Vec<Chapter>) -> Result<Vec<Chapter>> {
        let Some(link) = self.source_links(tracker.to_owned(), series.to_owned())?.into_iter().next().filter(|l| l.backend == SourceBackend::LocalFiles) else { return Ok(chapters) };
        let local_chapters = self.files().source_chapters(&link.manga)?;
        let (choices, rules) = (self.store.chapter_matches(tracker, series, &link)?, self.store.group_rules(tracker, Some(series))?);
        let chapter_offset = self.chapter_offset(tracker, series)?;
        chapters.retain(|c| !matches!(match_chapter(c, &local_chapters, &choices, &rules, None, chapter_offset), ChapterMatch::Found { .. }));
        Ok(chapters)
    }
    /// Renames the folders of downloads whose series or chapter got another id, and deletes those of chapters that were there already.
    pub(crate) fn move_download_folders(&self, moved: Vec<MovedDownload>) {
        for MovedDownload { old, new } in moved {
            let old_folder = self.download_folder(&old);
            if let Some(new) = new && old_folder.exists() {
                let new_folder = self.download_folder(&new);
                self.delete_folder(&new_folder);
                self.end_attempt(&old_folder);
                // If this fails, the chapter is downloaded again.
                let _ = fs::rename(old_folder, new_folder);
            } else {
                self.delete_folder(&old_folder);
            }
        }
    }
    /// Downloads that are queued, running or failed.
    fn pending_downloads(&self, series: Option<(&str, &str)>) -> Result<Vec<(Job, DownloadRecord)>> {
        self.store.jobs(series)?.into_iter().filter(|j| j.kind == JobKind::Download).map(|j| Ok((j.clone(), j.parse_data()?))).collect()
    }
    fn download_state(&self, job: &Job, download: &DownloadRecord, lanes: &LaneStates) -> Result<DownloadState> {
        Ok(if let Some(e) = &job.failure {
            let mut reason = describe_error(e.clone());
            let page_count = downloaded_page_count(&self.download_folder(download));
            if page_count > 0 && page_count < download.page_count {
                // The chapter can still be read without them.
                reason.summary = format!("{} · {}", t::downloads::pages_missing((download.page_count - page_count).into()), reason.summary);
            }
            DownloadState::Failed { reason }
        } else if self.job_state.is_running(job.id) {
            DownloadState::Downloading { downloaded_page_count: downloaded_page_count(&self.download_folder(download)), page_count: download.page_count }
        } else {
            DownloadState::Queued { reason: lanes.blocking_error(self, job)?.map(describe_error) }
        })
    }
    /// Sorted by number, newest first.
    pub(crate) fn downloaded_chapters(&self, tracker: &str, series: &str) -> Result<Vec<Chapter>> {
        let mut chapters: Vec<_> = self.store.downloads(Some((tracker, series)))?.into_iter().map(|download| download.chapter).collect();
        chapters.sort_by(|a, b| parse_number(b.number.as_deref()).unwrap_or(-1.0).total_cmp(&parse_number(a.number.as_deref()).unwrap_or(-1.0)));
        Ok(chapters)
    }
    /// A series page made from the downloads, for when the device is offline and the page isn't cached.
    pub(crate) fn offline_series_page(&self, tracker: &str, series: &str) -> Result<Option<SeriesPage>> {
        let Some(download) = self.store.downloads(Some((tracker, series)))?.into_iter().next() else { return Ok(None) };
        let item = download.item;
        let header = Component::Header(HeaderSet {
            title: item.title.clone(),
            subtitle: item.subtitle,
            cover: item.cover.clone(),
            badges: item.badges,
            details: vec![t::downloads::YOURE_OFFLINE_THESE_ARE_YOUR_DOWNLOADS.get().into()],
            ..Default::default()
        });
        let list = Component::Chapters(ChapterSet { series: item.id.clone(), languages: vec![] });
        let sections = [("header", header), ("downloads", list)].map(|(id, c)| Section { component: Some(c), ..empty_section(id) }).into();
        Ok(Some(SeriesPage {
            info: SeriesInfo {
                id: item.id,
                title: item.title,
                alt_titles: item.other_titles,
                authors: vec![],
                cover: item.cover,
                url: None,
                latest_chapter: item.chapter,
                reading: direction_from_genres(&item.genres),
                mature: false,
                genres: item.genres,
                country: item.country,
                titles: item.titles,
                status: item.status,
            },
            page: Page { title: None, tabs: vec![], sections, follow: None },
        }))
    }

    pub(crate) fn download_folder(&self, download: &DownloadRecord) -> PathBuf {
        let key = Sha256::digest([download.tracker.as_str(), &download.item.id, &download.chapter.id].join("\n"));
        self.downloads_dir.join(key[..16].iter().map(|b| format!("{b:02x}")).collect::<String>())
    }

    /// Deletes the pages of a chapter.
    fn delete_folder(&self, folder: &Path) {
        self.end_attempt(folder);
        let _ = fs::remove_dir_all(folder);
    }
    /// The next attempt requests new page urls, and tries the failed pages again.
    fn end_attempt(&self, folder: &Path) {
        lock(&self.job_state.page_urls).remove(folder);
        lock(&self.job_state.failed_pages).remove(folder);
    }

    /// Runs a download job: downloads the next pages. Sets `used_source` to the source that was used.
    pub(crate) async fn fetch_next_pages(&self, job: &mut Job, max_concurrent: usize, used_source: &mut Option<SourceLink>) -> Result<()> {
        let mut download: DownloadRecord = job.parse_data()?;
        let folder = self.download_folder(&download);
        let known_page_count = downloaded_page_count(&folder);
        let result = self.fetch_pages(job, &mut download, &folder, max_concurrent, used_source).await;
        let page_count = downloaded_page_count(&folder);
        let is_done = matches!(result, Ok(true)) && page_count == download.page_count;
        if result.is_err() || is_done {
            self.end_attempt(&folder);
        }
        if is_done {
            download.total_bytes = fs::read_dir(&folder)?.flatten().filter_map(|f| Some(f.metadata().ok()?.len())).sum();
            self.platform.log_note(LogArea::Downloads, format!("Downloaded {}, {} pages, {} KB", download.log_name(), download.page_count, download.total_bytes / 1000));
        }
        // An attempt in which only pages failed counts, or it would be repeated forever.
        if matches!(result, Ok(false)) || result.is_ok() && page_count > known_page_count {
            job.attempts = 0;
        }
        job.data = serde_json::to_string(&download).map_err(CoreError::internal)?;
        let is_saved = if is_done { self.store.finish_download(job.id, &download)? } else { self.store.save_job(job)? };
        // The user may have removed the download meanwhile. The pages are only deleted if they haven't added it again since.
        let series = Some((download.tracker.as_str(), download.item.id.as_str()));
        if !is_saved && !self.store.jobs(series)?.iter().any(|j| j.kind == JobKind::Download && j.key == download.chapter.id) && !self.store.downloads(series)?.iter().any(|d| d.chapter.id == download.chapter.id) {
            self.delete_folder(&folder);
        }
        result.map(|_| ())
    }
    /// Downloads the next pages. Returns `false` if the job was removed or now waits for another source.
    async fn fetch_pages(
        &self,
        job: &mut Job,
        download: &mut DownloadRecord,
        folder: &Path,
        max_concurrent: usize,
        used_source: &mut Option<SourceLink>,
    ) -> Result<bool> {
        *used_source = download.source.as_ref().map(|(link, _)| link.clone());
        let cached = lock(&self.job_state.page_urls).get(folder).cloned().filter(|a| download.source.is_some() && download.page_count == a.len() as u32);
        let urls = match cached {
            Some(urls) => urls,
            None => {
                let Some((link, source, urls)) = self.find_chapter_source(job, download, used_source).await? else { return Ok(false) };
                // If the user has removed the download meanwhile, the folder may belong to a newer one.
                if !self.store.has_job(job.id)? {
                    return Ok(false);
                }
                // Pages of another version of the chapter can't be combined with these.
                if download.page_count != urls.len() as u32 || download.source.as_ref().is_none_or(|(l, c)| *l != link || c.id != source.id) {
                    let _ = fs::remove_dir_all(folder);
                }
                (download.source, download.page_count) = (Some((link, source)), urls.len() as u32);
                self.platform.log_note(LogArea::Downloads, format!("Downloads {} from {}, {} pages", download.log_name(), download.source.as_ref().map_or("", |(l, _)| &l.source_name), urls.len()));
                lock(&self.job_state.page_urls).insert(folder.to_owned(), urls.clone());
                urls
            }
        };
        fs::create_dir_all(folder)?;
        let mut failed = lock(&self.job_state.failed_pages).get(folder).cloned().unwrap_or_default();
        let missing = |failed: &BTreeMap<usize, CoreError>| (0..urls.len()).filter(|i| !failed.contains_key(i) && !page_path(folder, *i).exists()).collect::<Vec<_>>();
        let batch: Vec<_> = missing(&failed).into_iter().take(max_concurrent).collect();
        let results = futures_util::future::join_all(batch.iter().map(|i| self.download_page(&urls[*i], page_path(folder, *i)))).await;
        let has_pages = downloaded_page_count(folder) > 0;
        for (index, result) in batch.into_iter().zip(results) {
            self.platform.log_detail(LogOption::Downloads, LogArea::Downloads, || format!("Page {} of {}: {}", index + 1, download.log_name(), result.as_ref().map_or_else(CoreError::log_text, |()| "saved".into())));
            match result {
                Ok(()) => {}
                // One page that is broken at the source shouldn't keep the others from being downloaded.
                Err(e) if has_pages && failed.len() < MAX_FAILED_PAGES && describe_error(e.clone()).is_item_specific => drop(failed.insert(index, e)),
                Err(e) => return Err(e),
            }
        }
        if missing(&failed).is_empty() && let Some((_, e)) = failed.pop_first() {
            return Err(e);
        }
        if !failed.is_empty() {
            lock(&self.job_state.failed_pages).insert(folder.to_owned(), failed);
        }
        Ok(true)
    }

    /// The first source with the chapter, in the user's order. `None` if only a source in backoff may have it, whose lane the job then waits in.
    async fn find_chapter_source(
        &self,
        job: &mut Job,
        download: &DownloadRecord,
        used_source: &mut Option<SourceLink>,
    ) -> Result<Option<(SourceLink, SourceChapter, Vec<String>)>> {
        *used_source = None;
        let (links, unavailable) = self.available_links(&download.tracker, &download.item.id)?;
        let missing = if links.is_empty() { t::downloads::NO_SOURCE_IS_LINKED } else { t::downloads::THE_SOURCES_DONT_HAVE_THIS_CHAPTER };
        let mut first_error = None;
        for link in links {
            let found = async {
                let found = self.match_source_chapter(download.tracker.clone(), download.item.id.clone(), link.clone(), download.chapter.clone(), None).await?;
                let ChapterMatch::Found { index } = found.result else { return Ok(None) };
                let source = found.chapters[index as usize].clone();
                let pages = self.fetch_chapter_pages(link.clone(), source.clone()).await?;
                Ok(Some((source, pages)))
            };
            match found.await {
                Ok(Some((source, pages))) => {
                    // Puts the preferred source into backoff, so that it isn't tried again for the next chapter.
                    if let Some((link, e)) = first_error {
                        self.record_failure(&source_lane(&link), &e)?;
                    }
                    *used_source = Some(link.clone());
                    return Ok(Some((link, source, pages)));
                }
                Ok::<_, CoreError>(None) => {}
                Err(e) if e.is_offline() => return Err(e),
                // The error of the first source is returned. For the others, it is only recorded.
                Err(e) if first_error.is_none() => first_error = Some((link, e)),
                Err(e) => self.record_failure(&source_lane(&link), &e)?,
            }
        }
        if let Some((link, e)) = first_error {
            *used_source = Some(link);
            return Err(e);
        }
        let Some(unavailable) = unavailable else { return Err(CoreError::plugin(missing.get())) };
        job.lane = Some(source_lane(&unavailable));
        Ok(None)
    }

    async fn download_page(&self, url: &str, path: PathBuf) -> Result<()> {
        let data = if url.starts_with(SCHEME) {
            self.fetch_extension_image(url.to_owned(), false).await?
        } else {
            let request = HttpRequest { timeout_seconds: 90, ..HttpRequest::get(url) };
            self.platform.http(request).await?.check(url)?.body
        };
        // Some sites send an error page instead of the image.
        if data.is_empty() || matches!(data.trim_ascii_start().first(), None | Some(b'<' | b'{')) {
            return Err(CoreError::plugin(t::downloads::THE_SOURCE_SENT_SOMETHING_THAT_ISNT.get()));
        }
        let temporary = path.with_extension("part");
        fs::write(&temporary, data)?;
        Ok(fs::rename(temporary, path)?)
    }
}

fn page_path(folder: &Path, index: usize) -> PathBuf {
    folder.join(format!("{index:04}"))
}
fn page_paths(folder: &Path, pages: u32) -> Vec<String> {
    (0..pages).map(|i| page_path(folder, i as usize).to_string_lossy().into_owned()).collect()
}
/// The number of completely downloaded pages.
fn downloaded_page_count(folder: &Path) -> u32 {
    fs::read_dir(folder).map_or(0, |files| files.flatten().filter(|f| Path::new(&f.file_name()).extension().is_none()).count() as u32)
}
