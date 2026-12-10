//! Budgeted, non-blocking promotion of GPU-produced tiles (Phase 32, ADR-0047).
//!
//! [`PromotionQueue`] is the pure bookkeeping behind "a tile is drawn from its GPU result only
//! when that result is ready": keys are requested, taken in budgeted batches, submitted under a
//! fence, polled without waiting and promoted when the fence says ready. Until then (and after
//! any failure, cancellation or device loss) the caller keeps drawing the CPU tile. Nothing here
//! touches a GPU type or a clock; frames are plain counters.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::error::RenderError;
use crate::handles::BufferId;
use crate::program::{ProgramBuffer, ProgramPass, ResidentStats};

/// Handle of one submission whose completion can be polled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FenceId(pub u64);

/// Completion state of a fence, obtained without waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FenceState {
    /// The GPU has not finished the submission yet.
    Pending,
    /// The submission finished; its outputs may be bound.
    Ready,
    /// The submission failed or was dropped; the CPU result stays.
    Failed,
    /// The device is lost; everything falls back to the CPU.
    Lost,
}

/// Runtime settings of the stage (defaults recorded in ADR-0047).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageBudget {
    /// Tiles per submitted batch.
    pub batch: u32,
    /// Batches allowed in flight at once.
    pub in_flight: u32,
    /// Input bytes submitted per frame.
    pub submit_bytes_per_frame: u64,
    /// Bytes of kept GPU outputs (resident plus in flight).
    pub resident_bytes: u64,
}

impl Default for StageBudget {
    fn default() -> Self {
        Self {
            batch: DEFAULT_BATCH,
            in_flight: 2,
            submit_bytes_per_frame: DEFAULT_SUBMIT_BYTES,
            resident_bytes: 64 * 1024 * 1024,
        }
    }
}

/// Default tiles per batch.
pub const DEFAULT_BATCH: u32 = 4;
/// Default input bytes per frame.
pub const DEFAULT_SUBMIT_BYTES: u64 = 1024 * 1024;

/// Where a GPU stream is copied inside an interleaved vertex buffer: `count` vertices, each
/// receiving `comps` consecutive f32 from the kept stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScatterSpec {
    /// Vertices written.
    pub count: u32,
    /// Floats copied per vertex (3 for position or normal).
    pub comps: u32,
    /// Destination stride in f32 words.
    pub dst_stride: u32,
    /// Destination offset in f32 words.
    pub dst_offset: u32,
    /// Source stride in f32 words.
    pub src_stride: u32,
    /// Source offset in f32 words.
    pub src_offset: u32,
}

/// Where the texels of a kept packed-RGBA8 tile go inside an interleaved vertex buffer: the
/// `(cells + 1)^2` vertices of a row-major grid each take the rgb bytes of the nearest texel of a
/// `tile`-texel square tile, and keep their own alpha byte (Phase 33, ADR-0048).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackScatterSpec {
    /// Cells per grid edge; the grid has `(cells + 1)^2` vertices.
    pub cells: u32,
    /// Texels per tile edge (at least 2).
    pub tile: u32,
    /// Word offset of the tile in the kept stream (one RGBA8 word per texel).
    pub src_offset: u32,
    /// Destination stride in 32-bit words.
    pub dst_stride: u32,
    /// Destination offset in words of the `Unorm8x4` attribute that receives the rgb bytes.
    pub dst_offset: u32,
}

impl PackScatterSpec {
    /// Vertices written.
    #[must_use]
    pub fn count(&self) -> u32 {
        (self.cells + 1) * (self.cells + 1)
    }
}

