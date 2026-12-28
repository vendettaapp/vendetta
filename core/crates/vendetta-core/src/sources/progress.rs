//! Syncs reading progress with the user's servers: loads what was read on other devices, and reports what is read here.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use futures_timer::Delay;
use futures_util::future::{Either, select};
use serde::{Deserialize, Serialize};

use crate::jobs::{lock, source_lane};
use crate::library::history::ChapterProgress;
use crate::log::LogArea;
use crate::model::SeriesItem;
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, match_chapter};
use crate::sources::{SourceLink, SourceBackend};
use crate::store::{Job, JobKind, NewJob, now};
use crate::{Chapter, Result, Vendetta};

/// Short, because the user is waiting for the chapter to open.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a server that didn't respond isn't asked again.
const RETRY_AFTER_SECONDS: i64 = 300;
/// If a report waited for longer than this, newer progress on the server wins. Below that, the clocks may just differ.
const MAX_CLOCK_DIFFERENCE_SECONDS: i64 = 600;

/// The progress of a chapter as the server has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteProgress {
    /// From 0.
    pub page: u32,
    /// 0 if unknown.
    #[serde(rename = "pages")]
    pub page_count: u32,
    #[serde(rename = "finished")]
    pub is_finished: bool,
    /// Seconds since 1970, or 0 if unknown.
    #[serde(rename = "at")]
    pub read_at: i64,
}

/// Progress that has yet to be sent to a server. This is stored in a job.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ProgressReport {
    pub link: SourceLink,
    source: SourceChapter,
    #[serde(rename = "place")]
    progress: RemoteProgress,
}

fn has_remote_progress(link: &SourceLink) -> bool {
    matches!(link.backend, SourceBackend::MediaServer | SourceBackend::Server)
}

#[uniffi::export]
impl Vendetta {
    /// Loads the progress of other devices from the server that a series is read from. Returns whether anything has changed.
    pub async fn fetch_remote_progress(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Result<bool> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let Some(link) = self.source_links(tracker.clone(), series.clone())?.into_iter().next().filter(has_remote_progress) else { return Ok(false) };
        let mut progress = self.fetch_progress(&link).await;
        if progress.is_empty() {
            return Ok(false);
        }
        let source_chapters = self.fetch_source_chapters(link.clone(), false).await?;
        let (choices, rules) = (self.store.chapter_matches(&tracker, &series, &link)?, self.store.group_rules(&tracker, Some(&series))?);
        let chapter_offset = self.chapter_offset(&tracker, &series)?;
        let finished: HashSet<_> = self.series_history(tracker.clone(), series.clone())?.into_iter().filter(|r| r.is_finished).map(|r| r.chapter).collect();
        let by_chapter = chapters.into_iter().filter(|c| !finished.contains(&c.id)).filter_map(|c| {
            let ChapterMatch::Found { index } = match_chapter(&c, &source_chapters, &choices, &rules, None, chapter_offset) else { return None };
            Some((progress.remove(&source_chapters[index as usize].id)?, c))
        }).collect();
        Ok(!self.save_remote_progress(&tracker, &series, &link, by_chapter)?.is_empty())
    }
    /// Must be called when a chapter is opened, so that its progress is reported. Returns the progress of another device if that is newer.
    /// Does nothing in private mode.
    pub async fn start_chapter(
        &self,
        tracker: String,
        series: String,
        chapter: Chapter,
        link: SourceLink,
        source: SourceChapter,
        is_private: bool,
    ) -> Option<ChapterProgress> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let key = (tracker.clone(), series.clone(), chapter.id.clone());
        if is_private || !has_remote_progress(&link) {
            lock(&self.job_state.opened_chapters).remove(&key);
            return None;
        }
        lock(&self.job_state.opened_chapters).insert(key, (link.clone(), source.clone()));
        let progress = self.fetch_progress(&link).await.remove(&source.id)?;
        let updated = self.save_remote_progress(&tracker, &series, &link, vec![(progress, chapter)]);
        updated.inspect_err(|e| self.platform.log_problem(LogArea::Reader, format!("The progress of another device couldn't be saved: {}", e.log_text()))).ok()?.pop()
    }
}

