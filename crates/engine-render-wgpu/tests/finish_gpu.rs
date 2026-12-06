//! The finishing chain (Phase 27, GRADE-01): the extra tone-map operators, the 3D LUT and the
//! vignette against their CPU references on a lit quad. They run on the software adapter too (no
//! compute is involved); a machine with no adapter at all skips.

mod support;

use engine_render::{ColorLut, GradeSettings, PostSettings, Tonemap, tonemap_rgb};
use support::*;

const W: usize = 96;
const OUT: &str = "C:/Users/Arpa/AppData/Local/Temp/claude/s/201196427002/scratchpad";

fn scene(b: &mut engine_render_wgpu::WgpuBackend) -> engine_render::FramePacket {
    let pipe = lit_pipeline(b);
    let mesh = quad(b, -0.8, -0.8, 0.8, 0.8, 0.5);
    packet(
        vec![draw(
            pipe,
            mesh,
            engine_render::Mat4::IDENTITY,
            [0.9, 0.5, 0.2, 1.0],
        )],
        0,
    )
}

fn with(f: impl FnOnce(&mut PostSettings)) -> PostSettings {
    let mut p = post();
    f(&mut p);
    p
}

#[test]
fn every_tone_map_operator_matches_its_cpu_reference() {
    let Some(mut b) = hardware(W as u32, W as u32) else {
        return;
    };
    let p = scene(&mut b);
    // Scene radiance of the quad from a clamped image at -3 EV (radiance / 8 stays below 1).
    let probe = render(
        &mut b,
        &p,
        Some(&with(|s| {
            s.tonemap = Tonemap::Clamp;
            s.exposure_ev = -3.0;
        })),
    );
    let c = px(&probe, W, W / 2, W / 2);
    let radiance = [decode(c[0]) * 8.0, decode(c[1]) * 8.0, decode(c[2]) * 8.0];
    for (mode, name) in [
        (Tonemap::Aces, "aces"),
        (Tonemap::Reinhard, "reinhard"),
        (Tonemap::Clamp, "clamp"),
        (Tonemap::Filmic, "filmic"),
        (Tonemap::Neutral, "neutral"),
    ] {
        for ev in [0.0_f32, 1.0] {
            let img = render(
                &mut b,
                &p,
                Some(&with(|s| {
                    s.tonemap = mode;
                    s.exposure_ev = ev;
                })),
            );
            if ev == 0.0 {
                save_png(
                    &format!("{OUT}/tonemap_{name}.png"),
                    W as u32,
                    W as u32,
                    &img,
                );
            }
            let got = px(&img, W, W / 2, W / 2);
            let k = ev.exp2();
            let want = tonemap_rgb([radiance[0] * k, radiance[1] * k, radiance[2] * k], mode);
            for ch in 0..3 {
                let w = encode(want[ch]);
                assert!(
                    (f32::from(got[ch]) - w).abs() <= 3.0,
                    "{name} ev {ev} channel {ch}: gpu {} cpu {w}",
                    got[ch]
                );
            }
        }
    }
}

#[test]
fn an_inactive_grade_leaves_the_frame_bit_identical_and_runs_no_grade_pass() {
    let Some(mut b) = hardware(W as u32, W as u32) else {
        return;
    };
    let p = scene(&mut b);
    let plain = render(&mut b, &p, Some(&post()));
    let inactive = render(
        &mut b,
        &p,
        Some(&with(|s| {
            s.grade = GradeSettings {
                lut: Some(ColorLut::identity(8)),
                lut_strength: 0.0,
                ..GradeSettings::default()
            };
        })),
    );
    assert_eq!(plain, inactive);
}

#[test]
fn an_identity_lut_is_invisible_and_a_swap_lut_swaps_channels() {
    let Some(mut b) = hardware(W as u32, W as u32) else {
        return;
    };
    let p = scene(&mut b);
    let plain = render(&mut b, &p, Some(&post()));
    let id = render(
        &mut b,
        &p,
        Some(&with(|s| {
            s.grade.lut = Some(ColorLut::identity(33));
        })),
    );
    assert!(
        max_diff(&plain, &id) <= 2,
        "identity LUT drift {}",
        max_diff(&plain, &id)
    );
    // A LUT that swaps red and blue.
    let mut swap = ColorLut::identity(17);
    for e in &mut swap.data {
        e.swap(0, 2);
    }
    let swapped = render(&mut b, &p, Some(&with(|s| s.grade.lut = Some(swap))));
    save_png(
        &format!("{OUT}/grade_lut_swap.png"),
        W as u32,
        W as u32,
        &swapped,
    );
    let (a, c) = (px(&plain, W, W / 2, W / 2), px(&swapped, W, W / 2, W / 2));
    assert!(
        a[0].abs_diff(c[2]) <= 3 && a[2].abs_diff(c[0]) <= 3,
        "{a:?} {c:?}"
    );
    assert!(
        a[0].abs_diff(a[2]) > 40,
        "the probe colour must not be grey"
    );
}

#[test]
fn the_vignette_darkens_the_corners_like_its_reference() {
    let Some(mut b) = hardware(W as u32, W as u32) else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    let mesh = quad(&mut b, -1.0, -1.0, 1.0, 1.0, 0.5);
    let p = packet(
        vec![draw(
            pipe,
            mesh,
            engine_render::Mat4::IDENTITY,
            [0.6, 0.6, 0.6, 1.0],
        )],
        0,
    );
    let plain = render(&mut b, &p, Some(&post()));
    let g = GradeSettings {
        vignette: 0.8,
        vignette_radius: 0.4,
        ..GradeSettings::default()
    };
    let v = render(&mut b, &p, Some(&with(|s| s.grade = g.clone())));
    save_png(&format!("{OUT}/grade_vignette.png"), W as u32, W as u32, &v);
    assert_eq!(
        px(&plain, W, W / 2, W / 2)[0],
        px(&v, W, W / 2, W / 2)[0],
        "centre untouched"
    );
    for (x, y) in [(2usize, 2usize), (W - 3, 3), (10, 40), (W / 2, 3)] {
        let base = decode(px(&plain, W, x, y)[0]);
        let uv = [(x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / W as f32];
        let want = encode(g.apply([base; 3], uv)[0]);
        let got = f32::from(px(&v, W, x, y)[0]);
        assert!((got - want).abs() <= 3.0, "({x},{y}) gpu {got} cpu {want}");
    }
}
