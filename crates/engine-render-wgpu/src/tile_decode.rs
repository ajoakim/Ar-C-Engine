//! GPU decode of quantised tile payloads into resident slots (Phase 29, ADR-0044): the decode
//! kernel on the Phase 23 framework and a slot store that keeps the decoded samples in a few
//! storage buffers under a byte budget. The slot bookkeeping is `engine_render::SlotTable`
//! (pure CPU), the CPU twin of the kernel is `engine_render::decode_tile_payload`. Nothing here
//! knows what a sample means: heights, a colour channel or anything else.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use engine_render::{
    GpuCapabilities, RenderError, SlotConfig, SlotDenied, SlotTable, TILE_DECODE_WORKGROUP,
    TileMode, parse_tile_payload,
};

use crate::compute::{Binding, BufferPool, Kernel, KernelCache};
use crate::gpu_timing::ticks_ms;

/// Name of the decode dispatch in timing lists.
pub const TILE_DECODE_DISPATCH: &str = "dispatch:tile_decode";
/// What is shown when the adapter has no timestamp queries.
pub const CPU_TIMER_NOTICE: &str = "timing: CPU timers (no timestamp queries)";
/// Default array limit: the 256 layers of a texture array, kept for buffer ranges too so the
/// store behaves the same whichever backing is used.
pub const DEFAULT_ARRAY_SLOTS: u32 = 256;

const SHADER: &str = include_str!("shaders/tile_decode.wgsl");

/// Sizing of a [`TileStore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileStoreConfig {
    /// Nodes per tile edge; every payload of the store has it.
    pub nodes: u32,
    /// Most bytes of decoded samples that may be resident.
    pub byte_budget: u64,
    /// New tiles decoded per frame.
    pub uploads_per_frame: u32,
    /// Slots per array, at most [`DEFAULT_ARRAY_SLOTS`] by default; lowered further by the
    /// device's storage binding limit. A smaller value forces the store to span more arrays.
    pub max_array_slots: u32,
}

/// Time of one kernel family, never blocking to obtain.
#[derive(Debug, Clone, PartialEq)]
pub struct KernelTiming {
    /// Dispatch name, for example [`TILE_DECODE_DISPATCH`].
    pub name: &'static str,
    /// Milliseconds.
    pub ms: f64,
    /// True for GPU timestamps; false for CPU encode time.
    pub gpu: bool,
    /// Set when `gpu` is false: the visible notice that the numbers are CPU timers.
    pub notice: Option<&'static str>,
}

/// What one [`TileStore`] upload did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TileUploadReport {
    /// Tiles decoded into a fresh slot.
    pub decoded: u32,
    /// Tiles that were already resident.
    pub resident: u32,
    /// Keys that lost their slot.
    pub evicted: Vec<u64>,
    /// Keys the store could not take now (no free slot or the frame cap); retry later.
    pub denied: Vec<(u64, SlotDenied)>,
    /// Keys whose payload is invalid or of another size; never retry.
    pub rejected: Vec<u64>,
}

/// Residency numbers for the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileStoreStats {
    /// Tiles resident.
    pub tiles: usize,
    /// Bytes held by them (never above `byte_budget`).
    pub resident_bytes: u64,
    /// The budget.
    pub byte_budget: u64,
    /// Arrays the budget spans.
    pub arrays: u32,
    /// Slots evicted so far.
    pub evictions: u64,
}

/// Outcome of a standalone decode run.
#[derive(Debug, Default)]
pub struct TileDecodeRun {
    /// Decoded samples of each payload.
    pub tiles: Vec<Result<Vec<f32>, engine_render::TilePayloadError>>,
    /// The dispatch time (GPU timestamps, or CPU timers with their notice).
    pub timing: Option<KernelTiming>,
    /// Wall time of record, submit, wait and readback in milliseconds.
    pub wall_ms: f64,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DescData {
    word_offset: u32,
    nodes: u32,
    mode: u32,
    out_offset: u32,
    base: f32,
    scale: f32,
    pad: [u32; 2],
}

struct PendingTiming {
    read: wgpu::Buffer,
    state: Arc<AtomicU8>,
    pairs: u32,
}

/// Decoded samples of many tiles in slots of a few storage buffers.
pub(crate) struct TileStore {
    nodes: u32,
    slot_bytes: u64,
    table: SlotTable<u64>,
    arrays: Vec<Option<wgpu::Buffer>>,
    kernel: Arc<Kernel>,
    pending: Option<PendingTiming>,
    last: Option<KernelTiming>,
}

impl TileStore {
    pub(crate) fn supported(caps: &GpuCapabilities) -> bool {
        engine_render::TileDecodeWorkload::kernel_supported(caps)
    }

