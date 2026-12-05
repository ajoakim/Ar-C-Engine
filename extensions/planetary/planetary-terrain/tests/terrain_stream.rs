//! Headless streaming integration through `Runtime` + `App::gpu_frame` on `NullBackend`.
#![allow(clippy::result_large_err)]

use std::collections::{BTreeMap, BTreeSet};

use engine_sdk::streaming::Uploader;
use engine_sdk::{
    App, AppControl, DVec3, Engine, EngineConfig, MAX_DRAWS_PER_FRAME, NullBackend, Resources,
    Runtime, SceneState, SdkError,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::lod::{LodParams, View, is_partition};
use planetary_core::topology::select::select_cells;
use planetary_core::{
    CELL_HEADER_LEN, CELL_VERTEX_BYTES_V8, CubeSphere, Face, PatchId, PlanetTerrain, TerrainParams,
    Topology, encode_cell_payload_v8, vertex_count,
};
use planetary_terrain::{
    BudgetLimits, CameraParams, DRAW_MARGIN, GpuUploader, PatchKey, PlanetaryCamera, Scope,
    ScopeProbe, StreamBudget, TAN_HALF_FOV_Y, TerrainConfig, TerrainReport, TerrainSystem,
    base_patch_budget, cell_payload_estimate,
};

const RADIUS: f64 = 6_371_000.0;

struct Harness<T: Topology = CubeSphere> {
    sys: TerrainSystem<T>,
    eyes: Vec<DVec3>,
    frame: usize,
    frustum: bool,
    /// RT casters: relaxed selection frustum toward a fixed light, strict one for drawing.
    casters: bool,
    /// Items seen at `gpu_frame` and how many violated the plan-23 invariants (morph layout,
    /// morph factor 0).
    items_seen: usize,
    items_bad: usize,
    /// Items drawn with a morph factor other than 0, and the factors of the last frame.
    morph_nonzero: usize,
    frame_morphs: Vec<f32>,
    /// When set, `prepare_with` records every scope begin (`true`) and end (`false`) here.
    probe_log: Option<Vec<(bool, Scope)>>,
}

struct LogProbe<'a>(&'a mut Vec<(bool, Scope)>);

impl ScopeProbe for LogProbe<'_> {
    fn begin(&mut self, scope: Scope) {
        self.0.push((true, scope));
    }
    fn end(&mut self, scope: Scope) {
        self.0.push((false, scope));
    }
}

impl<T: Topology> App for Harness<T> {
    fn setup(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
        self.sys.setup(r, s)
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        let eye = self.eyes[self.frame.min(self.eyes.len() - 1)];
        let mut view = View {
            eye,
            proj_scale: 720.0 / (2.0 * TAN_HALF_FOV_Y),
            frustum: None,
        };
        if self.frustum {
            let cam = PlanetaryCamera::new(eye, CameraParams::default()).expect("camera");
            let strict = cam.frustum_planes(16.0 / 9.0, 10.0);
            if self.casters {
                let l = DVec3::new(1.0, 0.3, 0.2).normalize();
                self.sys.set_raster_frustum(Some(strict));
                view = view.with_frustum(planetary_core::lod::caster_frustum(&strict, &[l], 2.0e5));
            } else {
                view = view.with_frustum(strict);
            }
        }
        if let Some(log) = self.probe_log.as_mut() {
            self.sys.prepare_with(&view, &mut LogProbe(log));
        } else {
            self.sys.prepare(&view);
        }
        self.frame += 1;
        AppControl::Continue
    }

    fn gpu_frame(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
        self.sys.gpu_frame(r, s)?;
        self.frame_morphs.clear();
        for item in &s.items {
            self.items_seen += 1;
            // `VertexLayout` is not re-exported by engine-sdk; compare by its variant name.
            if format!("{:?}", item.mesh.layout) != "PosNormalUvMorph" {
                self.items_bad += 1;
            }
            if item.morph != 0.0 {
                self.morph_nonzero += 1;
            }
            self.frame_morphs.push(item.morph);
        }
        Ok(())
    }
}

fn test_cfg() -> TerrainConfig {
    TerrainConfig {
        cells_per_edge: 8,
        lod: LodParams {
            max_level: 10,
            ..Default::default()
        },
        settle_each_frame: true,
        workers: 2,
        ..Default::default()
    }
}

fn start(cfg: TerrainConfig, eyes: Vec<DVec3>) -> (Runtime<NullBackend>, Harness) {
    let topo = CubeSphere::new(cfg.cells_per_edge);
    start_with(cfg, topo, eyes)
}

fn start_with<T: Topology>(
    cfg: TerrainConfig,
    topo: T,
    eyes: Vec<DVec3>,
) -> (Runtime<NullBackend>, Harness<T>) {
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    let mut app = Harness {
        sys: TerrainSystem::new(cfg, topo).expect("terrain system"),
        eyes,
        frame: 0,
        frustum: false,
        casters: false,
        items_seen: 0,
        items_bad: 0,
        morph_nonzero: 0,
        frame_morphs: Vec::new(),
        probe_log: None,
    };
    rt.setup(&mut app).expect("setup");
    (rt, app)
}

fn step<T: Topology>(rt: &mut Runtime<NullBackend>, app: &mut Harness<T>) {
    rt.frame(app, 1.0 / 60.0).expect("frame");
}

fn above_pos_x() -> Vec<DVec3> {
    vec![DVec3::new(RADIUS + 1000.0, 0.0, 0.0)]
}

fn orbit(n: usize, altitude: f64) -> Vec<DVec3> {
    (0..n)
        .map(|i| {
            let a = (i as f64) * core::f64::consts::TAU / (n as f64);
            DVec3::new(a.cos(), a.sin() * 0.6, a.sin() * 0.8) * (RADIUS + altitude)
        })
        .collect()
}

