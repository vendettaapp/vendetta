//! Decides when a page that failed to load is requested again, when the user sees the error, and when the source needs to provide new urls.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

use crate::error::{CoreError, SourceFault::*};
use crate::log::{LogArea, LogLevel, LogOption, write_log, write_log_detail};

/// The delays of the first retries in seconds. Most errors are temporary, so they aren't shown to the user.
const QUICK_RETRY_DELAYS: [f64; 3] = [1.0, 3.0, 8.0];
/// The delay of all further retries, which last for about five minutes.
const SLOW_RETRY_DELAY: f64 = 30.0;
const MAX_RETRIES: usize = 13;
/// The timeouts of the first and all further requests. A new request is often faster than waiting, unless the connection is slow.
const TIMEOUTS: (f64, f64) = (15.0, 30.0);
/// The timeout for servers, which may first have to fetch the page from a slow site.
const SERVER_TIMEOUT: f64 = 90.0;

/// What to do about a page that failed to load. Independent of it, all pages are retried when the connection is back or the user asks for it.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageRetryPlan {
    /// The delay until the next automatic retry. None if only the user can retry.
    pub retry_after_seconds: Option<f64>,
    /// Whether the error is shown with a button to retry.
    pub shows_error: bool,
    /// Whether the urls of the chapter have expired and the source has to provide new ones.
    pub needs_new_urls: bool,
}

#[derive(Default)]
struct State {
    /// The number of failures of each page.
    failure_counts: HashMap<String, usize>,
    /// The pages of each chapter whose url no longer works.
    expired_pages: HashMap<String, HashSet<String>>,
    /// The chapters whose urls were already requested again.
    renewed_chapters: HashSet<String>,
}

/// Tracks the failures of the pages of all open chapters.
#[derive(uniffi::Object, Default)]
pub struct PageRetryTracker {
    state: Mutex<State>,
}

