//! Terrain streaming system: LOD selection, request planning, stream update, eviction
//! reconcile, effective cut and the camera-relative draw list.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use engine_sdk::streaming::{
    ClassBudget, FrameReport, ResidencyManager, ResidencyState, StreamConfig, StreamError,
    StreamManager, StreamRequest, Uploader,
};
use engine_sdk::{
    CancelToken, CullBound, CullFrame, DVec3, IndexBufferHandle, JobSystem, MAX_DRAWS_PER_FRAME,
    Material, MaterialId, Priority, RenderItem, Resources, SceneState, SdkError, WorldPos,
};
use planetary_core::lod::{
    DEFAULT_KAPPA, Footprint, HeightRange, LodModel, LodParams, SelectStats, View, cell_bound,
    cell_distance, eye_in_cone, frustum_visible, horizon_visible, morph_factor, refine_distance,
};
use planetary_core::topology::select::{
    CellSelection, retain_culled_known, select_cells_with, unsplit_reasons,
};
use planetary_core::{DatasetSource, MAX_LEVEL, PlanetTerrain, Surface, TerrainParams, Topology};

use crate::churn::{ChurnFlags, ChurnTracker};
use crate::effective::effective_cut;
use crate::key::CellKey;
use crate::palette::{
    DEBUG_PALETTE_H, PALETTE_H, PALETTE_H_V2, PALETTE_W, debug_palette_rgba8, palette_rgba8,
    palette_rgba8_airless, palette_rgba8_desert, palette_rgba8_earth, palette_rgba8_ice,
    palette_rgba8_v2, palette_rgba8_v3,
};
use crate::requests::{
    plan_requests_scored, priority_for_level, request_score, stale_requests, wanted_closure,
};
use crate::source::{CellSource, cell_payload_estimate, cell_payload_estimate_coloured};
use crate::uploader::{GpuUploader, HeldCell};
use crate::{BASE_CLASS, DEMO_SEED, DETAIL_CLASS};

/// Static culling data of a cell: its footprint cone extruded over its measured height range and
/// the bounding sphere of that shell (`cell_bound`), padded for the `f32` rounding of the kernel.
#[must_use]
pub fn cull_bound_of(radius: f64, fp: &Footprint, r: HeightRange) -> CullBound {
    let b = cell_bound(radius, fp, r);
    CullBound {
        dir: [fp.center.x as f32, fp.center.y as f32, fp.center.z as f32],
        cos_delta: fp.cos_delta as f32,
        sin_delta: fp.sin_delta as f32,
        mid_radius: (radius + 0.5 * (r.min + r.max)) as f32,
        max_radius: (radius + r.max) as f32,
        bound_radius: (b.radius + f64::from(engine_sdk::BOUND_PAD_M)) as f32,
    }
}

/// Frame inputs of the kernel from the selection view: the world-space planes moved to the
/// camera-relative frame (`d' = d + n . eye`, in `f64`), the eye and the occluder radius.
#[must_use]
pub fn cull_frame_of(view: &View, occluder: f64) -> CullFrame {
    let eye = view.eye;
    CullFrame {
        planes: view.frustum.map(|p| {
            p.map(|[a, b, c, d]| {
                [
                    a as f32,
                    b as f32,
                    c as f32,
                    (d + a * eye.x + b * eye.y + c * eye.z) as f32,
                ]
            })
        }),
        eye: [eye.x as f32, eye.y as f32, eye.z as f32],
        eye_radius: (eye.x * eye.x + eye.y * eye.y + eye.z * eye.z).sqrt() as f32,
        occluder_radius: occluder as f32,
    }
}

/// A timed section of [`TerrainSystem::prepare_with`] (07.1-27 profiling).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Scope {
    /// `select_cells`.
    Select,
    /// Culled-split retention (`retain_culled`) and the piece rebuild after it.
    Closure,
    /// Request scores of the non-resident pieces.
    Score,
    /// Diagnostics-only unsplit classification (empty with diagnostics off).
    Cull,
    /// Split-set bookkeeping: `prev_split`, `wanted`, pending retain, ancestor closure, stale set.
    SetBuild,
    /// Request planning and issuing.
    Requests,
    /// `gpu_frame`: the stream update (completions decoded and uploaded as GPU meshes).
    Upload,
    /// `gpu_frame`: destroying stale meshes, `effective_cut` and the residency touches.
    Effective,
    /// `gpu_frame`: the per-piece loop (morph factor, horizon and frustum test, draw item).
    Draws,
    /// `gpu_frame`: handover and morph bookkeeping and the churn diagnostics.
    Bookkeeping,
}

impl Scope {
    /// Every scope, in the fixed order `prepare_with` runs them.
    pub const ALL: [Scope; 6] = [
        Scope::Select,
        Scope::Closure,
        Scope::Score,
        Scope::Cull,
        Scope::SetBuild,
        Scope::Requests,
    ];

    /// The `gpu_frame` scopes, in the order `gpu_frame_with` runs them.
    pub const GPU_FRAME: [Scope; 4] = [
        Scope::Upload,
        Scope::Effective,
        Scope::Draws,
        Scope::Bookkeeping,
    ];

    /// Number of distinct scopes (prepare and `gpu_frame`).
    pub const COUNT: usize = 10;

    /// Dense index (prepare scopes 0..6 in [`Scope::ALL`] order, then the `gpu_frame` scopes).
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Scope::Select => 0,
            Scope::Closure => 1,
            Scope::Score => 2,
            Scope::Cull => 3,
            Scope::SetBuild => 4,
            Scope::Requests => 5,
            Scope::Upload => 6,
            Scope::Effective => 7,
            Scope::Draws => 8,
            Scope::Bookkeeping => 9,
        }
    }
}

/// Receives the begin and end of each [`Scope`] of a prepare. The terrain system reads no clock;
/// the app implements this over its telemetry clock.
pub trait ScopeProbe {
    fn begin(&mut self, scope: Scope);
    fn end(&mut self, scope: Scope);
}

/// The probe that does nothing (what [`TerrainSystem::prepare`] uses).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoProbe;

impl ScopeProbe for NoProbe {
    fn begin(&mut self, _scope: Scope) {}
    fn end(&mut self, _scope: Scope) {}
}

/// Draw slots kept free below `MAX_DRAWS_PER_FRAME` (other scene items).
pub const DRAW_MARGIN: usize = 24;

/// Terrain system configuration.
#[derive(Clone, Debug, PartialEq)]
pub struct TerrainConfig {
    pub planet: u32,
    pub world_seed: u64,
    pub terrain: TerrainParams,
    /// Dataset height source (ADR-0021). `None` (default) is the procedural planet, unchanged;
    /// `Some` replaces the procedural layers by the dataset (`terrain.relief_scale` still
    /// applies, `terrain.radius` should equal the dataset radius).
    pub dataset: Option<DatasetSource>,
    pub cells_per_edge: u32,
    pub lod: LodParams,
    pub kappa: f64,
    pub stream: StreamConfig,
    /// Per-frame upload cap (patches) for the residency manager.
    pub uploads_per_frame: u32,
    /// Levels `0..=base_levels` use the base class budget.
    pub base_levels: u8,
    /// Detail class budget in patches.
    pub detail_budget_patches: u64,
    pub max_requests_per_frame: u32,
    /// Block on workers every frame. Tests only: production never settles.
    pub settle_each_frame: bool,
    pub workers: usize,
    /// Colour each cell by level/id through the debug palette (visible LOD transitions).
    pub debug_cells: bool,
    /// Adapt the per-frame streaming caps to the measured frame cost (see [`StreamBudget`]).
    /// Off by default: the caps above then apply exactly as configured.
    pub adaptive: bool,
    /// Hard maxima and the time target of the adaptive budget.
    pub budget: BudgetLimits,
    /// Compute the per-frame churn counters of [`TerrainReport`] (flicker diagnosis). Off by
    /// default: the counters then stay 0 and cost nothing.
    pub diagnostics: bool,
    /// Frames a split cell that was culled (outside the frustum or beyond the horizon) is kept
    /// split instead of dropping out of the selection (07.1-20); 0 disables the retention.
    pub retain_frames: u32,
    /// Drive the per-piece geomorph factor (ADR-0014). Off: every item is drawn at morph 0.
    pub morph_enabled: bool,
    /// The morph ends at `morph_end_scale * refine_distance(level)`; valid `1.0 <= s < 1.9`.
    pub morph_end_scale: f64,
    /// Slew limit: a shown factor falls by at most `1 / morph_frames` per frame (>= 1 when
    /// `morph_enabled`).
    pub morph_frames: u32,
    /// Run `select_cells` every frame even when the previous selection provably still holds
    /// (07.1-27). Off by default: a selection is reused only when `SelectSlack::allows` the view
    /// change and no other input changed; the result is identical either way (tested).
    pub always_reselect: bool,
    /// Cap on the bytes of detail cells (levels above `base_levels`) uploaded to the GPU per frame
    /// (0 = unlimited). The first upload of a frame is always admitted, the rest wait for the next
    /// frame in request order, so a burst of finished cells is spread over several frames. Base
    /// levels (the coverage fallback) are never held back.
    pub upload_bytes_per_frame: u64,
    /// Let the GPU cull the drawn cells (horizon and frustum, plan 16-02) when the backend can run
    /// the kernel (`SceneState::caps`); the CPU test is skipped then. Off by default: it must
    /// first win its benchmark. Without compute support the CPU path runs unchanged.
    pub gpu_cull: bool,
    /// GPU generation paths requested (`--gpu-gen`, ADR-0047). Default none: all-CPU. Only the
    /// cube-sphere topology has a GPU kernel; any other topology stays on the CPU.
    pub gpu_gen: crate::gpu_stage::GpuGen,
    /// Batch size, in-flight depth, submit bytes per frame and resident bytes of the GPU stage.
    pub gpu_budget: engine_sdk::StageBudget,
    /// Lookahead (predicted view, see [`TerrainSystem::set_lookahead`]): most requests issued
    /// per frame for predicted-only cells.
    pub predict_max_requests: u32,
    /// Lookahead: most predicted-only requests outstanding at once.
    pub predict_max_pending: u32,
    /// Lookahead: frames a predicted-only request survives after the prediction dropped it.
    pub predict_grace_frames: u32,
    /// Lookahead: the predicted selection runs every this many frames (>= 1).
    pub predict_stride: u32,
}

