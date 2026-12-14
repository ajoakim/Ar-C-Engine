//! Parity of the GPU culling kernel with its CPU twin (`engine_render::cull_visible`), plan 16-02.
//!
//! Runs on the default adapter, or on the software adapter (WARP, lavapipe) with `ARC_SOFTWARE=1`
//! (Phase 81, ADR-0098: the kernel is parity-checked there too; the old "HDR post crashes WARP"
//! note was stale and nothing here touches post anyway). An adapter without compute and indirect
//! execution skips with a message, or fails with `ARC_REQUIRE_ADAPTER=1`.

use engine_render::{
    BOUND_PAD_M, CullBound, CullFrame, GpuCapabilities, RenderBackend, cull_visible,
};
use engine_render_wgpu::WgpuBackend;

/// Small deterministic generator (splitmix64); the seed is part of the test.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn dir(&mut self) -> [f32; 3] {
        loop {
            let v = [
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
            ];
            let l2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            if (0.01..=1.0).contains(&l2) {
                let l = l2.sqrt();
                return [v[0] / l, v[1] / l, v[2] / l];
            }
        }
    }
}

fn backend_or_skip() -> Option<WgpuBackend> {
    let require = std::env::var("ARC_REQUIRE_ADAPTER").is_ok_and(|v| v == "1");
    let made = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        WgpuBackend::new_offscreen_software(64, 64)
    } else {
        WgpuBackend::new_offscreen(64, 64)
    };
    let b = match made {
        Ok(b) => b,
        Err(e) => {
            assert!(!require, "no adapter: {e}");
            eprintln!("SKIP gpu_cull: no GPU adapter ({e})");
            return None;
        }
    };
    let c: GpuCapabilities = b.capabilities();
    if !c.gpu_cull() {
        assert!(
            !require,
            "{} lacks compute or indirect execution",
            b.adapter_summary()
        );
        eprintln!(
            "SKIP gpu_cull: {} lacks compute or indirect execution ({c:?}); the CPU path runs",
            b.adapter_summary()
        );
        return None;
    }
    println!("adapter: {} caps: {c:?}", b.adapter_summary());
    Some(b)
}

const R: f32 = 6_371_000.0;

/// Random bounds around a sphere: cones of 1e-5 to 0.16 rad (cell sizes of 60 m to 1000 km) over
/// a shell between -500 and 9000 m.
fn bounds(rng: &mut Rng, n: usize) -> Vec<CullBound> {
    (0..n)
        .map(|_| {
            let half = 1.0e-5 * 2.0f32.powf(rng.unit() * 14.0);
            let lo = -500.0 + rng.unit() * 500.0;
            let hi = lo + rng.unit() * 8500.0;
            CullBound {
                dir: rng.dir(),
                cos_delta: half.cos(),
                sin_delta: half.sin(),
                mid_radius: R + 0.5 * (lo + hi),
                max_radius: R + hi,
                bound_radius: (half * R).min(R) + 0.5 * (hi - lo) + BOUND_PAD_M,
            }
        })
        .collect()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

fn add(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}

/// A view from altitude `altitude` over a random point, looking at the planet centre, with side
/// planes of about 45 degrees (planes through the eye: camera-relative d is 0) and a far plane.
fn frame(rng: &mut Rng, altitude: f32, with_planes: bool) -> CullFrame {
    let d = rng.dir();
    let r = R + altitude;
    let eye = [d[0] * r, d[1] * r, d[2] * r];
    let planes = with_planes.then(|| {
        let look = [-d[0], -d[1], -d[2]];
        let helper = if d[1].abs() < 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let side = norm(cross(look, helper));
        let up = cross(side, look);
        let mk = |n: [f32; 3]| [n[0], n[1], n[2], 0.0];
        [
            mk(add(look, side, 1.0)),
            mk(add(look, side, -1.0)),
            mk(add(look, up, 1.0)),
            mk(add(look, up, -1.0)),
            [look[0], look[1], look[2], 0.0],
            [look[0], look[1], look[2], 1.0e9],
        ]
    });
    CullFrame {
        planes,
        eye,
        eye_radius: r,
        occluder_radius: R - 11_000.0,
    }
}

#[test]
fn gpu_kernel_matches_the_cpu_twin_on_seeded_scenes() {
    let Some(mut b) = backend_or_skip() else {
        return;
    };
    let mut rng = Rng(0x1602_C011);
    let mut total = 0usize;
    let mut mismatches = 0usize;
    let mut kept = 0usize;
    // Altitudes from 2 m to 12000 km, with and without a frustum.
    for (alt, planes) in [
        (2.0, false),
        (500.0, true),
        (8_000.0, true),
        (120_000.0, false),
        (1_000_000.0, true),
        (12_000_000.0, true),
    ] {
        let f = frame(&mut rng, alt, planes);
        let bs = bounds(&mut rng, 4000);
        let run = b.run_cull_kernel(&f, &bs).expect("kernel");
        assert_eq!(run.visible.len(), bs.len());
        for (g, bound) in run.visible.iter().zip(&bs) {
            let c = cull_visible(&f, bound);
            total += 1;
            kept += usize::from(c);
            if *g != c {
                mismatches += 1;
            }
        }
        println!(
            "alt {alt:>10} planes {planes:5}: gpu kept {} of {}, gpu {:?} ms, wall {:.2} ms",
            run.visible.iter().filter(|v| **v).count(),
            bs.len(),
            run.gpu_ms,
            run.wall_ms
        );
    }
    println!("{total} items, {kept} kept by the CPU twin, {mismatches} GPU/CPU differences");
    // Both run the same f32 arithmetic; only fused multiply-add and sqrt rounding differ, so a
    // difference needs a test value within a few ulps of a threshold.
    assert!(
        mismatches * 1000 <= total,
        "GPU and CPU twin disagree on {mismatches} of {total} items (limit 0.1 percent)"
    );
}

#[test]
fn an_empty_and_a_single_item_batch_work() {
    let Some(mut b) = backend_or_skip() else {
        return;
    };
    let mut rng = Rng(7);
    let f = frame(&mut rng, 1000.0, false);
    assert!(
        b.run_cull_kernel(&f, &[])
            .expect("empty")
            .visible
            .is_empty()
    );
    let one = bounds(&mut rng, 1);
    let run = b.run_cull_kernel(&f, &one).expect("one");
    assert_eq!(run.visible.len(), 1);
}

/// Scaling of the kernel against the CPU twin (prints a table; no assertion on speed).
#[test]
#[ignore = "benchmark: cargo test --release -p engine-render-wgpu --test gpu_cull -- --ignored --nocapture"]
fn cull_scaling_table() {
    let Some(mut b) = backend_or_skip() else {
        return;
    };
    let mut rng = Rng(99);
    let f = frame(&mut rng, 5_000.0, true);
    println!("items | CPU twin ms | GPU pass ms | GPU run wall ms (record+submit+wait+readback)");
    for n in [240usize, 2_000, 20_000, 100_000] {
        let bs = bounds(&mut rng, n);
        let t = std::time::Instant::now();
        let mut out = Vec::new();
        for _ in 0..20 {
            engine_render::cull_all_cpu(&f, &bs, &mut out);
        }
        let cpu = t.elapsed().as_secs_f64() * 1e3 / 20.0;
        let _ = b.run_cull_kernel(&f, &bs).expect("warm");
        let run = b.run_cull_kernel(&f, &bs).expect("run");
        println!(
            "{n} | {cpu:.4} | {:?} | {:.3}",
            run.gpu_ms.map(|g| (g * 1e4).round() / 1e4),
            run.wall_ms
        );
    }
}
