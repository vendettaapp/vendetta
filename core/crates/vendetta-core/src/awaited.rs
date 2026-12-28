//! Which requests the user is waiting for. Only those may open a site's check by themselves. All other errors wait where the result would be.

use std::cell::Cell;
use std::future::poll_fn;
use std::pin::pin;

thread_local! {
    static IS_AWAITED: Cell<bool> = const { Cell::new(false) };
}

/// Whether the user is waiting for the result of the work that runs now. Work that nobody has marked runs in the background.
pub(crate) fn is_awaited() -> bool {
    IS_AWAITED.get()
}

/// Runs work that the user is waiting for, such as a chapter that they opened, or work in the background that belongs to it.
pub(crate) async fn run_awaited<T>(is_awaited: bool, work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    // Other work runs on the same thread between two polls.
    poll_fn(|cx| {
        let previous = IS_AWAITED.replace(is_awaited);
        let state = work.as_mut().poll(cx);
        IS_AWAITED.set(previous);
        state
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use futures::future::join;

    /// Reads the mark twice, with a pause in which other work runs.
    async fn read_twice() -> [bool; 2] {
        let first = is_awaited();
        let mut has_paused = false;
        poll_fn(|cx| {
            if std::mem::replace(&mut has_paused, true) { return std::task::Poll::Ready(()) }
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        }).await;
        [first, is_awaited()]
    }

    #[test]
    fn work_that_runs_at_the_same_time_keeps_its_own_mark() {
        let work = join(read_twice(), run_awaited(true, join(run_awaited(false, read_twice()), read_twice())));
        assert_eq!(block_on(work), ([false; 2], ([false; 2], [true; 2])));
        assert!(!is_awaited());
    }
}