#[test]
fn warm_up_draws_roots_then_partition() {
    let (mut rt, mut app) = start(test_cfg(), above_pos_x());
    for f in 0..60 {
        step(&mut rt, &mut app);
        if f >= 10 {
            let r = app.sys.report();
            assert!(r.drawn_leaves >= 6, "frame {f}: drawn {}", r.drawn_leaves);
            assert!(is_partition(app.sys.drawn()), "frame {f}");
            assert!(r.drawn_max_jump <= 1, "frame {f}");
        }
    }
    app.sys.shutdown();
}

#[test]
fn converges_to_wanted() {
    let (mut rt, mut app) = start(test_cfg(), above_pos_x());
    let mut done = false;
    for _ in 0..400 {
        step(&mut rt, &mut app);
        if app.sys.drawn() == app.sys.wanted_leaves() && app.sys.report().requests_issued == 0 {
            done = true;
            break;
        }
    }
    assert!(done, "did not converge");
    app.sys.shutdown();
}

#[test]
fn per_frame_caps_hold() {
    let cfg = test_cfg();
    let (mut rt, mut app) = start(cfg.clone(), orbit(200, 2000.0));
    for _ in 0..200 {
        step(&mut rt, &mut app);
        let r: &TerrainReport = app.sys.report();
        assert!(r.stream.started <= cfg.stream.max_starts_per_frame);
        assert!(r.stream.completions_applied <= cfg.stream.max_completions_per_frame);
        assert!(r.stream.uploads <= cfg.uploads_per_frame);
        assert!(r.requests_issued <= cfg.max_requests_per_frame);
        assert!(r.drawn_leaves <= MAX_DRAWS_PER_FRAME);
        assert!(r.draw_items <= MAX_DRAWS_PER_FRAME);
        assert_eq!(r.request_errors, 0);
    }
    app.sys.shutdown();
}

#[test]
fn eviction_reconciles_without_leak() {
    let cfg = TerrainConfig {
        detail_budget_patches: 40,
        ..test_cfg()
    };
    let (mut rt, mut app) = start(cfg, orbit(600, 2000.0));
    let mut evicted = 0u64;
    for _ in 0..600 {
        step(&mut rt, &mut app);
        evicted += u64::from(app.sys.report().stream.evicted);
        assert_eq!(
            rt.backend().buffer_count(),
            app.sys.held_mesh_count() + 1,
            "buffer leak or dangling mesh"
        );
    }
    assert!(evicted > 0, "no eviction happened");
    app.sys.shutdown();
}

#[test]
fn stale_requests_are_cancelled() {
    let mut cfg = test_cfg();
    cfg.stream.max_starts_per_frame = 1;
    let a = DVec3::new(RADIUS + 1000.0, 0.0, 0.0);
    let b = -a;
    let mut eyes: Vec<DVec3> = Vec::new();
    for i in 0..12 {
        let e = if i % 2 == 0 { a } else { b };
        eyes.extend(std::iter::repeat_n(e, 5));
    }
    let jump_frames = eyes.len();
    eyes.push(a);
    let (mut rt, mut app) = start(cfg, eyes);
    let mut cancelled = 0u64;
    for _ in 0..jump_frames {
        step(&mut rt, &mut app);
        cancelled += u64::from(app.sys.report().requests_cancelled);
    }
    assert!(cancelled > 0, "no request was cancelled");
    let mut done = false;
    for _ in 0..1500 {
        step(&mut rt, &mut app);
        if app.sys.drawn() == app.sys.wanted_leaves() && app.sys.report().requests_issued == 0 {
            done = true;
            break;
        }
    }
    assert!(
        done,
        "did not converge after the eye stopped: wanted {} drawn {} held {} rep {:?}",
        app.sys.wanted_leaves().len(),
        app.sys.drawn().len(),
        app.sys.held_mesh_count(),
        app.sys.report()
    );
    app.sys.shutdown();
}

type Trace = Vec<(u32, u32, Vec<PatchId>)>;

fn run_trace() -> Trace {
    let (mut rt, mut app) = start(test_cfg(), orbit(200, 2000.0));
    let mut out = Vec::new();
    for _ in 0..200 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        out.push((r.stream.started, r.stream.uploads, app.sys.drawn().to_vec()));
    }
    app.sys.shutdown();
    out
}

#[test]
fn deterministic_twice() {
    assert_eq!(run_trace(), run_trace());
}

struct Corrupt {
    cells: u32,
    checked: bool,
    before: usize,
    after: usize,
    rejected: usize,
    accepted: bool,
}

impl App for Corrupt {
    fn setup(&mut self, _r: &mut Resources<'_>, _s: &mut SceneState) -> Result<(), SdkError> {
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }

    fn gpu_frame(&mut self, r: &mut Resources<'_>, _s: &mut SceneState) -> Result<(), SdkError> {
        let mut held = BTreeMap::new();
        let key = PatchKey::new(
            &std::sync::Arc::new(planetary_core::CubeSphere::new(32)),
            1,
            PatchId::root(Face::PosX),
        )?;
        let counts = [Some(self.cells)];
        let mut up = GpuUploader {
            resources: r,
            held: &mut held,
            vertex_counts: &counts,
            rejected: Vec::new(),
        };
        self.accepted = up.upload(&key, &[1, 2, 3]);
        self.rejected = up.rejected.len();
        self.after = held.len();
        self.before = 0;
        self.checked = true;
        Ok(())
    }
}

#[test]
fn corrupt_payload_rejected() {
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    let mut app = Corrupt {
        cells: 8,
        checked: false,
        before: 1,
        after: 1,
        rejected: 0,
        accepted: false,
    };
    rt.setup(&mut app).expect("setup");
    rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    assert!(app.checked);
    assert!(app.accepted, "corrupt payload must not be retried");
    assert_eq!(app.rejected, 1);
    assert_eq!(app.after, app.before);
    assert_eq!(rt.backend().buffer_count(), 0);
}

