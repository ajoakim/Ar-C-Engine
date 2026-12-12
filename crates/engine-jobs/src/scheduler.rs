//! Priority queue scheduler served by named std worker threads.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::cancel::CancelToken;
use crate::counter::{CounterGuard, JobCounter};
use crate::error::JobError;
use crate::priority::Priority;

/// Final status of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobStatus {
    /// Ran to completion.
    Completed,
    /// Cancelled before or during execution.
    Cancelled,
    /// The job panicked; the worker survived.
    Panicked,
}

type JobFn = Box<dyn FnOnce(&CancelToken) + Send>;

struct Entry {
    priority: Priority,
    seq: u64,
    token: CancelToken,
    job: JobFn,
    done: crossbeam_channel::Sender<JobStatus>,
    /// Released when the entry is dropped, after the job ran or was discarded.
    _guard: Option<CounterGuard>,
}

impl Entry {
    fn key(&self) -> (Priority, std::cmp::Reverse<u64>) {
        (self.priority, std::cmp::Reverse(self.seq))
    }
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Entry {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

struct State {
    heap: BinaryHeap<Entry>,
    paused: bool,
    shutting_down: bool,
    next_seq: u64,
}

struct Shared {
    queue: Mutex<State>,
    cv: Condvar,
    stats: Counters,
}

#[derive(Default)]
struct Counters {
    submitted: AtomicU64,
    completed: AtomicU64,
    cancelled: AtomicU64,
    panicked: AtomicU64,
    helped: AtomicU64,
}

/// Job counts since the system started (`Copy` snapshot of relaxed counters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobStats {
    /// Jobs accepted by `submit`.
    pub submitted: u64,
    /// Jobs that ran to completion.
    pub completed: u64,
    /// Jobs cancelled before or during execution.
    pub cancelled: u64,
    /// Jobs that panicked.
    pub panicked: u64,
    /// Jobs run by a waiting caller instead of a worker (counted in the other fields too).
    pub helped: u64,
}

/// How long a helping wait parks when no job is queued: a job submitted by another job can appear
/// without a wake-up for this waiter, so the wait polls at this bound instead of sleeping forever.
const HELP_POLL: Duration = Duration::from_millis(1);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Handle to a submitted job.
pub struct JobHandle {
    token: CancelToken,
    done: crossbeam_channel::Receiver<JobStatus>,
    cached: OnceLock<JobStatus>,
}

impl JobHandle {
    /// Request cancellation.
    pub fn cancel(&self) {
        self.token.cancel();
    }

    /// Whether cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.token.is_cancelled()
    }

    /// Clone of the job's cancel token.
    #[must_use]
    pub fn token(&self) -> CancelToken {
        self.token.clone()
    }

    /// Non-blocking status poll.
    #[must_use]
    pub fn try_status(&self) -> Option<JobStatus> {
        if let Some(s) = self.cached.get() {
            return Some(*s);
        }
        match self.done.try_recv() {
            Ok(s) => Some(*self.cached.get_or_init(|| s)),
            Err(_) => None,
        }
    }

    /// Block until the job resolves. A job dropped without reporting is `Cancelled`.
    #[must_use]
    pub fn wait(self) -> JobStatus {
        if let Some(s) = self.cached.get() {
            return *s;
        }
        self.done.recv().unwrap_or(JobStatus::Cancelled)
    }