/// Hard maxima and target of the adaptive per-frame streaming budget.
///
/// The caps of `TerrainConfig` (`uploads_per_frame`, `stream.max_starts_per_frame`,
/// `max_requests_per_frame`) are the base values; the adaptive budget scales them between
/// a quarter and these maxima. The terrain never reads a clock: the app feeds the measured cost
/// of the previous frame through [`TerrainSystem::set_frame_cost`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BudgetLimits {
    /// Per-frame time (ms) of terrain work (prepare plus gpu_frame) the budget aims for.
    pub target_ms: f64,
    /// Hard maximum uploads per frame.
    pub max_uploads: u32,
    /// Hard maximum request starts (and completions applied) per frame.
    pub max_starts: u32,
    /// Hard maximum requests issued per frame.
    pub max_requests: u32,
}

impl Default for BudgetLimits {
    fn default() -> Self {
        Self {
            target_ms: 8.0,
            max_uploads: 32,
            max_starts: 64,
            max_requests: 128,
        }
    }
}

/// Recommended `TerrainConfig::upload_bytes_per_frame` for a flight (the library default is 0,
/// unlimited, so headless tests that settle every frame keep their burst behaviour): about six cells of the default hex planet
/// (58 KB each); about eight times the mean upload rate of a fast flight (47 KB/frame), so it
/// only binds on the top few percent of burst frames.
pub const DEFAULT_UPLOAD_BYTES_PER_FRAME: u64 = 384 * 1024;

/// Requests in flight (started, not yet uploaded) allowed per upload slot.
const IN_FLIGHT_PER_UPLOAD: usize = 3;
/// Frames of request starts the manager queue may hold.
const QUEUE_FRAMES: usize = 2;
/// Lowest budget scale (a slow frame shrinks the caps to a quarter of the base).
const MIN_SCALE: f64 = 0.25;

/// Effective per-frame streaming caps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreamBudget {
    pub uploads: u32,
    pub starts: u32,
    pub requests: u32,
    /// Smoothed scale applied to the base caps (1.0 = base).
    pub scale: f64,
}

impl StreamBudget {
    /// The configured base caps (scale 1).
    #[must_use]
    pub fn base(cfg: &TerrainConfig) -> Self {
        Self {
            uploads: cfg.uploads_per_frame,
            starts: cfg.stream.max_starts_per_frame,
            requests: cfg.max_requests_per_frame,
            scale: 1.0,
        }
    }

    /// Caps for the next frame from the previous scale and the measured cost (ms) of the last
    /// frame. An absent, non-finite or negative cost, or a non-adaptive configuration, gives the
    /// base caps. Otherwise `scale = (prev + target / max(cost, 0.05)) / 2` clamped to
    /// `[0.25, max / base]`, and each cap is `round(base * scale)` clamped to `[1, max(base, hard
    /// maximum)]`. Pure; fast frames grow the caps, slow frames shrink them.
    #[must_use]
    pub fn next(cfg: &TerrainConfig, prev_scale: f64, frame_ms: Option<f64>) -> Self {
        let base = Self::base(cfg);
        let Some(ms) = frame_ms.filter(|m| m.is_finite() && *m >= 0.0) else {
            return base;
        };
        if !cfg.adaptive {
            return base;
        }
        let b = &cfg.budget;
        let target = if b.target_ms.is_finite() && b.target_ms > 0.0 {
            b.target_ms
        } else {
            return base;
        };
        let prev = if prev_scale.is_finite() && prev_scale > 0.0 {
            prev_scale
        } else {
            1.0
        };
        let raw = target / ms.max(0.05);
        let cap = |base: u32, hard: u32| -> u32 { hard.max(base).max(1) };
        let hi_up = cap(base.uploads, b.max_uploads);
        let hi_st = cap(base.starts, b.max_starts);
        let hi_rq = cap(base.requests, b.max_requests);
        let max_scale = [
            f64::from(hi_up) / f64::from(base.uploads.max(1)),
            f64::from(hi_st) / f64::from(base.starts.max(1)),
            f64::from(hi_rq) / f64::from(base.requests.max(1)),
        ]
        .into_iter()
        .fold(1.0_f64, f64::max);
        let scale = (0.5 * (prev + raw)).clamp(MIN_SCALE, max_scale);
        let scaled = |base: u32, hi: u32| -> u32 {
            let v = (f64::from(base) * scale).round();
            let v = if v >= 1.0 { v } else { 1.0 };
            let v = if v <= f64::from(hi) { v } else { f64::from(hi) };
            v as u32
        };
        Self {
            uploads: scaled(base.uploads, hi_up),
            starts: scaled(base.starts, hi_st),
            requests: scaled(base.requests, hi_rq),
            scale,
        }
    }
}

/// Uploader wrapper that refuses uploads beyond a per-frame count. A refused upload stays
/// `CpuReady` and is retried next frame (it is not rejected or evicted).
struct Budgeted<U, F> {
    inner: U,
    /// Cells of the base levels (the coverage fallback): never held back by the byte cap.
    is_base: F,
    left: u32,
    /// Uploads that succeeded this frame (each may have inserted or replaced a held mesh).
    done: u32,
    /// Payload bytes still admitted this frame (`u64::MAX`: no byte cap).
    bytes_left: u64,
    /// Set once an upload was refused by the byte cap: every later one waits too, so the upload
    /// order of the manager (priority, then request order) is never overtaken by a smaller cell.
    capped: bool,
    /// Uploads refused by the byte cap this frame.
    deferred: u32,
}

impl<K, U: Uploader<K>, F: Fn(&K) -> bool> Uploader<K> for Budgeted<U, F> {
    fn upload(&mut self, key: &K, data: &[u8]) -> bool {
        if self.left == 0 {
            return false;
        }
        if (self.is_base)(key) {
            let ok = self.inner.upload(key, data);
            if ok {
                self.left -= 1;
                self.done += 1;
            }
            return ok;
        }
        if self.capped {
            return false;
        }
        let len = data.len() as u64;
        // The first upload of a frame is always admitted so a cell larger than the cap still
        // makes progress.
        if self.done > 0 && len > self.bytes_left {
            self.capped = true;
            self.deferred += 1;
            return false;
        }
        let ok = self.inner.upload(key, data);
        if ok {
            self.left -= 1;
            self.done += 1;
            self.bytes_left = self.bytes_left.saturating_sub(len);
        }
        ok
    }
}

/// Palette texture for a configuration: label, rows and RGBA8 bytes. The debug palette wins;
/// otherwise generator v2 uses the 8-row dry-to-rock ramp palette, v1 the 4-row mask palette.
pub(crate) fn palette_for(
    terrain: &TerrainParams,
    dataset: bool,
    debug_cells: bool,
    seed: u64,
) -> (&'static str, u32, Vec<u8>) {
    if debug_cells {
        (
            "planet-debug-palette",
            DEBUG_PALETTE_H,
            debug_palette_rgba8(),
        )
    } else if terrain.surface == Surface::Airless && !dataset {
        // D-airless-palette
        (
            "planet-palette-airless",
            PALETTE_H_V2,
            palette_rgba8_airless(seed),
        )
    } else if terrain.surface == Surface::Desert && !dataset {
        (
            "planet-palette-desert",
            PALETTE_H_V2,
            palette_rgba8_desert(seed),
        )
    } else if terrain.surface == Surface::Ice && !dataset {
        ("planet-palette-ice", PALETTE_H_V2, palette_rgba8_ice(seed))
    } else if dataset {
        ("planet-palette-earth", PALETTE_H_V2, palette_rgba8_earth())
    } else if terrain.generator_version >= 3 {
        ("planet-palette-v3", PALETTE_H_V2, palette_rgba8_v3())
    } else if terrain.generator_version >= 2 {
        ("planet-palette-v2", PALETTE_H_V2, palette_rgba8_v2())
    } else {
        ("planet-palette", PALETTE_H, palette_rgba8())
    }
}

impl Default for TerrainConfig {
    fn default() -> Self {
        Self {
            planet: 1,
            world_seed: DEMO_SEED,
            terrain: TerrainParams::demo_v3(),
            dataset: None,
            cells_per_edge: 32,
            lod: LodParams::default(),
            kappa: DEFAULT_KAPPA,
            stream: StreamConfig::default(),
            uploads_per_frame: 4,
            base_levels: 3,
            detail_budget_patches: 1500,
            max_requests_per_frame: 16,
            settle_each_frame: false,
            workers: 2,
            debug_cells: false,
            adaptive: false,
            budget: BudgetLimits::default(),
            diagnostics: false,
            retain_frames: 8,
            morph_enabled: true,
            morph_end_scale: 1.25,
            morph_frames: 8,
            always_reselect: false,
            upload_bytes_per_frame: 0,
            gpu_cull: false,
            gpu_gen: crate::gpu_stage::GpuGen::NONE,
            gpu_budget: engine_sdk::StageBudget::default(),
            predict_max_requests: 4,
            predict_max_pending: 24,
            predict_grace_frames: 8,
            predict_stride: 2,
        }
    }
}