#[test]
fn config_rejects_draw_budget_overflow() {
    for max_leaves in [
        5usize,
        MAX_DRAWS_PER_FRAME - DRAW_MARGIN + 1,
        MAX_DRAWS_PER_FRAME,
    ] {
        let mut cfg = test_cfg();
        cfg.lod.max_leaves = max_leaves;
        assert!(
            TerrainSystem::new(cfg.clone(), CubeSphere::new(cfg.cells_per_edge)).is_err(),
            "max_leaves {max_leaves}"
        );
    }
    for max_leaves in [6usize, MAX_DRAWS_PER_FRAME - DRAW_MARGIN] {
        let mut cfg = test_cfg();
        cfg.lod.max_leaves = max_leaves;
        TerrainSystem::new(cfg.clone(), CubeSphere::new(cfg.cells_per_edge))
            .expect("valid")
            .shutdown();
    }
}

#[test]
fn resident_ranges_reduce_node_visits() {
    // 11-07: pinned to v2 (the default is v3 now); the visit counts were tuned on v2 terrain.
    let cfg = TerrainConfig {
        terrain: TerrainParams::demo_v2(),
        ..test_cfg()
    };
    let (mut rt, mut app) = start(cfg, above_pos_x());
    let mut done = false;
    for _ in 0..400 {
        step(&mut rt, &mut app);
        if app.sys.drawn() == app.sys.wanted_leaves() && app.sys.report().requests_issued == 0 {
            done = true;
            break;
        }
    }
    assert!(done, "did not converge");
    assert_eq!(app.sys.drawn(), app.sys.wanted_leaves());
    let view = View {
        eye: above_pos_x()[0],
        proj_scale: 720.0 / (2.0 * TAN_HALF_FOV_Y),
        frustum: None,
    };
    let none = select_cells(
        &CubeSphere::new(app.sys.config().cells_per_edge),
        app.sys.model(),
        &app.sys.config().lod,
        &view,
        &Default::default(),
        &|_| None,
    );
    let with = app.sys.report().select.nodes_visited;
    assert!(
        with < none.stats.nodes_visited,
        "resident ranges {with} vs global {}",
        none.stats.nodes_visited
    );
    app.sys.shutdown();
}

#[test]
fn draw_items_plus_culled_equals_drawn() {
    let (mut rt, mut app) = start(test_cfg(), orbit(200, 2000.0));
    app.frustum = true;
    let mut culled_any = false;
    for _ in 0..200 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        assert_eq!(r.draw_items + r.culled_draws as usize, r.drawn_leaves);
        assert!(r.draw_items <= r.drawn_leaves);
        culled_any |= r.culled_draws > 0;
    }
    assert!(culled_any, "no draw was ever culled");
    app.sys.shutdown();
}

#[test]
fn caster_frustum_submits_offscreen_cells_rt_only() {
    let (mut rt, mut app) = start(test_cfg(), orbit(200, 2000.0));
    app.frustum = true;
    app.casters = true;
    let mut rt_only_any = false;
    for _ in 0..200 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        assert_eq!(
            r.draw_items + r.culled_draws as usize + r.rt_only_items + r.rt_only_dropped,
            r.drawn_leaves
        );
        rt_only_any |= r.rt_only_items > 0;
    }
    assert!(rt_only_any, "no cell was ever RT-only");
    app.sys.shutdown();
}

#[test]
fn held_mesh_cap_is_base_plus_detail() {
    let cfg = TerrainConfig {
        base_levels: 3,
        detail_budget_patches: 60,
        ..test_cfg()
    };
    let (_rt, app) = start(cfg, above_pos_x());
    assert_eq!(app.sys.held_mesh_cap(), 526 + 60);
    assert_eq!(app.sys.held_mesh_cap(), base_patch_budget(3) + 60);
}

#[test]
fn held_meshes_bounded_while_hovering() {
    let cfg = TerrainConfig {
        detail_budget_patches: 60,
        ..test_cfg()
    };
    // Slow drift 40 m above the surface: new cells keep entering the wanted set.
    let eyes: Vec<DVec3> = (0..600)
        .map(|i| {
            let a = f64::from(i) * 2.0e-6;
            DVec3::new(a.cos(), a.sin(), 0.0) * (RADIUS + 40.0)
        })
        .collect();
    let (mut rt, mut app) = start(cfg.clone(), eyes);
    // Same value the debug overlay shows as the held-mesh cap.
    let bound = usize::try_from(app.sys.held_mesh_cap()).expect("bound");
    let mut max_held = 0usize;
    for _ in 0..600 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        assert!(r.stream.pending <= cfg.stream.max_pending);
        assert!(app.sys.held_mesh_count() <= bound, "held {}", r.held_meshes);
        assert!(
            r.pending_requests <= bound,
            "requests {}",
            r.pending_requests
        );
        max_held = max_held.max(app.sys.held_mesh_count());
    }
    assert!(max_held > 0);
    app.sys.shutdown();
}

#[test]
fn shared_index_buffers_created_once() {
    let (mut rt, mut app) = start(test_cfg(), above_pos_x());
    // setup created exactly one shared index buffer (one cube vertex class), no meshes yet.
    assert_eq!(rt.backend().buffer_count(), 1, "after setup");
    for f in 0..2 {
        step(&mut rt, &mut app);
        assert_eq!(
            rt.backend().buffer_count(),
            app.sys.held_mesh_count() + 1,
            "frame {f}: held + classes"
        );
    }
    assert!(
        app.sys.held_mesh_count() > 0,
        "nothing uploaded in 2 frames"
    );
    app.sys.shutdown();
}

