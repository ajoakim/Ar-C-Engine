//! Water plane (Phase 87, WTR-02, ADR-0103): the GPU pass against the CPU twin
//! (`engine_render::water_shade`) on a scene of one lit quad in front of the sky, and the cases
//! where nothing is drawn. Runs on hardware and software adapters (`SKIP` without one).

mod support;

use engine_render::{
    PostSettings, Tonemap, WaterSettings, WaterTap, refraction_offset_px, water_footprint,
    water_hit, water_normal_at, water_shade,
};
use glam::{Vec3, Vec4};
use support::*;

const N: u32 = 64;
const QUAD_DEPTH: f32 = 0.01;

fn water() -> WaterSettings {
    WaterSettings {
        camera_above_m: 1.0,
        camera_xz: [2.0, -3.0],
        time_s: 1.3,
        wave_amplitude_m: 0.08,
        foam_width_m: 1.5,
        ..WaterSettings::default()
    }
}

fn settings(water: Option<WaterSettings>) -> PostSettings {
    PostSettings {
        tonemap: Tonemap::Clamp,
        bloom_strength: 0.0,
        water,
        ..post()
    }
}

fn scene(b: &mut engine_render_wgpu::WgpuBackend) -> engine_render::FramePacket {
    let pipe = lit_pipeline(b);
    let q = quad(b, -0.5, -0.5, 0.5, 0.5, QUAD_DEPTH);
    packet(
        vec![draw(pipe, q, glam::Mat4::IDENTITY, [0.5, 0.5, 0.5, 1.0])],
        0,
    )
}

fn ndc(x: i32, y: i32) -> (f32, f32) {
    (
        (x as f32 + 0.5) / N as f32 * 2.0 - 1.0,
        1.0 - (y as f32 + 0.5) / N as f32 * 2.0,
    )
}

fn ray(x: i32, y: i32) -> Vec3 {
    let (nx, ny) = ndc(x, y);
    let p = inv_view_proj() * Vec4::new(nx, ny, 1.0, 1.0);
    (p.truncate() / p.w).normalize()
}

/// Distance to the quad (its depth is `QUAD_DEPTH` where it covers) or infinity for the sky.
fn dist(x: i32, y: i32) -> f32 {
    let (nx, ny) = ndc(x, y);
    if nx.abs() < 0.5 && ny.abs() < 0.5 {
        let p = inv_view_proj() * Vec4::new(nx, ny, QUAD_DEPTH, 1.0);
        (p.truncate() / p.w).length()
    } else {
        f32::INFINITY
    }
}

#[test]
fn the_water_pass_equals_its_cpu_twin_and_leaves_the_rest_of_the_frame_alone() {
    let Some(mut b) = any_or_skip(N, N, "water_gpu") else {
        return;
    };
    let Some(mut off) = any_or_skip(N, N, "water_gpu") else {
        return;
    };
    let (pk_on, pk_off) = (scene(&mut b), scene(&mut off));
    let base = render(&mut off, &pk_off, Some(&settings(None)));
    // Without and with the band limit (ADR-0148): the same twin covers both.
    for band_limit in [0.0, 1.0] {
        let s = WaterSettings {
            band_limit,
            // A coarse 64 px frame spans metres per pixel at the far edge, so the long waves fade too.
            wave_length_m: 1.0,
            ..water()
        };
        let on = render(&mut b, &pk_on, Some(&settings(Some(s.clone()))));
        if let Ok(dir) = std::env::var("ARC_SCENE_PNG_DIR") {
            save_png(&format!("{dir}/water_gpu.png"), N, N, &on);
        }
        let (mut worst, mut drawn, mut untouched) = (0.0f32, 0, 0);
        for y in 0..N as i32 {
            for x in 0..N as i32 {
                let d = ray(x, y);
                let got = px(&on, N as usize, x as usize, y as usize);
                let was = px(&base, N as usize, x as usize, y as usize);
                let Some(t) = water_hit(&s, d, dist(x, y)) else {
                    assert_eq!(got, was, "({x},{y}) outside the water is unchanged");
                    untouched += 1;
                    continue;
                };
                drawn += 1;
                let at = |x: i32, y: i32| {
                    let x = x.clamp(0, N as i32 - 1);
                    let y = y.clamp(0, N as i32 - 1);
                    let c = decode(px(&base, N as usize, x as usize, y as usize)[0]);
                    let g = decode(px(&base, N as usize, x as usize, y as usize)[1]);
                    let bl = decode(px(&base, N as usize, x as usize, y as usize)[2]);
                    WaterTap {
                        color: [c, g, bl],
                        dist: dist(x, y),
                    }
                };
                let p = [s.camera_xz[0] + d.x * t, s.camera_xz[1] + d.z * t];
                let fp = water_footprint(&s, d, ray(x + 1, y), ray(x, y + 1));
                let o = refraction_offset_px(&s, water_normal_at(&s, p, fp));
                let centre = at(x, y);
                let offset = at(
                    x + o[0].round_ties_even() as i32,
                    y + o[1].round_ties_even() as i32,
                );
                let want = water_shade(&s, d, t, centre, offset, fp);
                for c in 0..3 {
                    let w = want[c].clamp(0.0, 1.0);
                    let g = decode(got[c]);
                    worst = worst.max(((encode(g) - encode(w)).abs()).max(0.0));
                }
            }
        }
        println!(
            "water (band limit {band_limit}): {drawn} pixels drawn, {untouched} untouched, worst error {worst:.2} of 255"
        );
        assert!(drawn > 500 && untouched > 500, "{drawn} {untouched}");
        assert!(worst <= 2.0, "GPU and CPU twin differ by {worst} of 255");
    }
}

#[test]
fn no_water_is_drawn_when_off_or_when_the_camera_is_below_the_plane() {
    let Some(mut b) = any_or_skip(N, N, "water_gpu") else {
        return;
    };
    let pk = scene(&mut b);
    let off = render(&mut b, &pk, Some(&settings(None)));
    let under = WaterSettings {
        camera_above_m: -0.5,
        ..water()
    };
    assert_eq!(render(&mut b, &pk, Some(&settings(Some(under)))), off);
    // Out-of-range settings are skipped with a warning, not drawn.
    let bad = WaterSettings {
        foam: -1.0,
        ..water()
    };
    assert_eq!(render(&mut b, &pk, Some(&settings(Some(bad)))), off);
    let with = render(&mut b, &pk, Some(&settings(Some(water()))));
    assert_ne!(with, off, "the water shows");
}
