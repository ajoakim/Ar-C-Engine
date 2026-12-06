//! The GPU ambient occlusion passes against the CPU reference (Phase 26, AO-01..AO-03). The same
//! synthetic distance image goes through `gtao_pixel` / `bilateral_pixel` and through the `ao`
//! and `ao-denoise` shaders. Hardware and the software adapter (WARP) both run it.

use engine_render::{AoFrame, AoSettings, DepthImage, RenderBackend, bilateral_pixel, gtao_pixel};
use engine_render_wgpu::WgpuBackend;
use glam::Vec3;

const W: u32 = 128;
const H: u32 = 72;

fn frame() -> AoFrame {
    let tan_y = 0.5774;
    AoFrame {
        settings: AoSettings {
            enabled: true,
            radius: 0.8,
            ..AoSettings::default()
        },
        tan_x: tan_y * W as f32 / H as f32,
        tan_y,
        near: 0.1,
    }
}

/// A floor and a back wall meeting in a corner, plus a box standing on the floor; sky above.
fn scene(f: &AoFrame) -> DepthImage {
    let mut z = Vec::new();
    for y in 0..H {
        for x in 0..W {
            let nx = (x as f32 + 0.5) / W as f32 * 2.0 - 1.0;
            let ny = 1.0 - (y as f32 + 0.5) / H as f32 * 2.0;
            let ray = Vec3::new(nx * f.tan_x, ny * f.tan_y, 1.0);
            let mut best = f32::INFINITY;
            // Floor y = -1.2 (camera height 1.2), wall z = 6, box [-0.5,0.5] x [-1.2,-0.4] x [3,4].
            if ray.y < 0.0 {
                best = best.min(-1.2 / ray.y);
            }
            best = best.min(6.0);
            let t = 3.0;
            let (px, py) = (ray.x * t, ray.y * t);
            if (-0.5..=0.5).contains(&px) && (-1.2..=-0.4).contains(&py) {
                best = best.min(t);
            }
            z.push(if ray.y > 0.35 { 0.0 } else { best });
        }
    }
    DepthImage {
        width: W,
        height: H,
        view_z: z,
    }
}

fn check(b: &mut WgpuBackend, label: &str) {
    let f = frame();
    let img = scene(&f);
    let (raw, den) = b.run_ao(&img.view_z, (W, H), &f).unwrap();
    let mut diffs = Vec::new();
    for y in 0..H {
        for x in 0..W {
            let cpu = gtao_pixel(&img, &f, x, y);
            diffs.push((raw[(y * W + x) as usize] - cpu).abs());
        }
    }
    diffs.sort_by(f32::total_cmp);
    let mean = diffs.iter().sum::<f32>() / diffs.len() as f32;
    let p99 = diffs[diffs.len() * 99 / 100];
    // The denoise on the GPU's own raw image against the CPU denoise of the same input.
    let mut worst_den = 0.0f32;
    for y in 0..H {
        for x in 0..W {
            let cpu = bilateral_pixel(&raw, &img, &f, x, y);
            worst_den = worst_den.max((den[(y * W + x) as usize] - cpu).abs());
        }
    }
    let occluded = raw.iter().filter(|v| **v < 0.8).count();
    println!(
        "{label}: raw vs CPU mean {mean:.5}, p99 {p99:.4}, max {:.3}; denoise worst {worst_den:.5}; {occluded} occluded pixels",
        diffs[diffs.len() - 1]
    );
    assert!(occluded > 50, "scene should have occluded pixels");
    assert!(mean < 0.005, "mean AO difference {mean}");
    assert!(p99 < 0.05, "p99 AO difference {p99}");
    assert!(worst_den < 2.0e-3, "denoise difference {worst_den}");
}

#[test]
fn gpu_ao_matches_the_cpu_reference_on_hardware() {
    let Ok(mut b) = WgpuBackend::new_offscreen(64, 64) else {
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP: software or paravirtual adapter");
        return;
    }
    check(&mut b, "hardware");
}

#[test]
fn gpu_ao_matches_the_cpu_reference_on_the_software_adapter() {
    match WgpuBackend::new_offscreen_software(64, 64) {
        Ok(mut b) => check(&mut b, "software"),
        Err(e) => println!("SKIP: no software adapter: {e}"),
    }
}