    pub(crate) fn new(
        device: &wgpu::Device,
        cache: &mut KernelCache,
        cfg: TileStoreConfig,
    ) -> Result<Self, RenderError> {
        let n = u64::from(cfg.nodes);
        if !(engine_render::TILE_MIN_NODES..=engine_render::TILE_MAX_NODES).contains(&cfg.nodes) {
            return Err(RenderError::Backend(
                "tile store: node count out of range".into(),
            ));
        }
        let slot_bytes = n * n * 4;
        let limits = device.limits();
        let per_binding = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size)
            / slot_bytes;
        let per_array = per_binding
            .min(u64::from(cfg.max_array_slots))
            .min(u64::from(u32::MAX));
        if per_array == 0 {
            return Err(RenderError::Backend(
                "tile store: one tile exceeds the storage binding limit".into(),
            ));
        }
        let table = SlotTable::new(SlotConfig {
            slot_bytes,
            byte_budget: cfg.byte_budget,
            max_slots_per_array: per_array as u32,
            uploads_per_frame: cfg.uploads_per_frame,
        })
        .map_err(|e| RenderError::Backend(format!("tile store: {e}")))?;
        let kernel = cache.get(
            device,
            "tile_decode",
            SHADER,
            &[
                Binding::StorageRead,
                Binding::StorageRead,
                Binding::StorageReadWrite,
            ],
        );
        let arrays = (0..table.array_count()).map(|_| None).collect();
        Ok(Self {
            nodes: cfg.nodes,
            slot_bytes,
            table,
            arrays,
            kernel,
            pending: None,
            last: None,
        })
    }

    pub(crate) fn begin_frame(&mut self) {
        self.table.begin_frame();
    }

    pub(crate) fn pin(&mut self, key: u64) -> bool {
        self.table.pin(&key)
    }

    pub(crate) fn unpin(&mut self, key: u64) {
        self.table.unpin(&key);
    }

    pub(crate) fn stats(&self, byte_budget: u64) -> TileStoreStats {
        TileStoreStats {
            tiles: self.table.len(),
            resident_bytes: self.table.resident_bytes(),
            byte_budget,
            arrays: self.table.array_count(),
            evictions: self.table.evictions(),
        }
    }

