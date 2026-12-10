//! Phase 32 (STRM-01, STRM-02, STRM-04): the GPU stage in the real render loop against a fake
//! compute host. A cell is drawn from its CPU mesh first; its GPU result is applied only after
//! the fence says ready; failures, a lost device, a missing host and an over-budget batch leave
//! the CPU meshes drawn. The stage never waits: the fake counts the calls it gets and none of
//! them can block.

use std::sync::{Arc, Mutex};

use engine_sdk::{
    App, AppControl, BufferId, ComputeHost, DVec3, Engine, EngineConfig, FenceId, FenceState,
    NullBackend, ProgramBuffer, ProgramPass, RenderError, ResidentStats, Resources, Runtime,
    ScatterSpec, SceneState, SdkError, StageBudget,
};
use planetary_core::lod::{LodParams, View};
use planetary_core::{CubeSphere, HexSphere};
use planetary_terrain::{GpuGen, StageMode, TAN_HALF_FOV_Y, TerrainConfig, TerrainSystem};

const RADIUS: f64 = 6_371_000.0;

#[derive(Clone, Copy, PartialEq)]
enum Behaviour {
    ReadyAfter(u32),
    Fail,
    Lost,
    RefuseSubmit,
}

#[derive(Default)]
struct Log {
    submits: Vec<(u64, &'static str, usize)>,
    scatters: Vec<(u64, usize, ScatterSpec)>,
    released: Vec<u64>,
    polls: u32,
    max_unready: usize,
}

struct Fake {
    log: Arc<Mutex<Log>>,
    how: Behaviour,
    fences: Vec<(u64, u32)>,
    next: u64,
    bytes: u64,
    sizes: Vec<(u64, u64)>,
}

impl ComputeHost for Fake {
    fn supports(&self, _n: u32) -> bool {
        true
    }
    fn submit(
        &mut self,
        key: u64,
        name: &'static str,
        bufs: &[ProgramBuffer<'_>],
        _passes: &[ProgramPass],
        keep: &[usize],
    ) -> Result<FenceId, RenderError> {
        if self.how == Behaviour::RefuseSubmit {
            return Err(RenderError::Backend("over budget".into()));
        }
        let size = |b: &ProgramBuffer<'_>| match b {
            ProgramBuffer::Input(d) => d.len() as u64,
            ProgramBuffer::Output(n) => *n,
        };
        let kept: u64 = keep.iter().map(|&i| size(&bufs[i])).sum();
        self.sizes.retain(|(k, _)| *k != key);
        self.sizes.push((key, kept));
        self.bytes = self.sizes.iter().map(|(_, b)| b).sum();
        self.next += 1;
        self.fences.push((self.next, 0));
        let mut l = self.log.lock().unwrap();
        l.submits.push((key, name, keep.len()));
        l.max_unready = l.max_unready.max(self.fences.len());
        Ok(FenceId(self.next))
    }
    fn fence(&mut self, id: FenceId) -> FenceState {
        self.log.lock().unwrap().polls += 1;
        let Some(f) = self.fences.iter_mut().find(|(i, _)| *i == id.0) else {
            return FenceState::Failed;
        };
        f.1 += 1;
        match self.how {
            Behaviour::Fail => FenceState::Failed,
            Behaviour::Lost => FenceState::Lost,
            Behaviour::ReadyAfter(n) if f.1 >= n => {
                self.fences.retain(|(i, _)| *i != id.0);
                FenceState::Ready
            }
            _ => FenceState::Pending,
        }
    }
    fn scatter(
        &mut self,
        key: u64,
        index: usize,
        _dst: BufferId,
        spec: ScatterSpec,
    ) -> Result<(), RenderError> {
        self.log.lock().unwrap().scatters.push((key, index, spec));
        Ok(())
    }
    fn release(&mut self, key: u64) -> bool {
        self.sizes.retain(|(k, _)| *k != key);
        self.bytes = self.sizes.iter().map(|(_, b)| b).sum();
        self.log.lock().unwrap().released.push(key);
        true
    }
    fn set_budget(&mut self, _bytes: u64) {}
    fn resident(&self) -> ResidentStats {
        ResidentStats {
            sets: self.sizes.len(),
            bytes: self.bytes,
            budget: 0,
        }
    }
    fn blocking_waits(&self) -> u64 {
        0
    }
}

struct Harness<T: planetary_core::Topology> {
    sys: TerrainSystem<T>,
    frame: usize,
}

impl<T: planetary_core::Topology> App for Harness<T> {
    fn setup(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
        self.sys.setup(r, s)
    }
    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        let a = self.frame as f64 * 0.0004;
        let eye = DVec3::new(a.cos(), a.sin() * 0.6, a.sin() * 0.8) * (RADIUS + 1500.0);
        let view = View {
            eye,
            proj_scale: 720.0 / (2.0 * TAN_HALF_FOV_Y),
            frustum: None,
        };
        self.sys.prepare(&view);
        self.frame += 1;
        AppControl::Continue
    }
    fn gpu_frame(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
        self.sys.gpu_frame(r, s)
    }
}

