//! Phase 34 (CELL-01, CELL-02): the cell kernel (surface attribute and geomorph target) against the
//! CPU on procedural generator-v3 cells, and the f64 twin `morph_from_lattice` against the CPU
//! `cube_morph_targets`. The twin test needs no adapter; the kernel tests run on the software and
//! the hardware adapter and skip on a missing or paravirtual one.

use engine_render_wgpu::WgpuBackend;
use engine_sdk::DVec3;
use planetary_core::gpu_cell::{
    CellBatch, CellInputs, compare_with_cpu, morph_from_lattice, unsupported_reason,
};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::topology::cube::cube_morph_targets_f64;
use planetary_core::{CubeSphere, Face, PatchId, PlanetTerrain, TerrainParams, Topology};

const SEED: u64 = 0x0034_0001_CE11;
const N: u32 = 16;

fn terrain() -> (PlanetTerrain, LodModel) {
    let t = PlanetTerrain::new(SEED, TerrainParams::demo_v3(), N).expect("terrain");
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, CubeSphere::new(N).sample_angle0());
    (t, model)
}

/// Cells of both parities on several faces and from level 0 to a deep level.
fn ids() -> Vec<PatchId> {
    let mut v = vec![PatchId::root(Face::PosY)];
    for (f, l, x, y) in [
        (Face::PosY, 1u8, 0u32, 1u32),
        (Face::PosY, 1, 1, 0),
        (Face::PosX, 2, 3, 2),
        (Face::NegZ, 3, 4, 5),
        (Face::PosY, 6, 20, 33),
        (Face::NegY, 8, 101, 87),
        (Face::PosZ, 12, 1500, 901),
        (Face::PosY, 16, 40_001, 12_345),
        (Face::NegX, 20, 700_001, 33),
    ] {
        v.push(PatchId::new(f, l, x, y).expect("id"));
    }
    v
}

#[test]
fn the_lattice_twin_equals_the_cpu_morph_targets() {
    let (t, model) = terrain();
    assert!(unsupported_reason(&t).is_none());
    let n = N as usize;
    let mut worst = 0f64;
    for id in ids() {
        let cpu = cube_morph_targets_f64(&t, &model, id).expect("targets");
        let inp = CellInputs::new(&t, &model, id).expect("inputs");
        let (twin, stats) = morph_from_lattice(&inp);
        assert_eq!(stats.identity, 0, "{id:?}: identity vertices");
        assert_eq!(stats.extrapolated, 0, "{id:?}: extrapolated vertices");
        for k in 0..(n + 1) * (n + 1) {
            let d = |a: DVec3, b: DVec3| {
                (a.x - b.x)
                    .abs()
                    .max((a.y - b.y).abs())
                    .max((a.z - b.z).abs())
            };
            worst = worst.max(d(twin[k].pos, cpu.position[k]));
            assert_eq!(twin[k].uv, cpu.uv[k], "{id:?} vertex {k} uv");
            assert!(
                d(twin[k].normal, cpu.normal[k]) < 1e-12,
                "{id:?} vertex {k} normal"
            );
        }
    }
    println!("twin against cube_morph_targets: worst position difference {worst:e} m");
    assert!(worst == 0.0, "the twin must equal the CPU morph exactly");
}

fn adapter() -> Option<WgpuBackend> {
    let b = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(64, 64).ok()?
    } else {
        WgpuBackend::new_offscreen(64, 64).ok()?
    };
    if b.adapter_summary().to_lowercase().contains("paravirtual")
        || !b.program_supported(planetary_core::gpu_cell::STORAGE_BUFFERS)
    {
        return None;
    }
    Some(b)
}

fn run_and_compare(b: &mut WgpuBackend, label: &str) {
    let (t, model) = terrain();
    let ids = ids();
    let batch = CellBatch::new(&t, &model, &ids).expect("batch");
    let gpu = batch
        .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
        .expect("kernel");
    if std::env::var("CELL_DEBUG").is_ok() {
        for t in 0..2 {
            for k in [0usize, 1, 17, 18, 40] {
                println!("tile {t} v{k}: {:?}", gpu[t][k]);
            }
        }
    }
    // Per-cell worst morph position difference (the f32 error grows with the cell extent).
    for (id, g) in ids.iter().zip(&gpu) {
        let r = compare_with_cpu(&t, &model, &[*id], std::slice::from_ref(g));
        println!(
            "{label} L{} uv {:.2e} mpos {:.2e} muv {:.2e} mn {:.2e}",
            id.level(),
            r[0].max_abs_diff,
            r[1].max_abs_diff,
            r[2].max_abs_diff,
            r[3].max_abs_diff
        );
    }
    for r in compare_with_cpu(&t, &model, &ids, &gpu) {
        println!(
            "{label} {}: max {:.3e} bad {}/{}",
            r.field, r.max_abs_diff, r.bad, r.total
        );
        assert!(r.passed, "{label}: {r:?}");
    }
}

#[test]
fn the_kernel_matches_the_cpu_cells() {
    let Some(mut b) = adapter() else {
        println!("SKIP gpu_cell_parity: no adapter");
        return;
    };
    println!("adapter: {}", b.adapter_summary());
    run_and_compare(&mut b, "procedural");
}
