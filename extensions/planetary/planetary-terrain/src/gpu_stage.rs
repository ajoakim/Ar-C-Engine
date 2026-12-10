//! Render-thread streaming stage for the GPU terrain kernels (Phase 32, ADR-0047).
//!
//! Every cell is built and drawn by the CPU first (the CPU path is the truth). For the drawn
//! cube-sphere cells this stage asks the GPU for the same grid: a worker thread prepares the
//! kernel inputs (never the render thread), a budgeted batch is submitted under a fence, the
//! fence is polled without waiting and, when it is ready, the GPU positions and normals are
//! scattered into the first `(n + 1)^2` vertices of the cell's vertex buffer on the GPU. Until
//! then, and after any failure, cancellation or device loss, the CPU mesh stays as it is.
//!
//! Colour tiles (`gpu-gen colour`) are produced and timed in the same way, kept resident under
//! the budget and not sampled by the draw path yet (Phase 31 deferral, ADR-0047). `decode` has no
//! consumer for cube or hex cells and only selects the tile-decode stream measured elsewhere.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use engine_sdk::{
    BufferId, ComputeHost, FenceId, PackScatterSpec, PromotionQueue, ScatterSpec, StageBudget,
    VertexLayout,
};
use planetary_core::gpu_colour::{self, ColourBatch, ColourTile};
use planetary_core::gpu_detail::{self, BUF_NORMAL, BUF_POS, PatchBatch};
use planetary_core::lod::LodModel;
use planetary_core::{PatchId, PlanetTerrain, Topology, build_patch};

use crate::palette::{PALETTE_W, palette_rgba8};
use crate::uploader::HeldCell;

/// Which GPU paths are requested (STRM-06). Default: none, the all-CPU path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuGen {
    /// GPU tile decode (the quantised tile stream; no consumer in the cell path).
    pub decode: bool,
    /// GPU terrain detail and normals, scattered into the drawn meshes.
    pub detail: bool,
    /// GPU colour tiles (produced and timed; not sampled by the draw path yet).
    pub colour: bool,
}

impl GpuGen {
    /// Nothing on the GPU.
    pub const NONE: Self = Self {
        decode: false,
        detail: false,
        colour: false,
    };
    /// Every path.
    pub const ALL: Self = Self {
        decode: true,
        detail: true,
        colour: true,
    };

    /// Parses `decode,detail,colour` (any subset, any order), `all` or `none`.
    ///
    /// # Errors
    /// Names the unknown word.
    pub fn parse(list: &str) -> Result<Self, String> {
        let mut out = Self::NONE;
        for w in list.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            match w {
                "none" => {}
                "all" => out = Self::ALL,
                "decode" => out.decode = true,
                "detail" => out.detail = true,
                "colour" | "color" => out.colour = true,
                other => return Err(format!("unknown gpu-gen path `{other}`")),
            }
        }
        Ok(out)
    }

    /// The effective set. Precedence: `ARC_GPU_CAPS=none` beats everything, then the command
    /// line flag, then `ARC_GPU_GEN`, then the per-path variables of earlier phases
    /// (`legacy`: `ARC_GPU_TERRAIN`, `ARC_GPU_COLOUR`), then the default (none).
    ///
    /// # Errors
    /// A malformed flag or environment list.
    pub fn resolve(
        flag: Option<&str>,
        env: Option<&str>,
        legacy: Self,
        caps_none: bool,
    ) -> Result<Self, String> {
        if caps_none {
            return Ok(Self::NONE);
        }
        match (flag, env) {
            (Some(f), _) => Self::parse(f),
            (None, Some(e)) => Self::parse(e),
            (None, None) => Ok(legacy),
        }
    }

    /// The per-path variables of Phases 30 and 31 as a set.
    #[must_use]
    pub fn legacy_env() -> Self {
        Self {
            decode: false,
            detail: gpu_detail::enabled(),
            colour: gpu_colour::enabled(),
        }
    }

    /// Whether any path is requested.
    #[must_use]
    pub fn any(self) -> bool {
        self.decode || self.detail || self.colour
    }

    /// `decode,detail` style label (`none` when empty).
    #[must_use]
    pub fn label(self) -> String {
        let mut v = Vec::new();
        if self.decode {
            v.push("decode");
        }
        if self.detail {
            v.push("detail");
        }
        if self.colour {
            v.push("colour");
        }
        if v.is_empty() {
            "none".into()
        } else {
            v.join(",")
        }
    }
}

