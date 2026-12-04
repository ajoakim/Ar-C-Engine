//! Streaming and missing-tile behaviour of a dataset planet through the app (plan 14-06,
//! ADR-0021 item 9): the cache counters reach the telemetry, the drawn cut does not depend on the
//! cache budget, and a pack with tiles removed still renders, counts the lookups and never errors.
//!
//! Uses the committed synthetic fixture (copied to a temp dir and edited there); the real pack
//! `target/earth/gebco-l6s` adds a descent when present (skipped with a message otherwise).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_sdk::streaming::StreamSource;
use engine_sdk::{CancelToken, DVec3, Engine, EngineConfig, NullBackend, Runtime};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::lod::LodModel;
use planetary_core::{
    CubeSphere, DatasetHeights, DatasetSource, DatasetStats, DetailConfig, Face, PatchId,
    PlanetTerrain, TerrainParams, Topology,
};
use planetary_dataset::{Dataset, Index};
use planetary_terrain::{CellKey, CellSource};

const DT: f64 = 1.0 / 60.0;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../planetary-dataset/tests/fixtures")
}

fn real() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s")
}

/// Copy of the fixture in a fresh temp dir whose index keeps only the entries `keep` accepts. The
/// pack file is copied untouched (its length still matches the index header).
fn holey_copy(tag: &str, keep: impl Fn(PatchId) -> bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("arc_dataset_streaming_{tag}"));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::copy(fixture().join("tiles.pack"), dir.join("tiles.pack")).expect("pack");
    let index = Index::from_bytes(&std::fs::read(fixture().join("index.bin")).expect("index"))
        .expect("parse");
    let kept = index
        .entries()
        .iter()
        .copied()
        .filter(|e| keep(PatchId::from_raw(e.raw).expect("id")))
        .collect();
    let holey = Index::new(index.header().clone(), kept).expect("holey index");
    std::fs::write(dir.join("index.bin"), holey.to_bytes()).expect("write");
    dir
}

/// Dataset settings like `AppSettings::set_dataset`, with the height cache set to `cache_bytes`.
fn settings(kind: TopologyKind, dir: &Path, cache_bytes: usize) -> AppSettings {
    let mut s = AppSettings {
        topology: kind,
        ..AppSettings::default()
    };
    s.terrain.cells_per_edge = 8;
    s.terrain.lod.max_level = 10;
    s.terrain.settle_each_frame = true;
    s.terrain.workers = 1;
    let mut ds = Dataset::open(dir).expect("dataset");
    ds.set_cache_bytes(cache_bytes);
    let source = DatasetSource {
        heights: DatasetHeights::new(Arc::new(ds)),
        detail: DetailConfig::default(),
    };
    let mut p = TerrainParams::demo_v3();
    p.radius = source.heights.0.radius_m();
    s.terrain.terrain = p;
    s.terrain.dataset = Some(source);
    s.script = Some(DescentScript::orbit_to_surface(s.terrain.terrain.radius));
    s
}

/// Runs the scripted descent; returns the drawn cut per frame and the last telemetry stats.
fn descend(kind: TopologyKind, dir: &Path, cache_bytes: usize) -> (Vec<usize>, DatasetStats) {
    let mut app = PlanetaryApp::new(settings(kind, dir, cache_bytes)).expect("app");
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    rt.setup(&mut app).expect("setup");
    let mut cut = Vec::new();
    for _ in 0..90 {
        rt.frame(&mut app, DT)
            .expect("frame must never fail on a damaged pack");
        cut.push(app.report().drawn_leaves);
    }
    assert!(cut.iter().any(|&n| n > 0), "nothing was drawn");
    let stats = app.telemetry().last().expect("sample").dataset;
    app.shutdown();
    (cut, stats)
}

#[test]
fn tiny_cache_misses_more_but_draws_the_same_cut() {
    for kind in [TopologyKind::Hex, TopologyKind::Cube] {
        let (big_cut, big) = descend(kind, &fixture(), 256 << 20);
        let (small_cut, small) = descend(kind, &fixture(), 1);
        assert_eq!(
            big_cut, small_cut,
            "{kind:?}: the cut depends on the cache size"
        );
        assert!(
            big.height_hits + big.height_misses > 0,
            "{kind:?}: no height reads"
        );
        assert!(
            small.height_misses > big.height_misses,
            "{kind:?}: {small:?} vs {big:?}"
        );
        assert!(big.resident_bytes > 0, "{kind:?}: nothing resident");
        assert_eq!(big.missing_lookups, 0);
    }
}

#[test]
fn one_missing_finest_tile_is_served_by_its_parent() {
    // Level 1 is the finest tile level of the fixture; drop one tile of the face the descent
    // starts over. The parent covers it, so no lookup is lost.
    let victim = PatchId::level_iter(1)
        .find(|p| p.face() == Face::PosX)
        .expect("tile");
    let dir = holey_copy("one", |p| p != victim);
    for kind in [TopologyKind::Hex, TopologyKind::Cube] {
        let (cut, stats) = descend(kind, &dir, 256 << 20);
        let (intact, _) = descend(kind, &fixture(), 256 << 20);
        assert_eq!(
            stats.missing_lookups, 0,
            "{kind:?}: the parent level serves it"
        );
        assert_eq!(cut.len(), intact.len());
    }
    // Cells on the other faces produce the same payload bytes as on the intact pack.
    let dirs = [
        DVec3::new(-1.0, 0.1, 0.1),
        DVec3::new(0.1, 1.0, -0.1),
        DVec3::new(0.0, -1.0, 0.2),
        DVec3::new(0.1, 0.0, 1.0),
        DVec3::new(-0.1, 0.1, -1.0),
    ];
    assert_eq!(payloads(&fixture(), &dirs), payloads(&dir, &dirs));
}

#[test]
fn a_missing_face_is_counted_and_never_an_error() {
    // No payload comparison here: removing a whole face also changes index-wide values (the
    // height extent), which legitimately shifts a few vertices of cells on other faces.
    let dir = holey_copy("face", |p| p.face() != Face::PosX);
    for kind in [TopologyKind::Hex, TopologyKind::Cube] {
        // The descent starts over +X: every height lookup there finds no tile at any level.
        let (_, stats) = descend(kind, &dir, 256 << 20);
        assert!(stats.missing_lookups > 0, "{kind:?}: {stats:?}");
    }
}

fn payloads(dir: &Path, dirs: &[DVec3]) -> Vec<Vec<u8>> {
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
    let topo = Arc::new(CubeSphere::new(n));
    let model = LodModel::for_topology(&terrain, s.terrain.kappa, topo.sample_angle0());
    let vc = topo
        .index_variants()
        .iter()
        .flat_map(|v| v.indices.iter().copied())
        .max()
        .expect("indices")
        + 1;
    let src = CellSource::new(topo.clone(), terrain, model, false, vc);
    dirs.iter()
        .map(|d| {
            let l = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
            let cell = topo.locate(DVec3::new(d.x / l, d.y / l, d.z / l), 3);
            let key = CellKey::new(&topo, 1, cell).expect("key");
            src.produce(&key, &CancelToken::new()).expect("payload")
        })
        .collect()
}

#[test]
fn real_pack_descent_reports_cache_activity() {
    let dir = real();
    if !dir.join("index.bin").exists() {
        eprintln!("SKIP: {} not available", dir.display());
        return;
    }
    let (cut, stats) = descend(TopologyKind::Cube, &dir, 256 << 20);
    assert!(cut.iter().any(|&n| n > 0));
    assert!(stats.height_hits + stats.height_misses > 0, "{stats:?}");
    assert_eq!(stats.missing_lookups, 0);
}