/// Counted per-frame work.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainReport {
    pub frame: u64,
    pub stream: FrameReport,
    pub select: SelectStats,
    pub wanted_leaves: usize,
    pub drawn_leaves: usize,
    pub drawn_max_jump: u8,
    pub requests_issued: u32,
    pub requests_backpressure: u32,
    pub request_errors: u32,
    pub requests_cancelled: u32,
    pub upload_rejects: u32,
    pub destroyed: u32,
    pub held_meshes: usize,
    /// Patch requests issued and not yet resident.
    pub pending_requests: usize,
    /// Render items pushed this frame.
    pub draw_items: usize,
    /// Effective-cut leaves skipped by draw culling.
    pub culled_draws: u32,
    /// Items submitted RT-only (outside the raster frustum, inside the caster frustum).
    pub rt_only_items: usize,
    /// Casters dropped because the RT-only cap (`MAX_DRAWS_PER_FRAME`) was reached.
    pub rt_only_dropped: usize,
    /// Wanted pieces plus ancestors, and how many of them are resident.
    pub closure_cells: usize,
    pub closure_resident: usize,
    /// Splits removed by the effective-cut coarsen stage this frame.
    pub effective_coarsened: u32,
    /// Churn counters (only with `TerrainConfig::diagnostics`, else 0); see [`crate::churn`].
    pub level_changes: u32,
    pub drawn_appeared: u32,
    pub drawn_disappeared: u32,
    pub cull_toggles: u32,
    pub overlap_pairs: u32,
    pub flipflops: u32,
    pub flipflops_unexplained: u32,
    /// Why cells split last selection are not split now (diagnostics): total, culled this frame,
    /// below the hysteresis band, within the band or above tau (budget or trim), parent unsplit.
    pub unsplit: [u32; 6],
    /// Previously split cells not retained this frame because they had been culled for
    /// `retain_frames` frames already (the retention age bound).
    pub retain_expired: u32,
    /// Cells the selection dropped as culled that the draw pass nevertheless drew visibly
    /// (selection and draw culling disagree; diagnostics).
    pub unsplit_culled_drawn_visible: u32,
    /// Geomorph factor over the drawn cells of this frame (0 when nothing is drawn).
    pub morph_min: f64,
    pub morph_mean: f64,
    /// Cells that appeared by refinement (a parent was drawn last frame) and were not shown at
    /// morph 1 on their first frame. Expected 0.
    pub morph_first_frame_defects: u32,
    /// Largest morph a drawn cell showed in the frame before it was replaced by descendants.
    pub handover_gap_max: f64,
    /// Drawn cells replaced by descendants more than one level deeper this frame.
    pub multi_level_handovers: u32,
    /// The selection of the previous frame was reused (`select_cells` was not run; 07.1-27).
    pub reselect_skipped: bool,
    /// Resident-range probes the selection made this frame (0 when it was reused): a
    /// deterministic proxy for the held-table lookups of `select_cells` (07.1-27).
    pub range_lookups: u32,
    /// Leaves of the predicted selection (0 without a lookahead view; lookahead only).
    pub pred_wanted_leaves: usize,
    /// Requests issued this frame for predicted-only cells (low priority).
    pub pred_requests_issued: u32,
    /// Predicted-only requests outstanding (still at low priority).
    pub pred_pending: usize,
    /// Predicted requests that became needed by the current view and were raised to the normal
    /// priority this frame.
    pub pred_promoted: u32,
    /// Predicted-only requests cancelled this frame (the prediction went stale).
    pub pred_cancelled: u32,
    /// Finished cells left for a later frame by the upload byte cap this frame.
    pub upload_deferred: u32,
    /// The GPU stage (Phase 32): mode, promotions, fallbacks, residency.
    pub gpu: crate::gpu_stage::StageReport,
}

/// Streams, uploads and draws the terrain of any [`Topology`].
///
/// Each held cell owns one vertex buffer; drawn pieces are index-range draws into one shared
/// static index buffer per vertex class (created in `setup`, ADR-0013).
pub struct TerrainSystem<T: Topology> {
    cfg: TerrainConfig,
    terrain: Arc<PlanetTerrain>,
    topo: Arc<T>,
    model: LodModel,
    manager: StreamManager<CellKey<T>, CellSource<T>>,
    jobs: JobSystem,
    held: BTreeMap<T::Cell, HeldCell<T>>,
    /// Static culling data of the held cells (computed on first draw, dropped with the mesh).
    cull_cache: BTreeMap<T::Cell, CullBound>,
    requested: BTreeMap<T::Cell, (CellKey<T>, CancelToken)>,
    prev_split: BTreeSet<T::Cell>,
    last_view: Option<View>,
    /// Strict raster frustum when `last_view` carries the relaxed caster frustum (RT casters).
    raster_frustum: Option<[[f64; 4]; 6]>,
    wanted_split: BTreeSet<T::Cell>,
    wanted: Vec<T::Cell>,
    /// Wanted pieces plus all their ancestors (the fallback chains); kept resident.
    closure: BTreeSet<T::Cell>,
    drawn: Vec<T::Cell>,
    drawn_set: BTreeSet<T::Cell>,
    /// Split cells of the last drawn cut (see [`TerrainSystem::drawn_split`]).
    drawn_split: BTreeSet<T::Cell>,
    material: MaterialId,
    frame: u64,
    report: TerrainReport,
    /// Exact vertex count per vertex class (`None` for classes the topology does not use).
    vertex_counts: Vec<Option<u32>>,
    /// Per `Piece::variant`: (vertex class, first index, index count) in the shared buffer.
    variant_ranges: Vec<(u8, u32, u32)>,
    /// Shared index buffer per vertex class, created by `setup`.
    shared: Vec<Option<IndexBufferHandle>>,
    /// Caps in force for the current frame (see [`StreamBudget`]).
    budget: StreamBudget,
    /// Measured cost (ms) of the previous frame as reported by the app.
    frame_cost_ms: Option<f64>,
    /// Churn counters state (diagnostics only).
    churn: ChurnTracker<T::Cell>,
    /// Cells dropped from the split set by this frame's selection because they were culled
    /// (diagnostics only).
    unsplit_culled: BTreeSet<T::Cell>,
    /// Consecutive frames each retained culled cell has been kept split.
    retained_age: BTreeMap<T::Cell, u32>,
    /// Cells drawn (or culled in the partition) in the previous frame.
    prev_drawn: BTreeSet<T::Cell>,
    /// Shown morph factor per cell drawn in the last frame.
    morph_shown: BTreeMap<T::Cell, f64>,
    /// Bumped whenever `held` gains, replaces or loses a mesh (its ranges feed the selection).
    held_version: u64,
    /// The last real selection equalled its `prev_split` (predicts the next one will).
    settled: bool,
    /// The last selection that may be reused while the view stays inside its slack.
    reusable: Option<Reusable<T::Cell>>,
    /// Predicted view for the next `prepare` (see [`TerrainSystem::set_lookahead`]).
    predicted: Option<View>,
    /// Split set of the predicted selection (its own hysteresis state, like `prev_split`).
    pred_split: BTreeSet<T::Cell>,
    /// Pieces of the predicted selection with the urgency score each had when it was selected.
    pred_scored: Vec<(T::Cell, f64)>,
    /// Predicted pieces plus their ancestors.
    pred_closure: BTreeSet<T::Cell>,
    /// Requested cells still at the low predicted priority, with frames since the prediction last
    /// needed them.
    pred_requested: BTreeMap<T::Cell, u32>,
    /// GPU generation stage (off unless `TerrainConfig::gpu_gen` asks for a path).
    stage: crate::gpu_stage::GpuStage<T>,
}

/// A selection that a later frame may reuse instead of running `select_cells` again.
struct Reusable<C> {
    view: View,
    held_version: u64,
    selection: CellSelection<C>,
}

/// Maximum level difference across any shared edge of `cells` (cells may repeat).
fn max_level_jump<T: Topology>(topo: &T, cells: &[T::Cell]) -> u8 {
    let set: BTreeSet<T::Cell> = cells.iter().copied().collect();
    let mut jump = 0u8;
    let mut nb = Vec::new();
    for &p in &set {
        nb.clear();
        topo.neighbors(p, &mut nb);
        for &n in &nb {
            let mut cur = Some(n);
            while let Some(q) = cur {
                if set.contains(&q) {
                    jump = jump.max(topo.level(p).saturating_sub(topo.level(q)));
                    break;
                }
                cur = topo.primary_parent(q);
            }
        }
    }
    jump
}

/// Patch budget of the base class: every cell of levels `0..=base_levels` plus 16 spare.
#[must_use]
pub fn base_patch_budget(base_levels: u8) -> u64 {
    6 * ((1u64 << (2 * (u32::from(base_levels) + 1))) - 1) / 3 + 16
}

fn app_err(what: &str, e: impl std::fmt::Display) -> SdkError {
    SdkError::App(format!("{what}: {e}"))
}

