//! Phase 30 (TER-05): per-tile cost of the CPU mesh builder against the GPU detail path for the
//! procedural arm at the batch sizes the streaming uses, hardware and software adapter.
//!
//! The GPU path per tile is: input preparation on the CPU (`PatchBatch::new`, which still
//! evaluates the CPU-side terms: base, mask, ridge, mountains, craters), the two dispatches
//! and the readback (the blocking runner; the streaming path will not wait, Phase 32), reported
//! separately from the kernel-only GPU time. The CPU reference is the full `build_patch_data`
//! (everything the kernel replaces plus uv and skirts, which stay on the CPU in both paths).
//!
//! `ARC_GPU_TERRAIN_BENCH=1` runs the full table; without it only a one-batch smoke run checks
//! that the numbers are measured. The table and the verdict are recorded in ADR-0045.

use std::time::Instant;

use engine_render::RenderBackend;
use engine_render_wgpu::WgpuBackend;
use planetary_core::gpu_detail::{PatchBatch, cpu_grid};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{CubeSphere, Face, PatchId, PlanetTerrain, TerrainParams, Topology};

const N: u32 = 32;

fn ids(level: u8, count: usize) -> Vec<PatchId> {
    let w = 1u32 << level;
    (0..count)
        .map(|k| {
            let k = k as u32;
            PatchId::new(Face::PosX, level, (k * 7 + 3) % w, (k * 13 + 5) % w).expect("id")
        })
        .collect()
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn bench(label: &str, b: &mut WgpuBackend, full: bool) {
    let terrains = [
        (
            "earthlike",
            PlanetTerrain::new(7, TerrainParams::demo_v3(), N).expect("t"),
        ),
        (
            "rocky",
            PlanetTerrain::new(7, TerrainParams::rocky_airless(1_737_000.0), N).expect("t"),
        ),
    ];
    let batches: &[usize] = if full { &[1, 8, 32] } else { &[4] };
    let levels: &[u8] = if full { &[6, 12, 18] } else { &[8] };
    println!("TER-05 {label} ({}) n={N}", b.adapter_summary());
    println!(
        "arm        level batch  cpu ms/tile  prep ms/tile  kernel ms/tile  gpu total ms/tile (prep+run+readback)"
    );
    for (name, t) in &terrains {
        let m = LodModel::for_topology(t, DEFAULT_KAPPA, CubeSphere::new(N).sample_angle0());
        for &level in levels {
            for &batch in batches {
                let list = ids(level, batch);
                // Warm both paths once, then take the best of three (the machine is shared).
                let mut best = (f64::MAX, f64::MAX, f64::MAX, f64::MAX);
                let mut kernel_ms = None;
                for _ in 0..3 {
                    let t0 = Instant::now();
                    for id in &list {
                        std::hint::black_box(cpu_grid(t, &m, *id));
                    }
                    let cpu = ms(t0) / batch as f64;
                    let t1 = Instant::now();
                    let pb = PatchBatch::new(t, &list).expect("batch");
                    let prep = ms(t1) / batch as f64;
                    let t2 = Instant::now();
                    let (_, run) = pb
                        .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
                        .expect("run");
                    let run_ms = ms(t2) / batch as f64;
                    kernel_ms = run.timing.map(|x| x.ms / batch as f64);
                    best = (
                        best.0.min(cpu),
                        best.1.min(prep),
                        best.2.min(run_ms),
                        best.3.min(prep + run_ms),
                    );
                }
                println!(
                    "{name:<10} L{level:<4} {batch:<5} {:>10.3}   {:>11.3}   {:>13}   {:>10.3} (run+readback {:.3})",
                    best.0,
                    best.1,
                    kernel_ms.map_or("n/a".into(), |k| format!("{k:.4}")),
                    best.3,
                    best.2
                );
                assert!(best.0 > 0.0 && best.3 > 0.0);
            }
        }
    }
}

#[test]
fn procedural_arm_benchmark_hardware() {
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
    bench("hardware", &mut b, full);
}

#[test]
fn procedural_arm_benchmark_software() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(32, 32) else {
        println!("SKIP gpu_detail_bench: no software adapter");
        return;
    };
    if !b.program_supported(planetary_core::gpu_detail::STORAGE_BUFFERS) {
        println!("SKIP gpu_detail_bench: software adapter cannot run the kernel");
        return;
    }
    // Software numbers are a correctness-path measurement only (no verdict is drawn from them).
    bench("software", &mut b, false);
}