impl Vendetta {
    /// The progress at the server by chapter id. Empty if the server doesn't respond quickly.
    async fn fetch_progress(&self, link: &SourceLink) -> HashMap<String, RemoteProgress> {
        let lane = source_lane(link);
        if lock(&self.job_state.unresponsive_servers).get(&lane).is_some_and(|until| *until > now()) {
            return HashMap::new();
        }
        let Ok(provider) = self.provider(link.backend) else { return HashMap::new() };
        let reason = match select(provider.fetch_progress(link), Delay::new(RESPONSE_TIMEOUT)).await {
            Either::Left((Ok(progress), _)) => return progress,
            Either::Left((Err(e), _)) => e.to_string(),
            Either::Right(_) => "no answer".to_owned(),
        };
        self.platform.log_warning(LogArea::Sources, format!("{} doesn't return the reading progress: {reason}", link.source));
        lock(&self.job_state.unresponsive_servers).insert(lane, now() + RETRY_AFTER_SECONDS);
        HashMap::new()
    }
    /// Saves the progress from the server that is newer than what is stored here, and returns it.
    fn save_remote_progress(&self, tracker: &str, series: &str, link: &SourceLink, by_chapter: Vec<(RemoteProgress, Chapter)>) -> Result<Vec<ChapterProgress>> {
        let jobs = self.store.jobs(Some((tracker, series)))?;
        let unreported: HashSet<_> = jobs.into_iter().filter(|j| j.kind == JobKind::ReportProgress).map(|j| j.key).collect();
        let stored: HashMap<_, _> = self.store.chapter_marks_with_unread(tracker, series)?.into_iter().map(|(r, _)| (r.chapter.clone(), r)).collect();
        let updated: Vec<_> = by_chapter.into_iter().filter_map(|(progress, chapter)| {
            let previous = stored.get(&chapter.id);
            let is_new = previous.is_none_or(|b| progress.read_at > b.read_at && if progress.is_finished { !b.is_finished } else { b.page != progress.page });
            if !is_new || unreported.contains(&chapter.id) {
                return None;
            }
            Some(ChapterProgress {
                chapter: chapter.id, name: chapter.name,
                page: progress.page, page_offset: 0.0,
                // Without a date, the chapter is stored like one that was only marked as read, which isn't listed in the history.
                page_count: if progress.read_at > 0 { progress.page_count } else { 0 },
                is_finished: progress.is_finished || previous.is_some_and(|b| b.is_finished),
                read_at: progress.read_at,
            })
        }).collect();
        if !updated.is_empty() {
            self.store.import_readings(tracker, &self.series_item(tracker, series, link)?, &updated)?;
        }
        Ok(updated)
    }
    fn series_item(&self, tracker: &str, series: &str, link: &SourceLink) -> Result<SeriesItem> {
        if let Some(entry) = self.store.entry(tracker, series)? {
            return Ok(entry.item);
        }
        let cached = self.cached_series(tracker.to_owned(), series.to_owned()).map(|c| c.value.info.item(None));
        let item = cached.unwrap_or_else(|| SeriesItem { id: series.to_owned(), title: link.title.clone(), cover: link.cover.clone(), ..Default::default() });
        self.with_original_details(tracker, item)
    }

    /// Adds a job that reports the progress to the server that the chapter was opened from.
    pub(crate) fn queue_progress_report(&self, tracker: &str, series: &str, progress: &ChapterProgress) -> Result<()> {
        let key = (tracker.to_owned(), series.to_owned(), progress.chapter.clone());
        let Some((link, source)) = lock(&self.job_state.opened_chapters).get(&key).cloned() else { return Ok(()) };
        let &ChapterProgress { page, page_count, is_finished, read_at, .. } = progress;
        let report = ProgressReport { link, source, progress: RemoteProgress { page, page_count, is_finished, read_at } };
        self.store.replace_job(JobKind::ReportProgress, &NewJob::new(tracker, series, &progress.chapter, &report)?)
    }
    pub(crate) async fn send_progress_report(&self, job: &Job, used_source: &mut Option<SourceLink>) -> Result<()> {
        let report: ProgressReport = job.parse_data()?;
        *used_source = Some(report.link.clone());
        let provider = self.provider(report.link.backend)?;
        let at_server = provider.fetch_progress(&report.link).await?.remove(&report.source.id);
        // Never reduces the progress at the server, such as when a chapter is read again or another device has read further.
        let is_newer = |p: &RemoteProgress| now() - report.progress.read_at > MAX_CLOCK_DIFFERENCE_SECONDS && p.read_at > report.progress.read_at;
        let is_further = at_server.is_some_and(|p| p.is_finished || !report.progress.is_finished && (p.page > report.progress.page || is_newer(&p)));
        if !is_further {
            provider.save_progress(&report.link, &report.source, &report.progress).await?;
        }
        // If the user has read on meanwhile, there is a new job with another id.
        self.store.remove_jobs([job.id])
    }
}
