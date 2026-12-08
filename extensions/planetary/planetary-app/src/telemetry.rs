//! Frame telemetry for the planetary app.
//!
//! The ONLY module in the planetary crates allowed to read wall-clock time; see tests/sdk_only.rs.
//! Time is read through the [`Clock`] trait so deterministic tests use [`SimClock`].

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;

use planetary_terrain::{Scope, ScopeProbe};

/// Number of most recent samples kept in memory.
pub const RECENT_CAP: usize = 600;

/// Monotonic nanosecond clock.
pub trait Clock: Send {
    fn now_ns(&mut self) -> u64;

    /// Reads the time for a diagnostic `gpu_frame` scope. Real clocks just read the time; the
    /// simulated clock returns the current time WITHOUT advancing, so adding or removing
    /// diagnostic scopes never changes the simulated frame cost that drives the adaptive
    /// streaming budget (a7310c0 added eight such reads and silently raised it by 0.8 ms).
    fn now_scope_ns(&mut self) -> u64 {
        self.now_ns()
    }
}

/// Real time since construction.
pub struct WallClock {
    start: std::time::Instant,
}

impl WallClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            start: std::time::Instant::now(),
        }
    }
}

impl Default for WallClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for WallClock {
    fn now_ns(&mut self) -> u64 {
        u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

/// Spins (yielding the thread, no sleep) until `ms` real milliseconds have passed. Used by the
/// example to give worker threads a realistic real-time slice per simulated frame (the windowed
/// run is present-bound at about 31 ms per frame). Wall-clock use stays in this module.
pub fn spin_for_ms(ms: f64) {
    let start = std::time::Instant::now();
    while start.elapsed().as_secs_f64() * 1000.0 < ms {
        std::thread::yield_now();
    }
}

/// Deterministic clock advancing a fixed step per read.
pub struct SimClock {
    t_ns: u64,
    step_ns: u64,
}

impl SimClock {
    #[must_use]
    pub fn new(step_ns: u64) -> Self {
        Self { t_ns: 0, step_ns }
    }
}

impl Clock for SimClock {
    fn now_ns(&mut self) -> u64 {
        let t = self.t_ns;
        self.t_ns = self.t_ns.saturating_add(self.step_ns);
        t
    }

    fn now_scope_ns(&mut self) -> u64 {
        self.t_ns
    }
}

/// One frame of measurements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameSample {
    pub frame: u64,
    pub sim_time_s: f64,
    pub frame_ms: f64,
    pub prepare_ms: f64,
    pub gpu_frame_ms: f64,
    /// Prepare time per scope (ms), indexed by `Scope::index`: select, closure, score, cull,
    /// set build, requests.
    pub prep_scope_ms: [f64; 6],
    /// The terrain selection was reused this frame instead of recomputed (07.1-27).
    pub reselect_skipped: bool,
    /// Resident-range probes of the terrain selection this frame (`TerrainReport::range_lookups`).
    pub prep_lookups: u32,
    /// `|eye| - surface_radius_at(dir)`.
    pub altitude_m: f64,
    /// `|eye| - nominal radius`.
    pub nominal_altitude_m: f64,
    pub center_distance_m: f64,
    pub nodes_visited: u32,
    pub leaves: usize,
    pub wanted_leaves: usize,
    pub drawn_leaves: usize,
    pub held_meshes: usize,
    pub pending: usize,
    pub in_flight: usize,
    pub awaiting_upload: usize,
    pub started: u32,
    pub completions: u32,
    pub uploads: u32,
    pub uploaded_bytes: u64,
    pub evicted: u32,
    pub cancelled: u32,
    pub destroyed: u32,
    pub upload_rejects: u32,
    pub pending_requests: usize,
    pub draw_items: usize,
    pub culled_draws: u32,
    pub tau_eff: f64,
    pub forced_splits: u32,
    pub trimmed_splits: u32,
    pub culled_horizon: u32,
    pub culled_frustum: u32,
    pub node_budget_hit: bool,
    pub leaf_budget_hit: bool,
    /// Churn counters (zero unless `AppSettings::diagnostics`).
    pub level_changes: u32,
    pub drawn_appeared: u32,
    pub drawn_disappeared: u32,
    pub cull_toggles: u32,
    pub overlap_pairs: u32,
    pub flipflops: u32,
    pub flipflops_unexplained: u32,
    /// Geomorph counters (always computed by the terrain system).
    pub morph_min: f64,
    pub morph_mean: f64,
    pub morph_first_frame_defects: u32,
    pub handover_gap_max: f64,
    pub multi_level_handovers: u32,
    /// Runtime, backend and GPU stage timings of the PREVIOUS frame (the runtime writes them after
    /// its submit; the GPU pass times are a few frames old). Zero until the first frame is done.
    pub prev: engine_sdk::FrameTimings,
    /// `gpu_frame` time per scope (ms), indexed by `Scope::index() - 6`: stream update with
    /// uploads, effective cut, per-piece draw loop, bookkeeping.
    pub gf_scope_ms: [f64; 4],
    /// Dataset tile caches (all zero on a procedural planet).
    pub dataset: planetary_core::DatasetStats,
    /// The GPU generation stage of the terrain (Phase 32): mode, promotions, fallbacks and the
    /// kept-output residency. All zero with `--gpu-gen` off.
    pub gpu: planetary_terrain::StageReport,
}

/// Frames over twice the median frame time (STRM-03). Pure: the frame times come from the caller
/// (telemetry samples or the simulated clock), so the count is reproducible.
#[must_use]
pub fn hitch_count(frame_ms: &[f64]) -> usize {
    if frame_ms.is_empty() {
        return 0;
    }
    let mut v = frame_ms.to_vec();
    v.sort_by(f64::total_cmp);
    let median = if v.len() % 2 == 1 {
        v[v.len() / 2]
    } else {
        (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0
    };
    frame_ms.iter().filter(|&&m| m > 2.0 * median).count()
}

/// Aggregate frame-time statistics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PerfSummary {
    pub count: usize,
    pub avg_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
    pub fps: f64,
}

/// Average, nearest-rank p95, max and FPS of `frame_ms`.
#[must_use]
pub fn summarize(frame_ms: &[f64]) -> PerfSummary {
    if frame_ms.is_empty() {
        return PerfSummary::default();
    }
    let mut v = frame_ms.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let avg = v.iter().sum::<f64>() / n as f64;
    // ceil(0.95 * n) in integer arithmetic.
    let rank = (n * 95).div_ceil(100).max(1);
    PerfSummary {
        count: n,
        avg_ms: avg,
        p95_ms: v[rank - 1],
        max_ms: v[n - 1],
        fps: if avg > 0.0 { 1000.0 / avg } else { 0.0 },
    }
}

/// Altitude bands: (label, lower inclusive, upper exclusive), highest first.
pub const ALTITUDE_BANDS: [(&str, f64, f64); 6] = [
    (">1000 km", 1.0e6, f64::INFINITY),
    ("100-1000 km", 1.0e5, 1.0e6),
    ("10-100 km", 1.0e4, 1.0e5),
    ("1-10 km", 1.0e3, 1.0e4),
    ("100 m-1 km", 1.0e2, 1.0e3),
    ("<100 m", f64::NEG_INFINITY, 1.0e2),
];

/// Index into [`ALTITUDE_BANDS`] for an altitude.
#[must_use]
pub fn band_of(altitude_m: f64) -> usize {
    ALTITUDE_BANDS
        .iter()
        .position(|&(_, lo, hi)| altitude_m >= lo && altitude_m < hi)
        .unwrap_or(ALTITUDE_BANDS.len() - 1)
}

const COLUMNS: [&str; 100] = [
    "frame",
    "sim_time_s",
    "frame_ms",
    "prepare_ms",
    "gpu_frame_ms",
    "prep_select_ms",
    "prep_closure_ms",
    "prep_score_ms",
    "prep_cull_ms",
    "prep_setbuild_ms",
    "prep_requests_ms",
    "reselect_skipped",
    "prep_lookups",
    "altitude_m",
    "nominal_altitude_m",
    "center_distance_m",
    "nodes_visited",
    "leaves",
    "wanted_leaves",
    "drawn_leaves",
    "held_meshes",
    "pending",
    "in_flight",
    "awaiting_upload",
    "started",
    "completions",
    "uploads",
    "uploaded_bytes",
    "evicted",
    "cancelled",
    "destroyed",
    "upload_rejects",
    "pending_requests",
    "draw_items",
    "culled_draws",
    "tau_eff",
    "forced_splits",
    "trimmed_splits",
    "culled_horizon",
    "culled_frustum",
    "node_budget_hit",
    "leaf_budget_hit",
    "level_changes",
    "drawn_appeared",
    "drawn_disappeared",
    "cull_toggles",
    "overlap_pairs",
    "flipflops",
    "flipflops_unexplained",
    "morph_min",
    "morph_mean",
    "morph_first_frame_defects",
    "handover_gap_max",
    "multi_level_handovers",
    "rt_update_ms",
    "rt_tick_ms",
    "rt_gpu_frame_ms",
    "rt_extract_ms",
    "rt_packet_ms",
    "rt_submit_ms",
    "be_hdr_compile_ms",
    "be_uniforms_ms",
    "be_scene_encode_ms",
    "be_post_encode_ms",
    "be_queue_submit_ms",
    "be_acquire_present_ms",
    "gpu_scene_ms",
    "gpu_sky_ms",
    "gpu_bloom_ms",
    "gpu_composite_ms",
    "gpu_clouds_ms",
    "gpu_total_ms",
    "gf_upload_ms",
    "gf_effective_ms",
    "gf_draws_ms",
    "gf_bookkeeping_ms",
    "gpu_cull_ms",
    "cull_total",
    "cull_visible",
    "ds_height_hits",
    "ds_height_misses",
    "ds_colour_hits",
    "ds_colour_misses",
    "ds_water_hits",
    "ds_water_misses",
    "ds_resident_bytes",
    "ds_missing_lookups",
    "gpu_glare_ms",
    "gpu_rt_ms",
    "gpu_as_build_ms",
    "gpu_denoise_ms",
    "gpu_decode_ms",
    "gpu_detail_ms",
    "gpu_colour_ms",
    "gpu_stage_resident_bytes",
    "gpu_stage_peak_bytes",
    "gpu_promoted",
    "gpu_colour_tiles",
    "gpu_fallbacks",
    "gpu_submitted",
];

/// CSV header line (no newline).
#[must_use]
pub fn csv_header() -> &'static str {
    "frame,sim_time_s,frame_ms,prepare_ms,gpu_frame_ms,prep_select_ms,prep_closure_ms,prep_score_ms,prep_cull_ms,prep_setbuild_ms,prep_requests_ms,reselect_skipped,prep_lookups,altitude_m,nominal_altitude_m,center_distance_m,nodes_visited,leaves,wanted_leaves,drawn_leaves,held_meshes,pending,in_flight,awaiting_upload,started,completions,uploads,uploaded_bytes,evicted,cancelled,destroyed,upload_rejects,pending_requests,draw_items,culled_draws,tau_eff,forced_splits,trimmed_splits,culled_horizon,culled_frustum,node_budget_hit,leaf_budget_hit,level_changes,drawn_appeared,drawn_disappeared,cull_toggles,overlap_pairs,flipflops,flipflops_unexplained,morph_min,morph_mean,morph_first_frame_defects,handover_gap_max,multi_level_handovers,rt_update_ms,rt_tick_ms,rt_gpu_frame_ms,rt_extract_ms,rt_packet_ms,rt_submit_ms,be_hdr_compile_ms,be_uniforms_ms,be_scene_encode_ms,be_post_encode_ms,be_queue_submit_ms,be_acquire_present_ms,gpu_scene_ms,gpu_sky_ms,gpu_bloom_ms,gpu_composite_ms,gpu_clouds_ms,gpu_total_ms,gf_upload_ms,gf_effective_ms,gf_draws_ms,gf_bookkeeping_ms,gpu_cull_ms,cull_total,cull_visible,ds_height_hits,ds_height_misses,ds_colour_hits,ds_colour_misses,ds_water_hits,ds_water_misses,ds_resident_bytes,ds_missing_lookups,gpu_glare_ms,gpu_rt_ms,gpu_as_build_ms,gpu_denoise_ms,gpu_decode_ms,gpu_detail_ms,gpu_colour_ms,gpu_stage_resident_bytes,gpu_stage_peak_bytes,gpu_promoted,gpu_colour_tiles,gpu_fallbacks,gpu_submitted"
}

