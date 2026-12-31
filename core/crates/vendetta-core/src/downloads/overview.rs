//! What the screen of downloads and the notification about them show.

use std::collections::HashMap;

use crate::error::Result;
use crate::library::text_search::NameKey;
use crate::model::SeriesItem;
use crate::series::chapters::Chapter;
use crate::store::{Job, JobKind};
use crate::t;
use crate::{AutoDownload, Vendetta};
use super::{DownloadRecord, DownloadState, downloaded_page_count};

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
    /// How many pages are here, while it is being downloaded.
    pub progress_text: Option<String>,
    /// Whether it waits, but not in the first place.
    pub can_prioritize: bool,
    /// In bytes. 0 until the download is complete.
    pub size: u64,
}

/// The downloads as their screen shows them.
#[derive(Debug, Default, Clone, PartialEq, uniffi::Record)]
pub struct DownloadOverview {
    pub failed: Vec<Download>,
    /// The rest of the queue, in its order.
    pub waiting: Vec<Download>,
    pub completed: Vec<DownloadedSeries>,
    /// The size of all complete downloads.
    pub size: u64,
    /// Whether something is in the way of what waits. Failed downloads have a button of their own, which tries these again too.
    pub can_retry_waiting: bool,
}

/// The complete downloads of one series.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DownloadedSeries {
    pub tracker: String,
    pub item: SeriesItem,
    pub chapters: Vec<String>,
    pub size: u64,
}

/// How far the downloads are, for the notification or activity of the system.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DownloadProgress {
    /// How many chapters there are since the notification appeared. Has to be passed back for the next one.
    pub total: u32,
    /// Of all of them together.
    pub percent: u32,
    pub current: Option<CurrentDownload>,
}

/// The chapter that is being downloaded.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CurrentDownload {
    /// The title of the series. `None` if others may not see it.
    pub title: Option<String>,
    /// Which chapter of how many it is, with its name unless others may not see it.
    pub text: String,
    /// Whether a page of it has arrived.
    pub has_pages: bool,
}

#[uniffi::export]
impl Vendetta {
    /// What failed, what waits, and what is here. The largest series come first if the screen is about space, otherwise they are sorted by title.
    pub fn download_overview(&self, is_about_space: bool) -> Result<DownloadOverview> {
        let mut overview = DownloadOverview::default();
        let mut series_indexes: HashMap<(String, String), usize> = HashMap::new();
        for download in self.downloads()? {
            match &download.state {
                DownloadState::Failed { .. } => overview.failed.push(download),
                DownloadState::Queued { reason } => {
                    overview.can_retry_waiting |= reason.is_some();
                    overview.waiting.push(download);
                }
                DownloadState::Downloading { .. } => overview.waiting.push(download),
                DownloadState::Completed => {
                    overview.size += download.size;
                    let Download { tracker, item, chapter, size, .. } = download;
                    let index = *series_indexes.entry((tracker.clone(), item.id.clone())).or_insert_with(|| {
                        overview.completed.push(DownloadedSeries { tracker, item, chapters: vec![], size: 0 });
                        overview.completed.len() - 1
                    });
                    let series = &mut overview.completed[index];
                    series.chapters.push(chapter);
                    series.size += size;
                }
            }
        }
        overview.can_retry_waiting &= overview.failed.is_empty();
        overview.completed.sort_by_cached_key(|s| (std::cmp::Reverse(if is_about_space { s.size } else { 0 }), NameKey::of_title(&s.item.title)));
        Ok(overview)
    }
    /// `total` is that of the last progress, and 0 at first. Chapters that were already done by then don't count. `None` if there is nothing to download.
    pub fn download_progress(&self, total: u32) -> Result<Option<DownloadProgress>> {
        // Asked again and again while chapters are being downloaded, so nothing is read about those that only wait.
        let mut open_count = 0;
        let mut current = None;
        for job in self.store.jobs(None)?.into_iter().filter(|job| job.failure.is_none()) {
            let Some(download) = self.pending_download(&job)? else { continue };
            open_count += 1;
            if current.is_none() && self.job_state.is_running(job.id) {
                current = Some(download);
            }
        }
        let total = total.max(open_count);
        if total == 0 {
            return Ok(None);
        }
        let done = total - open_count;
        let Some(current) = current else {
            return Ok(Some(DownloadProgress { total, percent: done * 100 / total, current: None }));
        };
        let downloaded_page_count = downloaded_page_count(&self.download_folder(&current));
        let DownloadRecord { tracker, item, chapter, page_count, .. } = current;
        let part = f64::from(downloaded_page_count) / f64::from(page_count.max(1));
        let item = self.with_display_details(&tracker, item)?;
        let is_named = self.can_name_in_notification(tracker, item.clone())?;
        let text = match total {
            _ if !is_named => t::counts::of(done + 1, total),
            1 => chapter.name,
            _ => t::downloads::progress(chapter.name, done + 1, total),
        };
        let current = CurrentDownload { title: is_named.then_some(item.title), text, has_pages: downloaded_page_count > 0 };
        Ok(Some(DownloadProgress { total, percent: ((f64::from(done) + part) / f64::from(total) * 100.0) as u32, current: Some(current) }))
    }
}

impl Vendetta {
    /// All complete downloads, followed by the queue in its order.
    pub(crate) fn downloads(&self) -> Result<Vec<Download>> {
        let lanes = self.lanes()?;
        let mut downloads = vec![];
        for download in self.store.downloads(None)? {
            downloads.push((DownloadState::Completed, download.page_count, download));
        }
        for job in self.store.jobs(None)? {
            let Some(download) = self.pending_download(&job)? else { continue };
            downloads.push((self.download_state(&job, &download, &lanes)?, downloaded_page_count(&self.download_folder(&download)), download));
        }
        let items = self.with_display_details_for_all(downloads.iter().map(|(_, _, download)| (download.tracker.clone(), download.item.clone())).collect())?;
        let mut has_waiting = false;
        Ok(downloads.into_iter().zip(items).map(|((state, downloaded, download), (tracker, item))| Download {
            tracker,
            item,
            chapter: download.chapter.id,
            name: download.chapter.name,
            downloaded_page_count: downloaded,
            page_count: download.page_count,
            progress_text: (matches!(state, DownloadState::Downloading { .. }) && download.page_count > 0).then(|| t::counts::of(downloaded, download.page_count)),
            can_prioritize: matches!(state, DownloadState::Queued { .. }) && std::mem::replace(&mut has_waiting, true),
            state,
            size: download.total_bytes,
        }).collect())
    }
    /// What the user sees of a job among the downloads. `None` if it isn't one of them.
    fn pending_download(&self, job: &Job) -> Result<Option<DownloadRecord>> {
        Ok(match job.kind {
            JobKind::Download => Some(job.parse_data()?),
            // Shown as one entry until the chapters are known and replace it.
            JobKind::AutoDownload if !job.key.is_empty() => {
                let Some(item) = self.store.entry(&job.tracker, &job.series)?.map(|e| e.item) else { return Ok(None) };
                let chapter = Chapter { id: job.key.clone(), name: job.parse_data::<AutoDownload>()?.label(), ..Default::default() };
                Some(DownloadRecord { tracker: job.tracker.clone(), item, chapter, source: None, page_count: 0, total_bytes: 0, is_automatic: false })
            }
            JobKind::AutoDownload | JobKind::Link | JobKind::ReportProgress => None,
        })
    }
}
