//! Froxel volumetric fog on the GPU (Phase 28, VOL-01, VOL-02): the integrated volume against the
//! CPU reference of the ray integration, the apply pass against the closed form, the neutral and
//! fallback cases and the history reset rules. Hardware adapters only.

mod support;

use engine_render::{
    FogSettings, PostSettings, RenderBackend, Tonemap, fog_integrate_ray, fog_scatter,
};
use engine_render_wgpu::WgpuBackend;
use support::*;

const W: u32 = 64;
const H: u32 = 64;

fn fog() -> FogSettings {
    FogSettings {
        near_m: 0.5,
        max_distance_m: 100.0,
        grid: [16, 16, 32],
        history_weight: 0.0,
        ambient: 0.0,
        anisotropy: -0.5,
        ..FogSettings::uniform(0.03)
    }
}

fn settings(fog: Option<FogSettings>) -> PostSettings {
    PostSettings {
        tonemap: Tonemap::Clamp,
        bloom_strength: 0.0,
        fog,
        ..post()
    }
}

fn gpu(w: u32, h: u32) -> Option<WgpuBackend> {
    let b = hardware(w, h)?;
    b.capabilities().compute.then_some(b)
}

/// The camera-relative ray direction of the centre of column (x, y) of a `g` grid.
fn column_dir(g: [u32; 3], x: u32, y: u32) -> glam::Vec3 {
    let (u, v) = (
        (x as f32 + 0.5) / g[0] as f32,
        (y as f32 + 0.5) / g[1] as f32,
    );
    let p = inv_view_proj() * glam::Vec4::new(u * 2.0 - 1.0, 1.0 - v * 2.0, 1.0, 1.0);
    (p.truncate() / p.w).normalize()
}

#[test]
fn the_integrated_volume_matches_the_cpu_ray_integration() {
    let Some(mut b) = gpu(W, H) else {
        return;
    };
    let f = fog();
    render(&mut b, &packet(vec![], 0), Some(&settings(Some(f.clone()))));
    let (grid, vol) = b.read_fog_volume().expect("volume");
    assert_eq!(grid, f.grid);
    let centre = inv_view_proj() * glam::Vec4::new(0.0, 0.0, 1.0, 1.0);
    let fwd = (centre.truncate() / centre.w).normalize();
    // The light travels along -z (the packet's sun), the white colour reads 1.
    let light_dir = glam::Vec3::new(0.0, 0.0, -1.0);
    let mut worst = 0.0f32;
    for (x, y) in [(0, 0), (8, 8), (3, 12), (15, 15), (12, 2)] {
        let dn = column_dir(grid, x, y);
        let cosf = dn.dot(fwd);
        let (mut samples, mut dts) = (Vec::new(), Vec::new());
        for k in 0..grid[2] {
            samples.push(fog_scatter(
                f.density,
                f.albedo,
                f.anisotropy,
                [1.0; 3],
                1.0,
                light_dir.dot(-dn),
                [0.0; 3],
            ));
            dts.push((f.slice_depth(k as f32 + 1.0) - f.slice_depth(k as f32)) / cosf);
        }
        let (l, t) = fog_integrate_ray(&samples, &dts);
        let g = vol[(((grid[2] - 1) * grid[1] + y) * grid[0] + x) as usize];
        println!("column ({x},{y}): gpu {g:?} cpu {l:?} {t}");
        worst = worst.max((g[3] - t).abs() / t);
        for c in 0..3 {
            worst = worst.max((g[c] - l[c]).abs() / l[c].max(1.0e-3));
        }
    }
    println!("worst relative error against the CPU integration: {worst}");
    assert!(worst < 2.0e-3, "{worst}");
}

