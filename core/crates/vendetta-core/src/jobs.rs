//! Runs the queue of background jobs. Jobs are stored in the database, so they continue after the app was closed. Each source has its own
//! lane: jobs in one lane run one after another, those in different lanes run in parallel, and a source that is unreachable or needs the
//! user only blocks its own lane. The apps call `run_pending_work` repeatedly, with a few calls in parallel.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use futures_timer::Delay;

use crate::all_sources::BUILT_IN;
use crate::error::{CoreError, Result, SourceFault};
use crate::log::{LogArea, LogOption, mark_title};
use crate::sources::chapter_matching::SourceChapter;
use crate::sources::progress::ProgressReport;
use crate::sources::{SourceLink, SourceBackend};
use crate::store::{ChapterListKey, Job, JobKind, MAX_BACKOFF_SECONDS, SourceBackoff, now};
use crate::t;
use crate::texts::with_language;
use crate::{Vendetta, describe_error};

/// How many pages of a chapter are downloaded in parallel.
pub(crate) const PAGES_AT_ONCE: usize = 3;
/// How long an unreachable source isn't asked, in minutes. Increases with each failure in a row.
const BACKOFF_MINUTES: [i64; 5] = [1, 5, 30, 120, 360];
/// After this many attempts, the job fails if the source works for other jobs.
const MIN_ATTEMPTS: u32 = 3;
/// After this many attempts, the job fails in any case.
const MAX_ATTEMPTS: u32 = 8;
/// Downloads stop if there is less free storage than this.
const MIN_FREE_BYTES: u64 = 300 << 20;
/// If the next job can run within this time, the app keeps running instead of being told to stop.
const SHORT_WAIT_SECONDS: i64 = 30;
/// How long to wait for a running job at most before looking for work again.
const MAX_BUSY_WAIT_SECONDS: u32 = 60;

/// The current state of the device.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DeviceConditions {
    pub is_offline: bool,
    /// Whether the connection is metered, such as mobile data.
    pub is_metered: bool,
    pub is_hot: bool,
    pub is_charging: bool,
    pub free_bytes: Option<u64>,
    /// Whether a chapter is open. Its pages have priority over downloads.
    pub is_reading: bool,
}

/// For the log.
impl std::fmt::Display for DeviceConditions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let network = if self.is_offline { "offline" } else if self.is_metered { "metered connection" } else { "connection without a limit" };
        let space = self.free_bytes.map_or("unknown".into(), |bytes| format!("{:.1} GB", bytes as f64 / 1e9));
        write!(f, "{network}, {}, {}, {space} free{}", if self.is_hot { "hot" } else { "not hot" },
            if self.is_charging { "charging" } else { "not charging" }, if self.is_reading { ", a chapter is open" } else { "" })
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WorkResult {
    /// Whether to call `run_pending_work` again immediately.
    pub has_more_work: bool,
    /// Whether a job was run, instead of only waiting.
    pub did_work: bool,
    /// Why no job runs although some are pending.
    pub waiting_reason: Option<String>,
    /// Whether downloads would continue if the user allows mobile data once.
    pub needs_mobile_data_permission: bool,
    /// Seconds until a job can run again.
    pub retry_after_seconds: Option<u32>,
    /// Whether a source was linked to a series.
    pub has_linked_source: bool,
}
impl WorkResult {
    const NEXT: Self = Self { has_more_work: true, did_work: true, waiting_reason: None, needs_mobile_data_permission: false, retry_after_seconds: None, has_linked_source: false };
    /// Nothing was done, but work may be available now. Returns so that the app can pass the current state of the device.
    const IDLE: Self = Self { did_work: false, ..Self::NEXT };
    const DONE: Self = Self { has_more_work: false, did_work: false, waiting_reason: None, needs_mobile_data_permission: false, retry_after_seconds: None, has_linked_source: false };
    fn blocked(reason: impl Into<String>) -> Self {
        Self { waiting_reason: Some(reason.into()), ..Self::DONE }
    }
}

