//! Phase 31 (COL-01, COL-02): the colour kernel fed by the ADR-0021 colour sidecar (land colour,
//! water colour, shoreline field, relief character of `VertexColour`) against its CPU twin, on
//! the committed height fixture with a synthetic colour layer attached in memory. The sidecar
//! read is the CPU call the dataset mesh builder makes; nothing here edits it. GPU tests skip on a
//! missing adapter and on paravirtual ones.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_render::{RenderBackend, compare_field};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::DVec3;
use planetary_core::gpu_colour::{
    ColourBatch, ColourTile, GPU_COLOUR_PARITY, RULE_VALUES, TILE_SIZE, synth_tile,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CubeSphere, DatasetHeights, DatasetSource, DetailConfig, PatchId, PlanetTerrain, TerrainParams,
    Topology, build_patch, locate,
};
use planetary_dataset::colour::{
    ColourBuildConfig, ColourLayer, build_colour_pyramid, colour_tile_from_fn,
};
use planetary_dataset::{Dataset, HeightProvider};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Smooth colour field with land-like and water-like regions (bytes).
fn field(d: DVec3) -> [f64; 3] {
    if d.y > 0.2 {
        [40.0, 90.0 + 30.0 * d.x, 170.0 + 40.0 * d.z]
    } else {
        [110.0 + 90.0 * d.x, 120.0 + 60.0 * d.y, 60.0 + 50.0 * d.z]
    }
}

fn coloured() -> Arc<Dataset> {
    let mut ds = Dataset::open(&fixture_dir()).expect("fixture");
    let t = ds.index().header().tile_intervals;
    let src = move |id: PatchId| colour_tile_from_fn(id, t, field);
    let mut pack = Vec::new();
    let idx = build_colour_pyramid(
        &ColourBuildConfig {
            tile_intervals: t,
            finest_level: 2,
            workers: 1,
            height_manifest_hash: [0; 32],
        },
        &src,
        &mut pack,
    )
    .expect("colour build");
    ds.set_colour(ColourLayer::from_memory(&idx.to_bytes(), pack).expect("layer"))
        .expect("attach");
    Arc::new(ds)
}

#[test]
fn dataset_colour_tiles_match_the_cpu_twin_and_use_the_sidecar() {
    let ds = coloured();
    assert!(ds.colour_levels().is_some());
    let source = DatasetSource {
        heights: DatasetHeights::new(ds),
        detail: DetailConfig::default(),
    };
    let n = 8;
    let t = PlanetTerrain::with_dataset(7, TerrainParams::demo_v3(), n, &source).expect("terrain");
    assert!(t.has_colour());
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, CubeSphere::new(n).sample_angle0());
    let dirs = [
        DVec3::new(0.3, 0.9, 0.3),
        DVec3::new(0.9, -0.2, 0.3),
        DVec3::new(-0.5, 0.2, 0.8),
    ];
    let mut tiles: Vec<ColourTile> = Vec::new();
    for d in dirs {
        for level in [3u8, 6] {
            let id = locate(d.normalize(), level);
            let mesh = build_patch(&t, &model, id);
            tiles.push(ColourTile::dataset(&t, id, &mesh).expect("colour tile"));
        }
    }
    // the sidecar colours reach the inputs: land and water colours differ between tiles
    assert!(tiles[0].verts[0][..3] != tiles[2].verts[0][..3] && !tiles.is_empty());
    assert!(
        tiles
            .iter()
            .all(|x| x.verts[1][3] >= 0.0 && x.verts[1][3] <= 1.0)
    );
    let cpu: Vec<Vec<u8>> = tiles
        .iter()
        .map(|x| synth_tile(RULE_VALUES, x, TILE_SIZE))
        .collect();
    let Ok(mut b) = WgpuBackend::new_offscreen(64, 64) else {
        println!("SKIP dataset gpu_colour_parity: no adapter");
        return;
    };
    if b.adapter_summary().to_lowercase().contains("paravirtual") || !b.capabilities().compute {
        println!("SKIP dataset gpu_colour_parity: adapter not usable");
        return;
    }
    let batch = ColourBatch::new(&tiles, RULE_VALUES).expect("batch");
    let (gpu, _) = batch
        .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
        .expect("kernel");
    for (c, tol) in GPU_COLOUR_PARITY.iter().enumerate() {
        let ch = |v: &[Vec<u8>]| -> Vec<f64> {
            v.iter()
                .flat_map(|t| t.chunks(4).map(move |p| f64::from(p[c])))
                .collect()
        };
        let r = compare_field(tol, &ch(&cpu), &ch(&gpu));
        println!("dataset {}: max {} bad {}", r.field, r.max_abs_diff, r.bad);
        assert!(r.passed, "{r:?}");
    }
}
