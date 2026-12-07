//! Compute-built atmosphere tables (Phase 28, ATM-02, ADR-0042): the transmittance,
//! multiple-scattering and sky-view kernels against the CPU references, against the
//! fragment-built tables, and the fallback without compute. Hardware adapters only.

mod support;

use engine_render::{
    AtmosphereSettings, AtmosphereTables, PostSettings, RenderBackend, SKYVIEW_SIZE,
    multiscatter_table, skyview_table, transmittance_table,
};
use engine_render_wgpu::WgpuBackend;
use support::*;

const W: u32 = 64;
const H: u32 = 48;

fn settings(compute: bool) -> AtmosphereSettings {
    let mut a = AtmosphereSettings::ground_scene(30.0_f32.to_radians(), 0.4, 1.7);
    a.compute_tables = compute;
    a
}

fn render_sky(b: &mut WgpuBackend, a: &AtmosphereSettings) {
    let p = PostSettings {
        atmosphere: Some(a.clone()),
        ..post()
    };
    let _ = render(b, &packet(vec![], 0), Some(&p));
}

fn worst_rel(gpu: &[[f32; 4]], cpu: &[[f32; 4]], floor: f32) -> f32 {
    assert_eq!(gpu.len(), cpu.len());
    let mut worst = 0.0f32;
    for (g, c) in gpu.iter().zip(cpu) {
        for k in 0..3 {
            assert!(g[k].is_finite() && g[k] >= 0.0, "{g:?}");
            worst = worst.max((g[k] - c[k]).abs() / c[k].abs().max(floor));
        }
    }
    worst
}

#[test]
fn compute_tables_match_the_cpu_reference_and_the_fragment_tables() {
    let Some(mut b) = hardware(W, H) else {
        return;
    };
    if !RenderBackend::capabilities(&b).compute {
        return;
    }
    let a = settings(true);
    render_sky(&mut b, &a);
    let (trans, ms) = b.read_atmosphere_tables().expect("tables");
    let cpu_t = transmittance_table(&a);
    let cpu_ms = multiscatter_table(&a, &cpu_t);
    let wt = worst_rel(&trans, &cpu_t, 0.02);
    let wm = worst_rel(&ms, &cpu_ms, 0.01);
    println!("compute vs CPU: transmittance {wt}, multiple scattering {wm}");
    assert!(wt < 0.01, "{wt}");
    assert!(wm < 0.03, "{wm}");

    // The sky-view table for the camera radius and the sun of this frame.
    let sv = b.read_skyview_table().expect("sky-view table");
    assert_eq!(sv.len(), (SKYVIEW_SIZE.0 * SKYVIEW_SIZE.1) as usize);
    let c = a.planet_center;
    let r_km = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() * 1.0e-3;
    let up = c.map(|v| -v / (r_km * 1.0e3));
    let s = a.sun_direction;
    let mu_s = s[0] * up[0] + s[1] * up[1] + s[2] * up[2];
    let cpu_sv = skyview_table(&a, &cpu_t, &cpu_ms, r_km, mu_s);
    // Rows within 0.03 of the horizon are skipped: from 1.7 m the ground sphere is grazed and the
    // f32 discriminant `r^2 (mu^2 - 1) + R^2` cancels to noise, so the CPU and GPU evaluations
    // of the same formula legitimately pick different hit distances there.
    let w = SKYVIEW_SIZE.0 as usize;
    let rows = |tab: &[[f32; 4]]| -> Vec<[f32; 4]> {
        tab.chunks(w)
            .enumerate()
            .filter(|(y, _)| engine_render::skyview_mu(*y as u32).abs() > 0.03)
            .flat_map(|(_, r)| r.iter().copied())
            .collect()
    };
    let ws = worst_rel(&rows(&sv), &rows(&cpu_sv), 0.002);
    println!("compute vs CPU: sky-view {ws}");
    assert!(ws < 0.1, "{ws}");

    // Multiple scattering lifts the sky: the same sky-view with the multiple-scattering table
    // zeroed (single scattering only) is darker overall.
    let zero_ms = vec![[0.0f32; 4]; cpu_ms.len()];
    let single = skyview_table(&a, &cpu_t, &zero_ms, r_km, mu_s);
    let mean = |t: &[[f32; 4]]| t.iter().map(|p| p[0] + p[1] + p[2]).sum::<f32>() / t.len() as f32;
    println!(
        "sky-view mean: single {} multi {}",
        mean(&single),
        mean(&cpu_sv)
    );
    assert!(mean(&cpu_sv) > 1.02 * mean(&single));
    if let Ok(dir) = std::env::var("ARC_ATMO_PNG_DIR") {
        // Two sky-view tables, single scattering above and with multiple scattering below
        // (exposed and gamma encoded), 96 x 96.
        let enc = |v: f32| ((1.0 - (-2.5 * v).exp()).powf(1.0 / 2.2) * 255.0) as u8;
        let rgba: Vec<u8> = single
            .iter()
            .chain(&cpu_sv)
            .flat_map(|p| [enc(p[0]), enc(p[1]), enc(p[2]), 255])
            .collect();
        std::fs::create_dir_all(&dir).expect("dir");
        save_png(
            &format!("{dir}/skyview_single_over_multi.png"),
            96,
            96,
            &rgba,
        );
    }

    // Against the fragment-built tables (the sky pass default), which differ only by the
    // hardware sampler in the multiple-scattering integrator.
    let Some(mut f) = hardware(W, H) else {
        return;
    };
    render_sky(&mut f, &settings(false));
    let (ftrans, fms) = f.read_atmosphere_tables().expect("tables");
    let wt = worst_rel(&trans, &ftrans, 0.02);
    let wm = worst_rel(&ms, &fms, 0.01);
    println!("compute vs fragment: transmittance {wt}, multiple scattering {wm}");
    assert!(wt < 0.02, "{wt}");
    assert!(wm < 0.06, "{wm}");
    assert!(
        f.read_skyview_table().is_none(),
        "fragment path builds no sky-view"
    );
}

#[test]
fn without_compute_the_flag_falls_back_to_the_fragment_tables() {
    let Some(mut none) = hardware(W, H) else {
        return;
    };
    none.disable_atmosphere_compute();
    render_sky(&mut none, &settings(true));
    let (t1, m1) = none.read_atmosphere_tables().expect("tables");
    assert!(none.read_skyview_table().is_none());
    let Some(mut f) = hardware(W, H) else {
        return;
    };
    render_sky(&mut f, &settings(false));
    let (t2, m2) = f.read_atmosphere_tables().expect("tables");
    assert_eq!(t1, t2, "same fragment build, bit for bit");
    assert_eq!(m1, m2);
}

#[test]
fn the_cpu_tables_are_what_the_lighting_helper_uses() {
    // Guards the helper against drifting from the table builders.
    let a = settings(false);
    let tabs = AtmosphereTables::build(&a);
    assert_eq!(tabs.trans, transmittance_table(&a));
}