#[uniffi::export]
impl PageRetryTracker {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }
    /// The timeout in seconds until a page starts to load. `is_direct` is true if the image comes directly from its site.
    pub fn timeout(&self, page: String, is_direct: bool) -> f64 {
        match self.state().failure_counts.get(&page) {
            _ if !is_direct => SERVER_TIMEOUT,
            None => TIMEOUTS.0,
            Some(_) => TIMEOUTS.1,
        }
    }
    /// `error` is None if the response wasn't an image. `is_here` is true for downloaded pages, which can't be requested again.
    pub fn record_failure(&self, chapter: String, page: String, error: Option<CoreError>, is_downloaded: bool) -> PageRetryPlan {
        let cause = error.as_ref().map_or("it isn't a picture that can be shown".into(), CoreError::log_text);
        let plan = self.plan_retry(chapter, page, error, is_downloaded);
        let next = match (plan.needs_new_urls, plan.retry_after_seconds) {
            (true, _) => "The source is asked for new addresses".into(),
            (false, Some(seconds)) => format!("Next try in {seconds} s"),
            (false, None) => "Not tried again by itself".into(),
        };
        // The first failures are usually over before anyone notices.
        let level = if plan.shows_error { LogLevel::Problem } else { LogLevel::Warning };
        write_log(level, LogArea::Reader, format!("A {} didn't load: {cause}. {next}", if is_downloaded { "downloaded page" } else { "page" }));
        plan
    }
    pub fn record_success(&self, page: String) {
        let failures = self.state().failure_counts.remove(&page);
        write_log_detail(LogOption::Reader, LogArea::Reader, failures.map_or("A page is ready".into(), |count| format!("A page is ready after {count} failures")), None);
    }
    /// Forgets all failures, because the user wants to retry or the connection is back.
    pub fn reset(&self) {
        *self.state() = State::default();
    }
    /// The source has provided new urls for the pages of this chapter.
    pub fn replace_pages(&self, chapter: String, pages: Vec<String>) {
        let mut state = self.state();
        state.expired_pages.remove(&chapter);
        for page in pages {
            state.failure_counts.remove(&page);
        }
    }
}
impl PageRetryTracker {
    fn plan_retry(&self, chapter: String, page: String, error: Option<CoreError>, is_downloaded: bool) -> PageRetryPlan {
        let show_error = |seconds| PageRetryPlan { retry_after_seconds: seconds, shows_error: true, needs_new_urls: false };
        if is_downloaded {
            return show_error(None);
        }
        match error {
            // The error is independent of the page, which is also retried once the connection is back.
            Some(CoreError::Network { is_offline: true, .. }) => return show_error(Some(SLOW_RETRY_DELAY)),
            // The user has to do something first.
            Some(CoreError::Challenge { .. } | CoreError::LoginRequired | CoreError::MissingPermission { .. } | CoreError::Incompatible { .. }) => return show_error(None),
            Some(CoreError::Source { fault: LoginRequired | NotInstalled | ServerLoginFailed | NoServerConfigured | TooLarge, .. }) => return show_error(None),
            _ => {}
        }
        let mut state = self.state();
        let count = state.failure_counts.entry(page.clone()).or_default();
        let previous_failures = *count;
        *count += 1;
        let is_expired = matches!(error, None | Some(CoreError::Http { status: 403 | 404 | 410 } | CoreError::Source { fault: NotFound | Forbidden, .. }));
        if is_expired {
            let expired_pages = state.expired_pages.entry(chapter.clone()).or_default();
            expired_pages.insert(page);
            // The image of a single page may just be missing.
            if expired_pages.len() > 1 && state.renewed_chapters.insert(chapter) {
                return PageRetryPlan { retry_after_seconds: Some(SLOW_RETRY_DELAY), shows_error: false, needs_new_urls: true };
            }
        }
        let delay = match QUICK_RETRY_DELAYS.get(previous_failures) {
            Some(soon) => Some(*soon),
            None if is_expired || previous_failures >= MAX_RETRIES => None,
            None => Some(SLOW_RETRY_DELAY),
        };
        // Sites with a rate limit may say how long to wait.
        let min_delay = match error {
            Some(CoreError::RateLimited { retry_after }) => f64::from(retry_after).clamp(5.0, 300.0),
            Some(CoreError::Http { status: 429 }) => 10.0,
            _ => 0.0,
        };
        PageRetryPlan { retry_after_seconds: delay.map(|p| p.max(min_delay)), shows_error: previous_failures >= QUICK_RETRY_DELAYS.len() || min_delay > QUICK_RETRY_DELAYS[2], needs_new_urls: false }
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(tracker: &PageRetryTracker, page: &str, error: Option<CoreError>) -> (Option<f64>, bool, bool) {
        let f = tracker.record_failure("c".into(), page.into(), error, false);
        (f.retry_after_seconds, f.shows_error, f.needs_new_urls)
    }
    fn http(status: u16) -> Option<CoreError> {
        Some(CoreError::Http { status })
    }

    #[test]
    fn first_failures_are_retried_without_an_error() {
        let tracker = PageRetryTracker::new();
        let mut all = vec![];
        while let (Some(seconds), shows, _) = failed(&tracker, "a", http(502)) {
            all.push((seconds, shows));
        }
        assert_eq!(all[..4], [(1.0, false), (3.0, false), (8.0, false), (30.0, true)]);
        assert_eq!(all.len(), MAX_RETRIES, "the retries end");
        tracker.record_success("a".into());
        assert_eq!(failed(&tracker, "a", http(502)), (Some(1.0), false, false));
    }

    #[test]
    fn some_failures_are_shown_immediately() {
        let tracker = PageRetryTracker::new();
        let offline = || Some(CoreError::Network { reason: String::new(), is_offline: true });
        for _ in 0..9 {
            assert_eq!(failed(&tracker, "a", offline()), (Some(30.0), true, false), "being offline doesn't count as a failure of the page");
        }
        assert_eq!(failed(&tracker, "a", Some(CoreError::Challenge { url: String::new() })), (None, true, false));
        assert_eq!(failed(&tracker, "a", Some(CoreError::source_fault(LoginRequired))), (None, true, false));
        assert_eq!(failed(&tracker, "a", http(500)).0, Some(1.0), "none of these errors counted");
        assert_eq!(failed(&tracker, "b", Some(CoreError::RateLimited { retry_after: 40 })), (Some(40.0), true, false));
        assert_eq!(tracker.record_failure("c".into(), "/a".into(), None, true), PageRetryPlan { retry_after_seconds: None, shows_error: true, needs_new_urls: false });
    }

    #[test]
    fn expired_urls_are_renewed_once() {
        let tracker = PageRetryTracker::new();
        assert!(!failed(&tracker, "a", http(404)).2, "one page may be gone");
        assert!(!failed(&tracker, "a", http(404)).2);
        assert_eq!(failed(&tracker, "b", Some(CoreError::source_fault(Forbidden))), (Some(30.0), false, true), "two missing pages mean expired urls");
        assert!(!failed(&tracker, "d", http(403)).2, "the urls are only renewed once");
        tracker.replace_pages("c".into(), vec!["a".into(), "b".into(), "d".into()]);
        assert_eq!(failed(&tracker, "a", http(404)), (Some(1.0), false, false));
        failed(&tracker, "b", None);
        failed(&tracker, "a", http(404));
        failed(&tracker, "a", http(404));
        assert_eq!(failed(&tracker, "a", http(404)), (None, true, false), "no more automatic retries");
        tracker.reset();
        failed(&tracker, "a", http(404));
        assert!(failed(&tracker, "b", None).2, "the user can retry");
    }

    #[test]
    fn servers_have_a_longer_timeout() {
        let tracker = PageRetryTracker::new();
        let timeout = |direct| tracker.timeout("a".into(), direct);
        assert_eq!((timeout(true), timeout(false)), (15.0, 90.0));
        failed(&tracker, "a", http(500));
        assert_eq!(timeout(true), 30.0);
    }
}
