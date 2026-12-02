//! Where the chat input's decorations are worked out off the UI thread, and
//! where a finished job wakes the event loop, so a result is drawn on the
//! next frame instead of at the next idle poll.
//!
//! Syntax colors of long code run on the highlight thread, which syntect
//! wants to itself to bound its regex cache.

#[cfg(test)]
use std::cell::RefCell;
#[cfg(test)]
use std::mem;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::LazyLock;

use pi_agent::UiWaker;
use pi_highlight::pool::Job;

static WAKER: LazyLock<UiWaker> = LazyLock::new(UiWaker::default);

#[cfg(test)]
thread_local! {
    /// Set by [`manual`]: jobs wait here until the test runs them, so it can
    /// look at the frame before a result and after it without timing
    /// anything.
    static MANUAL: RefCell<Option<Vec<Job>>> = const { RefCell::new(None) };
}

/// Ready once a job has finished since the loop last looked.
pub fn wakes() -> &'static UiWaker {
    &WAKER
}

/// Runs {job} on the highlight thread.
pub fn spawn(job: impl FnOnce() + Send + 'static) {
    send(job, pi_highlight::pool::spawn);
}

fn send(job: impl FnOnce() + Send + 'static, run: impl FnOnce(Job)) {
    // A job that panicked has finished too, and its input waits to hear it.
    let job: Job = Box::new(move || {
        let finished = catch_unwind(AssertUnwindSafe(job));
        WAKER.wake();
        if let Err(panic) = finished {
            resume_unwind(panic);
        }
    });
    #[cfg(test)]
    let Some(job) = MANUAL.with_borrow_mut(|manual| match manual {
        Some(queued) => {
            queued.push(job);
            None
        }
        None => Some(job),
    }) else {
        return;
    };
    run(job);
}

/// From now on, jobs spawned from this thread wait for [`run_queued`].
#[cfg(test)]
pub fn manual() {
    MANUAL.set(Some(Vec::new()));
}

/// Runs the jobs waiting, and returns how many there were.
#[cfg(test)]
pub fn run_queued() -> usize {
    let queued =
        MANUAL.with_borrow_mut(|manual| manual.as_mut().map(mem::take).unwrap_or_default());
    let count = queued.len();
    for job in queued {
        job();
    }
    count
}

#[cfg(test)]
mod tests {
    use std::panic::catch_unwind;

    use super::{manual, run_queued, spawn, wakes};

    const JOB_PANIC: &str = "the job broke";

    #[test]
    fn a_job_that_panics_still_wakes_the_loop() {
        manual();
        spawn(|| panic!("{JOB_PANIC}"));
        while wakes().take_wake() {}

        assert!(catch_unwind(run_queued).is_err());
        assert!(wakes().take_wake());
    }
}
