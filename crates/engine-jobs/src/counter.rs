//! Join counter for a group of jobs.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

#[derive(Default)]
struct Inner {
    pending: Mutex<usize>,
    cv: Condvar,
}

/// Counts jobs submitted with `JobSystem::submit_counted` that have not finished yet.
///
/// A job counts as finished when it completed, was cancelled, panicked or was dropped unrun.
/// Clones share the same count.
#[derive(Clone, Default)]
pub struct JobCounter(Arc<Inner>);

impl JobCounter {
    /// A counter at zero.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Jobs still outstanding.
    #[must_use]
    pub fn count(&self) -> usize {
        *self
            .0
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether every counted job has finished.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.count() == 0
    }

    /// Register one job and return the guard that releases it on drop.
    pub(crate) fn acquire(&self) -> CounterGuard {
        *self
            .0
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner) += 1;
        CounterGuard(Arc::clone(&self.0))
    }

    /// Park until the count may have changed or `timeout` passed; true when the count is zero.
    pub(crate) fn park(&self, timeout: Duration) -> bool {
        let g = self
            .0
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *g == 0 {
            return true;
        }
        let (g, _) = self
            .0
            .cv
            .wait_timeout(g, timeout)
            .unwrap_or_else(PoisonError::into_inner);
        *g == 0
    }
}

/// Decrements its counter exactly once, whatever happens to the job that owns it.
pub(crate) struct CounterGuard(Arc<Inner>);

impl Drop for CounterGuard {
    fn drop(&mut self) {
        let mut g = self
            .0
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *g -= 1;
        if *g == 0 {
            self.0.cv.notify_all();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_counts_and_releases() {
        let c = JobCounter::new();
        let a = c.acquire();
        let b = c.acquire();
        assert_eq!(c.count(), 2);
        drop(a);
        assert!(!c.is_zero());
        drop(b);
        assert!(c.is_zero());
        assert!(c.park(Duration::from_millis(1)));
    }
}
