//! Phase 31 (COL-02 verdict): per-tile cost of the CPU colour twin against the GPU colour kernel
//! at the batch sizes the streaming uses, hardware and software adapter. The GPU path per tile is
//! batch packing (the vertex inputs are prepared on the CPU in both paths and excluded from both),
//! dispatch and the blocking readback of the packed bytes, reported next to the kernel-only GPU
//! time. The streaming path will not wait (Phase 32).
//!
//! `ARC_GPU_COLOUR_BENCH=1` runs the full table; without it only a one-batch smoke run checks that
//! the numbers are measured. The table and the verdict are recorded in ADR-0046.

use std::time::Instant;

use engine_render::RenderBackend;
use engine_render_wgpu::WgpuBackend;
use planetary_core::gpu_colour::{ColourBatch, ColourTile, RULE_VALUES, TILE_SIZE, synth_tile};
use planetary_core::{Face, PatchId};

fn tiles(count: usize, texel: f32) -> Vec<ColourTile> {
    (0..count)
        .map(|t| {
            let n = 32u32;
            let mut verts = Vec::new();
            for j in 0..=n {
                for i in 0..=n {
                    let g = ((i * 7 + j * 13 + t as u32) % 5) as f32 * 0.1;
                    verts.push([0.25 + g, 0.4 + g * 0.5, 0.2, 0.5]);
                    verts.push([0.05, 0.2, 0.5, ((i + j) % 3) as f32 * 0.5]);
                    verts.push([
                        1000.0 + i as f32 * 3.0 + t as f32 * 100.0,
                        20.0,
                        500.0 + j as f32 * 3.0,
                        0.04,
                    ]);
                }
            }
            ColourTile {
                id: PatchId::new(Face::PosX, 10, 1, 1).expect("id"),
                n,
                seed: t as u32,
                texel_m: texel,
                verts,
            }
        })
        .collect()
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn bench(label: &str, b: &mut WgpuBackend, full: bool) {
    let sizes: &[usize] = if full { &[1, 8, 32] } else { &[4] };
    for &texel in &[0.05f32, 2.0] {
        for &n in sizes {
            let t = tiles(n, texel);
            let mut cpu_best = f64::MAX;
            let mut gpu_best = f64::MAX;
            let mut kernel_best = f64::MAX;
            for _ in 0..3 {
                let s = Instant::now();
                for x in &t {
                    std::hint::black_box(synth_tile(RULE_VALUES, x, TILE_SIZE));
                }
                cpu_best = cpu_best.min(ms(s) / n as f64);
                let s = Instant::now();
                let batch = ColourBatch::new(&t, RULE_VALUES).expect("batch");
                let (_, run) = batch
                    .run_blocking(|bufs, passes, read| b.run_program(bufs, passes, read))
                    .expect("kernel");
                gpu_best = gpu_best.min(ms(s) / n as f64);
                if let Some(k) = run.timing {
                    kernel_best = kernel_best.min(k.ms / n as f64);
                }
            }
            println!(
                "{label} texel {texel} m batch {n}: cpu {cpu_best:.3} ms/tile, gpu end-to-end {gpu_best:.3} ms/tile, kernel {} ms/tile",
                if kernel_best.is_finite() && kernel_best < f64::MAX {
                    format!("{kernel_best:.4}")
                } else {
                    "n/a".into()
                }
            );
            assert!(cpu_best > 0.0 && gpu_best > 0.0);
        }
    }
}

fn adapter(software: bool) -> Option<WgpuBackend> {
    let b = if software {
        WgpuBackend::new_offscreen_software(64, 64).ok()?
    } else {
        WgpuBackend::new_offscreen(64, 64).ok()?
    };
    let name = b.adapter_summary().to_lowercase();
    if name.contains("paravirtual") || !b.capabilities().compute {
        return None;
    }
    if !software && b.capabilities().software {
        return None;
    }
    Some(b)
}

#[test]
fn colour_benchmark_hardware() {
    let Some(mut b) = adapter(false) else {
        println!("SKIP gpu_colour_bench: no hardware adapter");
        return;
    };
    bench(
        &b.adapter_summary(),
        &mut b,
        std::env::var("ARC_GPU_COLOUR_BENCH").is_ok(),
    );
}

#[test]
fn colour_benchmark_software() {
    let Some(mut b) = adapter(true) else {
        println!("SKIP gpu_colour_bench: no software adapter");
        return;
    };
    bench(
        &b.adapter_summary(),
        &mut b,
        std::env::var("ARC_GPU_COLOUR_BENCH").is_ok(),
    );
}