#[test]
fn the_apply_pass_darkens_and_hazes_geometry_by_the_closed_form() {
    let Some(mut b) = gpu(W, H) else {
        return;
    };
    let Some(mut off) = gpu(W, H) else {
        return;
    };
    // A lit quad filling the middle of the picture, 10 m away (reverse-Z depth 0.01, near 0.1).
    let mk = |b: &mut WgpuBackend| {
        let pipe = lit_pipeline(b);
        let q = quad(b, -0.5, -0.5, 0.5, 0.5, 0.01);
        packet(
            vec![draw(pipe, q, glam::Mat4::IDENTITY, [0.5, 0.5, 0.5, 1.0])],
            0,
        )
    };
    let (pk_on, pk_off) = (mk(&mut b), mk(&mut off));
    let f = fog();
    let on = render(&mut b, &pk_on, Some(&settings(Some(f.clone()))));
    let base = render(&mut off, &pk_off, Some(&settings(None)));
    let (x, y) = (W as usize / 2, H as usize / 2);
    let scene = decode(px(&base, W as usize, x, y)[0]);
    let got = decode(px(&on, W as usize, x, y)[0]);
    // Uniform medium along the optical axis: T = exp(-sigma d), L = pi c phase (1 - T).
    let d = 10.0f32;
    let t = (-f.density * d).exp();
    let phase = engine_render::henyey_greenstein(-1.0, f.anisotropy);
    let want = scene * t + std::f32::consts::PI * phase * (1.0 - t);
    println!("scene {scene} -> fog {got}, closed form {want}");
    assert!((got - want).abs() < 0.02 + 0.03 * want, "{got} vs {want}");
    assert!(got != scene, "the fog is visible");
    // Away from the quad (the sky pixels) the fog adds the far scattering and darkens nothing.
    let sky_on = decode(px(&on, W as usize, 3, 3)[0]);
    let sky_off = decode(px(&base, W as usize, 3, 3)[0]);
    assert!(sky_on > sky_off, "{sky_on} {sky_off}");
}

#[test]
fn zero_density_and_a_missing_compute_leave_the_frame_bit_identical() {
    let Some(mut b) = gpu(W, H) else {
        return;
    };
    let mk = |b: &mut WgpuBackend| {
        let pipe = lit_pipeline(b);
        let q = quad(b, -0.5, -0.5, 0.5, 0.5, 0.01);
        packet(
            vec![draw(pipe, q, glam::Mat4::IDENTITY, [0.5, 0.5, 0.5, 1.0])],
            0,
        )
    };
    let pk = mk(&mut b);
    let none = render(&mut b, &pk, Some(&settings(None)));
    let mut empty = fog();
    empty.density = 0.0;
    let zero = render(&mut b, &pk, Some(&settings(Some(empty))));
    assert_eq!(none, zero, "an empty medium changes nothing");
    // No compute: the fog is skipped.
    let Some(mut nc) = gpu(W, H) else {
        return;
    };
    nc.disable_atmosphere_compute();
    let pk2 = mk(&mut nc);
    let skipped = render(&mut nc, &pk2, Some(&settings(Some(fog()))));
    assert_eq!(
        none, skipped,
        "without compute the frame is the fog-free frame"
    );
    assert!(nc.read_fog_volume().is_none());
}

#[test]
fn the_history_is_blended_and_a_reset_drops_it() {
    let Some(mut b) = gpu(W, H) else {
        return;
    };
    let mut f1 = fog();
    f1.history_weight = 0.8;
    f1.density = 0.01;
    let mut f2 = f1.clone();
    f2.density = 0.05;
    let frame = |idx: u64| packet(vec![], idx);
    let post_at = |f: &FogSettings, idx: u64, reset: bool| PostSettings {
        frame_index: idx,
        history_reset: reset,
        ..settings(Some(f.clone()))
    };
    let far = |b: &WgpuBackend| {
        let (g, v) = b.read_fog_volume().expect("volume");
        v[(((g[2] - 1) * g[1] + 8) * g[0] + 8) as usize][3]
    };
    render(&mut b, &frame(0), Some(&post_at(&f1, 0, true)));
    let t_old = far(&b);
    render(&mut b, &frame(1), Some(&post_at(&f2, 1, false)));
    let t_blend = far(&b);
    render(&mut b, &frame(2), Some(&post_at(&f2, 1, true)));
    let t_reset = far(&b);
    let Some(mut fresh) = gpu(W, H) else {
        return;
    };
    render(&mut fresh, &frame(1), Some(&post_at(&f2, 1, true)));
    let t_fresh = far(&fresh);
    println!("far transmittance: old {t_old}, blended {t_blend}, reset {t_reset}, fresh {t_fresh}");
    assert!(
        t_blend > t_fresh && t_blend < t_old,
        "the history pulls the new frame back"
    );
    assert_eq!(t_reset, t_fresh, "a reset forgets the history");
}