    /// Like [`wait`](Self::wait), but runs queued jobs on this thread while waiting, so a job
    /// running on `system` can wait for work it submitted even on a one-worker pool.
    #[must_use]
    pub fn wait_helping(self, system: &JobSystem) -> JobStatus {
        loop {
            if let Some(s) = self.try_status() {
                return s;
            }
            if system.help_one() {
                continue;
            }
            match self.done.recv_timeout(HELP_POLL) {
                Ok(s) => return s,
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                    return JobStatus::Cancelled;
                }
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

/// Builder for [`JobSystem`].
pub struct JobSystemBuilder {
    workers: usize,
    start_paused: bool,
    thread_name: String,
}

impl JobSystemBuilder {
    /// Number of worker threads.
    #[must_use]
    pub fn workers(mut self, n: usize) -> Self {
        self.workers = n;
        self
    }

    /// Start with workers paused (deterministic tests).
    #[must_use]
    pub fn start_paused(mut self, paused: bool) -> Self {
        self.start_paused = paused;
        self
    }

    /// Worker thread name prefix.
    #[must_use]
    pub fn thread_name(mut self, prefix: &str) -> Self {
        self.thread_name = prefix.to_owned();
        self
    }

    /// Spawn the workers.
    ///
    /// # Errors
    /// `ZeroWorkers` if zero workers requested; `Spawn` if a thread fails to start.
    pub fn build(self) -> Result<JobSystem, JobError> {
        if self.workers == 0 {
            return Err(JobError::ZeroWorkers);
        }
        let shared = Arc::new(Shared {
            queue: Mutex::new(State {
                heap: BinaryHeap::new(),
                paused: self.start_paused,
                shutting_down: false,
                next_seq: 0,
            }),
            cv: Condvar::new(),
            stats: Counters::default(),
        });
        let mut system = JobSystem {
            shared: Arc::clone(&shared),
            workers: Vec::with_capacity(self.workers),
        };
        for i in 0..self.workers {
            let s = Arc::clone(&shared);
            let spawned = std::thread::Builder::new()
                .name(format!("{}-{i}", self.thread_name))
                .spawn(move || worker_loop(&s));
            match spawned {
                Ok(h) => system.workers.push(h),
                Err(e) => {
                    system.stop(true);
                    return Err(JobError::Spawn(e));
                }
            }
        }
        Ok(system)
    }
}

fn worker_loop(shared: &Shared) {
    loop {
        let entry = {
            let mut state = shared.lock();
            while (state.paused && !state.shutting_down)
                || (state.heap.is_empty() && !state.shutting_down)
            {
                state = shared
                    .cv
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            match state.heap.pop() {
                Some(e) => e,
                None => return,
            }
        };
        run_entry(shared, entry, false);
    }
}

/// Run (or discard, when cancelled) one popped entry and report its status.
fn run_entry(shared: &Shared, entry: Entry, helped: bool) {
    let Entry {
        priority,
        token,
        job,
        done,
        _guard,
        ..
    } = entry;
    let stats = &shared.stats;
    if helped {
        stats.helped.fetch_add(1, AtomicOrdering::Relaxed);
    }
    if token.is_cancelled() {
        drop(job);
        stats.cancelled.fetch_add(1, AtomicOrdering::Relaxed);
        let _ = done.send(JobStatus::Cancelled);
        return;
    }
    let span = tracing::trace_span!("job", priority = ?priority, helped);
    let _span = span.enter();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&token)));
    let status = match result {
        Err(_) => JobStatus::Panicked,
        Ok(()) if token.is_cancelled() => JobStatus::Cancelled,
        Ok(()) => JobStatus::Completed,
    };
    let counter = match status {
        JobStatus::Completed => &stats.completed,
        JobStatus::Cancelled => &stats.cancelled,
        JobStatus::Panicked => &stats.panicked,
    };
    counter.fetch_add(1, AtomicOrdering::Relaxed);
    let _ = done.send(status);
}

/// Prioritized job system.
pub struct JobSystem {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
}

impl JobSystem {
    /// Start building a job system.
    #[must_use]
    pub fn builder() -> JobSystemBuilder {
        let n = std::thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .saturating_sub(1)
            .max(1);
        JobSystemBuilder {
            workers: n,
            start_paused: false,
            thread_name: "engine-job".to_owned(),
        }
    }

    /// Submit a job at the given priority.
    pub fn submit<F>(&self, priority: Priority, job: F) -> JobHandle
    where
        F: FnOnce(&CancelToken) + Send + 'static,
    {
        self.submit_inner(priority, job, None)
    }

    /// Submit a job that `counter` tracks until it completes, is cancelled, panics or is dropped.
    pub fn submit_counted<F>(&self, priority: Priority, counter: &JobCounter, job: F) -> JobHandle
    where
        F: FnOnce(&CancelToken) + Send + 'static,
    {
        self.submit_inner(priority, job, Some(counter.acquire()))
    }

    fn submit_inner<F>(&self, priority: Priority, job: F, guard: Option<CounterGuard>) -> JobHandle
    where
        F: FnOnce(&CancelToken) + Send + 'static,
    {
        self.shared
            .stats
            .submitted
            .fetch_add(1, AtomicOrdering::Relaxed);
        let token = CancelToken::new();
        let (tx, rx) = crossbeam_channel::bounded(1);
        {
            let mut state = self.shared.lock();
            let seq = state.next_seq;
            state.next_seq += 1;
            state.heap.push(Entry {
                priority,
                seq,
                token: token.clone(),
                job: Box::new(job),
                done: tx,
                _guard: guard,
            });
        }
        self.shared.cv.notify_one();
        JobHandle {
            token,
            done: rx,
            cached: OnceLock::new(),
        }
    }