fn cfg(gpu: GpuGen, budget: StageBudget) -> TerrainConfig {
    TerrainConfig {
        cells_per_edge: 8,
        lod: LodParams {
            max_level: 9,
            ..Default::default()
        },
        settle_each_frame: true,
        workers: 2,
        gpu_gen: gpu,
        gpu_budget: budget,
        ..Default::default()
    }
}

struct Run {
    report: planetary_terrain::StageReport,
    log: Arc<Mutex<Log>>,
    min_drawn: usize,
    peak_fake: u64,
    latencies: Vec<u32>,
}

fn run_cube(how: Option<Behaviour>, gpu: GpuGen, budget: StageBudget, frames: usize) -> Run {
    let log = Arc::new(Mutex::new(Log::default()));
    let mut backend = NullBackend::new();
    let mut fake_peak = 0;
    if let Some(how) = how {
        backend.set_compute_host(Box::new(Fake {
            log: log.clone(),
            how,
            fences: Vec::new(),
            next: 0,
            bytes: 0,
            sizes: Vec::new(),
        }));
    }
    let c = cfg(gpu, budget);
    let topo = CubeSphere::new(c.cells_per_edge);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("rt");
    let mut app = Harness {
        sys: TerrainSystem::new(c, topo).expect("sys"),
        frame: 0,
    };
    rt.setup(&mut app).expect("setup");
    let mut min_drawn = usize::MAX;
    for f in 0..frames {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        if f > 20 {
            min_drawn = min_drawn.min(app.sys.report().drawn_leaves);
        }
        fake_peak = fake_peak.max(app.sys.report().gpu.resident_bytes);
    }
    let report = app.sys.report().gpu.clone();
    let latencies = app.sys.gpu_stage().latencies().to_vec();
    app.sys.shutdown();
    Run {
        report,
        log,
        min_drawn,
        peak_fake: fake_peak,
        latencies,
    }
}

const DETAIL: GpuGen = GpuGen {
    decode: false,
    detail: true,
    colour: false,
    cell: false,
};

#[test]
fn flag_off_never_touches_the_host() {
    let r = run_cube(
        Some(Behaviour::ReadyAfter(1)),
        GpuGen::NONE,
        StageBudget::default(),
        60,
    );
    assert_eq!(r.report.mode, StageMode::Off);
    assert!(r.log.lock().unwrap().submits.is_empty());
}

#[test]
fn promotes_only_after_the_fence_is_ready() {
    let r = run_cube(
        Some(Behaviour::ReadyAfter(4)),
        DETAIL,
        StageBudget::default(),
        120,
    );
    let l = r.log.lock().unwrap();
    assert!(!l.submits.is_empty(), "batches were submitted");
    assert!(r.report.promoted > 0, "tiles were promoted");
    // Two scatters (position, normal) per promoted tile, each over the whole grid (9 x 9).
    assert_eq!(l.scatters.len() as u64, r.report.promoted * 2);
    assert!(
        l.scatters
            .iter()
            .all(|(_, _, s)| s.count == 81 && s.comps == 3)
    );
    // Every promotion waited at least the 4 polls of the fence.
    assert!(
        r.latencies.iter().all(|&f| f >= 4),
        "latencies {:?}",
        r.latencies
    );
    // The CPU mesh was drawn throughout.
    assert!(r.min_drawn >= 6, "drawn {}", r.min_drawn);
    assert_eq!(r.report.fallbacks, 0);
}

#[test]
fn batches_respect_the_budget() {
    let b = StageBudget {
        batch: 2,
        in_flight: 1,
        ..StageBudget::default()
    };
    let r = run_cube(Some(Behaviour::ReadyAfter(6)), DETAIL, b, 120);
    let l = r.log.lock().unwrap();
    assert!(l.max_unready <= 1, "in flight {}", l.max_unready);
    assert!(l.scatters.iter().all(|(_, _, s)| s.count == 81));
    drop(l);
    assert!(r.report.promoted > 0);
}

#[test]
fn resident_bytes_stay_within_the_budget() {
    // One tile's kept output is 2 x 81 x 16 = 2592 bytes; allow about three batches of two.
    let b = StageBudget {
        batch: 2,
        resident_bytes: 16 * 1024,
        ..StageBudget::default()
    };
    let r = run_cube(Some(Behaviour::ReadyAfter(2)), DETAIL, b, 250);
    assert!(r.report.peak_resident_bytes <= b.resident_bytes);
    assert!(r.peak_fake <= b.resident_bytes);
    assert!(r.report.promoted > 0);
    assert!(r.min_drawn >= 6);
}

#[test]
fn failed_fence_falls_back_to_the_cpu_tiles() {
    let r = run_cube(Some(Behaviour::Fail), DETAIL, StageBudget::default(), 80);
    assert_eq!(r.report.promoted, 0);
    assert!(r.report.fallbacks > 0);
    assert!(r.log.lock().unwrap().scatters.is_empty());
    assert!(r.min_drawn >= 6);
}