/// Where tile `k` of a colour batch goes in a mesh of `layout` with `cells` cells per edge: the
/// land colour (`ca`, attribute 5) of the colour layout; `None` for layouts without one.
#[must_use]
pub fn colour_pack_spec(layout: VertexLayout, cells: u32, k: u32) -> Option<PackScatterSpec> {
    if layout != VertexLayout::PosNormalUvMorphColor {
        return None;
    }
    Some(PackScatterSpec {
        cells,
        tile: gpu_colour::TILE_SIZE,
        src_offset: k * gpu_colour::TILE_SIZE * gpu_colour::TILE_SIZE,
        dst_stride: (layout.stride() / 4) as u32,
        dst_offset: (layout.attribute_offsets()[5] / 4) as u32,
    })
}

/// What the stage is doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StageMode {
    /// No GPU path requested.
    Off,
    /// Producing batches.
    Active,
    /// Requested, but the CPU path runs; the string says why (also the visible notice).
    Fallback(String),
}

/// Counters of the stage for the report, overlay and measurements.
#[derive(Clone, Debug, PartialEq)]
pub struct StageReport {
    /// Current mode.
    pub mode: StageMode,
    /// Detail tiles whose positions and normals were scattered into a drawn mesh.
    pub promoted: u64,
    /// Colour tiles produced.
    pub colour_tiles: u64,
    /// Colour tiles written into the land colour of a drawn mesh (ADR-0048).
    pub colour_promoted: u64,
    /// Colour tiles not consumed because the drawn mesh has no colour layout.
    pub colour_skipped: u64,
    /// Tiles that stayed on the CPU after a failure, a refused submission or device loss.
    pub fallbacks: u64,
    /// Batches waiting for a submission slot.
    pub queued: u32,
    /// Batches submitted and not yet ready.
    pub in_flight: u32,
    /// Bytes of kept GPU outputs now (in flight plus resident).
    pub resident_bytes: u64,
    /// Peak of `resident_bytes` since creation.
    pub peak_resident_bytes: u64,
    /// Batches submitted.
    pub submitted: u64,
}

impl Default for StageReport {
    fn default() -> Self {
        Self {
            mode: StageMode::Off,
            promoted: 0,
            colour_tiles: 0,
            colour_promoted: 0,
            colour_skipped: 0,
            fallbacks: 0,
            queued: 0,
            in_flight: 0,
            resident_bytes: 0,
            peak_resident_bytes: 0,
            submitted: 0,
        }
    }
}

enum Prepared {
    Detail(u64, PatchBatch),
    Colour(u64, ColourBatch),
    Failed(u64, String),
}

struct Job {
    id: u64,
    colour: bool,
    ids: Vec<PatchId>,
}

