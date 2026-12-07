//! Non-blocking GPU timestamp readback: a small ring of query sets whose results are mapped one
//! frame after they were recorded and collected by polling, never by waiting.
//!
//! The portable shape of GPU timing (pass-boundary timestamps via `timestamp_writes`): it needs
//! only `Features::TIMESTAMP_QUERY`, which is optional, so the ring is `None` on devices without
//! it and every consumer falls back to CPU timers.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const READY: u8 = 2;

/// Slots in flight. Three covers a frame being recorded, one executing and one being read.
pub(crate) const RING_SLOTS: usize = 3;

struct Slot {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// Frame sequence number the slot holds results of, plus the graph passes stamped into it:
    /// pass `k` owns queries `2k` (begin) and `2k+1` (end). Per slot, because the readback lags
    /// and the enabled passes change between frames.
    seq: u64,
    names: Vec<&'static str>,
}

/// One decoded readback: timestamps in ticks and the names of the passes they belong to.
pub(crate) struct Readback {
    pub(crate) ticks: Vec<u64>,
    pub(crate) names: Vec<&'static str>,
}

impl Readback {
    /// `(pass name, GPU milliseconds)` per stamped pass, in stamping order.
    pub(crate) fn pass_ms(&self, period_ns: f32) -> Vec<(&'static str, f64)> {
        self.names
            .iter()
            .enumerate()
            .map(|(k, n)| (*n, ticks_ms(&self.ticks, 2 * k, 2 * k + 1, period_ns)))
            .collect()
    }
}

/// Timestamp queries of a graph pass: the set and its begin and end query indices.
#[derive(Clone)]
pub(crate) struct PassTs {
    pub(crate) set: wgpu::QuerySet,
    pub(crate) begin: u32,
    pub(crate) end: u32,
}

impl PassTs {
    /// Write the begin stamp from an empty compute pass (for graph passes whose GPU work has no
    /// single first render pass to carry it).
    pub(crate) fn stamp_begin(&self, encoder: &mut wgpu::CommandEncoder) {
        self.stamp(encoder, "stamp-begin", Some(self.begin), None);
    }

    /// Write the end stamp from an empty compute pass.
    pub(crate) fn stamp_end(&self, encoder: &mut wgpu::CommandEncoder) {
        self.stamp(encoder, "stamp-end", None, Some(self.end));
    }

    fn stamp(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        begin: Option<u32>,
        end: Option<u32>,
    ) {
        drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(label),
            timestamp_writes: Some(wgpu::ComputePassTimestampWrites {
                query_set: &self.set,
                beginning_of_pass_write_index: begin,
                end_of_pass_write_index: end,
            }),
        }));
    }

    /// Timestamps for one GPU pass inside the graph pass: the first sub-pass writes the begin
    /// stamp and the last the end stamp, so the span covers the whole graph pass.
    pub(crate) fn writes(
        &self,
        first: bool,
        last: bool,
    ) -> Option<(&wgpu::QuerySet, Option<u32>, Option<u32>)> {
        (first || last).then(|| {
            (
                &self.set,
                first.then_some(self.begin),
                last.then_some(self.end),
            )
        })
    }
}

/// The stamps of one frame being recorded: hands out query pairs by graph pass name.
pub(crate) struct Stamps {
    set: Option<wgpu::QuerySet>,
    names: Vec<&'static str>,
}

impl Stamps {
    /// No timing (device without timestamp queries, or the ring is a frame behind).
    pub(crate) fn none() -> Self {
        Self {
            set: None,
            names: Vec::new(),
        }
    }

    /// A query pair for graph pass `name`, or `None` without timing or when the frame is full.
    /// Call only for passes that will record GPU work and write both stamps.
    pub(crate) fn pass(&mut self, name: &'static str) -> Option<PassTs> {
        let set = self.set.as_ref()?;
        if self.names.len() >= MAX_TIMED_PASSES {
            return None;
        }
        let begin = 2 * self.names.len() as u32;
        self.names.push(name);
        Some(PassTs {
            set: set.clone(),
            begin,
            end: begin + 1,
        })
    }

    pub(crate) fn into_names(self) -> Vec<&'static str> {
        self.names
    }
}

/// Graph passes and compute dispatches a frame can stamp (two queries each).
pub(crate) const MAX_TIMED_PASSES: usize = 48;