/// What the log says about the calls of `run_pending_work` that belong together.
#[derive(Default)]
struct WorkRun {
    /// Why the app began it.
    reason: String,
    has_begun: bool,
    /// Why no job could run any more. Several calls run at the same time, and find out one after the other.
    end: Option<String>,
}

/// The state of running jobs. Only kept in memory.
#[derive(Default)]
pub struct JobState {
    /// The running job of each lane.
    running_jobs: Mutex<HashMap<String, i64>>,
    /// The job that each lane is working on. Unlike `running_jobs`, this also includes jobs between two steps, so that a download is shown as
    /// running the whole time.
    current_jobs: Mutex<HashMap<String, i64>>,
    run: Mutex<WorkRun>,
    /// The page urls of chapters that are being downloaded, by folder. Not stored, because they expire at some sources.
    pub(crate) page_urls: Mutex<HashMap<PathBuf, Vec<String>>>,
    /// The pages of these chapters that couldn't be downloaded in this attempt, by folder and index.
    pub(crate) failed_pages: Mutex<HashMap<PathBuf, BTreeMap<usize, CoreError>>>,
    /// The sources of opened chapters, by tracker, series and chapter. Only for servers that store the reading progress.
    pub(crate) opened_chapters: Mutex<HashMap<(String, String, String), (SourceLink, SourceChapter)>>,
    /// The lists whose chapters got other numbers, until the app has loaded the library again.
    pub(crate) renumbered_lists: Mutex<HashSet<ChapterListKey>>,
    /// The lanes of servers that didn't return the reading progress in time, and when to ask them again.
    pub(crate) unresponsive_servers: Mutex<HashMap<String, i64>>,
}
impl JobState {
    pub(crate) fn is_running(&self, job: i64) -> bool {
        lock(&self.current_jobs).values().any(|b| *b == job)
    }
}
/// Marks a lane as busy until this is dropped, also if the call is cancelled.
struct LaneGuard<'a>(&'a JobState, String);
/// What `run_pending_work` has to do next.
enum NextJob<'a> {
    Step(LaneGuard<'a>, Job),
    /// Other calls are already running all jobs that can run.
    Busy,
    /// The number of seconds until a job can run.
    Wait(u64),
    Nothing(WorkResult),
}
impl Drop for LaneGuard<'_> {
    fn drop(&mut self) {
        lock(&self.0.running_jobs).remove(&self.1);
    }
}

/// The backoffs and links of all lanes, loaded once for several jobs.
pub(crate) struct LaneStates {
    backoffs: HashMap<String, SourceBackoff>,
    links: HashMap<(String, String), Vec<SourceLink>>,
}
impl LaneStates {
    /// The current backoff of a lane, if it has one.
    pub(crate) fn backoff_of(&self, lane: &str) -> Option<&SourceBackoff> {
        self.backoffs.get(lane).filter(|r| r.is_active())
    }
    /// The lane that a job runs in next.
    fn lane_for(&self, core: &Vendetta, job: &Job) -> Result<String> {
        if let Some(lane) = job.lane.as_ref().filter(|l| self.backoff_of(l).is_some()) {
            return Ok(lane.clone());
        }
        if job.kind == JobKind::Link {
            return Ok(JobKind::Link.stored_name().to_owned());
        }
        if job.kind == JobKind::ReportProgress {
            return Ok(source_lane(&job.parse_data::<ProgressReport>()?.link));
        }
        let mut links = self.links.get(&(job.tracker.clone(), job.series.clone())).cloned().unwrap_or_default();
        if links.is_empty() && (core.demo || job.tracker == BUILT_IN) {
            links = core.source_links(job.tracker.clone(), job.series.clone())?;
        }
        self.sort_available_first(&mut links);
        Ok(links.first().map(source_lane).unwrap_or_default())
    }
    /// Moves sources that need the user, or that fail again and again, to the end. Keeps the user's order otherwise.
    fn sort_available_first(&self, links: &mut [SourceLink]) {
        links.sort_by_key(|l| self.backoffs.get(&source_lane(l)).is_some_and(|r| r.until.is_none() || r.attempts >= MIN_ATTEMPTS));
    }
    /// The error that blocks a job, if its lane is in backoff.
    pub(crate) fn blocking_error(&self, core: &Vendetta, job: &Job) -> Result<Option<CoreError>> {
        Ok(if self.backoffs.is_empty() { None } else { self.backoff_of(&self.lane_for(core, job)?).map(|r| r.error.clone()) })
    }
}