    /// Run the highest-priority queued job on the calling thread; false when the queue is empty.
    ///
    /// Ignores `pause` so a waiter on a paused pool still makes progress. The job run can be
    /// unrelated to what the caller waits for.
    pub fn help_one(&self) -> bool {
        let entry = self.shared.lock().heap.pop();
        match entry {
            Some(e) => {
                run_entry(&self.shared, e, true);
                true
            }
            None => false,
        }
    }

    /// Wait until `counter` reaches zero, running queued jobs on this thread meanwhile.
    pub fn wait_counter(&self, counter: &JobCounter) {
        while !counter.is_zero() {
            if !self.help_one() {
                counter.park(HELP_POLL);
            }
        }
    }

    /// Run `f` on every item as jobs and return the results in input order (not completion
    /// order). An item whose job panicked or was cancelled yields `None`. Waits with helping, so
    /// it may be called from inside a job.
    pub fn map<T, R, F>(&self, priority: Priority, items: Vec<T>, f: F) -> Vec<Option<R>>
    where
        T: Send + 'static,
        R: Send + 'static,
        F: Fn(T) -> R + Send + Sync + 'static,
    {
        let slots: Arc<Mutex<Vec<Option<R>>>> =
            Arc::new(Mutex::new(items.iter().map(|_| None).collect()));
        let f = Arc::new(f);
        let counter = JobCounter::new();
        for (i, item) in items.into_iter().enumerate() {
            let (slots, f) = (Arc::clone(&slots), Arc::clone(&f));
            let _ = self.submit_counted(priority, &counter, move |_| {
                let r = f(item);
                slots.lock().unwrap_or_else(PoisonError::into_inner)[i] = Some(r);
            });
        }
        self.wait_counter(&counter);
        let mut guard = slots.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }

    /// Snapshot of the job counters.
    #[must_use]
    pub fn stats(&self) -> JobStats {
        let c = &self.shared.stats;
        let get = |a: &AtomicU64| a.load(AtomicOrdering::Relaxed);
        JobStats {
            submitted: get(&c.submitted),
            completed: get(&c.completed),
            cancelled: get(&c.cancelled),
            panicked: get(&c.panicked),
            helped: get(&c.helped),
        }
    }

    /// Pause workers (running jobs finish).
    pub fn pause(&self) {
        self.shared.lock().paused = true;
        self.shared.cv.notify_all();
    }

    /// Resume workers.
    pub fn resume(&self) {
        self.shared.lock().paused = false;
        self.shared.cv.notify_all();
    }

    /// Number of queued (not yet started) jobs.
    #[must_use]
    pub fn queued_len(&self) -> usize {
        self.shared.lock().heap.len()
    }

    /// Number of live worker threads.
    #[must_use]
    pub fn worker_count(&self) -> usize {
        self.workers.len()
    }

    /// Drain the queue and join all workers.
    pub fn shutdown(mut self) {
        self.stop(false);
    }

    fn stop(&mut self, cancel_queued: bool) {
        {
            let mut state = self.shared.lock();
            if cancel_queued {
                for e in &state.heap {
                    e.token.cancel();
                }
            }
            state.paused = false;
            state.shutting_down = true;
        }
        self.shared.cv.notify_all();
        for h in std::mem::take(&mut self.workers) {
            let _ = h.join();
        }
    }
}

impl Drop for JobSystem {
    fn drop(&mut self) {
        self.stop(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(p: Priority, seq: u64) -> Entry {
        let (tx, _rx) = crossbeam_channel::bounded(1);
        Entry {
            priority: p,
            seq,
            token: CancelToken::new(),
            job: Box::new(|_| {}),
            done: tx,
            _guard: None,
        }
    }

    #[test]
    fn entry_ordering() {
        let mut h = BinaryHeap::new();
        h.push(entry(Priority::Low, 0));
        h.push(entry(Priority::High, 2));
        h.push(entry(Priority::High, 1));
        h.push(entry(Priority::Critical, 3));
        let order: Vec<_> = std::iter::from_fn(|| h.pop().map(|e| e.seq)).collect();
        assert_eq!(order, vec![3, 1, 2, 0]);
    }

    #[test]
    fn builder_zero_workers() {
        assert!(matches!(
            JobSystem::builder().workers(0).build(),
            Err(JobError::ZeroWorkers)
        ));
    }

    #[test]
    fn submit_and_wait() {
        let sys = JobSystem::builder().workers(1).build().unwrap();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let h = sys.submit(Priority::Normal, move |_| {
            tx.send(42).unwrap();
        });
        assert_eq!(h.wait(), JobStatus::Completed);
        assert_eq!(rx.recv().unwrap(), 42);
        sys.shutdown();
    }
}
