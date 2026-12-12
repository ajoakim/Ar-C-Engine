//! In-process span ring: a bounded record of recently closed `tracing` spans (name, depth,
//! thread, start, duration), aggregated into a call tree for the profiler panel.
//!
//! Off by default. While disabled the layer costs one relaxed atomic load per span event and
//! stores nothing. Spans are timed from enter to exit on the thread that ran them, so a job on
//! a worker thread is its own root. No export format: this is a panel, not Tracy.

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use tracing::Id;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

/// Records kept by [`SpanProfiler::global`].
pub const DEFAULT_CAPACITY: usize = 8192;

/// One closed span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanRecord {
    pub name: &'static str,
    /// Number of ancestors when the span ran.
    pub depth: u16,
    /// Small per-process thread number (assigned on first use).
    pub thread: u32,
    /// Nanoseconds from the first recorded span of the process to this span's enter.
    pub start_ns: u64,
    pub dur_ns: u64,
}

/// One row of the aggregated call tree (same name under the same parent, summed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanLine {
    /// Depth in the aggregated tree (0 = root).
    pub depth: u16,
    pub name: &'static str,
    pub thread: u32,
    pub count: u32,
    pub total_ns: u64,
    /// `total_ns` minus the time of the direct children.
    pub self_ns: u64,
}

#[derive(Default)]
struct Ring {
    cap: usize,
    buf: VecDeque<SpanRecord>,
    dropped: u64,
}

impl Ring {
    fn push(&mut self, r: SpanRecord) {
        if self.buf.len() >= self.cap.max(1) {
            self.buf.pop_front();
            self.dropped += 1;
        }
        self.buf.push_back(r);
    }
}

struct Inner {
    enabled: AtomicBool,
    ring: Mutex<Ring>,
    epoch: OnceLock<Instant>,
}

/// Shared handle onto a span ring; clone it freely. The layer from [`SpanProfiler::layer`] fills
/// it, [`SpanProfiler::lines`] reads it.
#[derive(Clone)]
pub struct SpanProfiler {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for SpanProfiler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpanProfiler")
            .field("enabled", &self.enabled())
            .finish_non_exhaustive()
    }
}

impl SpanProfiler {
    /// A disabled ring holding at most `capacity` records (at least 1).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            inner: Arc::new(Inner {
                enabled: AtomicBool::new(false),
                ring: Mutex::new(Ring {
                    cap: capacity.max(1),
                    ..Ring::default()
                }),
                epoch: OnceLock::new(),
            }),
        }
    }

    /// The process-wide ring that [`crate::init`] attaches (`ARC_PROFILER=1` enables it).
    #[must_use]
    pub fn global() -> &'static Self {
        static G: OnceLock<SpanProfiler> = OnceLock::new();
        G.get_or_init(|| Self::new(DEFAULT_CAPACITY))
    }

    fn ring(&self) -> MutexGuard<'_, Ring> {
        self.inner
            .ring
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Start or stop recording. Stopping keeps what was recorded.
    pub fn set_enabled(&self, on: bool) {
        self.inner.enabled.store(on, Ordering::Relaxed);
    }

    #[must_use]
    pub fn enabled(&self) -> bool {
        self.inner.enabled.load(Ordering::Relaxed)
    }

    /// Drop all records.
    pub fn clear(&self) {
        let mut r = self.ring();
        r.buf.clear();
        r.dropped = 0;
    }

    /// Records evicted because the ring was full.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.ring().dropped
    }

    /// Copy of the ring, oldest first (close order).
    #[must_use]
    pub fn records(&self) -> Vec<SpanRecord> {
        self.ring().buf.iter().copied().collect()
    }

    /// The ring as an aggregated call tree.
    #[must_use]
    pub fn lines(&self) -> Vec<SpanLine> {
        aggregate(&self.records())
    }

    /// The `tracing_subscriber` layer that fills this ring.
    #[must_use]
    pub fn layer(&self) -> SpanRingLayer {
        SpanRingLayer { p: self.clone() }
    }

    /// A registry with only this ring's layer, for `tracing::subscriber::with_default` in tests
    /// and headless tools.
    #[must_use]
    pub fn subscriber(&self) -> impl tracing::Subscriber + Send + Sync + 'static {
        use tracing_subscriber::layer::SubscriberExt;
        tracing_subscriber::registry().with(self.layer())
    }
}