/// How to handle an error.
#[derive(Debug, PartialEq)]
pub(crate) enum FailurePolicy {
    /// No job can run now, such as without a connection.
    Stop,
    /// The source isn't asked for a while. Has the number of seconds if the source sent one.
    BackOff(Option<u32>),
    /// All jobs of the source wait until the user has done something, such as signing in.
    WaitForUser,
    /// The job fails. If this happens to several jobs in a row, the source needs the user.
    FailAndCount,
    /// The job is tried again a few times.
    Retry,
    /// The job fails.
    Fail,
}
pub(crate) fn failure_policy(error: &CoreError) -> FailurePolicy {
    match error {
        CoreError::Network { is_offline: true, .. } | CoreError::Cancelled | CoreError::StorageFull => FailurePolicy::Stop,
        CoreError::RateLimited { retry_after } => FailurePolicy::BackOff(Some(*retry_after)),
        CoreError::Network { .. } | CoreError::Http { status: 408 | 500.. } => FailurePolicy::BackOff(None),
        CoreError::Challenge { .. } | CoreError::LoginRequired | CoreError::MissingPermission { .. } | CoreError::Incompatible { .. } | CoreError::NoSources { .. } => FailurePolicy::WaitForUser,
        CoreError::Http { status: 401 | 403 } => FailurePolicy::FailAndCount,
        CoreError::SeriesNotFound { .. } | CoreError::NameTaken { .. } => FailurePolicy::Fail,
        CoreError::Http { .. } | CoreError::Plugin { .. } | CoreError::Internal { .. } => FailurePolicy::Retry,
        CoreError::Source { fault, .. } => match fault {
            SourceFault::Unreachable | SourceFault::Blocked | SourceFault::ServerUnreachable => FailurePolicy::BackOff(None),
            SourceFault::NotInstalled | SourceFault::ServerUntrusted | SourceFault::LocalNetworkDenied | SourceFault::ServerLoginFailed | SourceFault::NoServerConfigured => FailurePolicy::WaitForUser,
            SourceFault::LoginRequired | SourceFault::Forbidden => FailurePolicy::FailAndCount,
            SourceFault::Other => FailurePolicy::Retry,
            SourceFault::NotFound | SourceFault::Outdated | SourceFault::NoPages | SourceFault::Locked | SourceFault::TooLarge | SourceFault::FileTooLarge => FailurePolicy::Fail,
        },
    }
}

#[uniffi::export]
impl Vendetta {
    /// Clears all backoffs. For when the user has fixed a problem with a source.
    pub fn retry_sources(&self) -> Result<()> {
        self.store.clear_backoff(None)
    }
    /// Call this before the first `run_pending_work`, with the reason in English, for the log.
    pub fn begin_work(&self, reason: String) {
        *lock(&self.job_state.run) = WorkRun { reason, ..WorkRun::default() };
    }
    /// Runs one step of a pending job, or waits a bit if none can run.
    pub async fn run_pending_work(&self, device: DeviceConditions) -> Result<WorkResult> {
        let result = self.run_next_job(&device).await;
        if let Err(e) = &result {
            self.log_run_end(&format!("an error: {}", e.log_text()), &device);
        }
        result
    }
}