/// One CSV row (no newline).
#[must_use]
pub fn csv_row(s: &FrameSample) -> String {
    let mut row = format!(
        "{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.3},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.4},{:.4},{},{:.4},{}",
        s.frame,
        s.sim_time_s,
        s.frame_ms,
        s.prepare_ms,
        s.gpu_frame_ms,
        s.prep_scope_ms[0],
        s.prep_scope_ms[1],
        s.prep_scope_ms[2],
        s.prep_scope_ms[3],
        s.prep_scope_ms[4],
        s.prep_scope_ms[5],
        u8::from(s.reselect_skipped),
        s.prep_lookups,
        s.altitude_m,
        s.nominal_altitude_m,
        s.center_distance_m,
        s.nodes_visited,
        s.leaves,
        s.wanted_leaves,
        s.drawn_leaves,
        s.held_meshes,
        s.pending,
        s.in_flight,
        s.awaiting_upload,
        s.started,
        s.completions,
        s.uploads,
        s.uploaded_bytes,
        s.evicted,
        s.cancelled,
        s.destroyed,
        s.upload_rejects,
        s.pending_requests,
        s.draw_items,
        s.culled_draws,
        s.tau_eff,
        s.forced_splits,
        s.trimmed_splits,
        s.culled_horizon,
        s.culled_frustum,
        u8::from(s.node_budget_hit),
        u8::from(s.leaf_budget_hit),
        s.level_changes,
        s.drawn_appeared,
        s.drawn_disappeared,
        s.cull_toggles,
        s.overlap_pairs,
        s.flipflops,
        s.flipflops_unexplained,
        s.morph_min,
        s.morph_mean,
        s.morph_first_frame_defects,
        s.handover_gap_max,
        s.multi_level_handovers,
    );
    row.push_str(&timing_cols(&s.prev));
    for ms in s.gf_scope_ms {
        row.push_str(&format!(",{ms:.3}"));
    }
    let b = &s.prev.backend;
    let cull_ms = b.gpu.map_or(0.0, |g| g.cull_ms);
    row.push_str(&format!(
        ",{cull_ms:.3},{},{}",
        b.cull_total, b.cull_visible
    ));
    let d = &s.dataset;
    row.push_str(&format!(
        ",{},{},{},{},{},{},{},{}",
        d.height_hits,
        d.height_misses,
        d.colour_hits,
        d.colour_misses,
        d.water_hits,
        d.water_misses,
        d.resident_bytes,
        d.missing_lookups
    ));
    let g = b.gpu.unwrap_or_default();
    row.push_str(&format!(
        ",{:.3},{:.3},{:.3},{:.3}",
        g.glare_ms, g.rt_ms, g.as_build_ms, g.denoise_ms
    ));
    let k = &b.kernels;
    row.push_str(&format!(
        ",{:.3},{:.3},{:.3},{},{},{},{},{},{}",
        k.ms("dispatch:tile_decode"),
        k.ms("dispatch:terrain_detail"),
        k.ms("dispatch:gpu_colour"),
        s.gpu.resident_bytes,
        s.gpu.peak_resident_bytes,
        s.gpu.promoted,
        s.gpu.colour_tiles,
        s.gpu.fallbacks,
        s.gpu.submitted
    ));
    row
}