#[test]
fn debug_cells_uses_debug_material() {
    use engine_sdk::MaterialId;
    use engine_sdk::streaming::StreamSource;
    use planetary_core::lod::LodModel;
    use planetary_core::{PlanetTerrain, Topology, decode_cell_payload};
    use planetary_terrain::CellSource;
    use std::sync::Arc;

    let cfg = TerrainConfig {
        debug_cells: true,
        ..test_cfg()
    };
    let (mut rt, mut app) = start(cfg.clone(), above_pos_x());
    for _ in 0..30 {
        step(&mut rt, &mut app);
    }
    assert_ne!(app.sys.material(), MaterialId::DEFAULT);
    assert!(app.sys.report().draw_items > 0);
    app.sys.shutdown();

    // Per-cell row selector in uv[1] for debug cells, the terrain attribute otherwise.
    let topo = Arc::new(CubeSphere::new(cfg.cells_per_edge));
    let terrain = Arc::new(
        PlanetTerrain::new(cfg.world_seed, cfg.terrain, cfg.cells_per_edge).expect("terrain"),
    );
    let model = LodModel::for_topology(&terrain, cfg.kappa, topo.sample_angle0());
    let vc = topo.index_variants()[0]
        .indices
        .iter()
        .max()
        .copied()
        .expect("indices")
        + 1;
    let cell = PatchId::root(Face::PosX);
    let key = PatchKey::new(&topo, 1, cell).expect("key");
    let token = engine_sdk::CancelToken::new();
    let uv1 = |debug: bool| {
        let src = CellSource::new(topo.clone(), terrain.clone(), model, debug, vc);
        let bytes = src.produce(&key, &token).expect("payload");
        let m = decode_cell_payload(&bytes, key.raw(), &|c| (c == 0).then_some(vc)).expect("v3");
        m.vertices.iter().map(|v| v.uv[1]).collect::<Vec<f32>>()
    };
    let dbg = uv1(true);
    let row = ((u32::from(cell.level()) * 7).wrapping_add((cell.raw() >> 7) as u32) % 16) as f32;
    let want = (row + 0.5) / 16.0;
    assert!(
        dbg.iter().all(|v| (*v - want).abs() < 1e-6),
        "row selector {want}"
    );
    assert_ne!(dbg, uv1(false), "debug uv must differ from terrain uv");
}

fn adaptive_cfg() -> TerrainConfig {
    TerrainConfig {
        adaptive: true,
        ..test_cfg()
    }
}

#[test]
fn budget_grows_with_fast_frames_shrinks_with_slow_and_respects_hard_max() {
    let cfg = adaptive_cfg();
    let b = cfg.budget;
    let base = StreamBudget::base(&cfg);
    assert_eq!((base.uploads, base.starts, base.requests), (4, 8, 16));
    // Iterate the controller at a constant cost until it settles.
    let settle = |ms: f64| {
        let mut cur = base;
        for _ in 0..40 {
            cur = StreamBudget::next(&cfg, cur.scale, Some(ms));
        }
        cur
    };
    let fast = settle(0.01);
    assert_eq!(
        (fast.uploads, fast.starts, fast.requests),
        (b.max_uploads, b.max_starts, b.max_requests),
        "a very fast frame must reach the hard maxima and never exceed them"
    );
    let mid = settle(b.target_ms);
    assert_eq!(
        (mid.uploads, mid.starts, mid.requests),
        (base.uploads, base.starts, base.requests),
        "cost at target keeps the base caps"
    );
    let slow = settle(10_000.0);
    assert_eq!((slow.uploads, slow.starts, slow.requests), (1, 2, 4));
    assert!(slow.uploads < base.uploads && base.uploads < fast.uploads);
    // One step moves only part of the way (damped).
    let one = StreamBudget::next(&cfg, 1.0, Some(4.0));
    assert!(one.uploads > base.uploads && one.uploads < fast.uploads);
}

#[test]
fn budget_absent_invalid_or_disabled_gives_the_base_caps() {
    let cfg = adaptive_cfg();
    let base = StreamBudget::base(&cfg);
    for ms in [None, Some(f64::NAN), Some(-1.0), Some(f64::INFINITY)] {
        assert_eq!(StreamBudget::next(&cfg, 3.0, ms), base, "{ms:?}");
    }
    let off = TerrainConfig {
        adaptive: false,
        ..cfg.clone()
    };
    assert_eq!(StreamBudget::next(&off, 1.0, Some(0.01)), base);
    // Invalid limits fall back to the base caps instead of dividing by zero.
    let bad = TerrainConfig {
        budget: BudgetLimits {
            target_ms: 0.0,
            ..cfg.budget
        },
        ..cfg
    };
    assert_eq!(StreamBudget::next(&bad, 1.0, Some(1.0)), base);
    assert!(
        TerrainSystem::new(
            TerrainConfig {
                budget: BudgetLimits {
                    max_uploads: 0,
                    ..BudgetLimits::default()
                },
                ..adaptive_cfg()
            },
            CubeSphere::new(8)
        )
        .is_err()
    );
}

#[test]
fn absent_measurement_keeps_the_default_caps_in_the_system() {
    let cfg = adaptive_cfg();
    let (mut rt, mut app) = start(cfg.clone(), orbit(120, 2000.0));
    for _ in 0..120 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        assert_eq!(app.sys.stream_budget(), StreamBudget::base(&cfg));
        assert!(r.stream.uploads <= cfg.uploads_per_frame);
        assert!(r.requests_issued <= cfg.max_requests_per_frame);
    }
    app.sys.shutdown();
}

#[test]
fn adaptive_budget_respects_hard_max_and_throttles_when_slow() {
    let cfg = adaptive_cfg();
    let hard = cfg.budget;
    let (mut rt, mut app) = start(cfg.clone(), orbit(300, 2000.0));
    let mut max_up = 0u32;
    for _ in 0..100 {
        app.sys.set_frame_cost(0.01);
        step(&mut rt, &mut app);
        let r = app.sys.report();
        let b = app.sys.stream_budget();
        assert!(b.uploads <= hard.max_uploads && b.starts <= hard.max_starts);
        assert!(b.requests <= hard.max_requests);
        assert!(r.stream.uploads <= b.uploads, "uploads over the cap");
        assert!(r.stream.started <= hard.max_starts, "started over hard max");
        assert!(r.stream.completions_applied <= hard.max_starts);
        assert!(r.requests_issued <= b.requests);
        assert!(is_partition(app.sys.drawn()) || r.drawn_leaves == 0);
        max_up = max_up.max(r.stream.uploads);
    }
    assert!(
        max_up > cfg.uploads_per_frame,
        "fast frames never raised the upload rate above the base ({max_up})"
    );
    for f in 0..100 {
        app.sys.set_frame_cost(10_000.0);
        step(&mut rt, &mut app);
        let r = app.sys.report();
        let b = app.sys.stream_budget();
        assert!(r.stream.uploads <= b.uploads, "uploads over the cap");
        assert!(r.requests_issued <= b.requests);
        if f >= 20 {
            assert_eq!((b.uploads, b.starts, b.requests), (1, 2, 4));
            assert!(
                r.stream.uploads <= 1,
                "slow frame uploaded {}",
                r.stream.uploads
            );
            assert!(r.stream.started <= 2 * b.starts, "queue bound");
        }
        assert!(is_partition(app.sys.drawn()) || r.drawn_leaves == 0);
    }
    app.sys.shutdown();
}

