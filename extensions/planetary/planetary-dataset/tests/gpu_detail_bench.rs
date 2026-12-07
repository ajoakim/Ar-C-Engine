//! Phase 30 (TER-05): per-tile cost of the CPU mesh builder against the GPU detail path for the
//! dataset arm (invented detail over the CPU gate), on the real pack `target/earth/gebco-l6s`
//! when present, else the fixture. Same accounting as the procedural benchmark in
//! `planetary-core/tests/gpu_detail_bench.rs`; `ARC_GPU_TERRAIN_BENCH=1` runs the full table.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use engine_render::RenderBackend;
use engine_render_wgpu::WgpuBackend;
use engine_sdk::DVec3;
use planetary_core::gpu_detail::{PatchBatch, cpu_grid};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CubeSphere, DatasetHeights, DatasetSource, DetailConfig, PatchId, PlanetTerrain, TerrainParams,
    Topology, level_offset, locate,
};
use planetary_dataset::{Dataset, HeightProvider};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn dataset() -> (Arc<Dataset>, &'static str, u32) {
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s");
    if let Ok(d) = Dataset::open(&real) {
        return (Arc::new(d), "gebco-l6s", 16);
    }
    let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    (Arc::new(Dataset::open(&fx).expect("fixture")), "fixture", 8)
}

fn bench(b: &mut WgpuBackend, full: bool) {
    let (ds, name, n) = dataset();
    let t = PlanetTerrain::with_dataset(
        7,
        TerrainParams::demo_v3(),
        n,
        &DatasetSource {
            heights: DatasetHeights::new(ds.clone()),
            detail: DetailConfig::recommended(),
        },
    )
    .expect("terrain");
    let a0 = CubeSphere::new(n).sample_angle0();
    let m = LodModel::for_topology(&t, DEFAULT_KAPPA, a0);
    let (e, _) = level_offset(a0);
    let base = ds.max_sample_level() - e;
    let batches: &[usize] = if full { &[1, 8, 32] } else { &[4] };
    let extras: &[u8] = if full { &[1, 4, 8] } else { &[2] };
    println!("TER-05 dataset arm {name} n={n} ({})", b.adapter_summary());
    println!(
        "level batch  cpu ms/tile  prep ms/tile  kernel ms/tile  gpu total ms/tile (run+readback)"
    );
    for &extra in extras {
        let level = base + extra;
        for &batch in batches {
            // Land patches around a fixed spiral so tiles are not all water.
            let mut ids: Vec<PatchId> = Vec::new();
            let mut i = 0u32;
            while ids.len() < batch && i < 5000 {
                let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / 2000.0;
                let r = (1.0 - y * y).max(0.0).sqrt();
                let a = 2.399_963 * f64::from(i);
                let d = DVec3::new(a.cos() * r, y, a.sin() * r);
                i += 1;
                if t.height_at_dir(d) > 5.0 {
                    let id = locate(d, level);
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
            if ids.is_empty() {
                continue;
            }
            let count = ids.len();
            let mut best = (f64::MAX, f64::MAX, f64::MAX);
            let mut kernel = None;
            for _ in 0..3 {
                let t0 = Instant::now();
                for id in &ids {
                    std::hint::black_box(cpu_grid(&t, &m, *id));
                }
                let cpu = ms(t0) / count as f64;
                let t1 = Instant::now();
                let pb = PatchBatch::new(&t, &ids).expect("batch");
                let prep = ms(t1) / count as f64;
                let t2 = Instant::now();
                let (_, run) = pb
                    .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
                    .expect("run");
                let run_ms = ms(t2) / count as f64;
                kernel = run.timing.map(|x| x.ms / count as f64);
                best = (best.0.min(cpu), best.1.min(prep), best.2.min(run_ms));
            }
            println!(
                "L{level:<4} {count:<5} {:>10.3}   {:>11.3}   {:>13}   {:>10.3} (run+readback {:.3})",
                best.0,
                best.1,
                kernel.map_or("n/a".into(), |k| format!("{k:.4}")),
                best.1 + best.2,
                best.2
            );
            assert!(best.0 > 0.0 && best.1 > 0.0);
        }
    }
}

#[test]
fn dataset_arm_benchmark_hardware() {
    let full = std::env::var("ARC_GPU_TERRAIN_BENCH").is_ok_and(|v| v == "1");
    let Ok(mut b) = WgpuBackend::new_offscreen(32, 32) else {
        println!("SKIP gpu_detail_bench: no hardware adapter");
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP gpu_detail_bench: software or paravirtual adapter");
        return;
    }
    if !b.program_supported(planetary_core::gpu_detail::STORAGE_BUFFERS) {
        println!("SKIP gpu_detail_bench: adapter cannot run the kernel");
        return;
    }
    bench(&mut b, full);
}