/// The appended timing columns, each preceded by a comma.
fn timing_cols(t: &engine_sdk::FrameTimings) -> String {
    let b = &t.backend;
    let g = b.gpu.unwrap_or_default();
    format!(
        ",{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}",
        t.update_ms,
        t.tick_ms,
        t.gpu_frame_ms,
        t.extract_ms,
        t.packet_ms,
        t.submit_ms,
        b.hdr_compile_ms,
        b.uniforms_ms,
        b.scene_encode_ms,
        b.post_encode_ms,
        b.queue_submit_ms,
        b.acquire_present_ms,
        g.scene_ms,
        g.sky_ms,
        g.bloom_ms,
        g.composite_ms,
        g.clouds_ms,
        g.total_ms(),
    )
}

/// Telemetry options carried in `AppSettings`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PerfSettings {
    pub csv_path: Option<PathBuf>,
    pub console_summary: bool,
    pub exit_after_frames: Option<u64>,
}

/// Records per-frame samples, CSV rows and console summaries.
pub struct Telemetry {
    clock: Box<dyn Clock>,
    recent: VecDeque<FrameSample>,
    csv: Option<std::io::BufWriter<std::fs::File>>,
    last_frame_end_ns: Option<u64>,
    last_console_ns: u64,
    console: bool,
    phase_start_ns: u64,
    prepare_ms: f64,
    scope_start_ns: [u64; Scope::COUNT],
    scope_ns: [u64; Scope::COUNT],
    gpu_start_ns: u64,
    rows: u64,
    since_console: usize,
}