#[test]
fn partition_holds_under_throttling_and_eviction() {
    let cfg = TerrainConfig {
        detail_budget_patches: 60,
        ..adaptive_cfg()
    };
    let (mut rt, mut app) = start(cfg, orbit(400, 800.0));
    let mut evicted = 0u64;
    for f in 0..400 {
        // Alternate fast and slow measurements so the caps keep changing.
        app.sys
            .set_frame_cost(if (f / 25) % 2 == 0 { 0.01 } else { 1.0e4 });
        step(&mut rt, &mut app);
        let r = app.sys.report();
        evicted += u64::from(r.stream.evicted);
        if f >= 10 {
            assert!(!app.sys.drawn().is_empty(), "f{f} empty drawn set");
            assert!(is_partition(app.sys.drawn()), "f{f} not a partition");
            assert!(r.drawn_max_jump <= 1, "f{f} jump");
        }
    }
    assert!(evicted > 0, "eviction never happened");
    app.sys.shutdown();
}

#[test]
fn frozen_view_has_zero_churn_after_convergence() {
    let cfg = TerrainConfig {
        diagnostics: true,
        ..test_cfg()
    };
    let (mut rt, mut app) = start(cfg, above_pos_x());
    let mut converged = false;
    for _ in 0..400 {
        step(&mut rt, &mut app);
        if app.sys.drawn() == app.sys.wanted_leaves() && app.sys.report().requests_issued == 0 {
            converged = true;
            break;
        }
    }
    assert!(converged, "did not converge");
    for f in 0..30 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        assert_eq!(r.level_changes, 0, "frame {f}");
        assert_eq!(r.drawn_appeared, 0, "frame {f}");
        assert_eq!(r.drawn_disappeared, 0, "frame {f}");
        assert_eq!(r.cull_toggles, 0, "frame {f}");
        assert_eq!(r.overlap_pairs, 0, "frame {f}");
        assert_eq!(r.flipflops, 0, "frame {f}");
    }
    app.sys.shutdown();
}

#[test]
fn counters_are_zero_when_diagnostics_are_off() {
    let (mut rt, mut app) = start(test_cfg(), orbit(40, 2000.0));
    for _ in 0..40 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        assert_eq!(
            (
                r.level_changes,
                r.drawn_appeared,
                r.drawn_disappeared,
                r.cull_toggles,
                r.overlap_pairs,
                r.flipflops,
                r.flipflops_unexplained
            ),
            (0, 0, 0, 0, 0, 0, 0)
        );
    }
    app.sys.shutdown();
}

#[test]
fn moving_view_with_diagnostics_reports_churn_and_no_overlap() {
    let cfg = TerrainConfig {
        diagnostics: true,
        ..test_cfg()
    };
    let (mut rt, mut app) = start(cfg, orbit(120, 2000.0));
    let mut appeared = 0u32;
    for _ in 0..120 {
        step(&mut rt, &mut app);
        let r = app.sys.report();
        assert_eq!(r.overlap_pairs, 0);
        appeared += r.drawn_appeared;
    }
    assert!(appeared > 0, "the counters never saw a change");
    app.sys.shutdown();
}

#[test]
fn terrain_items_use_morph_layout_at_factor_zero_when_morph_is_disabled() {
    let cfg = TerrainConfig {
        morph_enabled: false,
        ..test_cfg()
    };
    let (mut rt, mut app) = start(cfg, orbit(40, 2000.0));
    for _ in 0..80 {
        step(&mut rt, &mut app);
        assert!(
            app.sys
                .drawn()
                .iter()
                .all(|&c| app.sys.drawn_morph(c) == Some(0.0))
        );
    }
    assert!(app.items_seen > 0, "nothing was drawn");
    assert_eq!(app.items_bad, 0, "non-morph layout");
    assert_eq!(app.morph_nonzero, 0, "morph != 0 with morph disabled");
    assert_eq!(app.sys.report().morph_first_frame_defects, 0);
    app.sys.shutdown();
}

#[test]
fn terrain_items_use_morph_layout_with_morph_enabled() {
    let (mut rt, mut app) = start(test_cfg(), descent_eyes(3.0e6, 3000.0, 0.025));
    for _ in 0..200 {
        step(&mut rt, &mut app);
    }
    assert!(app.items_seen > 0, "nothing was drawn");
    assert_eq!(app.items_bad, 0, "non-morph layout");
    assert!(app.morph_nonzero > 0, "no item was ever morphing");
    app.sys.shutdown();
}

#[test]
fn estimate_matches_real_payload() {
    const N: u32 = 8;
    assert_eq!(CELL_VERTEX_BYTES_V8, 64);
    let vc = vertex_count(N) as u32;
    assert_eq!(
        cell_payload_estimate(vc),
        (CELL_HEADER_LEN + vc as usize * 64) as u64
    );
    let terrain = PlanetTerrain::new(7, TerrainParams::default(), N).expect("terrain");
    let model = LodModel::from_terrain(&terrain, DEFAULT_KAPPA);
    let cube = CubeSphere::new(N);
    let m = cube
        .build_mesh(PatchId::root(Face::PosX), &terrain, &model, false, &|| {
            false
        })
        .expect("mesh");
    assert_eq!(
        encode_cell_payload_v8(&m).len() as u64,
        cell_payload_estimate(vc)
    );
}