/// The CPU twin of the pack-scatter kernel: writes the rgb bytes of the nearest tile texel of
/// each grid vertex into `dst` (words of the interleaved vertex buffer), keeping the high byte
/// of each destination word. Integer arithmetic only, so the GPU result is bit identical.
///
/// # Errors
/// When the spec is degenerate or a range does not fit.
pub fn pack_scatter_cpu(
    tile: &[u32],
    dst: &mut [u32],
    spec: PackScatterSpec,
) -> Result<(), &'static str> {
    if spec.cells == 0 || spec.tile < 2 {
        return Err("pack scatter needs cells and a tile of at least 2 texels");
    }
    let n1 = spec.cells + 1;
    let last_dst = u64::from(n1 * n1 - 1) * u64::from(spec.dst_stride) + u64::from(spec.dst_offset);
    let last_src = u64::from(spec.src_offset) + u64::from(spec.tile) * u64::from(spec.tile);
    if last_dst >= dst.len() as u64 || last_src > tile.len() as u64 {
        return Err("pack scatter range exceeds a buffer");
    }
    for v in 0..n1 * n1 {
        let (i, j) = (v % n1, v / n1);
        let tx = (2 * i * (spec.tile - 1) + spec.cells) / (2 * spec.cells);
        let ty = (2 * j * (spec.tile - 1) + spec.cells) / (2 * spec.cells);
        let s = tile[(spec.src_offset + ty * spec.tile + tx) as usize];
        let d = &mut dst[(spec.dst_offset + v * spec.dst_stride) as usize];
        *d = (*d & 0xFF00_0000) | (s & 0x00FF_FFFF);
    }
    Ok(())
}

/// The kept-output compute surface a backend offers to a streaming stage. Every method returns
/// without waiting for the GPU.
pub trait ComputeHost {
    /// Whether programs with up to `storage_buffers` bindings can run.
    fn supports(&self, storage_buffers: u32) -> bool;
    /// Submits the passes under `key`, keeps the buffers listed in `keep` and returns the fence of
    /// the submission. `name` labels its timing.
    ///
    /// # Errors
    /// Fails when unsupported, over the residency budget or invalid.
    fn submit(
        &mut self,
        key: u64,
        name: &'static str,
        bufs: &[ProgramBuffer<'_>],
        passes: &[ProgramPass],
        keep: &[usize],
    ) -> Result<FenceId, RenderError>;
    /// Completion of a fence, polled without waiting.
    fn fence(&mut self, id: FenceId) -> FenceState;
    /// Copies kept buffer `index` of `key` into the interleaved vertex buffer `dst` on the GPU.
    ///
    /// # Errors
    /// Fails when the kept buffer or the destination is missing or the ranges do not fit.
    fn scatter(
        &mut self,
        key: u64,
        index: usize,
        dst: BufferId,
        spec: ScatterSpec,
    ) -> Result<(), RenderError>;
    /// Writes the rgb bytes of kept packed-RGBA8 tile `index` of `key` into the `Unorm8x4`
    /// attribute of the grid vertices of `dst` on the GPU, keeping each alpha byte. The default
    /// refuses, so a host without the kernel leaves the CPU colours on screen.
    ///
    /// # Errors
    /// Fails when unsupported, the kept buffer or the destination is missing or a range does not
    /// fit.
    fn scatter_pack(
        &mut self,
        _key: u64,
        _index: usize,
        _dst: BufferId,
        _spec: PackScatterSpec,
    ) -> Result<(), RenderError> {
        Err(RenderError::Backend(
            "this compute host has no pack scatter".into(),
        ))
    }
    /// Frees the kept outputs of `key`.
    fn release(&mut self, key: u64) -> bool;
    /// Sets the byte budget of kept outputs.
    fn set_budget(&mut self, bytes: u64);
    /// Kept output bytes and sets.
    fn resident(&self) -> ResidentStats;
    /// Compiles the pipelines of `programs` (and the scatter kernel) now, so the first batch does
    /// not stall a frame on shader compilation. Call while loading; the default does nothing.
    fn prepare(&mut self, _programs: &[&'static crate::program::ComputeProgram]) {}
    /// Waits for the GPU that the host had to perform since creation (must stay 0 on the render
    /// path; blocking tool APIs count here).
    fn blocking_waits(&self) -> u64;
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    bytes: u64,
    requested: u64,
}

#[derive(Debug)]
struct Flight<K> {
    /// `None` while the batch is being built (taken, not yet submitted).
    fence: Option<FenceId>,
    keys: Vec<(K, Entry)>,
}

/// Result of [`PromotionQueue::take`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Take<K> {
    /// Keys to submit now (one batch).
    pub keys: Vec<K>,
    /// Promoted keys evicted to stay within the residency budget; the caller releases them.
    pub evict: Vec<K>,
}

/// Result of [`PromotionQueue::poll`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Polled<K> {
    /// Keys whose GPU result is ready: promote them.
    pub ready: Vec<K>,
    /// Keys cancelled while in flight (release their outputs, do not promote).
    pub dropped: Vec<K>,
    /// Keys that fell back to the CPU tile.
    pub failed: Vec<K>,
}

/// Counters of a queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PromotionStats {
    /// Tiles promoted.
    pub promoted: u64,
    /// Tiles that stayed on the CPU after a failure or device loss.
    pub fallbacks: u64,
    /// Tiles cancelled before promotion.
    pub cancelled: u64,
    /// Promoted tiles evicted under pressure.
    pub evicted: u64,
    /// Bytes resident now (promoted plus in flight).
    pub resident_bytes: u64,
    /// Peak of `resident_bytes`.
    pub peak_resident_bytes: u64,
    /// Keys waiting for a batch.
    pub queued: u32,
    /// Batches in flight.
    pub in_flight: u32,
    /// The device was lost: the stage is off for good.
    pub lost: bool,
}

