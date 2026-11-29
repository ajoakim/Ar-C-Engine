//! Dataset-backed planet through the app and the stream source (plan 14-02): payload bytes do not
//! depend on the worker count, both topologies run a scripted descent, a missing pack is an error.
//!
//! Uses the committed synthetic fixture; the real baked pack `target/earth/gebco-l5` adds a
//! descent over the Himalaya when it is present (skipped with a message otherwise).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_sdk::streaming::StreamSource;
use engine_sdk::{CancelToken, DVec3, Engine, EngineConfig, NullBackend, Runtime};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::lod::LodModel;
use planetary_core::{
    CubeSphere, DetailConfig, HexSphere, PlanetTerrain, Topology, decode_cell_payload,
};
use planetary_terrain::{CellKey, CellSource};

const DT: f64 = 1.0 / 60.0;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../planetary-dataset/tests/fixtures")
}

fn real() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l5")
}

fn dataset_settings(kind: TopologyKind, dir: &Path, workers: usize) -> AppSettings {
    let mut s = AppSettings {
        topology: kind,
        ..AppSettings::default()
    };
    s.terrain.cells_per_edge = 8;
    s.terrain.lod.max_level = 10;
    s.terrain.settle_each_frame = true;
    s.terrain.workers = workers;
    s.set_dataset(dir, DetailConfig::default())
        .expect("dataset");
    s.script = Some(DescentScript::orbit_to_surface(s.terrain.terrain.radius));
    s
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    fn dir(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(self.unit(), self.unit(), self.unit());
            let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
            if l2 > 0.01 && l2 <= 1.0 {
                let l = l2.sqrt();
                return DVec3::new(v.x / l, v.y / l, v.z / l);
            }
        }
    }
}

/// Payload bytes of a fixed list of cells, produced by `workers` threads on a cold dataset.
fn payloads<T: Topology>(topo: T, dir: &Path, workers: usize) -> Vec<Vec<u8>> {
    let mut s = AppSettings::default();
    s.set_dataset(dir, DetailConfig::default())
        .expect("dataset");
    let n = 8;
    let terrain = Arc::new(
        PlanetTerrain::with_dataset(
            s.terrain.world_seed,
            s.terrain.terrain,
            n,
            s.terrain.dataset.as_ref().expect("dataset"),
        )
        .expect("terrain"),
    );
    let model = LodModel::for_topology(&terrain, s.terrain.kappa, topo.sample_angle0());
    let variants = topo.index_variants();
    let vc = variants
        .iter()
        .flat_map(|v| v.indices.iter().copied())
        .max()
        .expect("indices")
        + 1;
    let mut counts: Vec<Option<u32>> = Vec::new();
    for v in &variants {
        let class = usize::from(v.vertex_class);
        if counts.len() <= class {
            counts.resize(class + 1, None);
        }
        let m = v.indices.iter().copied().max().unwrap_or(0) + 1;
        counts[class] = Some(counts[class].map_or(m, |c| c.max(m)));
    }
    let topo = Arc::new(topo);
    let mut rng = Rng(99);
    let cells: Vec<T::Cell> = (0..24)
        .map(|_| topo.locate(rng.dir(), (rng.next() % 6) as u8))
        .collect();
    let src = CellSource::new(topo.clone(), terrain, model, false, vc);
    let out = std::sync::Mutex::new(vec![Vec::new(); cells.len()]);
    std::thread::scope(|sc| {
        for w in 0..workers {
            let (src, topo, cells, out) = (&src, &topo, &cells, &out);
            sc.spawn(move || {
                for (i, c) in cells.iter().enumerate().skip(w).step_by(workers) {
                    let key = CellKey::new(topo, 1, *c).expect("key");
                    let bytes = src.produce(&key, &CancelToken::new()).expect("payload");
                    out.lock().expect("lock")[i] = bytes;
                }
            });
        }
    });
    let out = out.into_inner().expect("lock");
    // Every payload decodes (valid layout).
    for (i, c) in cells.iter().enumerate() {
        let key = CellKey::new(&topo, 1, *c).expect("key");
        decode_cell_payload(&out[i], key.raw(), &|class| {
            counts.get(usize::from(class)).copied().flatten()
        })
        .expect("valid payload");
    }
    out
}

#[test]
fn payload_bytes_are_identical_at_1_and_4_workers() {
    let mut dirs = vec![fixture()];
    if real().join("index.bin").exists() {
        dirs.push(real());
    } else {
        eprintln!("SKIP real pack: {} not available", real().display());
    }
    let cube = || CubeSphere::new(8);
    let hex = || HexSphere::new(8).expect("hex");
    for dir in dirs {
        let name = dir.display();
        assert_eq!(
            payloads(cube(), &dir, 1),
            payloads(cube(), &dir, 4),
            "{name} cube"
        );
        assert_eq!(
            payloads(hex(), &dir, 1),
            payloads(hex(), &dir, 4),
            "{name} hex"
        );
    }
}

fn run_descent(kind: TopologyKind, dir: &Path, workers: usize, frames: usize) -> Vec<(usize, u32)> {
    let mut app = PlanetaryApp::new(dataset_settings(kind, dir, workers)).expect("app");
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    rt.setup(&mut app).expect("setup");
    let mut trace = Vec::new();
    for _ in 0..frames {
        rt.frame(&mut app, DT).expect("frame");
        let draws = rt
            .backend()
            .last_frame()
            .map_or(0, |f| f.passes.iter().map(|p| p.draws.len()).sum());
        trace.push((draws, app.report().drawn_leaves as u32));
    }
    assert!(trace.iter().any(|t| t.0 > 0), "nothing was drawn");
    app.shutdown();
    trace
}

#[test]
fn fixture_descent_runs_on_both_topologies_and_is_worker_independent() {
    for kind in [TopologyKind::Hex, TopologyKind::Cube] {
        let a = run_descent(kind, &fixture(), 1, 90);
        let b = run_descent(kind, &fixture(), 4, 90);
        assert_eq!(a, b, "{kind:?}: the drawn cut depends on the worker count");
    }
}

#[test]
fn missing_pack_is_a_clean_error() {
    let mut s = AppSettings::default();
    let before = s.clone();
    let err = s.set_dataset(Path::new("no/such/pack"), DetailConfig::default());
    assert!(err.is_err());
    assert_eq!(s, before, "a failed load must leave the settings unchanged");
}

#[test]
fn real_pack_descent_draws_land() {
    let dir = real();
    if !dir.join("index.bin").exists() {
        eprintln!("SKIP: {} not available", dir.display());
        return;
    }
    // Himalaya end point: 28 N, 87 E.
    let (la, lo) = (28.0f64.to_radians(), 87.0f64.to_radians());
    let end = DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin());
    for kind in [TopologyKind::Hex, TopologyKind::Cube] {
        let mut s = dataset_settings(kind, &dir, 2);
        let r = s.terrain.terrain.radius;
        s.script = Some(DescentScript::orbit_to_surface(r).retarget(end));
        let mut app = PlanetaryApp::new(s).expect("app");
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new())
            .expect("runtime");
        rt.setup(&mut app).expect("setup");
        for _ in 0..120 {
            rt.frame(&mut app, DT).expect("frame");
        }
        assert!(app.report().drawn_leaves > 0, "{kind:?}");
        app.shutdown();
    }
}