pub(crate) struct TsRing {
    slots: Vec<Slot>,
    period_ns: f32,
    next_seq: u64,
    /// Newest decoded result, kept so a poll that finds nothing new still has an answer.
    newest: Option<(u64, Readback)>,
}

impl TsRing {
    /// `None` when the device has no timestamp queries.
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        count: u32,
    ) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let bytes = u64::from(count) * 8;
        let slots = (0..RING_SLOTS)
            .map(|i| Slot {
                set: device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some(&format!("{label}-ts-{i}")),
                    ty: wgpu::QueryType::Timestamp,
                    count,
                }),
                resolve: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("{label}-ts-resolve-{i}")),
                    size: bytes,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                read: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("{label}-ts-read-{i}")),
                    size: bytes,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(IDLE)),
                seq: 0,
                names: Vec::new(),
            })
            .collect();
        Some(Self {
            slots,
            period_ns: queue.get_timestamp_period(),
            next_seq: 1,
            newest: None,
        })
    }

    /// A free slot to record this frame into, or `None` when the GPU is more than a ring behind
    /// (the frame is then simply not measured).
    pub(crate) fn begin_frame(&mut self) -> Option<usize> {
        let i = (self.next_seq as usize) % RING_SLOTS;
        if self.slots[i].state.load(Ordering::Acquire) != IDLE {
            return None;
        }
        self.slots[i].seq = self.next_seq;
        self.next_seq += 1;
        Some(i)
    }

    /// Stamp handle for the frame recorded into `slot`.
    pub(crate) fn stamps(&self, slot: usize) -> Stamps {
        Stamps {
            set: Some(self.slots[slot].set.clone()),
            names: Vec::new(),
        }
    }

    /// Resolve the stamped queries and copy them to the slot's readback buffer (end of the
    /// encoder). A frame that stamped nothing leaves the slot free.
    pub(crate) fn finish(
        &mut self,
        slot: usize,
        names: Vec<&'static str>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        if names.is_empty() {
            return false;
        }
        let n = (names.len() * 2) as u32;
        let s = &mut self.slots[slot];
        s.names = names;
        let bytes = u64::from(n) * 8;
        encoder.resolve_query_set(&s.set, 0..n, &s.resolve, 0);
        encoder.copy_buffer_to_buffer(&s.resolve, 0, &s.read, 0, bytes);
        s.state.store(PENDING, Ordering::Release);
        true
    }

    /// Start mapping the slot after its encoder was submitted.
    pub(crate) fn after_submit(&mut self, slot: usize) {
        let s = &self.slots[slot];
        let state = s.state.clone();
        s.read
            .slice(..(s.names.len() * 16) as u64)
            .map_async(wgpu::MapMode::Read, move |r| {
                state.store(if r.is_ok() { READY } else { IDLE }, Ordering::Release);
            });
    }

    /// Collect finished slots (the caller has polled the device) and return the newest result.
    pub(crate) fn collect(&mut self) -> Option<(&Readback, f32)> {
        for s in &self.slots {
            if s.state.load(Ordering::Acquire) != READY {
                continue;
            }
            let ticks: Vec<u64> = match s
                .read
                .slice(..(s.names.len() * 16) as u64)
                .get_mapped_range()
            {
                Ok(view) => view
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|c| u64::from_le_bytes(*c))
                    .collect(),
                Err(_) => Vec::new(),
            };
            s.read.unmap();
            s.state.store(IDLE, Ordering::Release);
            if !ticks.is_empty() && self.newest.as_ref().is_none_or(|(q, _)| s.seq > *q) {
                self.newest = Some((
                    s.seq,
                    Readback {
                        ticks,
                        names: s.names.clone(),
                    },
                ));
            }
        }
        let p = self.period_ns;
        self.newest.as_ref().map(|(_, r)| (r, p))
    }

    /// Whether every recorded slot has been collected (tests and blocking readers).
    pub(crate) fn any_pending(&self) -> bool {
        self.slots
            .iter()
            .any(|s| s.state.load(Ordering::Acquire) != IDLE)
    }
}

/// Milliseconds between two ticks.
pub(crate) fn ticks_ms(ticks: &[u64], a: usize, b: usize, period_ns: f32) -> f64 {
    ticks[b].saturating_sub(ticks[a]) as f64 * f64::from(period_ns) * 1.0e-6
}
