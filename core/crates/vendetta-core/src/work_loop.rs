//! The frame around `run_pending_work`: when an app starts its workers, when they start again, and what is left when all have ended.
//! Timers and the ways to stay awake in the background belong to the apps.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::jobs::WorkResult;

/// How many workers an app runs in parallel. Each source has a lane of its own, so more than one can be useful.
const WORKER_COUNT: u32 = 3;

/// The workers of one app. A worker calls `run_pending_work` until a result has no more work.
///
/// An app calls `request` for every reason to look for work. If that returns true, it runs rounds until `end_round` says that none is left: a round
/// starts all workers, reports how each of them has ended, and waits for the last one.
#[derive(Default, uniffi::Object)]
pub struct WorkLoop {
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    is_running: bool,
    /// Whether something was requested since the round began. The workers may have looked before that.
    runs_again: bool,
    retry_after_seconds: Option<u32>,
}

/// What follows after a round.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct RoundEnd {
    /// Whether another round has to start. Otherwise the loop has ended, and the next request starts it again.
    pub runs_again: bool,
    /// When to request the next one, because a source may be asked again then. Any earlier request replaces it.
    pub retry_after_seconds: Option<u32>,
}

#[uniffi::export]
impl WorkLoop {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn worker_count(&self) -> u32 {
        WORKER_COUNT
    }
    /// Returns whether the app has to start the first round. If the loop is running, another round follows instead.
    pub fn request(&self) -> bool {
        let mut state = self.state();
        state.runs_again = state.is_running;
        !std::mem::replace(&mut state.is_running, true)
    }
    pub fn begin_round(&self) {
        *self.state() = State { is_running: true, ..State::default() };
    }
    /// Has to be called with the last result of every worker, except after an error.
    pub fn worker_ended(&self, result: WorkResult) {
        let mut state = self.state();
        state.retry_after_seconds = [state.retry_after_seconds, result.retry_after_seconds].into_iter().flatten().min();
    }
    pub fn end_round(&self) -> RoundEnd {
        let mut state = self.state();
        state.is_running = state.runs_again;
        RoundEnd { runs_again: state.runs_again, retry_after_seconds: state.retry_after_seconds.filter(|_| !state.runs_again) }
    }
}

impl WorkLoop {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(retry_after_seconds: Option<u32>) -> WorkResult {
        WorkResult { has_more_work: false, did_work: false, waiting_reason: None, needs_mobile_data_permission: false, retry_after_seconds, has_linked_source: false }
    }

    #[test]
    fn a_request_during_a_round_is_never_lost() {
        let work = WorkLoop::new();
        assert!(work.request());
        assert!(!work.request(), "between the request and the round, too, nothing starts twice");
        work.begin_round();
        assert_eq!(work.end_round(), RoundEnd { runs_again: false, retry_after_seconds: None }, "the round began after both requests");

        assert!(work.request(), "the loop has ended, so it starts again");
        work.begin_round();
        assert!(!work.request() && !work.request());
        work.worker_ended(ended(None));
        assert!(work.end_round().runs_again);
        assert!(!work.request(), "it is still running");
        work.begin_round();
        assert!(!work.end_round().runs_again, "two requests in the same round need only one more");
        assert!(work.request());
    }

    #[test]
    fn the_shortest_wait_of_the_last_round_counts() {
        let work = WorkLoop::new();
        work.request();
        work.begin_round();
        [Some(300), Some(60), None].into_iter().for_each(|wait| work.worker_ended(ended(wait)));
        assert_eq!(work.end_round().retry_after_seconds, Some(60));

        work.request();
        work.begin_round();
        work.worker_ended(ended(Some(60)));
        work.request();
        assert_eq!(work.end_round(), RoundEnd { runs_again: true, retry_after_seconds: None }, "the next round finds out again");
        work.begin_round();
        assert_eq!(work.end_round(), RoundEnd { runs_again: false, retry_after_seconds: None });
    }
}
