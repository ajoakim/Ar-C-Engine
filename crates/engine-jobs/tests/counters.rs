//! Counters, helping wait, ordered map and stats.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use engine_jobs::{JobCounter, JobStatus, JobSystem, Priority};

const T: Duration = Duration::from_secs(5);

/// Run `f` on a thread and fail instead of hanging when it does not finish in time.
fn within<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(T).expect("timed out (deadlock?)")
}

#[test]
fn counter_reaches_zero_for_every_ending() {
    let sys = JobSystem::builder()
        .workers(1)
        .start_paused(true)
        .build()
        .unwrap();
    let c = JobCounter::new();
    let ok = sys.submit_counted(Priority::Normal, &c, |_| {});
    let boom = sys.submit_counted(Priority::Normal, &c, |_| panic!("expected test panic"));
    let cancelled = sys.submit_counted(Priority::Normal, &c, |_| unreachable!());
    cancelled.cancel();
    assert_eq!(c.count(), 3);
    sys.resume();
    sys.wait_counter(&c);
    assert!(c.is_zero());
    assert_eq!(ok.wait(), JobStatus::Completed);
    assert_eq!(boom.wait(), JobStatus::Panicked);
    assert_eq!(cancelled.wait(), JobStatus::Cancelled);
    let s = sys.stats();
    assert_eq!(
        (s.submitted, s.completed, s.panicked, s.cancelled),
        (3, 1, 1, 1)
    );
}

#[test]
fn counter_releases_when_queue_is_dropped_unrun() {
    let c = JobCounter::new();
    {
        let sys = JobSystem::builder()
            .workers(1)
            .start_paused(true)
            .build()
            .unwrap();
        let _ = sys.submit_counted(Priority::Low, &c, |_| {});
        assert_eq!(c.count(), 1);
    }
    assert!(c.is_zero());
}

#[test]
fn job_waits_for_children_on_one_worker() {
    let (count, helped) = within(|| {
        let sys = std::sync::Arc::new(JobSystem::builder().workers(1).build().unwrap());
        let (tx, rx) = mpsc::channel();
        let inner = std::sync::Arc::clone(&sys);
        let _ = sys.submit(Priority::Normal, move |_| {
            let c = JobCounter::new();
            let done = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            for _ in 0..8 {
                let d = std::sync::Arc::clone(&done);
                let _ = inner.submit_counted(Priority::Normal, &c, move |_| {
                    d.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                });
            }
            inner.wait_counter(&c);
            let child = inner.submit(Priority::Normal, |_| {});
            let st = child.wait_helping(&inner);
            let _ = tx.send((done.load(std::sync::atomic::Ordering::SeqCst), st));
        });
        let (n, st) = rx.recv().unwrap();
        assert_eq!(st, JobStatus::Completed);
        (n, sys.stats().helped)
    });
    assert_eq!(count, 8);
    assert!(
        helped >= 1,
        "the only worker was busy, so the caller helped"
    );
}

#[test]
fn wait_counter_progresses_on_a_paused_pool() {
    within(|| {
        let sys = JobSystem::builder()
            .workers(1)
            .start_paused(true)
            .build()
            .unwrap();
        let c = JobCounter::new();
        for _ in 0..3 {
            let _ = sys.submit_counted(Priority::Normal, &c, |_| {});
        }
        sys.wait_counter(&c);
        assert_eq!(sys.stats().helped, 3);
    });
}

#[test]
fn map_keeps_input_order_when_completion_order_differs() {
    let sys = JobSystem::builder().workers(4).build().unwrap();
    // Earlier items sleep longer, so they finish last.
    let items: Vec<u64> = (0..16).collect();
    let out = sys.map(Priority::Normal, items, |i| {
        thread::sleep(Duration::from_millis((16 - i) * 2));
        i * 10
    });
    let want: Vec<Option<u64>> = (0..16).map(|i| Some(i * 10)).collect();
    assert_eq!(out, want);
}

#[test]
fn map_panicking_item_is_none_and_others_survive() {
    let sys = JobSystem::builder().workers(2).build().unwrap();
    let out = sys.map(Priority::Normal, vec![1, 2, 3, 4], |i| {
        assert_ne!(i, 3, "expected test panic");
        i
    });
    assert_eq!(out, vec![Some(1), Some(2), None, Some(4)]);
    assert_eq!(sys.stats().panicked, 1);
}

#[test]
fn map_of_nothing_is_empty() {
    let sys = JobSystem::builder().workers(1).build().unwrap();
    assert!(sys.map(Priority::Low, Vec::<u8>::new(), |x| x).is_empty());
}