/// Budgeted promotion queue over keys `K`.
#[derive(Debug)]
pub struct PromotionQueue<K: Copy + Ord> {
    queued: VecDeque<(K, Entry)>,
    flights: Vec<Flight<K>>,
    resident: BTreeMap<K, (Entry, u64)>,
    cancelled: BTreeSet<K>,
    in_flight_bytes: u64,
    resident_bytes: u64,
    stats: PromotionStats,
    latencies: Vec<u64>,
    frame_bytes: u64,
    frame: u64,
}

impl<K: Copy + Ord> Default for PromotionQueue<K> {
    fn default() -> Self {
        Self {
            queued: VecDeque::new(),
            flights: Vec::new(),
            resident: BTreeMap::new(),
            cancelled: BTreeSet::new(),
            in_flight_bytes: 0,
            resident_bytes: 0,
            stats: PromotionStats::default(),
            latencies: Vec::new(),
            frame_bytes: 0,
            frame: 0,
        }
    }
}

impl<K: Copy + Ord> PromotionQueue<K> {
    /// An empty queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a frame: resets the per-frame submit allowance.
    pub fn begin_frame(&mut self, frame: u64) {
        self.frame = frame;
        self.frame_bytes = 0;
    }

    /// Asks for a GPU result for `key` costing `bytes` of kept output. False when the key is
    /// already known or the device is lost (the CPU tile stays).
    pub fn request(&mut self, key: K, bytes: u64) -> bool {
        if self.stats.lost || self.known(&key) {
            return false;
        }
        self.cancelled.remove(&key);
        self.queued.push_back((
            key,
            Entry {
                bytes,
                requested: self.frame,
            },
        ));
        true
    }

    fn known(&self, key: &K) -> bool {
        self.resident.contains_key(key)
            || self.queued.iter().any(|(k, _)| k == key)
            || self
                .flights
                .iter()
                .any(|f| f.keys.iter().any(|(k, _)| k == key))
    }

    /// Whether `key` is promoted (resident).
    #[must_use]
    pub fn is_resident(&self, key: &K) -> bool {
        self.resident.contains_key(key)
    }

    /// Marks a promoted key used this frame (LRU).
    pub fn touch(&mut self, key: &K) {
        let frame = self.frame;
        if let Some(r) = self.resident.get_mut(key) {
            r.1 = frame;
        }
    }