impl Telemetry {
    /// # Errors
    /// I/O error creating the CSV file.
    pub fn new(mut clock: Box<dyn Clock>, settings: &PerfSettings) -> std::io::Result<Self> {
        let csv = match &settings.csv_path {
            Some(p) => {
                let mut w = std::io::BufWriter::new(std::fs::File::create(p)?);
                writeln!(w, "{}", csv_header())?;
                Some(w)
            }
            None => None,
        };
        let now = clock.now_ns();
        Ok(Self {
            clock,
            recent: VecDeque::new(),
            csv,
            last_frame_end_ns: None,
            last_console_ns: now,
            console: settings.console_summary,
            phase_start_ns: now,
            prepare_ms: 0.0,
            scope_start_ns: [0; Scope::COUNT],
            scope_ns: [0; Scope::COUNT],
            gpu_start_ns: now,
            rows: 0,
            since_console: 0,
        })
    }

    /// Marks the start of the prepare phase.
    pub fn begin_phase(&mut self) {
        self.phase_start_ns = self.clock.now_ns();
    }

    /// Marks the end of the prepare phase.
    pub fn end_prepare(&mut self) {
        let now = self.clock.now_ns();
        self.prepare_ms = ns_to_ms(now.saturating_sub(self.phase_start_ns));
    }