#[test]
fn lost_device_switches_the_stage_off_without_a_stall() {
    let r = run_cube(Some(Behaviour::Lost), DETAIL, StageBudget::default(), 80);
    assert_eq!(r.report.promoted, 0);
    let StageMode::Fallback(why) = &r.report.mode else {
        panic!("mode {:?}", r.report.mode);
    };
    assert!(why.contains("device lost"), "{why}");
    let submitted = r.log.lock().unwrap().submits.len();
    assert!(submitted <= 2, "no new work after the loss ({submitted})");
    assert!(r.min_drawn >= 6);
}

#[test]
fn refused_submission_keeps_the_cpu_tiles() {
    let r = run_cube(
        Some(Behaviour::RefuseSubmit),
        DETAIL,
        StageBudget::default(),
        60,
    );
    assert_eq!(r.report.promoted, 0);
    assert!(r.report.fallbacks > 0);
    assert!(r.min_drawn >= 6);
}

#[test]
fn no_host_means_cpu_with_a_visible_reason() {
    let r = run_cube(None, DETAIL, StageBudget::default(), 40);
    let StageMode::Fallback(why) = &r.report.mode else {
        panic!("mode {:?}", r.report.mode);
    };
    assert!(why.contains("no compute"), "{why}");
    assert!(r.min_drawn >= 6);
}

#[test]
fn colour_tiles_are_submitted_and_counted() {
    let g = GpuGen {
        colour: true,
        ..DETAIL
    };
    let r = run_cube(
        Some(Behaviour::ReadyAfter(2)),
        g,
        StageBudget::default(),
        120,
    );
    let l = r.log.lock().unwrap();
    assert!(
        l.submits
            .iter()
            .any(|(_, n, _)| *n == "dispatch:gpu_colour")
    );
    assert!(
        l.submits
            .iter()
            .any(|(_, n, _)| *n == "dispatch:terrain_detail")
    );
    assert!(
        l.scatters.iter().all(|(_, i, _)| *i != 3),
        "no pack scatter on procedural meshes"
    );
    drop(l);
    assert!(r.report.colour_tiles > 0 && r.report.promoted > 0);
    // Procedural cells have no per-vertex land colour: the tiles are counted, not consumed.
    assert_eq!(r.report.colour_promoted, 0);
    assert!(r.report.colour_skipped > 0);
}

#[test]
fn cell_tiles_write_four_fields_into_the_drawn_mesh_after_the_fence() {
    let g = GpuGen {
        cell: true,
        ..GpuGen::NONE
    };
    let r = run_cube(
        Some(Behaviour::ReadyAfter(3)),
        g,
        StageBudget::default(),
        120,
    );
    let l = r.log.lock().unwrap();
    assert!(l.submits.iter().any(|(_, n, _)| *n == "dispatch:gpu_cell"));
    assert!(
        l.submits.iter().all(|(_, n, _)| *n == "dispatch:gpu_cell"),
        "only the cell kernel was requested"
    );
    assert!(r.report.cell_promoted > 0, "{:?}", r.report);
    // uv, morph position, morph uv and morph normal: four scatters per promoted cell, all from
    // the cell output buffer (index 3), over the whole 9 x 9 grid.
    assert_eq!(l.scatters.len() as u64, r.report.cell_promoted * 4);
    assert!(
        l.scatters
            .iter()
            .all(|(_, i, s)| *i == 3 && s.count == 81 && s.src_stride == 12)
    );
    assert!(r.latencies.iter().all(|&f| f >= 3), "{:?}", r.latencies);
    assert_eq!(r.report.fallbacks, 0);
    assert!(r.min_drawn >= 6, "the CPU mesh stayed drawn");
}

#[test]
fn a_failed_cell_fence_leaves_the_cpu_cells() {
    let g = GpuGen {
        cell: true,
        ..GpuGen::NONE
    };
    let r = run_cube(Some(Behaviour::Fail), g, StageBudget::default(), 120);
    assert_eq!(r.report.cell_promoted, 0);
    assert!(r.report.fallbacks > 0);
    assert!(r.log.lock().unwrap().scatters.is_empty());
}

#[test]
fn hex_topology_stays_on_the_cpu() {
    let log = Arc::new(Mutex::new(Log::default()));
    let mut backend = NullBackend::new();
    backend.set_compute_host(Box::new(Fake {
        log: log.clone(),
        how: Behaviour::ReadyAfter(1),
        fences: Vec::new(),
        next: 0,
        bytes: 0,
        sizes: Vec::new(),
    }));
    let c = TerrainConfig {
        cells_per_edge: 8,
        ..cfg(DETAIL, StageBudget::default())
    };
    let topo = HexSphere::new(8).expect("hex");
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("rt");
    let mut app = Harness {
        sys: TerrainSystem::new(c, topo).expect("sys"),
        frame: 0,
    };
    rt.setup(&mut app).expect("setup");
    for _ in 0..60 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    assert!(log.lock().unwrap().submits.is_empty());
    assert_eq!(app.sys.report().gpu.promoted, 0);
    app.sys.shutdown();
}
