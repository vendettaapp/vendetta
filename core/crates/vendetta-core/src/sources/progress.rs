//! Syncs reading progress with the user's servers: loads what was read on other devices, and reports what is read here.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use futures_timer::Delay;
use futures_util::future::{BoxFuture, Either, select};
use serde::{Deserialize, Serialize};

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, SourceFault};
use crate::jobs::{FailurePolicy, failure_policy, lock, source_lane};
use crate::library::history::ChapterProgress;
use crate::library::{Tracking, TrackingStatus};
use crate::log::LogArea;
use crate::model::SeriesItem;
use crate::series::chapter_numbers::is_date_number;
use crate::sources::chapter_matching::{ChapterMatch, SourceChapter, match_chapter};
use crate::sources::{SourceBackend, SourceLink};
use crate::store::{ChapterListKey, Job, JobKind, NewJob, now};
use crate::{Chapter, Result, Vendetta};

/// Short, because the user is waiting for the chapter to open.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a server that didn't respond isn't asked again.
const RETRY_AFTER_SECONDS: i64 = 300;
/// If a report waited for longer than this, newer progress on the server wins. Below that, the clocks may just differ.
const MAX_CLOCK_DIFFERENCE_SECONDS: i64 = 600;

/// How many chapters are marked with one request, so that the server answers in time.
const MARKS_PER_REQUEST: usize = 200;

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
    /// Whether the user has marked the chapter, or undone that. Only this also reduces the progress on the server.
    #[serde(default)]
    is_mark: bool,
}
impl ProgressReport {
    /// Whether the server already has this progress, or some that is worth more.
    fn is_obsolete(&self, at_server: Option<&RemoteProgress>) -> bool {
        let is_newer = |p: &RemoteProgress| now() - self.progress.read_at > MAX_CLOCK_DIFFERENCE_SECONDS && p.read_at > self.progress.read_at;
        match at_server {
            Some(p) if self.is_mark => is_newer(p) || p.is_finished && self.progress.is_finished,
            // Such as when a chapter is read again or another device has read further.
            Some(p) => p.is_finished || !self.progress.is_finished && (p.page > self.progress.page || is_newer(p)),
            None => self.progress.is_unread(),
        }
    }
}
impl RemoteProgress {
    /// The progress of a chapter that the user marked. The number of pages isn't known.
    pub(crate) fn of_mark(is_finished: bool, page: u32) -> Self {
        Self { page, page_count: 0, is_finished, read_at: now() }
    }
    fn is_unread(&self) -> bool {
        self.page == 0 && !self.is_finished && self.page_count == 0
    }
}

fn has_remote_progress(link: &SourceLink) -> bool {
    matches!(link.backend, SourceBackend::MediaServer | SourceBackend::Server)
}