impl<T: Topology> TerrainSystem<T> {
    /// Validates the configuration and builds the terrain, stream manager and worker pool.
    /// `topo` must have been built for `cfg.cells_per_edge`-compatible sampling.
    ///
    /// # Errors
    /// `SdkError::App` for an invalid configuration, `SdkError::Job` if workers cannot start.
    pub fn new(cfg: TerrainConfig, topo: T) -> Result<Self, SdkError> {
        if cfg.lod.max_level > MAX_LEVEL {
            return Err(SdkError::App("lod.max_level exceeds MAX_LEVEL".into()));
        }
        if cfg.lod.max_leaves < 6 || cfg.lod.max_leaves + DRAW_MARGIN > MAX_DRAWS_PER_FRAME {
            return Err(SdkError::App(format!(
                "lod.max_leaves must be in 6..={}",
                MAX_DRAWS_PER_FRAME - DRAW_MARGIN
            )));
        }
        if cfg.predict_stride < 1 {
            return Err(SdkError::App("predict_stride must be >= 1".into()));
        }
        if cfg.workers < 1 {
            return Err(SdkError::App("workers must be >= 1".into()));
        }
        if cfg.morph_enabled {
            if !(cfg.morph_end_scale.is_finite()
                && cfg.morph_end_scale >= 1.0
                && cfg.morph_end_scale < 1.9)
            {
                return Err(SdkError::App("morph_end_scale must be in 1.0..1.9".into()));
            }
            if cfg.morph_frames == 0 {
                return Err(SdkError::App(
                    "morph_frames must be >= 1 when morph is enabled".into(),
                ));
            }
        }
        let terrain = Arc::new(
            match &cfg.dataset {
                None => PlanetTerrain::new(cfg.world_seed, cfg.terrain, cfg.cells_per_edge),
                Some(ds) => {
                    PlanetTerrain::with_dataset(cfg.world_seed, cfg.terrain, cfg.cells_per_edge, ds)
                }
            }
            .map_err(|e| app_err("terrain", e))?,
        );
        let model = LodModel::for_topology(&terrain, cfg.kappa, topo.sample_angle0());
        let topo = Arc::new(topo);
        let variants = topo.index_variants();
        if variants.is_empty() {
            return Err(SdkError::App("topology has no index variants".into()));
        }
        let class_count = variants
            .iter()
            .map(|v| usize::from(v.vertex_class) + 1)
            .max()
            .unwrap_or(0);
        let mut vertex_counts: Vec<Option<u32>> = vec![None; class_count];
        let mut variant_ranges = Vec::with_capacity(variants.len());
        let mut class_len = vec![0u32; class_count];
        for v in &variants {
            let max_index = v.indices.iter().copied().max().unwrap_or(0);
            let slot = &mut vertex_counts[usize::from(v.vertex_class)];
            *slot = Some(slot.map_or(max_index + 1, |c| c.max(max_index + 1)));
            let count = u32::try_from(v.indices.len())
                .map_err(|_| SdkError::App("index variant too large".into()))?;
            let len = &mut class_len[usize::from(v.vertex_class)];
            variant_ranges.push((v.vertex_class, *len, count));
            *len = len
                .checked_add(count)
                .ok_or_else(|| SdkError::App("shared index buffer too large".into()))?;
        }
        let max_vertex_count = vertex_counts.iter().flatten().copied().max().unwrap_or(0);
        let bytes = if terrain.has_colour() {
            cell_payload_estimate_coloured(max_vertex_count)
        } else {
            cell_payload_estimate(max_vertex_count)
        };
        if cfg.adaptive
            && !(cfg.budget.target_ms.is_finite()
                && cfg.budget.target_ms > 0.0
                && cfg.budget.max_uploads >= 1
                && cfg.budget.max_starts >= 1
                && cfg.budget.max_requests >= 1)
        {
            return Err(SdkError::App("invalid adaptive budget limits".into()));
        }
        // Adaptive mode builds the stream manager and the upload byte cap at the hard maxima
        // (neither can change after construction) and throttles per frame below them.
        let mut stream_cfg = cfg.stream;
        let mut upload_slots = cfg.uploads_per_frame;
        if cfg.adaptive {
            stream_cfg.max_starts_per_frame =
                stream_cfg.max_starts_per_frame.max(cfg.budget.max_starts);
            stream_cfg.max_completions_per_frame = stream_cfg
                .max_completions_per_frame
                .max(cfg.budget.max_starts);
            upload_slots = upload_slots.max(cfg.budget.max_uploads);
        }
        let mut residency = ResidencyManager::new(u64::from(upload_slots) * bytes);
        let base_patches = base_patch_budget(cfg.base_levels);
        residency.set_class_budget(
            BASE_CLASS,
            ClassBudget {
                cpu_bytes: base_patches * bytes,
                gpu_bytes: base_patches * bytes,
            },
        );
        residency.set_class_budget(
            DETAIL_CLASS,
            ClassBudget {
                cpu_bytes: cfg.detail_budget_patches * bytes,
                gpu_bytes: cfg.detail_budget_patches * bytes,
            },
        );
        let source = Arc::new(CellSource::new(
            topo.clone(),
            terrain.clone(),
            model,
            cfg.debug_cells,
            max_vertex_count,
        ));
        let mut manager = StreamManager::new(stream_cfg, residency, source)
            .map_err(|e| app_err("stream manager", e))?;
        manager.set_deterministic(cfg.settle_each_frame);
        let jobs = JobSystem::builder().workers(cfg.workers).build()?;
        let budget = StreamBudget::base(&cfg);
        let stage = crate::gpu_stage::GpuStage::new(
            cfg.gpu_gen,
            cfg.gpu_budget,
            &terrain,
            model,
            cfg.debug_cells,
        );
        Ok(Self {
            stage,
            budget,
            frame_cost_ms: None,
            churn: ChurnTracker::default(),
            unsplit_culled: BTreeSet::new(),
            retained_age: BTreeMap::new(),
            prev_drawn: BTreeSet::new(),
            morph_shown: BTreeMap::new(),
            held_version: 0,
            settled: false,
            reusable: None,
            predicted: None,
            pred_split: BTreeSet::new(),
            pred_scored: Vec::new(),
            pred_closure: BTreeSet::new(),
            pred_requested: BTreeMap::new(),
            cfg,
            terrain,
            topo,
            model,
            manager,
            jobs,
            held: BTreeMap::new(),
            cull_cache: BTreeMap::new(),
            requested: BTreeMap::new(),
            prev_split: BTreeSet::new(),
            last_view: None,
            raster_frustum: None,
            wanted_split: BTreeSet::new(),
            wanted: Vec::new(),
            closure: BTreeSet::new(),
            drawn: Vec::new(),
            drawn_set: BTreeSet::new(),
            drawn_split: BTreeSet::new(),
            material: MaterialId::DEFAULT,
            frame: 0,
            report: TerrainReport::default(),
            shared: vec![None; vertex_counts.len()],
            vertex_counts,
            variant_ranges,
        })
    }

    #[must_use]
    pub fn config(&self) -> &TerrainConfig {
        &self.cfg
    }

    #[must_use]
    pub fn terrain(&self) -> &Arc<PlanetTerrain> {
        &self.terrain
    }

    #[must_use]
    pub fn model(&self) -> &LodModel {
        &self.model
    }

    /// Sets the screen-space error threshold (pixels) of the cut selection from the next
    /// `prepare` on. Every selection, morph and bound computation reads it per frame, so the
    /// proofs hold for any value; an app that varies it must do so smoothly. Non-finite and
    /// non-positive values are ignored.
    /// With `Some(strict)` the selection view's frustum is the relaxed caster frustum: leaves that
    /// fail the strict raster test (horizon or frustum) but pass the caster frustum are submitted
    /// RT-only instead of culled. `None` (default) changes nothing.
    pub fn set_raster_frustum(&mut self, strict: Option<[[f64; 4]; 6]>) {
        self.raster_frustum = strict;
    }

    pub fn set_tau_px(&mut self, tau_px: f64) {
        if tau_px.is_finite() && tau_px > 0.0 {
            self.cfg.lod.tau_px = tau_px;
        }
    }

    /// Feeds the measured cost (ms of prepare plus gpu_frame) of the previous frame; it sets the
    /// caps of the next `prepare` and `gpu_frame` when `TerrainConfig::adaptive` is on. The
    /// terrain never reads a clock. Non-finite and negative values count as absent.
    pub fn set_frame_cost(&mut self, ms: f64) {
        self.frame_cost_ms = (ms.is_finite() && ms >= 0.0).then_some(ms);
    }

    /// BLOCKING: waits until every job started so far has finished (its completion is applied by
    /// the next `gpu_frame`). For benches and tests that model workers finishing within a frame
    /// without sleeping; never call it on a production frame path.
    pub fn wait_for_workers(&mut self) {
        self.manager.settle();
    }

    /// The per-frame caps currently in force.
    #[must_use]
    pub fn stream_budget(&self) -> StreamBudget {
        self.budget
    }

    /// The topology this system streams.
    #[must_use]
    pub fn topology(&self) -> &Arc<T> {
        &self.topo
    }

    /// The terrain material (the debug-palette material when `debug_cells` is set).
    #[must_use]
    pub fn material(&self) -> MaterialId {
        self.material
    }

    /// Creates the palette texture, the terrain material and one shared static index buffer per
    /// vertex class (all index variants of a class concatenated).
    ///
    /// # Errors
    /// Propagates texture, material and buffer creation errors.
    pub fn setup(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        let (label, rows, data) = palette_for(
            &self.cfg.terrain,
            self.cfg.dataset.is_some(),
            self.cfg.debug_cells,
            self.cfg.world_seed,
        );
        let tex = resources.create_texture(label, PALETTE_W, rows, &data)?;
        let mut lists: Vec<Vec<u32>> = vec![Vec::new(); self.shared.len()];
        for v in self.topo.index_variants() {
            lists[usize::from(v.vertex_class)].extend_from_slice(&v.indices);
        }
        for (class, list) in lists.iter().enumerate() {
            if !list.is_empty() {
                self.shared[class] = Some(resources.create_index_buffer("terrain-indices", list)?);
            }
        }
        self.material = scene.add_material(Material {
            base_color: [1.0; 4],
            base_color_texture: Some(tex),
            ..Material::default()
        })?;
        // Compile the GPU kernels now (loading), not on the first batch of a frame.
        self.stage.prepare(resources.compute_host());
        Ok(())
    }