    /// Decodes the payloads of `items` that are not resident into their slots with one dispatch
    /// per touched array, in one submit. Never waits; `timed` writes a timestamp pair per
    /// dispatch (read later by [`TileStore::poll_timing`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pool: &mut BufferPool,
        items: &[(u64, &[u8])],
        timed: bool,
    ) -> TileUploadReport {
        let started = std::time::Instant::now();
        let mut report = TileUploadReport::default();
        type Job<'a> = (DescData, &'a [u8]);
        let mut jobs: BTreeMap<u32, Vec<Job<'_>>> = BTreeMap::new();
        for &(key, bytes) in items {
            let Ok((h, data)) = parse_tile_payload(bytes) else {
                report.rejected.push(key);
                continue;
            };
            if h.nodes != self.nodes {
                report.rejected.push(key);
                continue;
            }
            match self.table.acquire(&key) {
                Ok(g) if !g.fresh => report.resident += 1,
                Ok(g) => {
                    report.decoded += 1;
                    report.evicted.extend(g.evicted);
                    jobs.entry(g.slot.array).or_default().push((
                        DescData {
                            word_offset: 0,
                            nodes: h.nodes,
                            mode: if h.mode == TileMode::Absolute { 0 } else { 1 },
                            out_offset: g.slot.index * self.nodes * self.nodes,
                            base: h.base,
                            scale: h.scale,
                            pad: [0; 2],
                        },
                        data,
                    ));
                }
                Err(d) => report.denied.push((key, d)),
            }
        }
        if jobs.is_empty() {
            return report;
        }
        let want_ts = timed && self.pending.is_none();
        let pairs = jobs.len() as u32;
        let set = want_ts.then(|| {
            device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("tile-decode"),
                ty: wgpu::QueryType::Timestamp,
                count: pairs * 2,
            })
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("tile-decode"),
        });
        let mut scratch = Vec::new();
        let slot_bytes = self.slot_bytes;
        for (pair, (array, list)) in jobs.iter_mut().enumerate() {
            let slots = self.table.slots_in_array(*array);
            let out = self.arrays[*array as usize].get_or_insert_with(|| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("tile-slots"),
                    size: u64::from(slots) * slot_bytes,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                })
            });
            let mut words: Vec<u32> = Vec::new();
            for (desc, data) in list.iter_mut() {
                desc.word_offset = words.len() as u32;
                words.extend(
                    data.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| u32::from_le_bytes(*c)),
                );
            }
            let descs: Vec<DescData> = list.iter().map(|j| j.0).collect();
            let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
            let dbuf = pool.acquire(device, "tile-descs", (descs.len() * 32) as u64, usage);
            let wbuf = pool.acquire(device, "tile-words", (words.len() * 4) as u64, usage);
            queue.write_buffer(&dbuf, 0, bytemuck::cast_slice(&descs));
            queue.write_buffer(&wbuf, 0, bytemuck::cast_slice(&words));
            let group = self.kernel.bind(device, &[&dbuf, &wbuf, &*out]);
            let p = pair as u32 * 2;
            self.kernel.dispatch(
                &mut encoder,
                &group,
                [
                    self.nodes.div_ceil(TILE_DECODE_WORKGROUP),
                    descs.len() as u32,
                    1,
                ],
                set.as_ref().map(|s| (s, p, p + 1)),
            );
            scratch.push(dbuf);
            scratch.push(wbuf);
        }
        let ts_read = set.as_ref().map(|s| {
            let bytes = u64::from(pairs) * 16;
            let resolve = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tile-decode-resolve"),
                size: bytes,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let read = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tile-decode-ts"),
                size: bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.resolve_query_set(s, 0..pairs * 2, &resolve, 0);
            encoder.copy_buffer_to_buffer(&resolve, 0, &read, 0, bytes);
            read
        });
        queue.submit(Some(encoder.finish()));
        for b in scratch {
            pool.release(b);
        }
        if let Some(read) = ts_read {
            let state = Arc::new(AtomicU8::new(0));
            let s = state.clone();
            read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                s.store(if r.is_ok() { 2 } else { 3 }, Ordering::Release);
            });
            self.pending = Some(PendingTiming { read, state, pairs });
        } else if !timed {
            self.last = Some(KernelTiming {
                name: TILE_DECODE_DISPATCH,
                ms: started.elapsed().as_secs_f64() * 1000.0,
                gpu: false,
                notice: Some(CPU_TIMER_NOTICE),
            });
        }
        report
    }

    /// The newest finished timing, collected without waiting (a non-blocking device poll).
    pub(crate) fn poll_timing(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Option<KernelTiming> {
        if let Some(p) = &self.pending {
            let _ = device.poll(wgpu::PollType::Poll);
            match p.state.load(Ordering::Acquire) {
                2 => {
                    let ticks: Vec<u64> = p
                        .read
                        .slice(..)
                        .get_mapped_range()
                        .map(|v| {
                            v.as_chunks::<8>()
                                .0
                                .iter()
                                .map(|c| u64::from_le_bytes(*c))
                                .collect()
                        })
                        .unwrap_or_default();
                    p.read.unmap();
                    let period = queue.get_timestamp_period();
                    let ms = (0..p.pairs as usize)
                        .filter(|k| ticks.len() > k * 2 + 1)
                        .map(|k| ticks_ms(&ticks, k * 2, k * 2 + 1, period))
                        .sum();
                    self.last = Some(KernelTiming {
                        name: TILE_DECODE_DISPATCH,
                        ms,
                        gpu: true,
                        notice: None,
                    });
                    self.pending = None;
                }
                3 => self.pending = None,
                _ => {}
            }
        }
        self.last.clone()
    }

    /// Copies the decoded samples of `key` back (tests, the benchmark and debug dumps only;
    /// blocks until the GPU is done).
    pub(crate) fn read(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
    ) -> Result<Option<Vec<f32>>, RenderError> {
        let Some(slot) = self.table.get(&key) else {
            return Ok(None);
        };
        let Some(Some(array)) = self.arrays.get(slot.array as usize) else {
            return Ok(None);
        };
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tile-slot-read"),
            size: self.slot_bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("tile-slot-read"),
        });
        encoder.copy_buffer_to_buffer(
            array,
            u64::from(slot.index) * self.slot_bytes,
            &read,
            0,
            self.slot_bytes,
        );
        queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(|e| RenderError::Backend(e.to_string()))?;
        rx.recv()
            .map_err(|e| RenderError::Backend(e.to_string()))?
            .map_err(|e| RenderError::Backend(e.to_string()))?;
        let out = read
            .slice(..)
            .get_mapped_range()
            .map_err(|e| RenderError::Backend(e.to_string()))?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect();
        Ok(Some(out))
    }
}