    /// Marks the start of `gpu_frame`; returns the mark.
    pub fn measure_gpu_frame_start(&mut self) -> u64 {
        self.gpu_start_ns = self.clock.now_ns();
        self.gpu_start_ns
    }

    /// Completes a sample: fills timings, stores, writes CSV and console output.
    pub fn record(&mut self, mut sample: FrameSample) {
        let now = self.clock.now_ns();
        sample.gpu_frame_ms = ns_to_ms(now.saturating_sub(self.gpu_start_ns));
        sample.prepare_ms = self.prepare_ms;
        for (o, ns) in sample.prep_scope_ms.iter_mut().zip(self.scope_ns) {
            *o = ns_to_ms(ns);
        }
        for (o, ns) in sample.gf_scope_ms.iter_mut().zip(&self.scope_ns[6..]) {
            *o = ns_to_ms(*ns);
        }
        self.scope_ns = [0; Scope::COUNT];
        let frame_start = self.last_frame_end_ns.unwrap_or(self.phase_start_ns);
        sample.frame_ms = ns_to_ms(now.saturating_sub(frame_start));
        self.last_frame_end_ns = Some(now);
        self.prepare_ms = 0.0;

        if let Some(w) = self.csv.as_mut() {
            // Telemetry must never take the app down; a failed write drops the log.
            let ok = writeln!(w, "{}", csv_row(&sample)).is_ok();
            self.rows += 1;
            if !ok || (self.rows.is_multiple_of(60) && w.flush().is_err()) {
                self.csv = None;
            }
        }
        self.recent.push_back(sample);
        while self.recent.len() > RECENT_CAP {
            self.recent.pop_front();
        }
        self.since_console += 1;

        if self.console && now.saturating_sub(self.last_console_ns) >= 1_000_000_000 {
            self.last_console_ns = now;
            let n = self.since_console.min(self.recent.len());
            self.since_console = 0;
            let ms: Vec<f64> = self
                .recent
                .iter()
                .skip(self.recent.len() - n)
                .map(|s| s.frame_ms)
                .collect();
            let sum = summarize(&ms);
            if let Some(l) = self.recent.back() {
                let churn = if l.level_changes
                    + l.drawn_appeared
                    + l.drawn_disappeared
                    + l.cull_toggles
                    + l.overlap_pairs
                    + l.flipflops
                    > 0
                {
                    format!(
                        " churn: lvl={} app={} dis={} cull={} overlap={} flip={}/{}",
                        l.level_changes,
                        l.drawn_appeared,
                        l.drawn_disappeared,
                        l.cull_toggles,
                        l.overlap_pairs,
                        l.flipflops,
                        l.flipflops_unexplained
                    )
                } else {
                    String::new()
                };
                println!(
                    "perf: frames={} avg={:.2}ms p95={:.2}ms max={:.2}ms fps={:.1} alt={:.0}m nodes={} wanted={} drawn={} held={} pending={}{churn}",
                    sum.count,
                    sum.avg_ms,
                    sum.p95_ms,
                    sum.max_ms,
                    sum.fps,
                    l.altitude_m,
                    l.nodes_visited,
                    l.wanted_leaves,
                    l.drawn_leaves,
                    l.held_meshes,
                    l.pending
                );
            }
        }
    }