struct Worker {
    tx: Option<Sender<Job>>,
    rx: Receiver<Prepared>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    fn spawn(terrain: Arc<PlanetTerrain>, model: LodModel) -> Option<Self> {
        let (tx, jobs) = channel::<Job>();
        let (done, rx) = channel::<Prepared>();
        let handle = std::thread::Builder::new()
            .name("gpu-stage-prep".into())
            .spawn(move || {
                let palette = palette_rgba8();
                while let Ok(job) = jobs.recv() {
                    let out = if job.colour {
                        let tiles: Vec<ColourTile> = job
                            .ids
                            .iter()
                            .map(|&id| {
                                let mesh = build_patch(&terrain, &model, id);
                                ColourTile::dataset(&terrain, id, &mesh).unwrap_or_else(|| {
                                    ColourTile::procedural(&terrain, id, &mesh, &palette, PALETTE_W)
                                })
                            })
                            .collect();
                        match ColourBatch::new(&tiles, &gpu_colour::rule_words()) {
                            Ok(b) => Prepared::Colour(job.id, b),
                            Err(e) => Prepared::Failed(job.id, e.into()),
                        }
                    } else {
                        match PatchBatch::new(&terrain, &job.ids) {
                            Ok(b) => Prepared::Detail(job.id, b),
                            Err(e) => Prepared::Failed(job.id, e.into()),
                        }
                    };
                    if done.send(out).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            tx: Some(tx),
            rx,
            handle: Some(handle),
        })
    }

    fn shutdown(&mut self) {
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

struct Tile<C> {
    cell: C,
    buffer: BufferId,
}

struct Info<C> {
    colour: bool,
    tiles: Vec<Tile<C>>,
    sent_frame: u64,
    prepared: Option<Prepared>,
}

/// Most batches the stage holds (prepared, queued, in flight or resident) per kind.
const MAX_BATCHES: usize = 64;
/// Most jobs outstanding at the prep worker.
const MAX_JOBS: usize = 2;

/// The stage of one terrain system.
pub struct GpuStage<T: Topology> {
    gen_: GpuGen,
    budget: StageBudget,
    queue: PromotionQueue<u64>,
    worker: Option<Worker>,
    info: BTreeMap<u64, Info<T::Cell>>,
    seen: BTreeSet<T::Cell>,
    next_id: u64,
    jobs_out: usize,
    n_cells: u32,
    mode: StageMode,
    report: StageReport,
    latencies: Vec<u32>,
}

impl<T: Topology> GpuStage<T> {
    /// A stage for `terrain`; `gen_` without `detail` or `colour` leaves it off.
    #[must_use]
    pub fn new(
        gen_: GpuGen,
        budget: StageBudget,
        terrain: &Arc<PlanetTerrain>,
        model: LodModel,
    ) -> Self {
        let wants = gen_.detail || gen_.colour;
        let mut mode = if wants {
            StageMode::Active
        } else {
            StageMode::Off
        };
        let mut worker = None;
        if wants {
            if let Some(why) = gpu_detail::unsupported_reason(terrain) {
                mode = StageMode::Fallback(format!("gpu terrain: CPU ({why})"));
            } else {
                worker = Worker::spawn(terrain.clone(), model);
                if worker.is_none() {
                    mode = StageMode::Fallback("gpu terrain: CPU (worker thread)".into());
                }
            }
        }
        let report = StageReport {
            mode: mode.clone(),
            ..StageReport::default()
        };
        Self {
            gen_,
            budget,
            queue: PromotionQueue::new(),
            worker,
            info: BTreeMap::new(),
            seen: BTreeSet::new(),
            next_id: 1,
            jobs_out: 0,
            n_cells: terrain.cells_per_edge(),
            mode,
            report,
            latencies: Vec::new(),
        }
    }

    /// Counters and the mode.
    #[must_use]
    pub fn report(&self) -> &StageReport {
        &self.report
    }

    /// Frames between the CPU cell being drawn (job sent) and its GPU result being applied, per
    /// promoted detail tile.
    #[must_use]
    pub fn latencies(&self) -> &[u32] {
        &self.latencies
    }

    /// The requested set.
    #[must_use]
    pub fn requested(&self) -> GpuGen {
        self.gen_
    }

    /// Compiles the kernels the requested paths will dispatch, while the app loads, so no frame
    /// pays for shader compilation when the first batch is submitted.
    pub fn prepare(&self, host: Option<&mut dyn ComputeHost>) {
        let (Some(h), true) = (host, self.mode == StageMode::Active) else {
            return;
        };
        let mut programs: Vec<&'static engine_sdk::ComputeProgram> = Vec::new();
        if self.gen_.detail {
            programs.push(&gpu_detail::HEIGHTS_PROGRAM);
            programs.push(&gpu_detail::NORMALS_PROGRAM);
        }
        if self.gen_.colour {
            programs.push(gpu_colour::program_buf());
        }
        h.prepare(&programs);
    }

    /// Stops the prep worker (joins it).
    pub fn shutdown(&mut self) {
        if let Some(w) = self.worker.as_mut() {
            w.shutdown();
        }
        self.worker = None;
    }

    fn fall_back(&mut self, host: Option<&mut dyn ComputeHost>, why: &str) {
        if let Some(h) = host {
            for id in self.info.keys() {
                h.release(*id);
            }
        }
        let tiles: u64 = self.info.values().map(|i| i.tiles.len() as u64).sum();
        self.report.fallbacks += tiles;
        self.info.clear();
        self.queue.device_lost();
        self.mode = StageMode::Fallback(why.into());
        self.shutdown();
    }

    /// One render-thread step: never waits for the GPU or the worker.
    pub fn frame(
        &mut self,
        host: Option<&mut dyn ComputeHost>,
        topo: &T,
        held: &BTreeMap<T::Cell, HeldCell<T>>,
        drawn: &[T::Cell],
        frame: u64,
    ) {
        if self.mode != StageMode::Active {
            self.report.mode = self.mode.clone();
            return;
        }
        let Some(h) = host else {
            self.fall_back(None, "gpu terrain: CPU (no compute on this backend)");
            self.report.mode = self.mode.clone();
            return;
        };
        if !h.supports(gpu_detail::STORAGE_BUFFERS) {
            self.fall_back(Some(h), "gpu terrain: CPU (adapter cannot run the kernel)");
            self.report.mode = self.mode.clone();
            return;
        }
        h.set_budget(self.budget.resident_bytes);
        self.queue.begin_frame(frame);

        // 1. Fences, without waiting.
        let polled = self.queue.poll(|f: FenceId| h.fence(f));
        for id in polled.ready {
            self.promote(h, held, id, frame);
        }
        for id in polled.dropped {
            h.release(id);
            self.info.remove(&id);
        }
        let mut lost = false;
        for id in polled.failed {
            h.release(id);
            if let Some(i) = self.info.remove(&id) {
                self.report.fallbacks += i.tiles.len() as u64;
            }
            lost |= self.queue.stats().lost;
        }
        if lost {
            self.fall_back(Some(h), "gpu terrain: CPU (device lost)");
            self.report.mode = self.mode.clone();
            return;
        }

        // 2. Batches whose cells all left the held table are forgotten (resident or in flight).
        let dead: Vec<u64> = self
            .info
            .iter()
            .filter(|(_, i)| {
                i.prepared.is_none()
                    && !i.tiles.iter().any(|t| {
                        held.get(&t.cell)
                            .is_some_and(|c| c.mesh.vertex_buffer == t.buffer)
                    })
            })
            .map(|(id, _)| *id)
            .collect();
        for id in dead {
            if self.queue.cancel(&id) {
                h.release(id);
            }
            self.info.remove(&id);
        }
        self.seen.retain(|c| held.contains_key(c));

        // 3. Prepared inputs from the worker (try_recv: never blocks).
        let mut arrived = Vec::new();
        if let Some(w) = &self.worker {
            while let Ok(p) = w.rx.try_recv() {
                arrived.push(p);
            }
        }
        for p in arrived {
            self.jobs_out = self.jobs_out.saturating_sub(1);
            match p {
                Prepared::Failed(id, why) => {
                    if let Some(i) = self.info.remove(&id) {
                        self.report.fallbacks += i.tiles.len() as u64;
                    }
                    self.mode = StageMode::Fallback(format!("gpu terrain: CPU ({why})"));
                }
                p @ (Prepared::Detail(id, _) | Prepared::Colour(id, _)) => {
                    let bytes = match &p {
                        Prepared::Detail(_, b) => b.resident_bytes(),
                        Prepared::Colour(_, b) => b.output_bytes(),
                        Prepared::Failed(..) => 0,
                    };
                    if let Some(i) = self.info.get_mut(&id) {
                        i.prepared = Some(p);
                        self.queue.request(id, bytes);
                    }
                }
            }
        }

        // 4. One budgeted batch per frame goes to the GPU.
        let qb = StageBudget {
            batch: 1,
            ..self.budget
        };
        let take = self.queue.take(&qb);
        for id in take.evict {
            h.release(id);
            self.info.remove(&id);
        }
        for id in take.keys {
            self.submit(h, id);
        }

        // 5. New work for the worker from the drawn cells (CPU meshes already on screen).
        if self.mode == StageMode::Active
            && self.jobs_out < MAX_JOBS
            && self.info.len() < MAX_BATCHES
        {
            self.send_jobs(topo, held, drawn, frame);
        }

        let s = self.queue.stats();
        self.report.mode = self.mode.clone();
        self.report.queued = s.queued;
        self.report.in_flight = s.in_flight;
        self.report.resident_bytes = s.resident_bytes;
        self.report.peak_resident_bytes = s.peak_resident_bytes;
    }

    fn submit(&mut self, h: &mut dyn ComputeHost, id: u64) {
        let Some(info) = self.info.get_mut(&id) else {
            return;
        };
        let Some(p) = info.prepared.take() else {
            return;
        };
        let res = match &p {
            Prepared::Detail(_, b) => h.submit(
                id,
                "dispatch:terrain_detail",
                &b.buffers(),
                &b.passes(),
                &[BUF_POS, BUF_NORMAL],
            ),
            Prepared::Colour(_, b) => {
                h.submit(id, "dispatch:gpu_colour", &b.buffers(), &b.passes(), &[3])
            }
            Prepared::Failed(..) => return,
        };
        match res {
            Ok(fence) => {
                self.queue.submitted(fence);
                self.report.submitted += 1;
            }
            Err(_) => {
                // Over the residency budget, unsupported or invalid: the CPU tiles stay.
                self.queue.submit_failed();
                if let Some(i) = self.info.remove(&id) {
                    self.report.fallbacks += i.tiles.len() as u64;
                }
            }
        }
    }

    fn promote(
        &mut self,
        h: &mut dyn ComputeHost,
        held: &BTreeMap<T::Cell, HeldCell<T>>,
        id: u64,
        frame: u64,
    ) {
        let n = self.n_cells;
        let nv = (n + 1) * (n + 1);
        let Some(info) = self.info.get(&id) else {
            return;
        };
        if info.colour {
            self.report.colour_tiles += info.tiles.len() as u64;
            for (k, t) in info.tiles.iter().enumerate() {
                let Some(c) = held.get(&t.cell) else {
                    continue;
                };
                if c.mesh.vertex_buffer != t.buffer || c.mesh.vertex_count < nv {
                    continue; // the mesh was replaced: its own CPU colours stay
                }
                let Some(spec) = colour_pack_spec(c.mesh.layout, n, k as u32) else {
                    self.report.colour_skipped += 1;
                    continue; // procedural cells carry no per-vertex land colour
                };
                if h.scatter_pack(id, 3, t.buffer, spec).is_ok() {
                    self.report.colour_promoted += 1;
                    self.latencies.push(
                        u32::try_from(frame.saturating_sub(info.sent_frame)).unwrap_or(u32::MAX),
                    );
                } else {
                    self.report.fallbacks += 1;
                }
            }
            return;
        }
        for (k, t) in info.tiles.iter().enumerate() {
            let Some(c) = held.get(&t.cell) else {
                continue;
            };
            if c.mesh.vertex_buffer != t.buffer || c.mesh.vertex_count < nv {
                continue; // the mesh was replaced: its own CPU data stays
            }
            let stride = (c.mesh.layout.stride() / 4) as u32;
            let src_offset = k as u32 * nv * 4;
            let mut ok = true;
            for (index, dst_offset) in [(BUF_POS, 0u32), (BUF_NORMAL, 3u32)] {
                ok &= h
                    .scatter(
                        id,
                        index,
                        t.buffer,
                        ScatterSpec {
                            count: nv,
                            comps: 3,
                            dst_stride: stride,
                            dst_offset,
                            src_stride: 4,
                            src_offset,
                        },
                    )
                    .is_ok();
            }
            if ok {
                self.report.promoted += 1;
                self.latencies
                    .push(u32::try_from(frame.saturating_sub(info.sent_frame)).unwrap_or(u32::MAX));
            } else {
                self.report.fallbacks += 1;
            }
        }
    }

    fn send_jobs(
        &mut self,
        topo: &T,
        held: &BTreeMap<T::Cell, HeldCell<T>>,
        drawn: &[T::Cell],
        frame: u64,
    ) {
        let mut cells = Vec::new();
        let mut ids = Vec::new();
        for &c in drawn {
            if cells.len() >= self.budget.batch as usize {
                break;
            }
            if self.seen.contains(&c) {
                continue;
            }
            let (Some(h), Some(p)) = (held.get(&c), topo.gpu_patch(c)) else {
                continue;
            };
            cells.push(Tile {
                cell: c,
                buffer: h.mesh.vertex_buffer,
            });
            ids.push(p);
        }
        if cells.is_empty() {
            return;
        }
        let Some(w) = self.worker.as_ref().and_then(|w| w.tx.as_ref()) else {
            return;
        };
        let kinds: &[bool] = match (self.gen_.detail, self.gen_.colour) {
            (true, true) => &[false, true],
            (true, false) => &[false],
            (false, true) => &[true],
            (false, false) => &[],
        };
        for &colour in kinds {
            let id = self.next_id;
            self.next_id += 1;
            let tiles = cells
                .iter()
                .map(|t| Tile {
                    cell: t.cell,
                    buffer: t.buffer,
                })
                .collect();
            if w.send(Job {
                id,
                colour,
                ids: ids.clone(),
            })
            .is_ok()
            {
                self.jobs_out += 1;
                self.info.insert(
                    id,
                    Info {
                        colour,
                        tiles,
                        sent_frame: frame,
                        prepared: None,
                    },
                );
            }
        }
        for t in &cells {
            self.seen.insert(t.cell);
        }
    }
}

impl<T: Topology> Drop for GpuStage<T> {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_goes_to_the_land_colour_of_the_colour_layout_only() {
        let s = colour_pack_spec(VertexLayout::PosNormalUvMorphColor, 8, 2).expect("colour layout");
        assert_eq!(s.cells, 8);
        assert_eq!(s.tile, gpu_colour::TILE_SIZE);
        assert_eq!(s.src_offset, 2 * 64 * 64);
        assert_eq!(s.dst_offset, 13, "ca is at byte 52");
        assert_eq!(s.dst_stride * 4, 96, "stride of the colour layout");
        assert!(colour_pack_spec(VertexLayout::PosNormalUvMorph, 8, 0).is_none());
        assert!(colour_pack_spec(VertexLayout::PosNormalUv, 8, 0).is_none());
    }

    #[test]
    fn parse_lists_and_precedence() {
        assert_eq!(GpuGen::parse("none").unwrap(), GpuGen::NONE);
        assert_eq!(GpuGen::parse("all").unwrap(), GpuGen::ALL);
        let g = GpuGen::parse("detail, colour").unwrap();
        assert!(g.detail && g.colour && !g.decode);
        assert_eq!(g.label(), "detail,colour");
        assert!(GpuGen::parse("detail,bogus").is_err());
        let legacy = GpuGen {
            detail: true,
            ..GpuGen::NONE
        };
        // flag beats env beats legacy; caps none beats all.
        assert_eq!(
            GpuGen::resolve(Some("colour"), Some("all"), legacy, false).unwrap(),
            GpuGen::parse("colour").unwrap()
        );
        assert_eq!(
            GpuGen::resolve(None, Some("decode"), legacy, false).unwrap(),
            GpuGen::parse("decode").unwrap()
        );
        assert_eq!(GpuGen::resolve(None, None, legacy, false).unwrap(), legacy);
        assert_eq!(
            GpuGen::resolve(Some("all"), None, legacy, true).unwrap(),
            GpuGen::NONE
        );
        assert_eq!(
            GpuGen::resolve(None, None, GpuGen::NONE, false).unwrap(),
            GpuGen::NONE
        );
    }
}