struct Upload {
    payload: Vec<u8>,
    key: PatchKey,
    n_vertices: u32,
    layout_ok: bool,
    held: usize,
    accepted: bool,
    rejected: usize,
}

impl App for Upload {
    fn setup(&mut self, _r: &mut Resources<'_>, _s: &mut SceneState) -> Result<(), SdkError> {
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }

    fn gpu_frame(&mut self, r: &mut Resources<'_>, _s: &mut SceneState) -> Result<(), SdkError> {
        let mut held = BTreeMap::new();
        let counts = [Some(self.n_vertices)];
        let mut up = GpuUploader {
            resources: r,
            held: &mut held,
            vertex_counts: &counts,
            rejected: Vec::new(),
        };
        self.accepted = up.upload(&self.key, &self.payload);
        self.rejected = up.rejected.len();
        self.held = held.len();
        if let Some(h) = held.values().next() {
            self.layout_ok = format!("{:?}", h.mesh.layout) == "PosNormalUvMorph"
                && h.mesh.vertex_count == self.n_vertices;
        }
        Ok(())
    }
}

fn run_upload(payload: Vec<u8>, key: PatchKey, n_vertices: u32) -> Upload {
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    let mut app = Upload {
        payload,
        key,
        n_vertices,
        layout_ok: false,
        held: 0,
        accepted: false,
        rejected: 0,
    };
    rt.setup(&mut app).expect("setup");
    rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    app
}

