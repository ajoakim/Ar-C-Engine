//! Named CPU memory counters (bytes). Subsystems report what they already account for; the
//! overlay and the crash report read them. Nothing here replaces or wraps the allocator.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};

static COUNTERS: Mutex<BTreeMap<&'static str, u64>> = Mutex::new(BTreeMap::new());

fn lock() -> MutexGuard<'static, BTreeMap<&'static str, u64>> {
    COUNTERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Set a counter to `bytes`.
pub fn set(name: &'static str, bytes: u64) {
    lock().insert(name, bytes);
}

/// Add to a counter (saturating).
pub fn add(name: &'static str, bytes: u64) {
    let mut g = lock();
    let e = g.entry(name).or_insert(0);
    *e = e.saturating_add(bytes);
}

/// Subtract from a counter (saturating at zero).
pub fn sub(name: &'static str, bytes: u64) {
    let mut g = lock();
    let e = g.entry(name).or_insert(0);
    *e = e.saturating_sub(bytes);
}

/// Current value (0 when never set).
#[must_use]
pub fn get(name: &str) -> u64 {
    lock().get(name).copied().unwrap_or(0)
}

/// All counters sorted by name.
#[must_use]
pub fn all() -> Vec<(&'static str, u64)> {
    lock().iter().map(|(k, v)| (*k, *v)).collect()
}

/// Like [`all`] but returns `None` instead of waiting when the lock is held (crash path).
#[must_use]
pub fn try_all() -> Option<Vec<(&'static str, u64)>> {
    match COUNTERS.try_lock() {
        Ok(g) => Some(g.iter().map(|(k, v)| (*k, *v)).collect()),
        Err(TryLockError::Poisoned(p)) => {
            Some(p.into_inner().iter().map(|(k, v)| (*k, *v)).collect())
        }
        Err(TryLockError::WouldBlock) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_add_sub_saturate() {
        set("mem_test.a", 10);
        add("mem_test.a", 5);
        assert_eq!(get("mem_test.a"), 15);
        sub("mem_test.a", 100);
        assert_eq!(get("mem_test.a"), 0);
        add("mem_test.b", u64::MAX);
        add("mem_test.b", 1);
        assert_eq!(get("mem_test.b"), u64::MAX);
        assert_eq!(get("mem_test.never"), 0);
    }

    #[test]
    fn all_is_sorted() {
        set("mem_test.z", 1);
        set("mem_test.y", 2);
        let names: Vec<_> = all().into_iter().map(|(n, _)| n).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
    }
}