fn thread_number() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    thread_local! { static ID: u32 = NEXT.fetch_add(1, Ordering::Relaxed); }
    ID.with(|i| *i)
}

struct Entered(Instant);

/// Layer that records every enabled span into a [`SpanProfiler`] ring.
pub struct SpanRingLayer {
    p: SpanProfiler,
}

impl<S> Layer<S> for SpanRingLayer
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_enter(&self, id: &Id, ctx: Context<'_, S>) {
        if !self.p.enabled() {
            return;
        }
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().replace(Entered(Instant::now()));
        }
    }

    fn on_exit(&self, id: &Id, ctx: Context<'_, S>) {
        if !self.p.enabled() {
            return;
        }
        let Some(span) = ctx.span(id) else { return };
        let Some(Entered(start)) = span.extensions_mut().remove::<Entered>() else {
            return;
        };
        let dur = start.elapsed();
        let epoch = *self.p.inner.epoch.get_or_init(|| start);
        let rec = SpanRecord {
            name: span.metadata().name(),
            depth: u16::try_from(span.scope().count() - 1).unwrap_or(u16::MAX),
            thread: thread_number(),
            start_ns: u64::try_from(start.saturating_duration_since(epoch).as_nanos())
                .unwrap_or(u64::MAX),
            dur_ns: u64::try_from(dur.as_nanos()).unwrap_or(u64::MAX),
        };
        self.p.ring().push(rec);
    }
}