    #[must_use]
    pub fn last(&self) -> Option<&FrameSample> {
        self.recent.back()
    }

    pub fn recent(&self) -> impl Iterator<Item = &FrameSample> {
        self.recent.iter()
    }

    pub fn flush(&mut self) {
        if let Some(w) = self.csv.as_mut() {
            let _ = w.flush();
        }
    }
}

impl Telemetry {
    /// Prepare scopes read the clock like every other mark; `gpu_frame` scopes are diagnostic only.
    fn scope_now(&mut self, scope: Scope) -> u64 {
        if Scope::GPU_FRAME.contains(&scope) {
            self.clock.now_scope_ns()
        } else {
            self.clock.now_ns()
        }
    }
}

/// Scoped prepare timing over the telemetry clock (the only wall-clock reader).
impl ScopeProbe for Telemetry {
    fn begin(&mut self, scope: Scope) {
        self.scope_start_ns[scope.index()] = self.scope_now(scope);
    }

    fn end(&mut self, scope: Scope) {
        let i = scope.index();
        let now = self.scope_now(scope);
        self.scope_ns[i] =
            self.scope_ns[i].saturating_add(now.saturating_sub(self.scope_start_ns[i]));
    }
}

fn ns_to_ms(ns: u64) -> f64 {
    ns as f64 / 1.0e6
}

/// Number of CSV columns.
#[must_use]
pub fn csv_columns() -> usize {
    COLUMNS.len()
}
