//! Chapters that are downloaded for reading offline. The downloads run as jobs, see `jobs`.

mod automatic;
mod fetching;
pub(crate) mod overview;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::all_sources::{BUILT_IN, empty_section, listed_id};
use crate::error::{CoreError, Result};
use crate::jobs::{LaneStates, DeviceConditions, lock};
use crate::library::text_search::parse_number;
use crate::log::{LogArea, mark_title};
use crate::model::{ChapterSet, Component, HeaderSet, Page, Section, SeriesInfo, SeriesItem, SeriesPage};
use crate::reader::spreads::direction_from_genres;
use crate::series::chapters::Chapter;
use crate::sources::{SourceLink, SourceBackend};
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, match_chapter};
use crate::store::{Job, JobKind, MovedDownload, NewJob};
use crate::settings::form::stored_name;
use crate::t;
use crate::{ErrorDetails, AutoDownload, Vendetta, describe_error};

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DownloadState {
    /// Has an error if one blocks the download.
    Queued { reason: Option<ErrorDetails> },
    /// Being downloaded.
    Downloading { downloaded_page_count: u32, page_count: u32 },
    Completed,
    Failed { reason: ErrorDetails },
}

/// Downloads that can be removed together.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RemovableDownloads {
    pub chapter_count: u32,
    pub size: u64,
}
impl RemovableDownloads {
    fn new(downloads: &[DownloadRecord]) -> Option<Self> {
        (!downloads.is_empty()).then(|| Self { chapter_count: downloads.len() as u32, size: downloads.iter().map(|download| download.total_bytes).sum() })
    }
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

    /// The choices for downloading several chapters of a series, without those downloaded or queued. `chapters` are the tracker's, newest
    /// first.
    pub fn download_batches(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Result<Vec<DownloadBatch>> {
        let options = self.chapter_list_options(tracker.clone(), series.clone())?;
        let locked: HashSet<_> = chapters.iter().filter(|c| c.is_locked).map(|c| c.id.clone()).collect();
        let view = self.chapter_list(tracker.clone(), series.clone(), chapters, options)?;
        let states = self.download_states(tracker, series)?;
        let missing = |ids: &[String]| ids.iter().rev().filter(|id| !states.contains_key(*id) && !locked.contains(*id)).cloned().collect::<Vec<_>>();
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
    /// Downloads the next or all unread chapters of several series.
    pub fn download_series(&self, tracker: String, series: Vec<String>, chapters: AutoDownload) -> Result<()> {
        let jobs = series.into_iter().map(|series| {
            let (tracker, series) = self.resolve_series(tracker.clone(), series);
            NewJob::new(&tracker, &series, &stored_name(&chapters), &chapters)
        }).collect::<Result<Vec<_>>>()?;
        self.store.add_jobs(JobKind::AutoDownload, &jobs).map(|_| ())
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
    /// The downloads that `remove_finished_downloads` would remove. `None` if there are none.
    pub fn finished_downloads(&self) -> Result<Option<RemovableDownloads>> {
        Ok(RemovableDownloads::new(&self.all_finished_downloads()?))
    }
    pub fn remove_finished_downloads(&self) -> Result<()> {
        self.delete_downloads(self.all_finished_downloads()?)
    }
    /// The downloads that `remove_downloads_not_in_library` would remove. `None` if there are none.
    pub fn downloads_not_in_library(&self) -> Result<Option<RemovableDownloads>> {
        Ok(RemovableDownloads::new(&self.all_downloads_not_in_library()?))
    }
    pub fn remove_downloads_not_in_library(&self) -> Result<()> {
        self.delete_downloads(self.all_downloads_not_in_library()?)
    }
    /// Queues failed downloads again and clears the backoffs of all sources.
    pub fn retry_downloads(&self) -> Result<()> {
        self.platform.log_note(LogArea::Downloads, "Failed downloads are tried again");
        self.store.retry_jobs(None)?;
        self.retry_sources()
    }
}

impl Vendetta {
    /// The downloads of series that no library has, also not under another tracker. Nothing if there is no library to compare them with, as
    /// after signing out.
    fn all_downloads_not_in_library(&self) -> Result<Vec<DownloadRecord>> {
        let mut downloads = self.store.downloads(None)?;
        let mut trackers: HashSet<_> = self.library_tracker_ids()?.into_iter().collect();
        trackers.extend(downloads.iter().map(|download| download.tracker.clone()));
        let (mut library, mut listed_trackers) = (HashSet::new(), HashSet::new());
        for tracker in trackers {
            let entries = &self.store.cached_library(&tracker)?.entries;
            library.extend(entries.iter().map(|entry| (tracker.clone(), entry.item.id.clone())));
            if !entries.is_empty() {
                listed_trackers.insert(tracker);
            }
        }
        // Whoever only uses trackers has nothing in the built-in library.
        if !library.is_empty() {
            listed_trackers.insert(BUILT_IN.to_owned());
        }
        let series_numbers = self.store.series_numbers()?;
        let numbers: HashSet<_> = library.iter().filter_map(|key| series_numbers.get(key)).collect();
        downloads.retain(|download| {
            let key = (download.tracker.clone(), download.item.id.clone());
            listed_trackers.contains(&download.tracker) && !library.contains(&key) && !series_numbers.get(&key).is_some_and(|number| numbers.contains(number))
        });
        Ok(downloads)
    }
    fn delete_downloads(&self, downloads: Vec<DownloadRecord>) -> Result<()> {
        for download in downloads {
            self.store.remove_download(&download)?;
            let _ = fs::remove_dir_all(self.download_folder(&download));
        }
        Ok(())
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
        let mut waiting = vec![];
        for MovedDownload { old, new } in moved {
            let old_folder = self.download_folder(&old);
            if let Some(new) = new && old_folder.exists() {
                // The new folder can be the old one of another chapter that has yet to move.
                let temporary_folder = old_folder.with_extension("moving");
                self.end_attempt(&old_folder);
                // If this fails, the chapter is downloaded again.
                if fs::rename(old_folder, &temporary_folder).is_ok() { waiting.push((temporary_folder, self.download_folder(&new))) }
            } else {
                self.delete_folder(&old_folder);
            }
        }
        for (temporary_folder, new_folder) in waiting {
            self.delete_folder(&new_folder);
            let _ = fs::rename(temporary_folder, new_folder);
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

    /// The folders of all downloads, also of those that aren't complete.
    pub(crate) fn all_download_folders(&self) -> Result<Vec<PathBuf>> {
        let mut downloads = self.store.downloads(None)?;
        for job in self.store.jobs(None)?.into_iter().filter(|j| j.kind == JobKind::Download) {
            downloads.push(job.parse_data()?);
        }
        Ok(downloads.iter().map(|download| self.download_folder(download)).collect())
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
