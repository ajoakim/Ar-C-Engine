//! Phase 30 (TER-01, TER-03): the dataset arm of the terrain detail kernel (invented detail noise
//! over the CPU gate, positions, normals) against the f64 mesh builder, on the committed fixture
//! and on the real baked pack `target/earth/gebco-l6s` when present, on the software and the
//! hardware adapter. GPU tests skip on a missing adapter; hardware tests also skip on software
//! and paravirtual adapters.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_render::{RenderBackend, compare_field};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::DVec3;
use planetary_core::gpu_detail::{PatchBatch, cpu_grid, grid_spacing_m, parity_table};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CubeSphere, DatasetHeights, DatasetSource, DetailConfig, PatchId, PlanetTerrain, TerrainParams,
    Topology, level_offset, locate,
};
use planetary_dataset::{Dataset, HeightProvider};

const SEED: u64 = 0x0030_0002_EA27;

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
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn dir(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
            );
            let l = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
            if (0.1..=1.0).contains(&l) {
                return DVec3::new(v.x / l, v.y / l, v.z / l);
            }
        }
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn cases() -> Vec<(&'static str, Arc<Dataset>, u32)> {
    let mut v = vec![(
        "fixture",
        Arc::new(Dataset::open(&fixture_dir()).expect("fixture")),
        8,
    )];
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s");
    if let Ok(ds) = Dataset::open(&real) {
        v.push(("gebco-l6s", Arc::new(ds), 16));
    }
    v
}

fn run_all(label: &str, b: &mut WgpuBackend) {
    for (name, ds, n) in cases() {
        let source = DatasetSource {
            heights: DatasetHeights::new(ds.clone()),
            detail: DetailConfig::recommended(),
        };
        let t = PlanetTerrain::with_dataset(SEED, TerrainParams::demo_v3(), n, &source)
            .expect("dataset terrain");
        let cube = CubeSphere::new(n);
        let a0 = cube.sample_angle0();
        let model = LodModel::for_topology(&t, DEFAULT_KAPPA, a0);
        let kmax = ds.max_sample_level();
        let (e, _) = level_offset(a0);
        let mut rng = Rng(77);
        let mut ids: Vec<PatchId> = Vec::new();
        for extra in [0u8, 1, 3, 5, 8] {
            for _ in 0..4 {
                let mut d = rng.dir();
                for _ in 0..200 {
                    if t.height_at_dir(d) > 5.0 {
                        break;
                    }
                    d = rng.dir();
                }
                ids.push(locate(d, (kmax - e) + extra));
            }
        }
        // Guard: the detail is really on in this batch (the kernel is not only copying heights).
        let plain = PlanetTerrain::with_dataset(
            SEED,
            TerrainParams::demo_v3(),
            n,
            &DatasetSource {
                heights: DatasetHeights::new(ds.clone()),
                detail: DetailConfig::default(),
            },
        )
        .expect("plain terrain");
        let mut detail_m = 0f64;
        for id in &ids {
            let (a, b) = (cpu_grid(&t, &model, *id), cpu_grid(&plain, &model, *id));
            for (x, y) in a.heights.iter().zip(&b.heights) {
                detail_m = detail_m.max(f64::from((x - y).abs()));
            }
        }
        println!("{label}/{name}: largest invented detail in the batch {detail_m:.2} m");
        assert!(detail_m > 0.5, "{name}: detail is not active in this batch");
        let batch = PatchBatch::new(&t, &ids).expect("batch");
        let (gpu, run) = batch
            .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
            .expect("gpu run");
        println!(
            "{label}/{name}: {} patches {:?} wall {:.1} ms",
            ids.len(),
            run.timing,
            run.wall_ms
        );
        let (mut wh, mut wp, mut wn) = (0f64, 0f64, 0f64);
        for (id, g) in ids.iter().zip(&gpu) {
            let c = cpu_grid(&t, &model, *id);
            let tol = parity_table(grid_spacing_m(&t, id.level()));
            let flat = |v: &[[f32; 3]]| -> Vec<f64> {
                v.iter().flatten().map(|x| f64::from(*x)).collect()
            };
            let hv = |v: &[f32]| -> Vec<f64> { v.iter().map(|x| f64::from(*x)).collect() };
            let rh = compare_field(&tol[0], &hv(&c.heights), &hv(&g.heights));
            let rp = compare_field(&tol[1], &flat(&c.positions), &flat(&g.positions));
            let rn = compare_field(&tol[2], &flat(&c.normals), &flat(&g.normals));
            wh = wh.max(rh.max_abs_diff);
            wp = wp.max(rp.max_abs_diff);
            wn = wn.max(rn.max_abs_diff);
            println!(
                "{label}/{name} L{} h={:.5} p={:.5} n={:.2e}",
                id.level(),
                rh.max_abs_diff,
                rp.max_abs_diff,
                rn.max_abs_diff
            );
            assert!(rh.passed, "{name} {id:?} height {} of {}", rh.bad, rh.total);
            assert!(
                rp.passed,
                "{name} {id:?} position {} of {}",
                rp.bad, rp.total
            );
            assert!(rn.passed, "{name} {id:?} normal {} of {}", rn.bad, rn.total);
        }
        println!("{label}/{name} worst: height {wh:.5} m position {wp:.5} m normal {wn:.3e}");
    }
}

#[test]
fn dataset_kernel_matches_the_cpu_builder_on_the_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(32, 32) else {
        println!("SKIP gpu_detail_parity: no software adapter");
        return;
    };
    if !b.program_supported(planetary_core::gpu_detail::STORAGE_BUFFERS) {
        println!("SKIP gpu_detail_parity: software adapter cannot run the kernel");
        return;
    }
    run_all("software", &mut b);
}

#[test]
fn dataset_kernel_matches_the_cpu_builder_on_hardware() {
    let Ok(mut b) = WgpuBackend::new_offscreen(32, 32) else {
        println!("SKIP gpu_detail_parity: no hardware adapter");
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP gpu_detail_parity: software or paravirtual adapter");
        return;
    }
    if !b.program_supported(planetary_core::gpu_detail::STORAGE_BUFFERS) {
        println!("SKIP gpu_detail_parity: adapter cannot run the kernel");
        return;
    }
    run_all("hardware", &mut b);
}