    /// Destroys the held cell meshes and the shared index buffers. Call once before the backend
    /// goes away if buffers must be released explicitly (otherwise they die with the backend).
    ///
    /// # Errors
    /// Propagates backend destroy errors (the first one; all destroys are attempted).
    pub fn teardown(&mut self, resources: &mut Resources<'_>) -> Result<(), SdkError> {
        let mut first: Option<SdkError> = None;
        self.stage.shutdown();
        self.held_version += 1;
        for (_, h) in std::mem::take(&mut self.held) {
            if let Err(e) = resources.destroy_mesh(h.mesh) {
                first.get_or_insert(e);
            }
        }
        for slot in &mut self.shared {
            if let Some(ib) = slot.take()
                && let Err(e) = resources.destroy_index_buffer(ib)
            {
                first.get_or_insert(e);
            }
        }
        first.map_or(Ok(()), Err)
    }

    /// Sets the predicted view (the camera some horizon ahead) used by the next `prepare`, or
    /// `None` to drop the prediction. Cells only the predicted view needs are requested at the
    /// lowest priority with leftover capacity, are kept resident (touched) while predicted, and
    /// never change which cells are drawn beyond what is already resident. The terrain reads no
    /// clock: the caller owns the prediction and must feed it deterministically.
    pub fn set_lookahead(&mut self, view: Option<View>) {
        self.predicted = view;
    }

    /// Reruns the predicted selection (every `predict_stride` frames) and rebuilds its scored
    /// pieces and ancestor closure; clears them when there is no predicted view.
    fn refresh_prediction(&mut self) {
        let Some(pv) = self.predicted else {
            self.pred_split.clear();
            self.pred_scored.clear();
            self.pred_closure.clear();
            return;
        };
        let stride = u64::from(self.cfg.predict_stride.max(1));
        if !self.pred_scored.is_empty() && !self.frame.is_multiple_of(stride) {
            return;
        }
        let held = &self.held;
        let sel = select_cells_with(
            &*self.topo,
            &self.model,
            &self.cfg.lod,
            &pv,
            &self.pred_split,
            &|id| held.get(&id).map(|h| h.range),
            false,
        );
        self.pred_scored = sel
            .pieces
            .iter()
            .map(|p| {
                let score = if self.held.contains_key(&p.cell) {
                    0.0
                } else {
                    request_score(
                        &self.model,
                        &pv,
                        &self.topo.footprint(p.cell),
                        self.model.height,
                        self.topo.level(p.cell),
                    )
                };
                (p.cell, score)
            })
            .collect();
        self.pred_split = sel.split;
        let cells: Vec<T::Cell> = sel.pieces.iter().map(|p| p.cell).collect();
        self.pred_closure = wanted_closure(&*self.topo, &cells);
    }

    /// `App::update` step: select (with hysteresis), cancel stale requests, issue capped requests.
    pub fn prepare(&mut self, view: &View) {
        self.prepare_with(view, &mut NoProbe);
    }

    /// [`TerrainSystem::prepare`] with scoped timing hooks (identical results).
    pub fn prepare_with(&mut self, view: &View, probe: &mut dyn ScopeProbe) {
        let mut rep = TerrainReport {
            frame: self.frame,
            ..TerrainReport::default()
        };
        self.last_view = Some(*view);
        self.budget = StreamBudget::next(&self.cfg, self.budget.scale, self.frame_cost_ms);
        probe.begin(Scope::Select);
        // A selection is a pure function of the view, `prev_split`, the held ranges, the (fixed)
        // configuration and the model. The previous one is reused only when it was a fixed point
        // of the hysteresis (it equals the `prev_split` it was computed from, nothing retained),
        // hit no budget, no meshes were uploaded or destroyed since, and the view moved less than
        // its recorded slack (identical views always qualify). `diagnostics` and
        // `always_reselect` force the real call.
        //
        // Why the reused result (including `stats`) is exactly what the real call would return:
        // the slack bounds every threshold the selection evaluates (distance thresholds, cone,
        // horizon, frustum planes) for every evaluated cell, so each cell is culled, split or kept
        // exactly as before. The heap pop order may differ under a view change, but without a
        // budget hit it cannot change the outcome: the node budget counts the same evaluated
        // cells, and the running piece estimate never decreases (a cube split adds three; an
        // eager hex split removes at most the pieces of its forced group and adds at least their
        // children), so a re-run cannot newly trip `leaf_budget_hit` when the stored run did not.
        // `reselect_equality.rs` checks the consequence on scripted and seeded random flights.
        let reuse = !self.cfg.always_reselect
            && !self.cfg.diagnostics
            && self.retained_age.is_empty()
            && self.reusable.as_ref().is_some_and(|r| {
                r.held_version == self.held_version && r.selection.slack.allows(&r.view, view)
            });
        rep.reselect_skipped = reuse;
        let mut sel = if let (true, Some(r)) = (reuse, self.reusable.as_ref()) {
            r.selection.clone()
        } else {
            let held = &self.held;
            let probes = std::cell::Cell::new(0u32);
            // The margins only matter when this selection can become a fixed point, which is
            // predicted by the previous one being a fixed point (a misprediction only costs one
            // extra real selection, never a wrong reuse).
            let want_slack = !self.cfg.always_reselect && !self.cfg.diagnostics && self.settled;
            let fresh = select_cells_with(
                &*self.topo,
                &self.model,
                &self.cfg.lod,
                view,
                &self.prev_split,
                &|id| {
                    probes.set(probes.get().saturating_add(1));
                    held.get(&id).map(|h| h.range)
                },
                want_slack,
            );
            self.settled = fresh.split == self.prev_split;
            rep.range_lookups = probes.get();
            let st = &fresh.stats;
            let clean = !st.node_budget_hit
                && !st.leaf_budget_hit
                && st.trimmed_splits == 0
                && self.settled;
            self.reusable = (clean && want_slack).then(|| Reusable {
                view: *view,
                held_version: self.held_version,
                selection: fresh.clone(),
            });
            fresh
        };
        probe.end(Scope::Select);
        // Pieces added by the retention: drawn if resident, never requested (they are not visible,
        // and requests for them would compete with the detail the camera is waiting for).
        let mut before: BTreeSet<T::Cell> = BTreeSet::new();
        probe.begin(Scope::Closure);
        if self.cfg.retain_frames > 0 {
            // Cells culled this frame keep their split for at most `retain_frames` frames, so a
            // cell that leaves the view and returns is not split again (flip-flop).
            let limit = self.cfg.retain_frames;
            let ages = &self.retained_age;
            let candidates: BTreeSet<T::Cell> = self
                .prev_split
                .iter()
                .copied()
                .filter(|c| ages.get(c).is_none_or(|a| *a < limit))
                .collect();
            rep.retain_expired = u32::try_from(
                self.prev_split
                    .iter()
                    .filter(|c| ages.get(c).is_some_and(|a| *a >= limit) && !sel.split.contains(c))
                    .count(),
            )
            .unwrap_or(u32::MAX);
            let held = &self.held;
            let r = retain_culled_known(
                &*self.topo,
                &self.model,
                &self.cfg.lod,
                view,
                &candidates,
                &|id| held.get(&id).map(|h| h.range),
                &mut sel.split,
                Some(sel.pieces.len()),
            );
            sel.stats.retained_culled = u32::try_from(r.cells.len()).unwrap_or(u32::MAX);
            sel.stats.retain_rejected = r.rejected;
            if !r.cells.is_empty() {
                before = sel.pieces.iter().map(|p| p.cell).collect();
                sel.pieces = match r.pieces {
                    Some(p) => p,
                    None => {
                        let mut p = Vec::new();
                        self.topo.pieces(&sel.split, &mut p);
                        p
                    }
                };
                sel.stats.leaves = sel.pieces.len();
            }
            self.retained_age = r
                .cells
                .iter()
                .map(|c| (*c, self.retained_age.get(c).copied().unwrap_or(0) + 1))
                .collect();
        }
        probe.end(Scope::Closure);
        // Urgency of each piece that is not resident yet: nearest and largest screen-space error
        // first. Resident pieces need no request, so they are not scored.
        probe.begin(Scope::Score);
        let scored: Vec<(T::Cell, f64)> = sel
            .pieces
            .iter()
            .filter(|p| {
                before.is_empty() || before.contains(&p.cell) || self.held.contains_key(&p.cell)
            })
            .map(|p| {
                let score = if self.held.contains_key(&p.cell) {
                    0.0
                } else {
                    request_score(
                        &self.model,
                        view,
                        &self.topo.footprint(p.cell),
                        self.model.height,
                        self.topo.level(p.cell),
                    )
                };
                (p.cell, score)
            })
            .collect();
        probe.end(Scope::Score);
        probe.begin(Scope::Cull);
        if self.cfg.diagnostics {
            let held = &self.held;
            let (u, culled_cells) = unsplit_reasons(
                &*self.topo,
                &self.model,
                &self.cfg.lod,
                view,
                &self.prev_split,
                &sel.split,
                &|id| held.get(&id).map(|h| h.range),
            );
            self.unsplit_culled = culled_cells.into_iter().collect();
            rep.unsplit = [
                u.total,
                u.culled,
                u.culled_horizon,
                u.below_band,
                u.within_band_or_above,
                u.cascade,
            ];
        }
        probe.end(Scope::Cull);
        probe.begin(Scope::SetBuild);
        self.prev_split.clone_from(&sel.split);
        self.wanted_split = sel.split;
        self.wanted = sel.pieces.iter().map(|p| p.cell).collect();
        rep.select = sel.stats;
        rep.wanted_leaves = self.wanted.len();

        // Requests that finished (resident) or failed/were evicted no longer count as pending.
        let manager = &self.manager;
        self.requested.retain(|_, (key, _)| {
            !matches!(manager.state(key), None | Some(ResidencyState::GpuResident))
        });

        let closure = wanted_closure(&*self.topo, &self.wanted);
        self.refresh_prediction();
        rep.pred_wanted_leaves = self.pred_scored.len();
        // Predicted requests that finished are no longer outstanding; those the current view now
        // needs are raised to the normal priority (they keep their place in the queue).
        {
            let requested = &self.requested;
            self.pred_requested.retain(|c, _| requested.contains_key(c));
        }
        let promote: Vec<T::Cell> = self
            .pred_requested
            .keys()
            .filter(|c| closure.contains(c))
            .copied()
            .collect();
        for c in promote {
            if let Some((key, _)) = self.requested.get(&c) {
                self.manager
                    .set_priority(key, priority_for_level(self.topo.level(c)));
            }
            self.pred_requested.remove(&c);
            rep.pred_promoted += 1;
        }
        for (c, age) in &mut self.pred_requested {
            if self.pred_closure.contains(c) {
                *age = 0;
            } else {
                *age += 1;
            }
        }
        // A request is kept while the current view or the prediction needs it, and a
        // predicted-only one for a few more frames (grace) so a prediction that wobbles at its
        // edge does not cancel and re-issue the same cell.
        let grace = self.cfg.predict_grace_frames;
        let ids: BTreeSet<T::Cell> = self
            .requested
            .keys()
            .copied()
            .filter(|c| {
                !self.pred_closure.contains(c)
                    && self.pred_requested.get(c).is_none_or(|a| *a > grace)
            })
            .collect();
        for id in stale_requests(&ids, &closure) {
            if let Some((key, token)) = self.requested.remove(&id) {
                token.cancel();
                let _ = self.manager.cancel(&key);
                if self.pred_requested.remove(&id).is_some() {
                    rep.pred_cancelled += 1;
                } else {
                    rep.requests_cancelled += 1;
                }
            }
        }

        // Keep the manager queue short so the next frame's nearest-first order is not stuck
        // behind a stale backlog: the queue holds at most two frames of starts, and the
        // in-flight window bounds started-but-not-uploaded work.
        let queued = self.manager.pending_len();
        let in_flight = self.manager.in_flight_len();
        let window = self.budget.uploads as usize * IN_FLIGHT_PER_UPLOAD;
        let issue = (self.budget.requests as usize)
            .min((self.budget.starts as usize * QUEUE_FRAMES).saturating_sub(queued))
            .min(window.saturating_sub(in_flight));
        self.closure = closure;
        probe.end(Scope::SetBuild);
        probe.begin(Scope::Requests);
        let planned = {
            let held = &self.held;
            let requested = &self.requested;
            plan_requests_scored(
                &*self.topo,
                &scored,
                &|id| held.contains_key(&id),
                &|id| requested.contains_key(&id),
                issue,
            )
        };
        for id in planned {
            let Ok(key) = CellKey::new(&self.topo, self.cfg.planet, id) else {
                rep.request_errors += 1;
                continue;
            };
            let token = CancelToken::new();
            let class = if self.topo.level(id) <= self.cfg.base_levels {
                BASE_CLASS
            } else {
                DETAIL_CLASS
            };
            let req =
                StreamRequest::new(key.clone(), priority_for_level(self.topo.level(id)), class)
                    .with_cancel(token.clone());
            match self.manager.request(req) {
                Ok(()) => {
                    self.requested.insert(id, (key, token));
                    rep.requests_issued += 1;
                }
                Err(StreamError::Duplicate(_) | StreamError::QueueFull { .. }) => {
                    rep.requests_backpressure += 1;
                }
                Err(_) => rep.request_errors += 1,
            }
        }
        // Lookahead: leftover capacity goes to cells only the predicted view needs, at the lowest
        // priority, bounded by their own outstanding cap and by the free start slots, so they never
        // delay or queue ahead of the work the camera is waiting for.
        if self.predicted.is_some() {
            let issued_now = rep.requests_issued as usize;
            let spare_starts = (self.budget.starts as usize).saturating_sub(queued + issued_now);
            let room = issue
                .saturating_sub(issued_now)
                .min(self.cfg.predict_max_requests as usize)
                .min(
                    (self.cfg.predict_max_pending as usize)
                        .saturating_sub(self.pred_requested.len()),
                )
                .min(spare_starts);
            if room > 0 {
                let planned = {
                    let held = &self.held;
                    let requested = &self.requested;
                    plan_requests_scored(
                        &*self.topo,
                        &self.pred_scored,
                        &|id| held.contains_key(&id),
                        &|id| requested.contains_key(&id),
                        room,
                    )
                };
                for id in planned {
                    let Ok(key) = CellKey::new(&self.topo, self.cfg.planet, id) else {
                        rep.request_errors += 1;
                        continue;
                    };
                    let token = CancelToken::new();
                    let class = if self.topo.level(id) <= self.cfg.base_levels {
                        BASE_CLASS
                    } else {
                        DETAIL_CLASS
                    };
                    let req = StreamRequest::new(key.clone(), Priority::Low, class)
                        .with_cancel(token.clone());
                    match self.manager.request(req) {
                        Ok(()) => {
                            self.requested.insert(id, (key, token));
                            self.pred_requested.insert(id, 0);
                            rep.pred_requests_issued += 1;
                        }
                        Err(StreamError::Duplicate(_) | StreamError::QueueFull { .. }) => {
                            rep.requests_backpressure += 1;
                        }
                        Err(_) => rep.request_errors += 1,
                    }
                }
            }
        }
        rep.pred_pending = self.pred_requested.len();
        rep.pending_requests = self.requested.len();
        probe.end(Scope::Requests);
        self.report = rep;
    }