#[uniffi::export]
impl Vendetta {
    /// Loads the progress of other devices from the server that a series is read from. Returns whether anything has changed, also if
    /// that was because the chapters just got other numbers.
    pub async fn fetch_remote_progress(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Result<bool> {
        let (tracker, series) = self.resolve_series(tracker, series);
        let links = self.source_links(tracker.clone(), series.clone())?;
        let is_renumbered = links.iter().any(|l| lock(&self.job_state.renumbered_lists).remove(&ChapterListKey::from(l)));
        Ok(self.save_progress_of_server(tracker, series, chapters).await? || is_renumbered)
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
        let progress = self.ask_for_progress(&link, self.provider(link.backend).ok()?.fetch_chapter_progress(&link, &source)).await??;
        let updated = self.save_remote_progress(&tracker, &series, &link, vec![(progress, chapter)]);
        updated.inspect_err(|e| self.platform.log_problem(LogArea::Reader, format!("The progress of another device couldn't be saved: {}", e.log_text()))).ok()?.pop()
    }
}

impl Vendetta {
    async fn save_progress_of_server(&self, tracker: String, series: String, chapters: Vec<Chapter>) -> Result<bool> {
        let Some(link) = self.source_links(tracker.clone(), series.clone())?.into_iter().next().filter(has_remote_progress) else { return Ok(false) };
        // Nobody waits for this, so a server whose disk has to start up first gets the time for it.
        let mut progress = match self.provider(link.backend)?.fetch_progress(&link).await {
            Ok(progress) => progress,
            Err(e) => {
                self.log_missing_progress(&link, &e.log_text());
                return Ok(false);
            }
        };
        lock(&self.job_state.unresponsive_servers).remove(&source_lane(&link));
        self.end_wait_for_server(&link)?;
        if progress.is_empty() {
            return Ok(false);
        }
        let source_chapters = self.fetch_source_chapters(link.clone(), false).await?;
        let (choices, rules) = (self.store.chapter_matches(&tracker, &series, &link)?, self.store.group_rules(&tracker, Some(&series))?);
        let chapter_offset = self.chapter_offset(&tracker, &series)?;
        let finished: HashSet<_> = self.series_history(tracker.clone(), series.clone())?.into_iter().filter(|r| r.is_finished).map(|r| r.chapter).collect();
        let by_chapter = chapters.iter().filter(|c| !finished.contains(&c.id)).filter_map(|c| {
            let ChapterMatch::Found { index } = match_chapter(c, &source_chapters, &choices, &rules, None, chapter_offset) else { return None };
            Some((progress.remove(&source_chapters[index as usize].id)?, c.clone()))
        }).collect();
        let updated = self.save_remote_progress(&tracker, &series, &link, by_chapter)?;
        if updated.iter().any(|r| r.is_finished) {
            self.count_read_chapters(&tracker, &series, &chapters)?;
        }
        Ok(!updated.is_empty())
    }
    /// The server answers again, such as when the user is back home, so progress that waits for it doesn't have to wait for hours.
    fn end_wait_for_server(&self, link: &SourceLink) -> Result<()> {
        let lane = source_lane(link);
        let is_server_down = |e: &CoreError| matches!(e, CoreError::Network { .. } | CoreError::Source { fault: SourceFault::ServerUnreachable, .. });
        if self.store.source_backoffs()?.get(&lane).is_some_and(|b| is_server_down(&b.error)) {
            self.store.clear_backoff(Some(&lane))?;
        }
        Ok(())
    }
    fn log_missing_progress(&self, link: &SourceLink, reason: &str) {
        self.platform.log_warning(LogArea::Sources, format!("{} doesn't return the reading progress: {reason}", link.source));
    }
    /// `None` if the server doesn't respond quickly.
    async fn ask_for_progress<T>(&self, link: &SourceLink, request: BoxFuture<'_, Result<T>>) -> Option<T> {
        let lane = source_lane(link);
        if lock(&self.job_state.unresponsive_servers).get(&lane).is_some_and(|until| *until > now()) {
            return None;
        }
        let reason = match select(request, Delay::new(RESPONSE_TIMEOUT)).await {
            Either::Left((Ok(progress), _)) => return Some(progress),
            Either::Left((Err(e), _)) if e.is_offline() => return None,
            Either::Left((Err(e), _)) => e.log_text(),
            Either::Right(_) => "no answer".to_owned(),
        };
        self.log_missing_progress(link, &reason);
        lock(&self.job_state.unresponsive_servers).insert(lane, now() + RETRY_AFTER_SECONDS);
        None
    }
    /// Saves the progress from the server that is newer than what is stored here, and returns it.
    fn save_remote_progress(&self, tracker: &str, series: &str, link: &SourceLink, by_chapter: Vec<(RemoteProgress, Chapter)>) -> Result<Vec<ChapterProgress>> {
        let jobs = self.store.jobs(Some((tracker, series)))?;
        let unreported: HashSet<_> = jobs.into_iter().filter(|j| j.kind == JobKind::ReportProgress).map(|j| j.key).collect();
        let stored: HashMap<_, _> = self.store.chapter_marks_with_unread(tracker, series)?.into_iter().map(|(r, _)| (r.chapter.clone(), r)).collect();
        let updated: Vec<_> = by_chapter.into_iter().filter_map(|(progress, chapter)| {
            let previous = stored.get(&chapter.id);
            let is_new = previous.is_none_or(|b| progress.read_at > b.read_at && if progress.is_finished { !b.is_finished } else { b.page != progress.page && self.image_position(tracker, series, &b.chapter, b.page, b.page_count).0 != progress.page });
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
    /// Moves a series in the library on this device to the last chapter before which all are read, such as on the server. Otherwise its library
    /// would call them new. Other trackers only learn what is read here.
    pub(crate) fn count_read_chapters(&self, tracker: &str, series: &str, chapters: &[Chapter]) -> Result<()> {
        let Some(entry) = self.store.entry(tracker, series)?.filter(|e| tracker == BUILT_IN && e.tracking.status != TrackingStatus::Rereading) else { return Ok(()) };
        let (history, unread) = self.store.chapter_marks(tracker, series)?;
        let finished: HashSet<_> = history.into_iter().filter(|r| r.is_finished && !unread.contains(&r.chapter)).map(|r| r.chapter).collect();
        // Those that only the number of the library includes have no mark.
        let is_read = |c: &&Chapter| finished.contains(&c.id) || !unread.contains(&c.id) && c.is_read_with(Some(&entry.tracking));
        let numbered = chapters.iter().rev().filter(|c| c.number.is_some() && !is_date_number(c.number.as_deref()));
        let Some(last) = numbered.take_while(is_read).last().filter(|c| !c.is_read_with(Some(&entry.tracking))) else { return Ok(()) };
        let tracking = Tracking { status: entry.tracking.status, ..last.progress(Some(entry.tracking)) };
        self.save_tracking(tracker.to_owned(), entry.item, Some(tracking), false, |_| false)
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
        let &ChapterProgress { is_finished, read_at, .. } = progress;
        let (page, page_count) = self.image_position(tracker, series, &progress.chapter, progress.page, progress.page_count);
        let report = ProgressReport { link, source, progress: RemoteProgress { page, page_count, is_finished, read_at }, is_mark: self.has_unsent_unread_mark(&key)? };
        self.store.replace_job(JobKind::ReportProgress, &NewJob::new(tracker, series, &progress.chapter, &report)?)
    }
    /// Whether the server still has to learn that the user marked the chapter as unread. A report that replaces this one also has to reduce the
    /// progress there, or the chapter would stay read.
    fn has_unsent_unread_mark(&self, (tracker, series, chapter): &(String, String, String)) -> Result<bool> {
        let mut jobs = self.store.jobs(Some((tracker, series)))?.into_iter();
        let Some(job) = jobs.find(|j| j.kind == JobKind::ReportProgress && j.key == *chapter) else { return Ok(false) };
        let report: ProgressReport = job.parse_data()?;
        Ok(report.is_mark && !report.progress.is_finished)
    }
    /// Adds jobs that report chapters which the user has marked, by the ids that they have in the list of the series.
    pub(crate) fn queue_marks(&self, tracker: &str, series: &str, marks: &HashMap<String, RemoteProgress>) -> Result<()> {
        let Some(link) = self.source_links(tracker.to_owned(), series.to_owned())?.into_iter().find(has_remote_progress) else { return Ok(()) };
        let Some((_, listed)) = self.cached_chapter_lists(std::slice::from_ref(&link))?.pop() else { return Ok(()) };
        let chapters = self.chapters_of_source(tracker, series, &link, &listed)?;
        let (owner, id) = self.resolve_series(tracker.to_owned(), series.to_owned());
        let mut keys = HashSet::new();
        let jobs: Vec<_> = listed.into_iter().zip(chapters).filter_map(|(source, chapter)| {
            let chapter = chapter?.id;
            let progress = marks.get(&chapter)?.clone();
            // The server can have several files with the same number.
            let key = if keys.insert(chapter.clone()) { chapter } else { format!("{chapter} {}", source.id) };
            Some(NewJob::new(&owner, &id, &key, &ProgressReport { link: link.clone(), source, progress, is_mark: true }))
        }).collect::<Result<_>>()?;
        self.store.replace_jobs(JobKind::ReportProgress, &jobs)
    }
    /// Sends all progress of the series that waits for the same server, or only that of `job` if the server refuses a part of it.
    pub(crate) async fn send_progress_report(&self, job: &Job, used_source: &mut Option<SourceLink>) -> Result<()> {
        let report: ProgressReport = job.parse_data()?;
        let link = report.link.clone();
        *used_source = Some(link.clone());
        let is_same = |other: &ProgressReport| (other.link.backend, &other.link.source, &other.link.manga) == (link.backend, &link.source, &link.manga);
        let jobs = self.store.jobs(Some((&job.tracker, &job.series)))?.into_iter().filter(|j| j.kind == JobKind::ReportProgress && j.is_pending() && j.id != job.id);
        let mut reports = vec![(job.id, report)];
        reports.extend(jobs.filter_map(|j| Some((j.id, j.parse_data().ok()?))).filter(|(_, other)| is_same(other)));
        let mut sent = self.send_reports(&link, &reports).await;
        if reports.len() > 1 && sent.as_ref().is_err_and(|e| matches!(failure_policy(e), FailurePolicy::Fail | FailurePolicy::FailAndCount | FailurePolicy::Retry)) {
            reports.truncate(1);
            sent = self.send_reports(&link, &reports).await;
        }
        sent?;
        // If the user has read on meanwhile, there is a new job with another id.
        self.store.remove_jobs(reports.into_iter().map(|(id, _)| id))
    }
    async fn send_reports(&self, link: &SourceLink, reports: &[(i64, ProgressReport)]) -> Result<()> {
        let provider = self.provider(link.backend)?;
        let at_server = match reports {
            [(_, report)] => provider.fetch_chapter_progress(link, &report.source).await?.map(|p| (report.source.id.clone(), p)).into_iter().collect(),
            _ => provider.fetch_progress(link).await?,
        };
        let (marks, others): (Vec<_>, Vec<_>) = reports.iter().map(|(_, report)| report).filter(|r| !r.is_obsolete(at_server.get(&r.source.id)))
            .partition(|r| r.is_mark && (r.progress.is_finished || r.progress.is_unread()));
        for is_read in [true, false] {
            let chapters: Vec<_> = marks.iter().filter(|r| r.progress.is_finished == is_read).map(|r| &r.source).collect();
            for chapters in chapters.chunks(MARKS_PER_REQUEST) {
                provider.mark_chapters(link, chapters, is_read).await?;
            }
        }
        for report in others {
            provider.save_progress(link, &report.source, &report.progress).await?;
        }
        Ok(())
    }
}