impl Vendetta {
    async fn run_next_job(&self, device: &DeviceConditions) -> Result<WorkResult> {
        let writes = self.store.change_count();
        let next = self.take_next_job(device)?;
        self.platform.log_detail(LogOption::Background, LogArea::App, || match &next {
            NextJob::Step(lane, job) => format!("Runs a {} job in {}, attempt {}", job.kind.stored_name(), lane.1, job.attempts + 1),
            NextJob::Busy => "All jobs that can run are running".into(),
            NextJob::Wait(seconds) => format!("A job can run in {seconds} s"),
            NextJob::Nothing(_) => format!("No job can run now: {device:?}"),
        });
        match next {
            NextJob::Step(turn, job) => return self.run_job(turn.1.clone(), job, device, if device.is_reading { 1 } else { PAGES_AT_ONCE }).await,
            NextJob::Nothing(step) => return Ok(step),
            NextJob::Wait(seconds) => Delay::new(Duration::from_secs(seconds)).await,
            // Waits until the database has changed, because another job made progress or the user added one.
            NextJob::Busy => for _ in 0..MAX_BUSY_WAIT_SECONDS {
                Delay::new(Duration::from_secs(1)).await;
                if self.store.change_count() != writes {
                    break;
                }
            },
        }
        Ok(WorkResult::IDLE)
    }
    fn log_run_begin(&self, pending: &[Job], device: &DeviceConditions) {
        let mut run = lock(&self.job_state.run);
        run.end = None;
        if std::mem::replace(&mut run.has_begun, true) {
            return;
        }
        let downloads = pending.iter().filter(|j| j.kind.is_download()).count();
        let reason = if run.reason.is_empty() { "unknown" } else { &run.reason };
        self.platform.log_note(LogArea::Downloads, format!("Work began ({reason}): {downloads} downloads and {} other jobs. Device: {device}", pending.len() - downloads));
    }
    fn log_run_end(&self, why: &str, device: &DeviceConditions) {
        let mut run = lock(&self.job_state.run);
        let has_begun = std::mem::take(&mut run.has_begun);
        if has_begun || run.end.as_deref() != Some(why) {
            self.platform.log_note(LogArea::Downloads, format!("{}: {why}. Device: {device}", if has_begun { "Work ended" } else { "No work can begin" }));
        }
        run.end = Some(why.to_owned());
    }
    /// Takes the next job with a free lane. Holds the lock while reading the jobs, so that no other call takes one that was just finished.
    fn take_next_job(&self, device: &DeviceConditions) -> Result<NextJob<'_>> {
        let mut running = lock(&self.job_state.running_jobs);
        let mut current = lock(&self.job_state.current_jobs);
        // The lane of the next job is added again below.
        current.retain(|lane, _| running.contains_key(lane));
        let pending: Vec<_> = self.store.jobs(None)?.into_iter().filter(Job::is_pending).collect();
        if !pending.iter().any(|j| j.kind.is_download()) {
            self.clear_mobile_data_permission()?;
        }
        if pending.is_empty() {
            if lock(&self.job_state.run).has_begun {
                self.log_run_end("everything is done", device);
            }
            return Ok(NextJob::Nothing(WorkResult::DONE));
        }
        // Progress reports wait silently.
        let only_reports = pending.iter().all(|j| j.kind == JobKind::ReportProgress);
        if device.is_offline && only_reports {
            return Ok(NextJob::Nothing(WorkResult::DONE));
        }
        if device.is_offline {
            self.log_run_end("the device is offline", device);
            return Ok(NextJob::Nothing(WorkResult::blocked(t::failures::YOURE_OFFLINE)));
        }
        let (mut block_reason, mut is_blocked) = (None, false);
        let downloads_blocked = self.download_block_reason(device)?;
        let states = self.lanes()?;
        let mut next_jobs: Vec<(String, Job)> = vec![];
        // The lanes with jobs other than progress reports. Only these are shown to the user.
        let mut visible_lanes = HashSet::new();
        for job in pending.iter().cloned() {
            // Auto-download jobs count as downloads.
            if job.kind.is_download() && let Some(why) = &downloads_blocked {
                block_reason = block_reason.or(why.clone());
                is_blocked = true;
                continue;
            }
            let lane = states.lane_for(self, &job)?;
            if job.kind != JobKind::ReportProgress {
                visible_lanes.insert(lane.clone());
            }
            match next_jobs.iter_mut().find(|(name, _)| *name == lane) {
                // Jobs that have failed run after the others.
                Some((_, first)) if job.attempts < first.attempts => *first = job,
                Some(_) => {}
                None => next_jobs.push((lane, job)),
            }
        }
        let is_free = |(lane, job): &(String, Job)| !running.contains_key(lane) && !running.values().any(|b| *b == job.id) && states.backoff_of(lane).is_none();
        if let Some(i) = next_jobs.iter().position(is_free) {
            self.log_run_begin(&pending, device);
            let (lane, job) = next_jobs.swap_remove(i);
            running.insert(lane.clone(), job.id);
            current.insert(lane.clone(), job.id);
            return Ok(NextJob::Step(LaneGuard(&self.job_state, lane), job));
        }
        if !running.is_empty() {
            return Ok(NextJob::Busy);
        }
        let next_backoff = |only_visible: bool| {
            let backoffs = next_jobs.iter().filter(|(lane, _)| !only_visible || visible_lanes.contains(lane)).filter_map(|(lane, _)| states.backoff_of(lane));
            backoffs.min_by_key(|r| r.until.unwrap_or(i64::MAX))
        };
        let wait_seconds = next_backoff(false).and_then(|r| r.until).map(|u| (u - now()).max(1));
        if let Some(left) = wait_seconds && left <= SHORT_WAIT_SECONDS {
            return Ok(NextJob::Wait(left.min(3) as u64));
        }
        // The reason that blocks all downloads is more important than the backoff of one source.
        let needs_mobile_data = block_reason.is_some() && self.needs_wifi(device)?;
        let blocked = if is_blocked { with_language(Some("en"), || self.download_block_reason(device))? } else { None };
        let why = blocked.map(|why| why.unwrap_or_else(|| "the user paused them".into()));
        let why = why.or_else(|| next_backoff(false).map(|r| format!("a source or tracker is asked again later, after this error: {}", r.error.log_text())));
        let retry = wait_seconds.map(|s| format!("; it goes on in {s} s")).unwrap_or_default();
        self.log_run_end(&format!("{}{retry}", why.as_deref().unwrap_or("no job can run")), device);
        let waits_for = block_reason.or_else(|| next_backoff(true).map(|r| describe_error(r.error.clone()).summary));
        Ok(NextJob::Nothing(WorkResult { waiting_reason: waits_for, needs_mobile_data_permission: needs_mobile_data, retry_after_seconds: wait_seconds.map(|l| l as u32), ..WorkResult::DONE }))
    }
    pub(crate) fn lanes(&self) -> Result<LaneStates> {
        Ok(LaneStates { backoffs: self.store.source_backoffs()?, links: self.store.source_links_of_jobs()? })
    }
    /// Runs one step of a job. `max_concurrent` is the number of pages to download in parallel.
    async fn run_job(&self, lane: String, mut job: Job, device: &DeviceConditions, max_concurrent: usize) -> Result<WorkResult> {
        let mut used_source = None;
        let area = match job.kind {
            JobKind::Download | JobKind::AutoDownload => LogArea::Downloads,
            JobKind::Link | JobKind::ReportProgress => LogArea::Sources,
        };
        // Auto-download jobs also use the tracker, which has its own lane.
        let tracker_lane = tracker_lane(&job.tracker);
        job.lane = None;
        let result = match job.kind {
            JobKind::Download => self.fetch_next_pages(&mut job, max_concurrent, &mut used_source).await.map(|_| false),
            JobKind::Link => self.run_source_search(&mut job).await,
            JobKind::AutoDownload => self.run_auto_download(&job).await.map(|_| false),
            JobKind::ReportProgress => self.send_progress_report(&job, &mut used_source).await.map(|_| false),
        };
        if result.is_err() {
            // The job is no longer shown as running.
            lock(&self.job_state.current_jobs).retain(|_, at| *at != job.id);
        }
        // The job may have used another source than that of its lane.
        let mut lane = used_source.as_ref().map_or(lane, source_lane);
        let e = match result {
            Ok(has_linked) => {
                self.store.clear_backoff(Some(&lane))?;
                if job.kind == JobKind::AutoDownload {
                    self.store.clear_backoff(Some(&tracker_lane))?;
                }
                return Ok(WorkResult { has_linked_source: has_linked, ..WorkResult::NEXT });
            }
            Err(e) => e,
        };
        let policy = match failure_policy(&e) {
            // The search uses all sources, so it doesn't wait for one of them.
            FailurePolicy::WaitForUser if job.kind == JobKind::Link => FailurePolicy::BackOff(None),
            other => other,
        };
        if policy == FailurePolicy::Stop {
            self.log_run_end(&if e == CoreError::Cancelled { "it was canceled".to_owned() } else { format!("no job can run after this error: {}", e.log_text()) }, device);
            return Ok(if e == CoreError::Cancelled { WorkResult::DONE } else { WorkResult::blocked(describe_error(e).summary) });
        }
        if job.kind == JobKind::AutoDownload && job.tracker != BUILT_IN && !matches!(e, CoreError::Source { .. }) {
            lane = tracker_lane;
            job.lane = Some(lane.clone());
        }
        let failures_in_lane = self.back_off_lane(&lane, &e, &policy)?;
        job.attempts += 1;
        let has_failed = match policy {
            FailurePolicy::Fail | FailurePolicy::FailAndCount => true,
            FailurePolicy::Retry => job.attempts >= MIN_ATTEMPTS,
            // The server may only be reachable in the user's local network, so this can take days.
            FailurePolicy::BackOff(_) if job.kind == JobKind::ReportProgress => false,
            FailurePolicy::BackOff(None) => job.attempts >= MAX_ATTEMPTS || job.attempts >= MIN_ATTEMPTS && failures_in_lane < MIN_ATTEMPTS,
            FailurePolicy::BackOff(Some(_)) => job.attempts >= MAX_ATTEMPTS,
            FailurePolicy::WaitForUser | FailurePolicy::Stop => false,
        };
        let next = if has_failed { "it isn't tried again" } else { "it is tried again" };
        let message = format!("Attempt {} of the {} job for {} failed, {next}: {}", job.attempts, job.kind.stored_name(), mark_title(&job.series), e.log_text());
        if has_failed { self.platform.log_problem(area, message) } else { self.platform.log_warning(area, message) }
        // These jobs weren't started by the user, and are added again after the next refresh.
        if has_failed && (job.kind == JobKind::ReportProgress || job.kind == JobKind::AutoDownload && job.key.is_empty()) {
            self.store.remove_jobs([job.id])?;
            return Ok(WorkResult::NEXT);
        }
        job.failure = has_failed.then_some(e);
        self.store.save_job(&job)?;
        Ok(WorkResult::NEXT)
    }
    /// Puts the lane into backoff if the error requires it.
    pub(crate) fn record_failure(&self, lane: &str, e: &CoreError) -> Result<()> {
        self.back_off_lane(lane, e, &failure_policy(e)).map(|_| ())
    }
    /// Like `record_failure`, with a given policy. Returns how often the lane has failed in a row.
    fn back_off_lane(&self, lane: &str, e: &CoreError, policy: &FailurePolicy) -> Result<u32> {
        let tries = self.store.source_backoffs()?.get(lane).map_or(0, |r| r.attempts) + 1;
        let until = match policy {
            // Uses the time that the source sent, but waits longer if it keeps failing.
            FailurePolicy::BackOff(Some(seconds)) => {
                let requested = i64::from(*seconds).max(5) * i64::from(tries.min(10));
                Some(now() + requested.max(if tries > MIN_ATTEMPTS { backoff_seconds(tries - MIN_ATTEMPTS) } else { 0 }).min(MAX_BACKOFF_SECONDS))
            }
            FailurePolicy::BackOff(None) => Some(now() + backoff_seconds(tries)),
            FailurePolicy::WaitForUser => None,
            FailurePolicy::FailAndCount if tries >= MIN_ATTEMPTS => None,
            // Only counts the failure. The next job can run at once.
            FailurePolicy::FailAndCount => Some(0),
            FailurePolicy::Stop | FailurePolicy::Retry | FailurePolicy::Fail => return Ok(0),
        };
        match until {
            Some(0) => {}
            Some(until) => self.platform.log_warning(LogArea::Sources, format!("The jobs of {lane} wait for {} s after failure {tries}: {}", until - now(), e.log_text())),
            None => self.platform.log_problem(LogArea::Sources, format!("The jobs of {lane} wait until the user does something: {}", e.log_text())),
        }
        self.store.back_off(lane, &SourceBackoff { attempts: tries, until, error: e.clone() })?;
        Ok(tries)
    }
    /// The sources of a series that can be used now, and the first one that is in backoff.
    pub(crate) fn available_links(&self, tracker: &str, series: &str) -> Result<(Vec<SourceLink>, Option<SourceLink>)> {
        let lanes = LaneStates { backoffs: self.store.source_backoffs()?, links: HashMap::new() };
        let mut links = self.source_links(tracker.to_owned(), series.to_owned())?;
        lanes.sort_available_first(&mut links);
        let (available, unavailable): (Vec<_>, Vec<_>) = links.into_iter().partition(|l| lanes.backoff_of(&source_lane(l)).is_none());
        Ok((available, unavailable.into_iter().next()))
    }
    /// Why no chapter can be downloaded now. `Some(None)` if the user has paused downloads.
    fn download_block_reason(&self, device: &DeviceConditions) -> Result<Option<Option<String>>> {
        let options = self.app_options()?;
        let limit = u64::from(options.download_limit_gigabytes) << 30;
        Ok(if self.are_downloads_paused()? {
            Some(None)
        } else if self.needs_wifi(device)? {
            Some(Some(t::downloads::WAITING_FOR_WI_FI.into()))
        } else if device.is_hot {
            Some(Some(t::downloads::WAITING_TO_COOL.into()))
        } else if options.downloads_only_while_charging && !device.is_charging {
            Some(Some(t::downloads::WAITING_FOR_THE_CHARGER.into()))
        } else if device.free_bytes.is_some_and(|b| b < MIN_FREE_BYTES) {
            Some(Some(t::failures::NO_SPACE_LEFT.into()))
        } else if limit > 0 && self.store.downloads_size()? >= limit {
            Some(Some(t::downloads::limit_reached(options.download_limit_gigabytes)))
        } else {
            None
        })
    }
}

pub(crate) fn tracker_lane(tracker: &str) -> String {
    format!("tracker {tracker}")
}
/// The length of a backoff after this many attempts.
fn backoff_seconds(tries: u32) -> i64 {
    60 * BACKOFF_MINUTES[(tries as usize - 1).min(BACKOFF_MINUTES.len() - 1)]
}
pub(crate) fn source_lane(link: &SourceLink) -> String {
    lane_name(link.backend, &link.source)
}
/// The lane of a source. These names are stored in the database.
pub(crate) fn lane_name(backend: SourceBackend, source: &str) -> String {
    // All local files share one lane. The sources of a Suwayomi server have one each, as they depend on different websites.
    if backend == SourceBackend::LocalFiles { backend.stored_name().into() } else { format!("{} {source}", backend.stored_name()) }
}

/// Locks a mutex, even if another thread panicked while it held the lock.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