    /// `App::gpu_frame` step: advance streaming and upload on the frame thread, destroy meshes
    /// of silently evicted patches, compute the effective cut and rewrite `scene.items`.
    ///
    /// The planetary app owns the whole item list, so `scene.items` is cleared every frame.
    ///
    /// # Errors
    /// Propagates stream, GPU and position errors.
    pub fn gpu_frame(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        self.gpu_frame_with(resources, scene, &mut NoProbe)
    }

    /// Like [`TerrainSystem::gpu_frame`], reporting the `gpu_frame` scopes to `probe`.
    ///
    /// # Errors
    /// Resource errors, a draw budget overrun or a missing shared index buffer.
    pub fn gpu_frame_with(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
        probe: &mut dyn ScopeProbe,
    ) -> Result<(), SdkError> {
        self.frame += 1;
        probe.begin(Scope::Upload);
        let topo = &self.topo;
        let base_levels = self.cfg.base_levels;
        let mut uploader = Budgeted {
            is_base: |k: &CellKey<T>| topo.level(k.cell) <= base_levels,
            inner: GpuUploader {
                resources: &mut *resources,
                held: &mut self.held,
                vertex_counts: &self.vertex_counts,
                rejected: Vec::new(),
            },
            // The byte cap alone admits more small cells (hex pentagons and half cells are
            // smaller than the estimate), so the count cap is always enforced here.
            left: if self.cfg.adaptive {
                self.budget.uploads
            } else {
                self.cfg.uploads_per_frame
            },
            done: 0,
            bytes_left: if self.cfg.upload_bytes_per_frame == 0 {
                u64::MAX
            } else {
                self.cfg.upload_bytes_per_frame
            },
            capped: false,
            deferred: 0,
        };
        let stream = self
            .manager
            .update(&self.jobs, self.frame, &mut uploader)
            .map_err(|e| app_err("stream update", e))?;
        engine_sdk::memory::set("streaming.cpu", self.manager.residency().cpu_used_total());
        if uploader.done > 0 {
            self.held_version += 1;
        }
        self.report.upload_deferred = uploader.deferred;
        probe.end(Scope::Upload);
        probe.begin(Scope::Effective);
        let rejected = std::mem::take(&mut uploader.inner.rejected);
        if self.cfg.settle_each_frame {
            // Test-only determinism: production never blocks on workers.
            self.manager.settle();
        }
        for key in &rejected {
            let _ = self.manager.evict(key);
        }
        let upload_rejects = u32::try_from(rejected.len()).unwrap_or(u32::MAX);

        // Destroy meshes of patches that are no longer GPU resident before building draws.
        let stale: Vec<T::Cell> = self
            .held
            .iter()
            .filter(|(_, h)| self.manager.state(&h.key) != Some(ResidencyState::GpuResident))
            .map(|(id, _)| *id)
            .collect();
        let mut destroyed = 0u32;
        let mut destroyed_ids: Vec<T::Cell> = Vec::new();
        for id in stale {
            self.cull_cache.remove(&id);
            if let Some(h) = self.held.remove(&id) {
                self.held_version += 1;
                resources.destroy_mesh(h.mesh)?;
                destroyed += 1;
                if self.cfg.diagnostics {
                    destroyed_ids.push(id);
                }
            }
        }

        let held = &self.held;
        let mut eff = effective_cut(&*self.topo, &self.wanted_split, &|id| {
            held.contains_key(&id)
        });
        self.drawn_split = std::mem::take(&mut eff.split);
        // Keep every wanted piece and its ancestors fresh in the residency LRU: an ancestor of a
        // drawn leaf is not drawn itself, so without this it would be the first eviction victim
        // and the fallback chain under the camera would be lost (holes back to the base level).
        // Predicted cells go first so the current ones are the most recently used.
        for id in &self.pred_closure {
            if let Some(h) = self.held.get(id) {
                let _ = self.manager.resolve(&h.key);
            }
        }
        let mut closure_resident = 0usize;
        for id in &self.closure {
            if let Some(h) = self.held.get(id) {
                let _ = self.manager.resolve(&h.key);
                closure_resident += 1;
            }
        }
        probe.end(Scope::Effective);
        probe.begin(Scope::Draws);
        let gpu_cull = self.cfg.gpu_cull
            && scene.caps.gpu_cull()
            && self.last_view.is_some()
            && self.raster_frustum.is_none();
        scene.cull_bounds.clear();
        scene.cull_frame = None;
        scene.items.clear();
        self.drawn.clear();
        self.drawn_set.clear();
        let mut culled = 0u32;
        let mut rt_only_items = 0usize;
        let mut rt_only_dropped = 0usize;
        let strict_view = self.raster_frustum.zip(self.last_view).map(|(f, v)| View {
            frustum: Some(f),
            ..v
        });
        let mut culled_cells: BTreeSet<T::Cell> = BTreeSet::new();
        let occluder = self.model.radius + self.model.height.min;
        let mut new_shown: BTreeMap<T::Cell, f64> = BTreeMap::new();
        let mut refine_cells: Vec<T::Cell> = Vec::new();
        let mut parent_buf: Vec<T::Cell> = Vec::new();
        for piece in &eff.pieces {
            let leaf = piece.cell;
            let Some(h) = self.held.get(&leaf) else {
                continue;
            };
            let morph = if let Some(&m) = new_shown.get(&leaf) {
                m
            } else {
                let level = self.topo.level(leaf);
                let m_dist = match &self.last_view {
                    Some(view) if self.cfg.morph_enabled && level >= 1 => {
                        let fp = self.topo.footprint(leaf);
                        let d = cell_distance(self.model.radius, view.eye, &fp, h.range);
                        let d = if d > self.cfg.lod.min_distance {
                            d
                        } else {
                            self.cfg.lod.min_distance
                        };
                        let tau = self.cfg.lod.tau_px;
                        let d_start = refine_distance(&self.model, view.proj_scale, tau, level - 1);
                        let d_end = self.cfg.morph_end_scale
                            * refine_distance(&self.model, view.proj_scale, tau, level);
                        morph_factor(d, d_start, d_end)
                    }
                    _ => 0.0,
                };
                let m = if !self.cfg.morph_enabled || level == 0 {
                    0.0
                } else if let Some(&prev) = self.morph_shown.get(&leaf) {
                    m_dist.max(prev - 1.0 / f64::from(self.cfg.morph_frames))
                } else {
                    parent_buf.clear();
                    self.topo.parents(leaf, &mut parent_buf);
                    if parent_buf.iter().any(|q| self.prev_drawn.contains(q)) {
                        refine_cells.push(leaf);
                        1.0
                    } else {
                        m_dist
                    }
                };
                new_shown.insert(leaf, m);
                m
            };
            let mut rt_only = false;
            let record = |drawn: &mut Vec<T::Cell>, set: &mut BTreeSet<T::Cell>| {
                if drawn.last() != Some(&leaf) {
                    drawn.push(leaf);
                }
                set.insert(leaf);
            };
            if gpu_cull {
                // The kernel decides on the GPU; the bound is static per cell.
                let b = match self.cull_cache.get(&leaf) {
                    Some(b) => *b,
                    None => {
                        let fp = self.topo.footprint(leaf);
                        let b = cull_bound_of(self.model.radius, &fp, h.range);
                        self.cull_cache.insert(leaf, b);
                        b
                    }
                };
                scene.cull_bounds.push(b);
            } else if let Some(view) = &self.last_view {
                let fp = self.topo.footprint(leaf);
                let bound = cell_bound(self.model.radius, &fp, h.range);
                // Strict raster test (the strict frustum when casters are on, else the view's).
                let sv = strict_view.as_ref().unwrap_or(view);
                let visible = horizon_visible(self.model.radius, sv.eye, &fp, h.range, occluder)
                    && (eye_in_cone(sv.eye, &fp) || frustum_visible(sv, &bound));
                // A caster skips the horizon test: a ridge beyond it can shadow visible slopes.
                rt_only = !visible
                    && strict_view.is_some()
                    && (eye_in_cone(view.eye, &fp) || frustum_visible(view, &bound));
                if !visible && !rt_only {
                    culled += 1;
                    if self.cfg.diagnostics {
                        culled_cells.insert(leaf);
                    }
                    // Culled leaves still belong to the drawn partition.
                    record(&mut self.drawn, &mut self.drawn_set);
                    continue;
                }
            }
            if rt_only {
                if rt_only_items >= MAX_DRAWS_PER_FRAME {
                    rt_only_dropped += 1;
                    record(&mut self.drawn, &mut self.drawn_set);
                    continue;
                }
            } else if scene.items.len() - rt_only_items >= MAX_DRAWS_PER_FRAME {
                return Err(SdkError::App(format!(
                    "draw budget exceeded: {} items",
                    scene.items.len() - rt_only_items + 1
                )));
            }
            let Some(&(class, first, count)) = self.variant_ranges.get(usize::from(piece.variant))
            else {
                return Err(SdkError::App(format!(
                    "piece variant {} out of range",
                    piece.variant
                )));
            };
            let Some(Some(shared)) = self.shared.get(usize::from(class)) else {
                return Err(SdkError::App(
                    "shared index buffer missing (setup not run)".into(),
                ));
            };
            let mesh = h.mesh.with_index_range(shared, first, count)?;
            let _ = self.manager.resolve(&h.key);
            let position =
                WorldPos::from_xyz(scene.frames.root(), h.origin.x, h.origin.y, h.origin.z)?;
            let item = RenderItem::new(mesh, position)
                .with_material(self.material)
                .with_morph(morph as f32);
            if rt_only {
                rt_only_items += 1;
                scene.items.push(item.with_rt_only());
            } else {
                scene.items.push(item);
            }
            record(&mut self.drawn, &mut self.drawn_set);
        }

        if gpu_cull && let Some(view) = &self.last_view {
            scene.cull_frame = Some(cull_frame_of(view, occluder));
        }
        probe.end(Scope::Draws);
        probe.begin(Scope::Bookkeeping);
        // Morph bookkeeping: counters, then roll the per-frame state.
        let defects = refine_cells
            .iter()
            .filter(|c| new_shown.get(c).is_none_or(|&m| m != 1.0))
            .count();
        self.report.morph_first_frame_defects = u32::try_from(defects).unwrap_or(u32::MAX);
        if new_shown.is_empty() {
            self.report.morph_min = 0.0;
            self.report.morph_mean = 0.0;
        } else {
            let mut lo = 1.0f64;
            let mut sum = 0.0f64;
            for &m in new_shown.values() {
                lo = lo.min(m);
                sum += m;
            }
            self.report.morph_min = lo;
            self.report.morph_mean = sum / new_shown.len() as f64;
        }
        let mut gap_max = 0.0f64;
        let mut replaced_deep: BTreeSet<T::Cell> = BTreeSet::new();
        let mut children: Vec<T::Cell> = Vec::new();
        for c in self.prev_drawn.difference(&self.drawn_set) {
            children.clear();
            self.topo.children(*c, &mut children);
            if children.iter().any(|k| self.drawn_set.contains(k)) {
                gap_max = gap_max.max(self.morph_shown.get(c).copied().unwrap_or(0.0));
            }
        }
        for d in self.drawn_set.difference(&self.prev_drawn) {
            parent_buf.clear();
            self.topo.parents(*d, &mut parent_buf);
            if parent_buf
                .iter()
                .any(|q| self.prev_drawn.contains(q) && !self.drawn_set.contains(q))
            {
                // A direct parent was replaced: an ordinary one-level handover.
                continue;
            }
            // Walk up to the first previously drawn ancestor that is gone now; two or more
            // levels up is a multi-level handover (the single-parent target cannot be exact).
            let mut cur = self.topo.primary_parent(*d);
            let mut depth = 1u32;
            while let Some(a) = cur {
                if self.prev_drawn.contains(&a) && !self.drawn_set.contains(&a) {
                    if depth >= 2 {
                        replaced_deep.insert(a);
                        gap_max = gap_max.max(self.morph_shown.get(&a).copied().unwrap_or(0.0));
                    }
                    break;
                }
                cur = self.topo.primary_parent(a);
                depth += 1;
            }
        }
        self.report.handover_gap_max = gap_max;
        self.report.multi_level_handovers = u32::try_from(replaced_deep.len()).unwrap_or(u32::MAX);
        self.prev_drawn.clone_from(&self.drawn_set);
        self.morph_shown = new_shown;

        if self.cfg.diagnostics {
            let sel = &self.report.select;
            let flags = ChurnFlags {
                budget_or_trim: sel.trimmed_splits > 0
                    || sel.node_budget_hit
                    || sel.leaf_budget_hit
                    || sel.retain_rejected > 0
                    || self.report.retain_expired > 0
                    || eff.coarsened > 0,
            };
            let culled_for_diag = culled_cells.clone();
            let c = self.churn.observe(
                &*self.topo,
                self.frame,
                &eff.pieces,
                &self.drawn_set,
                culled_cells,
                &self.drawn_split,
                flags,
                &destroyed_ids,
            );
            self.report.unsplit_culled_drawn_visible = u32::try_from(
                self.unsplit_culled
                    .iter()
                    .filter(|x| self.drawn_set.contains(x) && !culled_for_diag.contains(x))
                    .count(),
            )
            .unwrap_or(u32::MAX);
            self.report.level_changes = c.level_changes;
            self.report.drawn_appeared = c.drawn_appeared;
            self.report.drawn_disappeared = c.drawn_disappeared;
            self.report.cull_toggles = c.cull_toggles;
            self.report.overlap_pairs = c.overlap_pairs;
            self.report.flipflops = c.flipflops;
            self.report.flipflops_unexplained = c.flipflops_unexplained;
        }
        self.report.effective_coarsened = eff.coarsened;
        self.report.frame = self.frame;
        self.report.stream = stream;
        self.report.drawn_leaves = self.drawn.len();
        self.report.drawn_max_jump = max_level_jump(
            &*self.topo,
            &eff.pieces.iter().map(|p| p.cell).collect::<Vec<_>>(),
        );
        self.report.held_meshes = self.held.len();
        self.report.upload_rejects = upload_rejects;
        self.report.destroyed = destroyed;
        self.report.draw_items = scene.items.len() - rt_only_items;
        self.report.rt_only_items = rt_only_items;
        self.report.rt_only_dropped = rt_only_dropped;
        self.report.culled_draws = culled;
        self.report.closure_cells = self.closure.len();
        self.report.closure_resident = closure_resident;
        // The GPU stage runs last: the CPU meshes of this frame are already drawn, a ready GPU
        // result only rewrites vertex data on the GPU and nothing here waits (ADR-0047).
        self.stage.frame(
            resources.compute_host(),
            &*self.topo,
            &self.held,
            &self.drawn,
            self.frame,
        );
        self.report.gpu = self.stage.report().clone();
        probe.end(Scope::Bookkeeping);
        Ok(())
    }

