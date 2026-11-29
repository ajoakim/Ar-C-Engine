//! Per-tile stage costs of one hex cell build, for the GPU offload profile (plan 16-01).
//!
//! Plain `harness = false` timer (not criterion, so the `mesh_build` group that the mesh-ratio
//! gate reads is untouched). Stages (all single-threaded, one cell, median of `RUNS`):
//! `sample` heights of the lattice directions, `colour` per-vertex colour of the lattice (dataset), `build_nomorph` the mesh
//! without geomorph targets (pos + normals + uv + colours), `build` the full mesh with morph,
//! `encode` the payload encoding. The dataset arm reports the first (cold) build too: it includes
//! the tile reads and decodes the warm runs find cached.
//!
//! Run: `cargo bench -p planetary-dataset --bench tile_stages` (needs `target/earth/gebco-l6s`
//! for the dataset rows; skipped with a message when absent).

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use engine_sdk::DVec3;
use planetary_core::hex::mapping::{cell_sample_point, sample_dir};
use planetary_core::hex::mesh::{build_hex_cell, build_hex_cell_identity_morph};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    DatasetHeights, DatasetSource, DetailConfig, HexSphere, PlanetTerrain, TerrainParams, Topology,
    encode_cell_payload,
};
use planetary_dataset::Dataset;

const SEED: u64 = 0x0007_5EED_2026_0001;
const N: u32 = 16;
const RUNS: usize = 15;

fn dir_of_lat_lon(lat_deg: f64, lon_deg: f64) -> DVec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin())
}

fn median_ms(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn time_ms<R>(mut f: impl FnMut() -> R) -> f64 {
    median_ms(
        (0..RUNS)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(f());
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect(),
    )
}

fn run_case(label: &str, terrain: &PlanetTerrain, levels: &[u8]) {
    let hex = HexSphere::new(N).expect("hex");
    let model = LodModel::for_topology(terrain, DEFAULT_KAPPA, hex.sample_angle0());
    let target = dir_of_lat_lon(28.0, 87.0);
    println!("{label}");
    println!(
        "level | verts | cold ms | sample ms | colour ms | build_nomorph ms | build ms | morph ms | normals+uv+misc ms | encode ms | payload KB"
    );
    for &level in levels {
        let c = hex.locate(target, level);
        let cold = {
            let t = Instant::now();
            let m = build_hex_cell(c, terrain, &model, false, &|| false).expect("cell");
            std::hint::black_box(&m);
            t.elapsed().as_secs_f64() * 1e3
        };
        let dirs: Vec<DVec3> = (0..6u8)
            .flat_map(|k| (0..=N).flat_map(move |s| (0..=(N - s)).map(move |t| (k, s, t))))
            .map(|(k, s, t)| sample_dir(cell_sample_point(c, N, k, s, t)))
            .collect();
        let a0 = hex.sample_angle0();
        let pos = time_ms(|| {
            dirs.iter()
                .map(|d| terrain.sample_lv(*d, level, a0).height)
                .sum::<f64>()
        });
        let colour = if terrain.has_colour() {
            time_ms(|| {
                dirs.iter()
                    .filter_map(|d| terrain.vertex_colour_lv(*d, level, a0))
                    .count()
            })
        } else {
            0.0
        };
        let nomorph =
            time_ms(|| build_hex_cell_identity_morph(c, terrain, &model, false, &|| false));
        let full = time_ms(|| build_hex_cell(c, terrain, &model, false, &|| false));
        let mesh = build_hex_cell(c, terrain, &model, false, &|| false).expect("cell");
        let enc = time_ms(|| encode_cell_payload(&mesh));
        let bytes = encode_cell_payload(&mesh).len();
        println!(
            "{level} | {} | {cold:.3} | {pos:.3} | {colour:.3} | {nomorph:.3} | {full:.3} | {:.3} | {:.3} | {enc:.3} | {:.1}",
            mesh.vertices.len(),
            full - nomorph,
            nomorph - pos - colour,
            bytes as f64 / 1024.0
        );
    }
}

fn main() {
    let levels = [3u8, 6, 9, 12, 14];
    let t = PlanetTerrain::new(SEED, TerrainParams::demo_v3(), N).expect("terrain");
    run_case("procedural generator 3 (relief 1)", &t, &levels);
    let mut p = TerrainParams::demo_v3();
    p.relief_scale = 2.0;
    let t = PlanetTerrain::new(SEED, p, N).expect("terrain");
    run_case(
        "procedural generator 3 (relief 2, as flight.path)",
        &t,
        &levels,
    );

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s");
    match Dataset::open(&dir) {
        Ok(ds) => {
            let source = DatasetSource {
                heights: DatasetHeights::new(Arc::new(ds)),
                detail: DetailConfig::recommended(),
            };
            let mut p = TerrainParams::demo_v3();
            p.radius = source.heights.0.radius_m();
            let t = PlanetTerrain::with_dataset(SEED, p, N, &source).expect("dataset terrain");
            run_case(
                "dataset gebco-l6s (detail on, relief 1, Himalaya)",
                &t,
                &levels,
            );
        }
        Err(e) => println!("SKIP dataset rows: {} not available ({e})", dir.display()),
    }
}
