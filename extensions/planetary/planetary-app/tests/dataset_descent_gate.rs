//! Dataset descent gate (plan 14-10, DATA-05): the scripted descent over a dataset-backed planet on
//! both topologies. Fixture cases always run; the real-pack case skips with a message when
//! `target/earth/gebco-l6s` is absent. Wall-clock p95 per band stays in
//! `planetary_flight --bench-descent` (a test cannot hold a timing budget on shared CI).

use std::path::{Path, PathBuf};
use std::time::Instant;

use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::DetailConfig;

const DT: f64 = 1.0 / 60.0;
/// A frame this slow is a stall (the 14-05 descent benchmark records "no stalls over 100 ms").
const STALL_MS: f64 = 100.0;
const FRAMES: usize = 90;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../planetary-dataset/tests/fixtures")
}

fn real() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s")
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

struct Run {
    /// (draw items, drawn leaves) per frame.
    trace: Vec<(usize, u32)>,
    worst_frame_ms: f64,
    max_pending: usize,
    hit_rate: f64,
    missing_lookups: u64,
}

fn run_descent(kind: TopologyKind, dir: &Path, workers: usize, frames: usize) -> Run {
    let mut app = PlanetaryApp::new(dataset_settings(kind, dir, workers)).expect("app");
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    rt.setup(&mut app).expect("setup");
    let mut run = Run {
        trace: Vec::new(),
        worst_frame_ms: 0.0,
        max_pending: 0,
        hit_rate: 0.0,
        missing_lookups: 0,
    };
    for _ in 0..frames {
        let t = Instant::now();
        rt.frame(&mut app, DT).expect("frame");
        run.worst_frame_ms = run.worst_frame_ms.max(t.elapsed().as_secs_f64() * 1e3);
        let draws = rt
            .backend()
            .last_frame()
            .map_or(0, |f| f.passes.iter().map(|p| p.draws.len()).sum());
        let r = app.report();
        run.trace.push((draws, r.drawn_leaves as u32));
        run.max_pending = run.max_pending.max(r.pending_requests);
    }
    let d = app.telemetry().last().expect("telemetry").dataset;
    let hits = d.height_hits + d.colour_hits + d.water_hits;
    let all = hits + d.height_misses + d.colour_misses + d.water_misses;
    run.hit_rate = if all == 0 { 1.0 } else { hits as f64 / all as f64 };
    run.missing_lookups = d.missing_lookups;
    app.shutdown();
    run
}

#[test]
fn fixture_descent_is_stall_free_and_worker_independent() {
    for kind in [TopologyKind::Hex, TopologyKind::Cube] {
        let a = run_descent(kind, &fixture(), 1, FRAMES);
        let b = run_descent(kind, &fixture(), 4, FRAMES);
        eprintln!(
            "{kind:?}: worst frame {:.1}/{:.1} ms, hit rate {:.3}/{:.3}, max pending {}/{}",
            a.worst_frame_ms, b.worst_frame_ms, a.hit_rate, b.hit_rate, a.max_pending, b.max_pending
        );
        assert!(a.trace.iter().any(|t| t.0 > 0), "{kind:?}: nothing drawn");
        assert_eq!(
            a.trace, b.trace,
            "{kind:?}: the drawn cut depends on the worker count"
        );
        for r in [&a, &b] {
            assert!(
                r.worst_frame_ms < STALL_MS,
                "{kind:?}: stall of {:.1} ms",
                r.worst_frame_ms
            );
            assert!(
                r.hit_rate > 0.5,
                "{kind:?}: cache hit rate {:.3} over the descent",
                r.hit_rate
            );
        }
    }
}

#[test]
fn real_pack_descent_is_structurally_sound() {
    let dir = real();
    if !dir.join("index.bin").exists() {
        eprintln!("SKIP: {} not available", dir.display());
        return;
    }
    for kind in [TopologyKind::Hex, TopologyKind::Cube] {
        let r = run_descent(kind, &dir, 2, FRAMES);
        eprintln!(
            "{kind:?} real: worst frame {:.1} ms, max pending {}, hit rate {:.3}, missing {}",
            r.worst_frame_ms, r.max_pending, r.hit_rate, r.missing_lookups
        );
        // Settled after the first frames: something is always drawn.
        assert!(
            r.trace.iter().skip(5).all(|t| t.1 > 0),
            "{kind:?}: no drawn leaves in a settled frame"
        );
        assert!(r.max_pending < 20_000, "{kind:?}: pending {}", r.max_pending);
        assert_eq!(r.missing_lookups, 0, "{kind:?}: missing lookups");
    }
}
