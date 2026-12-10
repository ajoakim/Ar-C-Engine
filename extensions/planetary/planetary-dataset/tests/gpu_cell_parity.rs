//! Phase 34 (CELL-01, CELL-02): the cell kernel on dataset cells (the dataset surface rule: water
//! tint rows, climate column, parent lattice sampled at the parent level) against the CPU
//! `CellMesh`, and the f64 twin against `cube_morph_targets`, on the committed fixture. GPU tests
//! skip on a missing or paravirtual adapter; the software adapter runs them.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_render_wgpu::WgpuBackend;
use engine_sdk::DVec3;
use planetary_core::gpu_cell::{
    CellBatch, CellInputs, STORAGE_BUFFERS, compare_with_cpu, morph_from_lattice,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::topology::cube::cube_morph_targets_f64;
use planetary_core::{
    CubeSphere, DatasetHeights, DatasetSource, DetailConfig, PatchId, PlanetTerrain, TerrainParams,
    Topology, level_offset, locate,
};
use planetary_dataset::{Dataset, HeightProvider};

const SEED: u64 = 0x0034_0002_CE11;
const N: u32 = 8;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn world() -> (PlanetTerrain, LodModel, Vec<PatchId>) {
    let ds = Arc::new(Dataset::open(&fixture_dir()).expect("fixture"));
    let source = DatasetSource {
        heights: DatasetHeights::new(ds.clone()),
        detail: DetailConfig::default(),
    };
    let t =
        PlanetTerrain::with_dataset(SEED, TerrainParams::demo_v3(), N, &source).expect("terrain");
    let a0 = CubeSphere::new(N).sample_angle0();
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, a0);
    let (e, _) = level_offset(a0);
    let kmax = ds.max_sample_level();
    // Directions on a golden-angle spiral, so land, coast and ocean cells all occur.
    let mut ids = Vec::new();
    for extra in [0u8, 1, 3, 6] {
        for s in 0..8 {
            let y = 1.0 - (f64::from(s) + 0.5) / 4.0;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let a = f64::from(s) * 2.399_963_229_728_653 + f64::from(extra);
            let d = DVec3::new(r * a.cos(), y, r * a.sin());
            ids.push(locate(d, (kmax - e) + extra));
        }
    }
    (t, model, ids)
}

#[test]
fn the_lattice_twin_equals_the_cpu_morph_targets_on_dataset_cells() {
    let (t, model, ids) = world();
    let w = (N + 1) as usize;
    for id in ids {
        let cpu = cube_morph_targets_f64(&t, &model, id).expect("targets");
        let inp = CellInputs::new(&t, &model, id).expect("inputs");
        let (twin, stats) = morph_from_lattice(&inp);
        assert_eq!(stats.identity, 0, "{id:?}");
        for (k, tw) in twin.iter().enumerate().take(w * w) {
            assert_eq!(tw.pos, cpu.position[k], "{id:?} vertex {k}");
            assert_eq!(tw.uv, cpu.uv[k], "{id:?} vertex {k} uv");
        }
    }
}

#[test]
fn the_kernel_matches_the_cpu_dataset_cells() {
    let b = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(64, 64)
    } else {
        WgpuBackend::new_offscreen(64, 64)
    };
    let Ok(mut b) = b else {
        println!("SKIP gpu_cell_parity: no adapter");
        return;
    };
    if b.adapter_summary().to_lowercase().contains("paravirtual")
        || !b.program_supported(STORAGE_BUFFERS)
    {
        println!("SKIP gpu_cell_parity: adapter cannot run the kernel");
        return;
    }
    println!("adapter: {}", b.adapter_summary());
    let (t, model, ids) = world();
    let batch = CellBatch::new(&t, &model, &ids).expect("batch");
    let gpu = batch
        .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
        .expect("kernel");
    for r in compare_with_cpu(&t, &model, &ids, &gpu) {
        println!(
            "dataset {}: max {:.3e} bad {}/{}",
            r.field, r.max_abs_diff, r.bad, r.total
        );
        assert!(r.passed, "{r:?}");
    }
}