    /// Takes the next batch within the budget: at most `batch` keys, at most `in_flight` batches
    /// in flight, at least one key when any allowance is left, input bytes per frame and the
    /// residency budget respected (least recently used promoted keys are evicted to make room).
    /// Returns nothing when the device is lost.
    pub fn take(&mut self, budget: &StageBudget) -> Take<K> {
        let mut out = Take {
            keys: Vec::new(),
            evict: Vec::new(),
        };
        if self.stats.lost || self.flights.len() as u32 >= budget.in_flight {
            return out;
        }
        while out.keys.len() < budget.batch as usize {
            let Some((_, e)) = self.queued.front() else {
                break;
            };
            let bytes = e.bytes;
            if !out.keys.is_empty() && self.frame_bytes + bytes > budget.submit_bytes_per_frame {
                break;
            }
            if self.frame_bytes >= budget.submit_bytes_per_frame && !out.keys.is_empty() {
                break;
            }
            // Make room: evict the least recently used promoted keys.
            while self.resident_bytes + self.in_flight_bytes + bytes > budget.resident_bytes {
                let victim = self.resident.iter().min_by_key(|(_, (_, used))| *used);
                let Some((&k, _)) = victim else { break };
                let Some((e, _)) = self.resident.remove(&k) else {
                    break;
                };
                self.resident_bytes -= e.bytes;
                self.stats.evicted += 1;
                out.evict.push(k);
            }
            if self.resident_bytes + self.in_flight_bytes + bytes > budget.resident_bytes {
                break; // does not fit even when empty: the CPU tile stays
            }
            let Some((k, e)) = self.queued.pop_front() else {
                break;
            };
            self.in_flight_bytes += e.bytes;
            self.frame_bytes += e.bytes;
            out.keys.push(k);
            // The caller reports the fence with `submitted`; keep the entry meanwhile.
            self.flights_staging(k, e);
        }
        self.note_peak();
        out
    }

    fn flights_staging(&mut self, k: K, e: Entry) {
        // Entries of the batch being built wait in the last open (fence-less) flight.
        match self.flights.last_mut() {
            Some(f) if f.fence.is_none() => f.keys.push((k, e)),
            _ => self.flights.push(Flight {
                fence: None,
                keys: vec![(k, e)],
            }),
        }
    }

    /// Reports the fence of the batch returned by the last [`PromotionQueue::take`].
    pub fn submitted(&mut self, fence: FenceId) {
        if let Some(f) = self.flights.last_mut()
            && f.fence.is_none()
        {
            f.fence = Some(fence);
        }
    }

    /// The submission of the last taken batch failed: its keys fall back to the CPU tile.
    pub fn submit_failed(&mut self) -> Vec<K> {
        let mut failed = Vec::new();
        if self.flights.last().is_some_and(|f| f.fence.is_none())
            && let Some(f) = self.flights.pop()
        {
            for (k, e) in f.keys {
                self.in_flight_bytes -= e.bytes;
                self.stats.fallbacks += 1;
                failed.push(k);
            }
        }
        failed
    }

