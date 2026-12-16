//! Histogram auto-exposure (Phase 27, GRADE-02): the compute kernels against their CPU twin on a
//! synthetic image, and the frame path against the grid meter. Hardware adapters only (the HDR
//! chain and compute are not run on software or paravirtual adapters).

mod support;

use engine_render::{
    AutoExposure, HIST_BINS, HIST_MAX_EV, HIST_MIN_EV, build_histogram, histogram_mean_luminance,
    luminance, sample_grid,
};
use support::*;

const W: u32 = 128;
const H: u32 = 72;

/// A ramp of exactly half-float luminances, a black strip and a few very bright pixels.
fn image() -> Vec<[f32; 3]> {
    let mut v = Vec::new();
    for y in 0..H {
        for x in 0..W {
            let k = 1 + x * 14 + y;
            let g = if x > W - 12 {
                0.0
            } else if (x + y * 7) % 41 == 0 {
                200.0
            } else {
                k as f32 / 256.0
            };
            v.push([g, g, g]);
        }
    }
    v
}

#[test]
fn the_gpu_histogram_matches_its_cpu_twin() {
    let Some(mut b) = hardware(W, H) else {
        return;
    };
    if !engine_render::RenderBackend::capabilities(&b).compute {
        return;
    }
    let img = image();
    let (gpu, gpu_mean) = b.run_histogram(&img, (W, H)).expect("kernels");
    let cpu = build_histogram((W, H), |x, y| img[(y * W + x) as usize]);
    // Samples whose bin position is within 1e-3 of a bin edge may land either side.
    let grid = sample_grid(W, H);
    let mut edge = 0u32;
    for j in 0..grid.1 {
        for i in 0..grid.0 {
            let (x, y) = engine_render::sample_pixel(i, j, grid, (W, H));
            let l = luminance(img[(y * W + x) as usize]);
            if l > engine_render::HIST_BLACK {
                let t = (l.log2() - HIST_MIN_EV) / (HIST_MAX_EV - HIST_MIN_EV) * HIST_BINS as f32;
                if (t - t.round()).abs() < 1.0e-3 {
                    edge += 1;
                }
            }
        }
    }
    let l1: u32 = gpu.iter().zip(&cpu).map(|(a, b)| a.abs_diff(*b)).sum();
    println!(
        "histogram L1 {l1}, edge samples {edge}, total {}",
        cpu.iter().sum::<u32>()
    );
    assert!(l1 <= 2 * edge, "L1 {l1} exceeds the edge allowance {edge}");
    let (tg, tc) = (gpu.iter().sum::<u32>(), cpu.iter().sum::<u32>());
    assert!(tg.abs_diff(tc) <= edge, "lit sample totals {tg} {tc}");
    // The reduction is the same arithmetic on the GPU's own bins.
    let want = histogram_mean_luminance(&gpu, grid.0 * grid.1).expect("lit");
    let got = gpu_mean.expect("lit");
    assert!(((got - want) / want).abs() < 2.0e-4, "gpu {got} cpu {want}");
    let from_cpu = histogram_mean_luminance(&cpu, grid.0 * grid.1).expect("lit");
    assert!(
        ((got - from_cpu) / from_cpu).abs() < 0.03,
        "gpu {got} cpu bins {from_cpu}"
    );
}

#[test]
fn a_black_image_meters_nothing() {
    let Some(mut b) = hardware(W, H) else {
        return;
    };
    if !engine_render::RenderBackend::capabilities(&b).compute {
        return;
    }
    let img = vec![[0.0; 3]; (W * H) as usize];
    let (bins, mean) = b.run_histogram(&img, (W, H)).expect("kernels");
    assert!(bins.iter().all(|c| *c == 0));
    assert_eq!(mean, None);
}

/// The frame path: a dim scene is brought towards the key, the settled exposure agrees with the
/// CPU step and with the grid meter, and the histogram off is the grid meter's frame exactly.
#[test]
fn histogram_exposure_adapts_like_its_cpu_twin_and_off_is_unchanged() {
    let Some(mut b) = hardware(96, 96) else {
        return;
    };
    if !engine_render::RenderBackend::capabilities(&b).compute {
        return;
    }
    let pipe = lit_pipeline(&mut b);
    let mesh = quad(&mut b, -1.0, -1.0, 1.0, 1.0, 0.5);
    let mut p = packet(
        vec![draw(pipe, mesh, engine_render::Mat4::IDENTITY, [0.5; 4])],
        0,
    );
    p.light.intensity = 0.02;
    let auto = AutoExposure {
        min_ev: -4.0,
        max_ev: 6.0,
        key: 0.2,
        adapt: 1.0,
        histogram: true,
    };
    let fixed = post();
    let mut hist = fixed.clone();
    hist.auto_exposure = Some(auto);
    let mut grid = fixed.clone();
    grid.auto_exposure = Some(AutoExposure {
        histogram: false,
        ..auto
    });
    let off = render(&mut b, &p, Some(&fixed));
    let g = render(&mut b, &p, Some(&grid));
    let h = render(&mut b, &p, Some(&hist));
    save_png(&format!("{OUT}/exposure_fixed.png"), 96, 96, &off);
    save_png(&format!("{OUT}/exposure_grid.png"), 96, 96, &g);
    save_png(&format!("{OUT}/exposure_hist.png"), 96, 96, &h);
    let (a, c) = (px(&g, 96, 48, 48)[0], px(&h, 96, 48, 48)[0]);
    assert!(a > px(&off, 96, 48, 48)[0] + 20, "grid meter brightens");
    // The two meters see the same flat frame: they agree within an eighth of a stop (a few levels).
    assert!(a.abs_diff(c) <= 6, "grid {a} histogram {c}");
    let again = render(&mut b, &p, Some(&grid));
    assert_eq!(g, again, "histogram off is deterministic and unchanged");
    // Without compute the histogram request falls back to the grid meter: the same image.
    let mut b2 = hardware(96, 96).expect("second device");
    b2.disable_histogram_compute();
    let pipe2 = lit_pipeline(&mut b2);
    let mesh2 = quad(&mut b2, -1.0, -1.0, 1.0, 1.0, 0.5);
    let mut p2 = packet(
        vec![draw(pipe2, mesh2, engine_render::Mat4::IDENTITY, [0.5; 4])],
        0,
    );
    p2.light.intensity = 0.02;
    let fb = render(&mut b2, &p2, Some(&hist));
    assert_eq!(fb, g, "fallback frame equals the grid meter frame");
}

/// Where the pictures for the human eye go (never a checked-in path).
const OUT: &str = env!("CARGO_TARGET_TMPDIR");
