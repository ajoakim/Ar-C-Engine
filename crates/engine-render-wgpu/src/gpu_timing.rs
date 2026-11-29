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
    /// Frame sequence number the slot holds results of, plus a caller tag (pass flags).
    seq: u64,
    tag: u32,
}

/// One decoded readback: timestamps in ticks, the frame sequence number and the caller tag.
pub(crate) struct Readback {
    pub(crate) ticks: Vec<u64>,
    pub(crate) tag: u32,
}

pub(crate) struct TsRing {
    slots: Vec<Slot>,
    count: u32,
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
                tag: 0,
            })
            .collect();
        Some(Self {
            slots,
            count,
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

    pub(crate) fn set(&self, slot: usize) -> &wgpu::QuerySet {
        &self.slots[slot].set
    }

    /// Resolve the slot's queries and copy them to its readback buffer (end of the encoder).
    pub(crate) fn finish(&mut self, slot: usize, tag: u32, encoder: &mut wgpu::CommandEncoder) {
        let s = &mut self.slots[slot];
        s.tag = tag;
        let bytes = u64::from(self.count) * 8;
        encoder.resolve_query_set(&s.set, 0..self.count, &s.resolve, 0);
        encoder.copy_buffer_to_buffer(&s.resolve, 0, &s.read, 0, bytes);
        s.state.store(PENDING, Ordering::Release);
    }

    /// Start mapping the slot after its encoder was submitted.
    pub(crate) fn after_submit(&mut self, slot: usize) {
        let s = &self.slots[slot];
        let state = s.state.clone();
        s.read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            state.store(if r.is_ok() { READY } else { IDLE }, Ordering::Release);
        });
    }

    /// Collect finished slots (the caller has polled the device) and return the newest result.
    pub(crate) fn collect(&mut self) -> Option<(&Readback, f32)> {
        for s in &self.slots {
            if s.state.load(Ordering::Acquire) != READY {
                continue;
            }
            let ticks: Vec<u64> = match s.read.slice(..).get_mapped_range() {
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
                self.newest = Some((s.seq, Readback { ticks, tag: s.tag }));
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