    /// Polls the flights oldest first with `state` (never waits) and promotes ready keys.
    pub fn poll(&mut self, mut state: impl FnMut(FenceId) -> FenceState) -> Polled<K> {
        let mut out = Polled {
            ready: Vec::new(),
            dropped: Vec::new(),
            failed: Vec::new(),
        };
        let mut keep = Vec::new();
        for f in std::mem::take(&mut self.flights) {
            let Some(fence) = f.fence else {
                keep.push(f);
                continue;
            };
            let st = state(fence);
            match st {
                FenceState::Pending => keep.push(f),
                FenceState::Ready => {
                    for (k, e) in f.keys {
                        self.in_flight_bytes -= e.bytes;
                        if self.cancelled.remove(&k) {
                            self.stats.cancelled += 1;
                            out.dropped.push(k);
                        } else {
                            self.resident_bytes += e.bytes;
                            self.resident.insert(k, (e, self.frame));
                            self.latencies.push(self.frame.saturating_sub(e.requested));
                            self.stats.promoted += 1;
                            out.ready.push(k);
                        }
                    }
                }
                FenceState::Failed | FenceState::Lost => {
                    let lost = st == FenceState::Lost;
                    for (k, e) in f.keys {
                        self.in_flight_bytes -= e.bytes;
                        self.cancelled.remove(&k);
                        self.stats.fallbacks += 1;
                        out.failed.push(k);
                    }
                    if lost {
                        self.stats.lost = true;
                    }
                }
            }
        }
        self.flights = keep;
        if self.stats.lost {
            out.failed.extend(self.queued.drain(..).map(|(k, _)| k));
            self.stats.fallbacks += out.failed.len() as u64;
        }
        self.note_peak();
        out
    }

    /// The device is lost: every queued and in-flight key falls back to the CPU tile and nothing
    /// is requested again. Returns the keys that were waiting.
    pub fn device_lost(&mut self) -> Vec<K> {
        self.stats.lost = true;
        let mut keys: Vec<K> = self.queued.drain(..).map(|(k, _)| k).collect();
        for f in std::mem::take(&mut self.flights) {
            keys.extend(f.keys.into_iter().map(|(k, _)| k));
        }
        self.in_flight_bytes = 0;
        self.cancelled.clear();
        self.stats.fallbacks += keys.len() as u64;
        keys
    }

    /// Forgets `key`. `true` means a kept output exists or may exist (promoted or in flight) and
    /// the caller should release it (an in-flight key is released when its fence completes).
    pub fn cancel(&mut self, key: &K) -> bool {
        if let Some(i) = self.queued.iter().position(|(k, _)| k == key) {
            self.queued.remove(i);
            self.stats.cancelled += 1;
            return false;
        }
        if let Some((e, _)) = self.resident.remove(key) {
            self.resident_bytes -= e.bytes;
            self.stats.cancelled += 1;
            return true;
        }
        if self
            .flights
            .iter()
            .any(|f| f.keys.iter().any(|(k, _)| k == key))
        {
            self.cancelled.insert(*key);
            return true;
        }
        false
    }

    /// Frames between request and promotion of every promoted key, in promotion order.
    #[must_use]
    pub fn latencies(&self) -> &[u64] {
        &self.latencies
    }

    /// Counters and residency numbers.
    #[must_use]
    pub fn stats(&self) -> PromotionStats {
        PromotionStats {
            resident_bytes: self.resident_bytes + self.in_flight_bytes,
            queued: self.queued.len() as u32,
            in_flight: self.flights.len() as u32,
            ..self.stats
        }
    }

