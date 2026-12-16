//! The finishing chain (Phase 27, GRADE-01): the extra tone-map operators, the 3D LUT and the
//! vignette against their CPU references on a lit quad. The grain and aberration tests run on the software adapter too (no
//! compute is involved); a machine with no adapter at all skips.

mod support;

use engine_render::{ColorLut, GradeSettings, PostSettings, Tonemap, tonemap_rgb};
use support::*;

const W: usize = 96;
/// Where the pictures for the human eye go (never a checked-in path).
const OUT: &str = env!("CARGO_TARGET_TMPDIR");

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

/// The whole frame through the CPU reference of the grade pass (`GradeSettings::apply_image` on
/// the decoded plain frame) against the GPU frame, channel by channel.
fn compare_with_reference(b: &mut engine_render_wgpu::WgpuBackend, g: &GradeSettings, name: &str) {
    let p = scene(b);
    let plain = render(b, &p, Some(&post()));
    let got = render(b, &p, Some(&with(|s| s.grade = g.clone())));
    save_png(&format!("{OUT}/{name}.png"), W as u32, W as u32, &got);
    let lin: Vec<[f32; 3]> = (0..W * W)
        .map(|i| {
            let c = px(&plain, W, i % W, i / W);
            [decode(c[0]), decode(c[1]), decode(c[2])]
        })
        .collect();
    let want = g.apply_image(&lin, W, W);
    let mut worst = 0.0_f32;
    for (i, w) in want.iter().enumerate() {
        let c = px(&got, W, i % W, i / W);
        for ch in 0..3 {
            worst = worst.max((f32::from(c[ch]) - encode(w[ch])).abs());
        }
    }
    assert!(worst <= 3.0, "{name}: worst channel difference {worst}");
    assert!(max_diff(&plain, &got) > 3, "{name} changed nothing");
}

#[test]
fn film_grain_matches_its_reference_and_is_deterministic() {
    let Some(mut b) = any_or_skip(W as u32, W as u32, "film_grain") else {
        return;
    };
    let g = GradeSettings {
        grain: 0.25,
        grain_seed: 7,
        ..GradeSettings::default()
    };
    compare_with_reference(&mut b, &g, "grade_grain");
    // The same seed gives the same frame, another seed another.
    let p = scene(&mut b);
    let a = render(&mut b, &p, Some(&with(|s| s.grade = g.clone())));
    let a2 = render(&mut b, &p, Some(&with(|s| s.grade = g.clone())));
    let other = GradeSettings { grain_seed: 8, ..g };
    let c = render(&mut b, &p, Some(&with(|s| s.grade = other)));
    assert_eq!(a, a2);
    assert_ne!(a, c);
}

#[test]
fn chromatic_aberration_matches_its_reference() {
    let Some(mut b) = any_or_skip(W as u32, W as u32, "chromatic") else {
        return;
    };
    let g = GradeSettings {
        chromatic: 0.04,
        ..GradeSettings::default()
    };
    compare_with_reference(&mut b, &g, "grade_chromatic");
}

#[test]
fn every_grade_effect_together_matches_its_reference() {
    let Some(mut b) = any_or_skip(W as u32, W as u32, "all") else {
        return;
    };
    let g = GradeSettings {
        vignette: 0.5,
        vignette_radius: 0.4,
        grain: 0.1,
        grain_seed: 3,
        chromatic: 0.02,
        ..GradeSettings::default()
    };
    compare_with_reference(&mut b, &g, "grade_all");
}

/// Depth of field (v1.21): a wide quad at raw depth 0.5 and a nearer small one at 0.8 over a
/// background at infinity, focused on the small quad. The whole frame through the CPU reference
/// (`DepthOfField::apply_image` on the decoded plain frame and the known depth image) against the
/// GPU frame; the in-focus quad must stay sharp.
/// Without an adapter `any_or_skip` prints `SKIP depth_of_field`.
#[test]
fn depth_of_field_matches_its_reference_and_keeps_the_focus_sharp() {
    let Some(mut b) = any_or_skip(W as u32, W as u32, "depth_of_field") else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    let far = quad(&mut b, -0.8, -0.8, 0.8, 0.8, 0.5);
    let near = quad(&mut b, -0.2, -0.3, 0.3, 0.2, 0.8);
    let p = packet(
        vec![
            draw(
                pipe,
                far,
                engine_render::Mat4::IDENTITY,
                [0.9, 0.5, 0.2, 1.0],
            ),
            draw(
                pipe,
                near,
                engine_render::Mat4::IDENTITY,
                [0.2, 0.6, 0.9, 1.0],
            ),
        ],
        0,
    );
    let z_near = post().z_near;
    let dof = engine_render::DepthOfField {
        focus_m: z_near / 0.8,
        radius_px: 8.0,
    };
    let plain = render(&mut b, &p, Some(&post()));
    let got = render(&mut b, &p, Some(&with(|s| s.dof = Some(dof))));
    save_png(&format!("{OUT}/dof.png"), W as u32, W as u32, &got);
    // The depth image: pixel centres inside each quad's rectangle (NDC to pixels).
    let inside = |x: usize, y: usize, lo: f32, hi: f32, ylo: f32, yhi: f32| {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        cx > lo && cx < hi && cy > ylo && cy < yhi
    };
    let scale = W as f32 / 2.0;
    let depth: Vec<f32> = (0..W * W)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            if inside(x, y, 0.8 * scale, 1.3 * scale, 0.8 * scale, 1.3 * scale) {
                0.8
            } else if inside(x, y, 0.2 * scale, 1.8 * scale, 0.2 * scale, 1.8 * scale) {
                0.5
            } else {
                0.0
            }
        })
        .collect();
    let lin: Vec<[f32; 3]> = (0..W * W)
        .map(|i| {
            let c = px(&plain, W, i % W, i / W);
            [decode(c[0]), decode(c[1]), decode(c[2])]
        })
        .collect();
    let want = dof.apply_image(&lin, &depth, W, W, z_near);
    let mut worst = (0.0_f32, 0);
    for (i, w) in want.iter().enumerate() {
        let c = px(&got, W, i % W, i / W);
        for ch in 0..3 {
            let d = (f32::from(c[ch]) - encode(w[ch])).abs();
            if d > worst.0 {
                worst = (d, i);
            }
        }
    }
    let (wi, wp) = (worst.1, worst.1);
    println!(
        "worst {} at ({}, {}): gpu {:?} cpu {:?} plain {:?} depth {}",
        worst.0,
        wi % W,
        wp / W,
        px(&got, W, wi % W, wi / W),
        want[wi],
        px(&plain, W, wi % W, wi / W),
        depth[wi]
    );
    assert!(worst.0 <= 3.0, "worst channel difference {}", worst.0);
    assert!(max_diff(&plain, &got) > 20, "the blur changed the frame");
    // The centre of the focused quad is untouched.
    assert_eq!(px(&got, W, W / 2, W / 2), px(&plain, W, W / 2, W / 2));
}