    /// The GPU generation stage (counters, latencies of promoted tiles).
    #[must_use]
    pub fn gpu_stage(&self) -> &crate::gpu_stage::GpuStage<T> {
        &self.stage
    }

    #[must_use]
    pub fn report(&self) -> &TerrainReport {
        &self.report
    }

    /// Cells queued and not yet started, in the order they will start (diagnostics and tests).
    #[must_use]
    pub fn queue_order(&self) -> Vec<T::Cell> {
        self.manager
            .pending_keys()
            .into_iter()
            .map(|k| k.cell)
            .collect()
    }

    /// Requested cells still at the low predicted priority, ascending (diagnostics and tests).
    #[must_use]
    pub fn predicted_requests(&self) -> Vec<T::Cell> {
        self.pred_requested.keys().copied().collect()
    }

    /// Leaves drawn in the last `gpu_frame`, ascending.
    #[must_use]
    pub fn drawn(&self) -> &[T::Cell] {
        &self.drawn
    }

    /// Split cells of the drawn cut of the last `gpu_frame` (the pieces are
    /// `Topology::pieces` of this set, restricted to resident cells).
    #[must_use]
    pub fn drawn_split(&self) -> &BTreeSet<T::Cell> {
        &self.drawn_split
    }

    /// Morph factor shown for `cell` in the last `gpu_frame`, `None` when it was not drawn.
    #[must_use]
    pub fn drawn_morph(&self, cell: T::Cell) -> Option<f64> {
        self.morph_shown.get(&cell).copied()
    }