#[test]
fn valid_v4_payload_uploads_as_morph_layout_and_morph_flip_is_rejected() {
    const N: u32 = 8;
    let topo = std::sync::Arc::new(CubeSphere::new(N));
    let terrain = PlanetTerrain::new(7, TerrainParams::default(), N).expect("terrain");
    let model = LodModel::from_terrain(&terrain, DEFAULT_KAPPA);
    let id = PatchId::root(Face::PosX);
    let m = topo
        .build_mesh(id, &terrain, &model, false, &|| false)
        .expect("mesh");
    let key = PatchKey::new(&topo, 1, id).expect("key");
    let vc = vertex_count(N) as u32;
    let bytes = encode_cell_payload_v8(&m);

    let ok = run_upload(bytes.clone(), key.clone(), vc);
    assert!(ok.accepted && ok.rejected == 0 && ok.held == 1);
    assert!(ok.layout_ok, "uploaded mesh is not the morph layout");

    // A NaN in the morph_position / morph_uv region (floats 8..13 of the first vertex).
    for slot in 8..13 {
        let mut b = bytes.clone();
        let off = CELL_HEADER_LEN + slot * 4;
        b[off..off + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        let bad = run_upload(b, key.clone(), vc);
        assert!(bad.accepted, "corrupt payload must not be retried");
        assert_eq!((bad.rejected, bad.held), (1, 0), "slot {slot}");
    }
}

// ---- plan 24: morph factor driving -------------------------------------------------------

use planetary_core::HexSphere;
use planetary_core::lod::{HeightRange, cell_distance, morph_factor, refine_distance};

const PROJ_SCALE: f64 = 720.0 / (2.0 * TAN_HALF_FOV_Y);

/// Radial descent along +x from `from` to `to` meters of altitude, `rate` of the distance per
/// frame, then held.
fn descent_eyes(from: f64, to: f64, rate: f64) -> Vec<DVec3> {
    let mut v = Vec::new();
    let mut alt = from;
    while alt > to {
        v.push(DVec3::new(RADIUS + alt, 0.0, 0.0));
        alt *= 1.0 - rate;
    }
    for _ in 0..20 {
        v.push(DVec3::new(RADIUS + to, 0.0, 0.0));
    }
    v
}

fn parents_of<T: Topology>(topo: &T, c: T::Cell) -> Vec<T::Cell> {
    let mut v = Vec::new();
    topo.parents(c, &mut v);
    v
}

fn children_of<T: Topology>(topo: &T, c: T::Cell) -> Vec<T::Cell> {
    let mut v = Vec::new();
    topo.children(c, &mut v);
    v
}

/// (min, max) the distance-based factor of `c` can take for any measured height range inside the
/// model range: a lower height range gives the larger distance and the larger factor.
fn morph_bracket<T: Topology>(sys: &TerrainSystem<T>, c: T::Cell, eye: DVec3) -> (f64, f64) {
    let topo = sys.topology();
    let model = sys.model();
    let tau = sys.config().lod.tau_px;
    let level = topo.level(c);
    let fp = topo.footprint(c);
    let at = |range: HeightRange| {
        let d = cell_distance(model.radius, eye, &fp, range).max(sys.config().lod.min_distance);
        morph_factor(
            d,
            refine_distance(model, PROJ_SCALE, tau, level - 1),
            sys.config().morph_end_scale * refine_distance(model, PROJ_SCALE, tau, level),
        )
    };
    let wide = HeightRange {
        min: model.height.min - 1.0,
        max: model.height.max + 1.0,
    };
    let low = HeightRange {
        min: model.height.min,
        max: model.height.min,
    };
    (at(wide), at(low))
}

fn refine_first_frame_is_one<T: Topology>(cfg: TerrainConfig, topo: T) {
    let eyes = descent_eyes(3.0e6, 3000.0, 0.025);
    let n = eyes.len();
    let (mut rt, mut app) = start_with(cfg, topo, eyes);
    let mut prev: BTreeSet<T::Cell> = BTreeSet::new();
    let mut refine_seen = 0usize;
    for f in 0..n {
        step(&mut rt, &mut app);
        let topo = app.sys.topology().clone();
        let now: BTreeSet<T::Cell> = app.sys.drawn().iter().copied().collect();
        for &c in &now {
            let m = app
                .sys
                .drawn_morph(c)
                .expect("drawn cell has a shown morph");
            assert!((0.0..=1.0).contains(&m), "frame {f}: {m}");
            if topo.level(c) == 0 {
                assert_eq!(m, 0.0, "frame {f}: level-0 cell morphing");
            }
            if !prev.contains(&c) && parents_of(&*topo, c).iter().any(|p| prev.contains(p)) {
                refine_seen += 1;
                assert_eq!(m, 1.0, "frame {f}: refined cell {c:?} shown at {m}");
            }
        }
        assert_eq!(app.sys.report().morph_first_frame_defects, 0, "frame {f}");
        prev = now;
    }
    assert!(
        refine_seen > 20,
        "descent produced only {refine_seen} refine events"
    );
    app.sys.shutdown();
}

#[test]
fn refined_cells_first_frame_is_exactly_one_cube() {
    let cfg = test_cfg();
    refine_first_frame_is_one(cfg.clone(), CubeSphere::new(cfg.cells_per_edge));
}

#[test]
fn refined_cells_first_frame_is_exactly_one_hex() {
    let cfg = TerrainConfig {
        cells_per_edge: 16,
        ..test_cfg()
    };
    refine_first_frame_is_one(cfg, HexSphere::new(16).expect("hex"));
}

#[test]
fn settled_morph_matches_the_distance_formula() {
    let cfg = test_cfg();
    let eye = DVec3::new(RADIUS + 20_000.0, 0.0, 0.0);
    let (mut rt, mut app) = start(cfg, vec![eye]);
    for _ in 0..150 {
        step(&mut rt, &mut app);
    }
    let mut checked = 0;
    let mut partial = 0;
    for &c in app.sys.drawn() {
        let m = app.sys.drawn_morph(c).unwrap();
        if app.sys.topology().level(c) == 0 {
            assert_eq!(m, 0.0);
            continue;
        }
        let (lo, hi) = morph_bracket(&app.sys, c, eye);
        assert!(
            m >= lo - 1e-12 && m <= hi + 1e-12,
            "cell {c:?}: shown {m} outside [{lo}, {hi}]"
        );
        checked += 1;
        if m > 0.0 && m < 1.0 {
            partial += 1;
        }
    }
    assert!(checked > 10, "only {checked} cells checked");
    println!("settled cells {checked}, partially morphed {partial}");
    app.sys.shutdown();
}

#[test]
fn slew_guard_limits_the_fall_per_frame() {
    let cfg = test_cfg();
    let frames = f64::from(cfg.morph_frames);
    let mut eyes: Vec<DVec3> = (0..30)
        .map(|_| DVec3::new(RADIUS + 3.0e6, 0.0, 0.0))
        .collect();
    eyes.extend((0..80).map(|_| DVec3::new(RADIUS + 2000.0, 0.0, 0.0)));
    let n = eyes.len();
    let (mut rt, mut app) = start(cfg, eyes);
    let mut prev: BTreeMap<PatchId, f64> = BTreeMap::new();
    let mut max_fall = 0.0f64;
    for f in 0..n {
        step(&mut rt, &mut app);
        let mut now = BTreeMap::new();
        for &c in app.sys.drawn() {
            let m = app.sys.drawn_morph(c).unwrap();
            if let Some(&p) = prev.get(&c) {
                assert!(
                    p - m <= 1.0 / frames + 1e-12,
                    "frame {f}: {c:?} fell {p} -> {m}"
                );
                max_fall = max_fall.max(p - m);
            }
            now.insert(c, m);
        }
        prev = now;
    }
    assert!(
        max_fall > 0.0,
        "the scenario never exercised a falling factor"
    );
    app.sys.shutdown();
}

#[test]
fn coarsened_cells_start_at_the_distance_value_not_one() {
    let mut eyes = descent_eyes(3.0e6, 3000.0, 0.025);
    let down = eyes.len();
    let mut asc: Vec<DVec3> = eyes.iter().rev().copied().collect();
    eyes.append(&mut asc);
    let (mut rt, mut app) = start(test_cfg(), eyes.clone());
    let mut prev: BTreeSet<PatchId> = BTreeSet::new();
    let mut events = 0usize;
    let mut below_one = 0usize;
    for (f, eye) in eyes.iter().enumerate() {
        step(&mut rt, &mut app);
        let topo = app.sys.topology().clone();
        let now: BTreeSet<PatchId> = app.sys.drawn().iter().copied().collect();
        if f > down {
            for &c in &now {
                if prev.contains(&c) {
                    continue;
                }
                let kids = children_of(&*topo, c);
                if kids.iter().any(|k| prev.contains(k)) {
                    let m = app.sys.drawn_morph(c).unwrap();
                    let (lo, hi) = morph_bracket(&app.sys, c, *eye);
                    assert!(
                        m >= lo - 1e-12 && m <= hi + 1e-12,
                        "frame {f}: coarsened {c:?} shown {m} outside [{lo}, {hi}]"
                    );
                    events += 1;
                    if m < 1.0 {
                        below_one += 1;
                    }
                }
            }
        }
        prev = now;
    }
    assert!(events > 5, "ascent produced only {events} coarsen events");
    assert!(below_one > 0, "no coarsened cell appeared below morph 1");
    app.sys.shutdown();
}

fn replay_morphs(cfg: &TerrainConfig) -> Vec<(Vec<f64>, Vec<f32>)> {
    let eyes = descent_eyes(3.0e6, 3000.0, 0.03);
    let n = eyes.len();
    let (mut rt, mut app) = start(cfg.clone(), eyes);
    let mut out = Vec::new();
    for _ in 0..n {
        step(&mut rt, &mut app);
        let shown = app
            .sys
            .drawn()
            .iter()
            .map(|&c| app.sys.drawn_morph(c).unwrap())
            .collect();
        out.push((shown, app.frame_morphs.clone()));
    }
    app.sys.shutdown();
    out
}

#[test]
fn morph_replay_is_deterministic() {
    let cfg = test_cfg();
    let a = replay_morphs(&cfg);
    let b = replay_morphs(&cfg);
    assert_eq!(a, b);
    assert!(a.iter().any(|(s, _)| s.iter().any(|&m| m > 0.0 && m < 1.0)));
}

#[test]
fn morph_config_is_validated() {
    let bad = |f: fn(&mut TerrainConfig)| {
        let mut cfg = test_cfg();
        f(&mut cfg);
        TerrainSystem::new(cfg.clone(), CubeSphere::new(cfg.cells_per_edge)).is_err()
    };
    assert!(bad(|c| c.morph_end_scale = 1.9));
    assert!(bad(|c| c.morph_end_scale = 0.99));
    assert!(bad(|c| c.morph_end_scale = f64::NAN));
    assert!(bad(|c| c.morph_frames = 0));
    assert!(!bad(|c| c.morph_end_scale = 1.0));
    assert!(!bad(|c| {
        c.morph_enabled = false;
        c.morph_frames = 0;
    }));
}

#[test]
fn scope_probe_sees_each_scope_once_in_order_and_changes_nothing() {
    let run = |probe: bool| {
        let (mut rt, mut app) = start(test_cfg(), orbit(40, 2000.0));
        if probe {
            app.probe_log = Some(Vec::new());
        }
        let mut reports = Vec::new();
        let mut logs = Vec::new();
        for _ in 0..40 {
            if let Some(l) = app.probe_log.as_mut() {
                l.clear();
            }
            step(&mut rt, &mut app);
            reports.push(app.sys.report().clone());
            if let Some(l) = app.probe_log.as_ref() {
                logs.push(l.clone());
            }
        }
        app.sys.shutdown();
        (reports, logs)
    };
    let (plain, _) = run(false);
    let (probed, logs) = run(true);
    assert_eq!(plain, probed, "a probe must not change any prepare result");
    let mut expected = Vec::new();
    for sc in Scope::ALL {
        expected.push((true, sc));
        expected.push((false, sc));
    }
    assert_eq!(logs.len(), 40);
    for (i, l) in logs.iter().enumerate() {
        assert_eq!(
            l, &expected,
            "frame {i}: each scope begins and ends once, in order"
        );
    }
}

/// A stationary eye, a teleport to the far side, a stationary eye again.
fn still_jump_still() -> Vec<DVec3> {
    let mut eyes = vec![DVec3::new(RADIUS + 3000.0, 0.0, 0.0); 150];
    eyes.extend(vec![DVec3::new(-(RADIUS + 900.0), 0.0, 0.0); 150]);
    eyes
}

/// Generous per-frame caps so a hover converges within a hundred frames.
fn quick_cfg() -> TerrainConfig {
    let mut cfg = test_cfg();
    cfg.uploads_per_frame = 32;
    cfg.max_requests_per_frame = 64;
    cfg.stream.max_starts_per_frame = 64;
    cfg
}

fn trace_reports(cfg: TerrainConfig, eyes: Vec<DVec3>) -> (Vec<TerrainReport>, Vec<Vec<u64>>) {
    let n = eyes.len();
    let (mut rt, mut app) = start(cfg, eyes);
    // With the frustum attached the selection stays inside the leaf budget in a hover.
    app.frustum = true;
    let mut reports = Vec::new();
    let mut splits = Vec::new();
    for _ in 0..n {
        step(&mut rt, &mut app);
        reports.push(app.sys.report().clone());
        splits.push(
            app.sys
                .wanted_split()
                .iter()
                .map(|c| app.sys.topology().raw(*c))
                .collect(),
        );
    }
    app.sys.shutdown();
    (reports, splits)
}

#[test]
fn reselect_is_skipped_only_when_provably_safe() {
    let (reports, _) = trace_reports(quick_cfg(), still_jump_still());
    let skipped: Vec<usize> = (0..reports.len())
        .filter(|&f| reports[f].reselect_skipped)
        .collect();
    assert!(
        skipped.len() >= 20,
        "the skip never fires in a stationary hover ({} frames)",
        skipped.len()
    );
    for &f in &skipped {
        // The reused selection hit no budget and was not trimmed.
        let s = &reports[f].select;
        assert!(
            !s.node_budget_hit && !s.leaf_budget_hit && s.trimmed_splits == 0,
            "frame {f}"
        );
        // No mesh was uploaded or destroyed since the selection (the previous gpu_frame).
        assert!(f >= 1);
        let prev = &reports[f - 1];
        assert_eq!(prev.stream.uploads, 0, "frame {f}: skipped after an upload");
        assert_eq!(prev.destroyed, 0, "frame {f}: skipped after a destroy");
    }
    // The teleport frame (the eye jumps on frame 150) re-selects.
    assert!(
        !reports[150].reselect_skipped,
        "skipped on the teleport frame"
    );
}

#[test]
fn a_leaf_budget_hit_forbids_the_skip() {
    let mut cfg = test_cfg();
    cfg.lod.max_leaves = 40;
    let (reports, _) = trace_reports(cfg, vec![DVec3::new(RADIUS + 500.0, 0.0, 0.0); 80]);
    assert!(
        reports
            .iter()
            .any(|r| r.select.leaf_budget_hit || r.select.trimmed_splits > 0),
        "the budget was never hit: the test does not test anything"
    );
    for (f, r) in reports.iter().enumerate() {
        if r.select.leaf_budget_hit || r.select.trimmed_splits > 0 {
            assert!(
                !r.reselect_skipped,
                "frame {f}: skipped a budget-limited selection"
            );
        }
    }
}

#[test]
fn skipping_gives_the_same_selection_as_always_reselect() {
    let mut eyes = orbit(40, 2000.0);
    eyes.extend(vec![*eyes.last().expect("eye"); 120]);
    let mut always = quick_cfg();
    always.always_reselect = true;
    let (a, sa) = trace_reports(always, eyes.clone());
    let (b, sb) = trace_reports(quick_cfg(), eyes);
    assert_eq!(sa, sb, "wanted split differs");
    for (f, (x, y)) in a.iter().zip(&b).enumerate() {
        assert!(!x.reselect_skipped);
        let mut y = y.clone();
        y.reselect_skipped = false;
        // The probes of the held table are what a reused selection saves.
        y.range_lookups = x.range_lookups;
        assert_eq!(*x, y, "frame {f}");
    }
    assert!(b.iter().any(|r| r.reselect_skipped), "never skipped");
}