    fn note_peak(&mut self) {
        let now = self.resident_bytes + self.in_flight_bytes;
        self.stats.peak_resident_bytes = self.stats.peak_resident_bytes.max(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack_spec(cells: u32, tile: u32) -> PackScatterSpec {
        PackScatterSpec {
            cells,
            tile,
            src_offset: 3,
            dst_stride: 5,
            dst_offset: 2,
        }
    }

    #[test]
    fn pack_scatter_keeps_alpha_and_other_words() {
        let spec = pack_spec(4, 9);
        let tile: Vec<u32> = (0..3 + 81).map(|i| 0xAB00_0000 | (i * 0x0101)).collect();
        let mut dst = vec![0x7700_0000u32 | 0x00AA_BBCC; 25 * 5];
        let before = dst.clone();
        pack_scatter_cpu(&tile, &mut dst, spec).expect("fits");
        for v in 0..25u32 {
            let (i, j) = (v % 5, v / 5);
            // 4 cells over 9 texels: texel = 2 per cell, exact.
            let s = tile[(3 + (j * 2) * 9 + i * 2) as usize];
            let d = dst[(2 + v * 5) as usize];
            assert_eq!(d >> 24, 0x77, "alpha byte kept");
            assert_eq!(d & 0x00FF_FFFF, s & 0x00FF_FFFF, "rgb from the tile");
        }
        for (k, (a, b)) in before.iter().zip(&dst).enumerate() {
            if k % 5 != 2 {
                assert_eq!(a, b, "word {k} untouched");
            }
        }
    }

    #[test]
    fn pack_scatter_rounds_to_the_nearest_texel_and_checks_ranges() {
        // 3 cells over 8 texels: vertex 1 sits at 7/3 = 2.33 -> texel 2, vertex 2 at 4.67 -> 5.
        let tile: Vec<u32> = (0..64).collect();
        let mut dst = vec![0u32; 16];
        let spec = PackScatterSpec {
            cells: 3,
            tile: 8,
            src_offset: 0,
            dst_stride: 1,
            dst_offset: 0,
        };
        pack_scatter_cpu(&tile, &mut dst, spec).expect("fits");
        assert_eq!(&dst[0..4], &[0, 2, 5, 7]);
        assert_eq!(dst[15], 63);
        assert!(pack_scatter_cpu(&tile, &mut dst[..8], spec).is_err());
        assert!(pack_scatter_cpu(&tile[..10], &mut dst, spec).is_err());
        assert!(pack_scatter_cpu(&tile, &mut dst, PackScatterSpec { cells: 0, ..spec }).is_err());
        assert!(pack_scatter_cpu(&tile, &mut dst, PackScatterSpec { tile: 1, ..spec }).is_err());
    }

    fn budget() -> StageBudget {
        StageBudget {
            batch: 2,
            in_flight: 2,
            submit_bytes_per_frame: 1000,
            resident_bytes: 400,
        }
    }

    #[test]
    fn promotes_only_when_ready() {
        let mut q = PromotionQueue::new();
        q.begin_frame(1);
        assert!(q.request(1u32, 100));
        assert!(!q.request(1u32, 100), "duplicate");
        let t = q.take(&budget());
        assert_eq!(t.keys, vec![1]);
        q.submitted(FenceId(7));
        let p = q.poll(|_| FenceState::Pending);
        assert!(p.ready.is_empty() && !q.is_resident(&1));
        q.begin_frame(4);
        let p = q.poll(|_| FenceState::Ready);
        assert_eq!(p.ready, vec![1]);
        assert!(q.is_resident(&1));
        assert_eq!(q.latencies(), &[3]);
    }

    #[test]
    fn batch_in_flight_and_byte_caps() {
        let mut q = PromotionQueue::new();
        q.begin_frame(1);
        for k in 0..6u32 {
            q.request(k, 100);
        }
        let b = StageBudget {
            batch: 2,
            in_flight: 1,
            submit_bytes_per_frame: 150,
            resident_bytes: 10_000,
        };
        let t = q.take(&b);
        // 100 fits, the second would pass the 150 allowance.
        assert_eq!(t.keys, vec![0]);
        q.submitted(FenceId(1));
        assert!(q.take(&b).keys.is_empty(), "one batch in flight at most");
        q.poll(|_| FenceState::Ready);
        q.begin_frame(2);
        assert_eq!(q.take(&b).keys, vec![1]);
    }

    #[test]
    fn resident_budget_evicts_lru_and_never_exceeds() {
        let mut q = PromotionQueue::new();
        let b = budget();
        let mut f = 0;
        for frame in 1..40u64 {
            q.begin_frame(frame);
            q.request(frame as u32, 150);
            let t = q.take(&b);
            if !t.keys.is_empty() {
                f += 1;
                q.submitted(FenceId(f));
            }
            q.poll(|_| FenceState::Ready);
            assert!(q.stats().resident_bytes <= b.resident_bytes);
        }
        assert!(q.stats().peak_resident_bytes <= b.resident_bytes);
        assert!(q.stats().evicted > 0 && q.stats().promoted > 5);
    }

    #[test]
    fn cancel_in_flight_drops_the_result() {
        let mut q = PromotionQueue::new();
        q.begin_frame(1);
        q.request(5u32, 10);
        q.take(&budget());
        q.submitted(FenceId(1));
        assert!(q.cancel(&5), "in flight output must be released later");
        let p = q.poll(|_| FenceState::Ready);
        assert_eq!(p.dropped, vec![5]);
        assert!(p.ready.is_empty() && !q.is_resident(&5));
        assert_eq!(q.stats().resident_bytes, 0);
    }

    #[test]
    fn failure_and_device_loss_fall_back_without_blocking() {
        let mut q = PromotionQueue::new();
        q.begin_frame(1);
        q.request(1u32, 10);
        q.request(2u32, 10);
        q.take(&StageBudget {
            batch: 1,
            ..budget()
        });
        q.submitted(FenceId(1));
        let p = q.poll(|_| FenceState::Failed);
        assert_eq!(p.failed, vec![1]);
        assert!(!q.is_resident(&1));
        assert_eq!(q.stats().resident_bytes, 0);
        q.take(&budget());
        q.submitted(FenceId(2));
        let p = q.poll(|_| FenceState::Lost);
        assert_eq!(p.failed, vec![2]);
        assert!(q.stats().lost);
        assert!(!q.request(3, 10), "no requests after device loss");
        assert!(q.take(&budget()).keys.is_empty());
    }

    #[test]
    fn device_lost_returns_waiting_keys() {
        let mut q = PromotionQueue::new();
        q.begin_frame(1);
        q.request(1u32, 10);
        q.request(2u32, 10);
        q.take(&StageBudget {
            batch: 1,
            ..budget()
        });
        q.submitted(FenceId(1));
        let mut k = q.device_lost();
        k.sort_unstable();
        assert_eq!(k, vec![1, 2]);
        assert_eq!(q.stats().fallbacks, 2);
    }

    #[test]
    fn submit_failed_returns_the_batch_to_the_cpu() {
        let mut q = PromotionQueue::new();
        q.begin_frame(1);
        q.request(1u32, 10);
        q.take(&budget());
        assert_eq!(q.submit_failed(), vec![1]);
        assert_eq!(q.stats().resident_bytes, 0);
    }

    /// Seeded random operations keep the invariants: bytes within budget, a key is resident at
    /// most once, nothing is promoted before its fence is ready.
    #[test]
    fn random_operations_keep_invariants() {
        let mut s = 0x32u64;
        let mut next = move || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as u32
        };
        let b = StageBudget {
            batch: 3,
            in_flight: 3,
            submit_bytes_per_frame: 500,
            resident_bytes: 1000,
        };
        let mut q = PromotionQueue::new();
        let mut fences: Vec<(FenceId, bool)> = Vec::new();
        let mut id = 0u64;
        for frame in 1..400u64 {
            q.begin_frame(frame);
            for _ in 0..(next() % 4) {
                q.request(next() % 60, 50 + u64::from(next() % 150));
            }
            if next() % 7 == 0 {
                q.cancel(&(next() % 60));
            }
            let t = q.take(&b);
            if !t.keys.is_empty() {
                id += 1;
                q.submitted(FenceId(id));
                fences.push((FenceId(id), false));
            }
            for f in &mut fences {
                if next() % 3 == 0 {
                    f.1 = true;
                }
            }
            let snapshot = fences.clone();
            let p = q.poll(|f| {
                if snapshot.iter().any(|(i, r)| *i == f && *r) {
                    FenceState::Ready
                } else {
                    FenceState::Pending
                }
            });
            for k in &p.ready {
                assert!(q.is_resident(k));
            }
            assert!(q.stats().resident_bytes <= b.resident_bytes);
        }
        assert!(q.stats().peak_resident_bytes <= b.resident_bytes);
    }
}