    /// Split set the last `prepare` selected (the hysteresis input of the next one).
    #[must_use]
    pub fn wanted_split(&self) -> &BTreeSet<T::Cell> {
        &self.wanted_split
    }

    /// Leaves wanted by the last `prepare`, ascending.
    #[must_use]
    pub fn wanted_leaves(&self) -> &[T::Cell] {
        &self.wanted
    }

    #[must_use]
    pub fn held_mesh_count(&self) -> usize {
        self.held.len()
    }

    /// Hard cap on [`Self::held_mesh_count`]: base-class plus detail-class patch budgets.
    #[must_use]
    pub fn held_mesh_cap(&self) -> u64 {
        base_patch_budget(self.cfg.base_levels).saturating_add(self.cfg.detail_budget_patches)
    }

    /// Planet radius plus terrain height in direction `dir`.
    #[must_use]
    pub fn surface_radius_at(&self, dir: DVec3) -> f64 {
        self.terrain.params().radius + self.terrain.height_at_dir(dir)
    }

    /// Geometric error of the drawn leaf containing `dir`, 0.0 if none is drawn there.
    #[must_use]
    pub fn drawn_error_at(&self, dir: DVec3) -> f64 {
        for level in 0..=self.cfg.lod.max_level {
            if self.drawn_set.contains(&self.topo.locate(dir, level)) {
                return self.model.geometric_error(level);
            }
        }
        0.0
    }

    /// Stops the worker pool.
    pub fn shutdown(mut self) {
        self.stage.shutdown();
        self.jobs.shutdown();
    }
}

#[cfg(test)]
mod palette_tests {
    use super::*;

    #[test]
    fn default_config_is_generator_v3() {
        assert_eq!(TerrainConfig::default().terrain.generator_version, 3);
    }

    #[test]
    fn palette_follows_the_generator_version() {
        let v2 = TerrainParams::demo_v2();
        let v1 = TerrainParams::default();
        let (_, rows, data) = palette_for(&v2, false, false, 0);
        assert_eq!((rows, data.len()), (8, (PALETTE_W * 8 * 4) as usize));
        let (_, rows, data) = palette_for(&v1, false, false, 0);
        assert_eq!((rows, data.len()), (4, (PALETTE_W * 4 * 4) as usize));
        // A dataset planet uses the earth palette (8 rows); the debug palette wins over it.
        let (label, rows, _) = palette_for(&v2, true, false, 0);
        assert_eq!((label, rows), ("planet-palette-earth", 8));
        let (label, _, _) = palette_for(&v2, true, true, 0);
        assert_eq!(label, "planet-debug-palette");
        // The debug palette wins for both versions.
        for p in [&v1, &v2] {
            let (_, rows, data) = palette_for(p, false, true, 0);
            assert_eq!((rows, data.len()), (16, (PALETTE_W * 16 * 4) as usize));
        }
    }

    #[test]
    fn airless_palette_is_neutral_grey_and_seeded() {
        let p = TerrainParams::rocky_airless(1_737_000.0);
        let (label, rows, data) = palette_for(&p, false, false, 5);
        assert_eq!((label, rows), ("planet-palette-airless", 8));
        assert_eq!(data.len(), (PALETTE_W * 8 * 4) as usize);
        let (mut lo, mut hi) = (255u8, 0u8);
        for px in data.chunks(4) {
            assert!(px[0].abs_diff(px[1]) <= 3 && px[1].abs_diff(px[2]) <= 3);
            lo = lo.min(px[0]);
            hi = hi.max(px[0]);
        }
        assert!(lo >= 17 && hi <= 142 && hi - lo > 60, "{lo}..{hi}");
        assert_eq!(data, palette_for(&p, false, false, 5).2);
        assert_ne!(data, palette_for(&p, false, false, 6).2);
        let (_, _, dbg) = palette_for(&p, false, true, 5);
        assert_eq!(dbg.len(), (PALETTE_W * 16 * 4) as usize);
        let (label, _, _) = palette_for(&TerrainParams::demo_v3(), false, false, 5);
        assert_eq!(label, "planet-palette-v3");
    }

    #[test]
    fn ice_palette_is_bright_white_blue_with_brown_stains_and_seeded() {
        let p = TerrainParams::ice(1_560_000.0);
        let (label, rows, data) = palette_for(&p, false, false, 5);
        assert_eq!((label, rows), ("planet-palette-ice", 8));
        assert_eq!(data.len(), (PALETTE_W * 8 * 4) as usize);
        let w = PALETTE_W as usize;
        let lum = |c: &[u8]| 0.3 * f64::from(c[0]) + 0.6 * f64::from(c[1]) + 0.1 * f64::from(c[2]);
        // Plains columns (first third) are bright and blue-white; the last column is brown-red.
        for c in 0..w / 3 {
            let px = &data[c * 4..c * 4 + 4];
            assert!(lum(px) > 205.0 && px[2] >= px[0], "{px:?}");
        }
        let last = &data[(w - 1) * 4..w * 4];
        assert!(last[0] > last[1] && last[1] > last[2], "{last:?}");
        for row in data.chunks(w * 4) {
            for pair in row.chunks(4).collect::<Vec<_>>().windows(2) {
                assert!(pair[0][0].abs_diff(pair[1][0]) <= 14, "{pair:?}");
            }
        }
        assert_eq!(data, palette_for(&p, false, false, 5).2);
        assert_ne!(data, palette_for(&p, false, false, 6).2);
    }

    #[test]
    fn desert_palette_is_iron_oxide_and_seeded() {
        let p = TerrainParams::desert(3_390_000.0);
        let (label, rows, data) = palette_for(&p, false, false, 5);
        assert_eq!((label, rows), ("planet-palette-desert", 8));
        assert_eq!(data.len(), (PALETTE_W * 8 * 4) as usize);
        for px in data.chunks(4) {
            assert!(px[0] > px[1] && px[1] > px[2], "{px:?}");
        }
        let w = PALETTE_W as usize;
        let lum = |c: &[u8]| 0.3 * f64::from(c[0]) + 0.6 * f64::from(c[1]) + 0.1 * f64::from(c[2]);
        assert!(lum(&data[0..4]) < 0.5 * lum(&data[(w - 1) * 4..w * 4]));
        // Continuous along columns and across rows.
        for row in data.chunks(w * 4) {
            for pair in row.chunks(4).collect::<Vec<_>>().windows(2) {
                assert!(pair[0][0].abs_diff(pair[1][0]) <= 12, "{pair:?}");
            }
        }
        for c in 0..w {
            for r in 0..7 {
                let (a, b) = (
                    data[(r * w + c) * 4] as f64,
                    data[((r + 1) * w + c) * 4] as f64,
                );
                assert!((a - b).abs() <= 0.12 * a.max(b) + 2.0, "row step {a} {b}");
            }
        }
        assert_eq!(data, palette_for(&p, false, false, 5).2);
        assert_ne!(data, palette_for(&p, false, false, 6).2);
    }
}