/// Aggregate records into a preorder call tree: per thread, spans with the same name under the
/// same parent are summed; siblings are sorted by total time (largest first). A record whose
/// parent was evicted from the ring attaches to the nearest shallower record that is still there,
/// or becomes a root.
#[must_use]
pub fn aggregate(records: &[SpanRecord]) -> Vec<SpanLine> {
    struct Node {
        name: &'static str,
        thread: u32,
        count: u32,
        total: u64,
        children: Vec<usize>,
        by_name: BTreeMap<&'static str, usize>,
    }
    let new = |name, thread| Node {
        name,
        thread,
        count: 0,
        total: 0,
        children: Vec::new(),
        by_name: BTreeMap::new(),
    };
    let mut sorted = records.to_vec();
    sorted.sort_by_key(|r| (r.thread, r.start_ns, r.depth));
    let mut nodes: Vec<Node> = Vec::new();
    let mut roots: BTreeMap<(u32, &'static str), usize> = BTreeMap::new();
    // (record depth, node index) of the open ancestors on the current thread
    let mut stack: Vec<(u16, usize)> = Vec::new();
    let mut thread = None;
    for r in &sorted {
        if thread != Some(r.thread) {
            thread = Some(r.thread);
            stack.clear();
        }
        while stack.last().is_some_and(|&(d, _)| d >= r.depth) {
            stack.pop();
        }
        let existing = match stack.last() {
            Some(&(_, p)) => nodes[p].by_name.get(r.name).copied(),
            None => roots.get(&(r.thread, r.name)).copied(),
        };
        let idx = existing.unwrap_or_else(|| {
            nodes.push(new(r.name, r.thread));
            let i = nodes.len() - 1;
            match stack.last() {
                Some(&(_, p)) => {
                    nodes[p].by_name.insert(r.name, i);
                    nodes[p].children.push(i);
                }
                None => {
                    roots.insert((r.thread, r.name), i);
                }
            }
            i
        });
        nodes[idx].count += 1;
        nodes[idx].total = nodes[idx].total.saturating_add(r.dur_ns);
        stack.push((r.depth, idx));
    }
    let mut order: Vec<usize> = roots.values().copied().collect();
    order.sort_by_key(|&i| (nodes[i].thread, std::cmp::Reverse(nodes[i].total)));
    let mut out = Vec::with_capacity(nodes.len());
    fn walk(nodes: &[Node], i: usize, depth: u16, out: &mut Vec<SpanLine>) {
        let n = &nodes[i];
        let kids: u64 = n.children.iter().map(|&c| nodes[c].total).sum();
        out.push(SpanLine {
            depth,
            name: n.name,
            thread: n.thread,
            count: n.count,
            total_ns: n.total,
            self_ns: n.total.saturating_sub(kids),
        });
        let mut c = n.children.clone();
        c.sort_by_key(|&k| std::cmp::Reverse(nodes[k].total));
        for k in c {
            walk(nodes, k, depth.saturating_add(1), out);
        }
    }
    for i in order {
        walk(&nodes, i, 0, &mut out);
    }
    out
}

/// Whether the environment asks for the profiler (`ARC_PROFILER=1`).
#[must_use]
pub fn env_enabled() -> bool {
    std::env::var("ARC_PROFILER").is_ok_and(|v| v == "1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing::info_span;
    use tracing_subscriber::layer::SubscriberExt;

    fn run(p: &SpanProfiler, f: impl FnOnce()) {
        let sub = tracing_subscriber::registry().with(p.layer());
        tracing::subscriber::with_default(sub, f);
    }

    #[test]
    fn disabled_records_nothing() {
        let p = SpanProfiler::new(16);
        run(&p, || {
            let _s = info_span!("a").entered();
        });
        assert!(p.records().is_empty());
    }

    #[test]
    fn nesting_depth_and_aggregation() {
        let p = SpanProfiler::new(64);
        p.set_enabled(true);
        run(&p, || {
            for _ in 0..3 {
                let _f = info_span!("frame").entered();
                {
                    let _a = info_span!("update").entered();
                    let _b = info_span!("job").entered();
                }
                let _r = info_span!("render").entered();
            }
        });
        let recs = p.records();
        assert_eq!(recs.len(), 12);
        assert_eq!(
            recs.iter().find(|r| r.name == "job").map(|r| r.depth),
            Some(2)
        );
        let lines = p.lines();
        let names: Vec<_> = lines.iter().map(|l| (l.depth, l.name, l.count)).collect();
        assert_eq!(lines[0].name, "frame");
        assert_eq!(lines[0].count, 3);
        assert_eq!(names.len(), 4);
        assert!(names.contains(&(1, "update", 3)));
        assert!(names.contains(&(2, "job", 3)));
        assert!(names.contains(&(1, "render", 3)));
        let frame = lines[0];
        let kids: u64 = lines
            .iter()
            .filter(|l| l.depth == 1)
            .map(|l| l.total_ns)
            .sum();
        assert_eq!(frame.self_ns, frame.total_ns.saturating_sub(kids));
        assert!(frame.total_ns >= kids);
    }

    #[test]
    fn ring_is_bounded_and_keeps_newest() {
        let p = SpanProfiler::new(4);
        p.set_enabled(true);
        run(&p, || {
            for _ in 0..10 {
                let _s = info_span!("s").entered();
            }
        });
        assert_eq!(p.records().len(), 4);
        assert_eq!(p.dropped(), 6);
        p.clear();
        assert!(p.records().is_empty() && p.dropped() == 0);
    }

    #[test]
    fn threads_are_separate_roots() {
        let p = SpanProfiler::new(64);
        p.set_enabled(true);
        let sub = std::sync::Arc::new(tracing_subscriber::registry().with(p.layer()));
        let d = tracing::Dispatch::new(sub);
        let d2 = d.clone();
        tracing::dispatcher::with_default(&d, || {
            let _m = info_span!("main").entered();
            std::thread::spawn(move || {
                tracing::dispatcher::with_default(&d2, || {
                    let _j = info_span!("worker").entered();
                });
            })
            .join()
            .unwrap();
        });
        let lines = p.lines();
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.depth == 0));
        assert_ne!(lines[0].thread, lines[1].thread);
    }

    #[test]
    fn evicted_parent_makes_a_root() {
        let r = |name, depth, start_ns| SpanRecord {
            name,
            depth,
            thread: 0,
            start_ns,
            dur_ns: 5,
        };
        let lines = aggregate(&[r("child", 1, 10)]);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].depth, 0);
        assert!(aggregate(&[]).is_empty());
    }

    #[test]
    fn stopping_keeps_records() {
        let p = SpanProfiler::new(8);
        p.set_enabled(true);
        run(&p, || {
            let _s = info_span!("x").entered();
        });
        p.set_enabled(false);
        run(&p, || {
            let _s = info_span!("y").entered();
        });
        assert_eq!(p.records().len(), 1);
    }
}
