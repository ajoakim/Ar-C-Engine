//! Temporal anti-aliasing (Phase 27, TAA-01, TAA-02, TAA-04): a sub-pixel edge converges towards
//! its coverage, a trail left by a moved object is rejected in one frame, and the history is
//! dropped on a reset. Hardware adapters only.

mod support;

use engine_render::{Mat4, PostSettings, TaaSettings, Tonemap};
use engine_render_wgpu::WgpuBackend;
use support::*;

const N: usize = 64;
fn depth() -> Mat4 {
    Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.5))
}

/// Where the pictures for the human eye go (never a checked-in path).
const OUT: &str = env!("CARGO_TARGET_TMPDIR");

fn settings(taa: bool, frame: u64, reset: bool) -> PostSettings {
    let mut p = post();
    p.tonemap = Tonemap::Clamp;
    // A clip-space scene: identity reprojection means zero motion for static geometry.
    p.inv_view_proj = Mat4::IDENTITY;
    p.prev_view_proj = Mat4::IDENTITY;
    p.taa = taa.then(TaaSettings::default);
    p.frame_index = frame;
    p.history_reset = reset;
    p
}

fn frame(
    b: &mut WgpuBackend,
    d: Vec<engine_render::DrawCommand>,
    taa: bool,
    i: u64,
    reset: bool,
) -> Vec<u8> {
    render(b, &packet(d, i), Some(&settings(taa, i, reset)))
}

fn coverage(img: &[u8], x: usize) -> f32 {
    let (bg, fg) = (decode(px(img, N, 5, 32)[0]), decode(px(img, N, 50, 32)[0]));
    (decode(px(img, N, x, 32)[0]) - bg) / (fg - bg)
}

#[test]
fn a_sub_pixel_edge_converges_towards_its_coverage() {
    let Some(mut b) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    // The edge sits 30.6 pixels from the left: pixel 30 is 40 percent covered.
    let x0 = 30.6 / 32.0 - 1.0;
    let q = quad(&mut b, x0, -1.0, 1.0, 1.0, 0.0);
    let d = || vec![draw(pipe, q, depth(), [0.8, 0.8, 0.8, 1.0])];
    let off = frame(&mut b, d(), false, 0, false);
    let mut last = Vec::new();
    for i in 0..40 {
        last = frame(&mut b, d(), true, i, false);
    }
    save_png(&format!("{OUT}/taa_edge_off.png"), N as u32, N as u32, &off);
    save_png(&format!("{OUT}/taa_edge_on.png"), N as u32, N as u32, &last);
    let (e_off, e_on) = (
        (coverage(&off, 30) - 0.4).abs(),
        (coverage(&last, 30) - 0.4).abs(),
    );
    println!("edge coverage error: off {e_off:.3}, taa {e_on:.3}");
    assert!(e_on < 0.15, "taa error {e_on}");
    assert!(e_on < e_off, "taa {e_on} should beat no taa {e_off}");
}

#[test]
fn a_trail_behind_a_moved_object_is_rejected_and_a_reset_drops_the_history() {
    let Some(mut b) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    let red = quad(&mut b, -0.8, -0.3, -0.2, 0.3, 0.0);
    let moved = quad(&mut b, 0.2, -0.3, 0.8, 0.3, 0.0);
    let col = [0.9, 0.1, 0.1, 1.0];
    for i in 0..6 {
        frame(&mut b, vec![draw(pipe, red, depth(), col)], true, i, false);
    }
    // The object jumps; the old place must show the background at once, not a red ghost.
    let img = frame(
        &mut b,
        vec![draw(pipe, moved, depth(), col)],
        true,
        6,
        false,
    );
    save_png(
        &format!("{OUT}/taa_ghost_rejected.png"),
        N as u32,
        N as u32,
        &img,
    );
    let old = px(&img, N, 16, 32);
    let bg = px(&img, N, 32, 8);
    println!("old place {old:?} background {bg:?}");
    assert!(
        (decode(old[0]) - decode(bg[0])).abs() < 0.05,
        "ghost {old:?} vs background {bg:?}"
    );
    // A reset equals a fresh backend's first frame.
    let a = frame(&mut b, vec![draw(pipe, moved, depth(), col)], true, 7, true);
    let Some(mut fresh) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe2 = lit_pipeline(&mut fresh);
    let moved2 = quad(&mut fresh, 0.2, -0.3, 0.8, 0.3, 0.0);
    let f = frame(
        &mut fresh,
        vec![draw(pipe2, moved2, depth(), col)],
        true,
        7,
        false,
    );
    assert_eq!(a, f, "a reset frame must equal a history-less frame");
}

fn rotated(a: f32) -> Mat4 {
    Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.5)) * Mat4::from_rotation_z(a)
}

/// A rotated rectangle on black, `frames` frames at `scale` (0 = TAA off) on an `n` pixel image.
fn shape(n: u32, scale: f32, frames: u64) -> Vec<u8> {
    let Some(mut b) = hardware(n, n) else {
        return Vec::new();
    };
    let pipe = lit_pipeline(&mut b);
    let q = quad(&mut b, -0.6, -0.35, 0.6, 0.35, 0.0);
    let mut img = Vec::new();
    for i in 0..frames {
        let mut p = settings(scale > 0.0, i, false);
        if scale > 0.0 {
            p.taa = Some(TaaSettings {
                render_scale: scale,
                ..TaaSettings::default()
            });
        }
        let d = vec![draw(pipe, q, rotated(0.4), [0.9, 0.9, 0.9, 1.0])];
        img = render(&mut b, &packet(d, i), Some(&p));
    }
    img
}

/// The image `small` (`m` pixels square) stretched bilinearly to `n` pixels: what a plain
/// upscale of the aliased low-resolution render gives.
fn stretched(small: &[u8], m: usize, n: usize) -> Vec<f32> {
    let at = |x: usize, y: usize| decode(px(small, m, x.min(m - 1), y.min(m - 1))[0]);
    (0..n * n)
        .map(|k| {
            let fx = ((k % n) as f32 + 0.5) * m as f32 / n as f32 - 0.5;
            let fy = ((k / n) as f32 + 0.5) * m as f32 / n as f32 - 0.5;
            let (x0, y0) = (fx.floor().max(0.0), fy.floor().max(0.0));
            let (tx, ty) = ((fx - x0).clamp(0.0, 1.0), (fy - y0).clamp(0.0, 1.0));
            let (x0, y0) = (x0 as usize, y0 as usize);
            let top = at(x0, y0) * (1.0 - tx) + at(x0 + 1, y0) * tx;
            let bot = at(x0, y0 + 1) * (1.0 - tx) + at(x0 + 1, y0 + 1) * tx;
            top * (1.0 - ty) + bot * ty
        })
        .collect()
}

fn error_f(img: &[f32], reference: &[f32]) -> f32 {
    img.iter()
        .zip(reference)
        .map(|(a, b)| (a - b).abs())
        .sum::<f32>()
        / img.len() as f32
}

fn error_vs(img: &[u8], reference: &[f32], n: usize) -> f32 {
    let mut e = 0.0;
    for y in 0..n {
        for x in 0..n {
            e += (decode(px(img, n, x, y)[0]) - reference[y * n + x]).abs();
        }
    }
    e / (n * n) as f32
}

#[test]
fn the_upscaler_reconstructs_edges_from_a_smaller_render() {
    let n = 64usize;
    let big = shape(n as u32 * 4, 0.0, 1);
    if big.is_empty() {
        return;
    }
    // A 4x supersampled reference, box filtered down to the display size.
    let nb = n * 4;
    let reference: Vec<f32> = (0..n * n)
        .map(|k| {
            let (x, y) = (k % n, k / n);
            let mut s = 0.0;
            for j in 0..4 {
                for i in 0..4 {
                    s += decode(px(&big, nb, x * 4 + i, y * 4 + j)[0]);
                }
            }
            s / 16.0
        })
        .collect();
    let aliased = shape(n as u32, 0.0, 1);
    let native = shape(n as u32, 1.0, 48);
    let s07 = shape(n as u32, 0.7, 64);
    let s05 = shape(n as u32, 0.5, 64);
    let plain = |scale: f32| {
        let m = (n as f32 * scale).ceil() as usize;
        error_f(&stretched(&shape(m as u32, 0.0, 1), m, n), &reference)
    };
    let (p07, p05) = (plain(0.7), plain(0.5));
    let (e_al, e_nat, e_07, e_05) = (
        error_vs(&aliased, &reference, n),
        error_vs(&native, &reference, n),
        error_vs(&s07, &reference, n),
        error_vs(&s05, &reference, n),
    );
    println!(
        "error vs 4x reference: aliased {e_al:.4} native taa {e_nat:.4} | 0.7 taa {e_07:.4} plain {p07:.4} | 0.5 taa {e_05:.4} plain {p05:.4}"
    );
    for (name, img) in [
        ("aliased", &aliased),
        ("native", &native),
        ("s07", &s07),
        ("s05", &s05),
    ] {
        save_png(&format!("{OUT}/taa_up_{name}.png"), n as u32, n as u32, img);
    }
    assert!(e_nat < e_al, "native taa {e_nat} vs aliased {e_al}");
    assert!(
        e_07 < p07 && e_05 < p05,
        "taa upscale {e_07} {e_05} vs plain stretch {p07} {p05}"
    );
}

#[test]
fn a_render_scale_change_drops_the_history_and_taa_composes_with_the_grade() {
    let Some(mut b) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    let q = quad(&mut b, -0.6, -0.35, 0.6, 0.35, 0.0);
    let d = || vec![draw(pipe, q, rotated(0.4), [0.9, 0.9, 0.9, 1.0])];
    let at = |scale: f32, i: u64| {
        let mut p = settings(true, i, false);
        p.taa = Some(TaaSettings {
            render_scale: scale,
            ..TaaSettings::default()
        });
        p
    };
    for i in 0..4 {
        render(&mut b, &packet(d(), i), Some(&at(1.0, i)));
    }
    let switched = render(&mut b, &packet(d(), 4), Some(&at(0.5, 4)));
    let Some(mut fresh) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe2 = lit_pipeline(&mut fresh);
    let q2 = quad(&mut fresh, -0.6, -0.35, 0.6, 0.35, 0.0);
    let d2 = vec![draw(pipe2, q2, rotated(0.4), [0.9, 0.9, 0.9, 1.0])];
    let first = render(&mut fresh, &packet(d2, 4), Some(&at(0.5, 4)));
    assert_eq!(switched, first, "a scale change must start from no history");
    // With a grade after the TAA the chain still runs and the vignette darkens the corners.
    let mut p = at(0.7, 5);
    p.grade.vignette = 0.8;
    let img = render(&mut b, &packet(d(), 5), Some(&p));
    let mid = decode(px(&img, N, 32, 32)[0]);
    assert!(mid > 0.5, "centre {mid}");
}

#[test]
fn a_moving_draw_gets_its_own_motion_vectors_without_disturbing_the_frame() {
    use engine_render::{DrawMotion, RenderBackend};
    let Some(mut b) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    let q = quad(&mut b, -0.5, -0.4, 0.0, 0.4, 0.0);
    let shift = |i: u64| Mat4::from_translation(glam::Vec3::new(0.2 / 32.0 * i as f32, 0.0, 0.5));
    let mut img = Vec::new();
    for i in 0..24u64 {
        b.set_motion(&[DrawMotion {
            draw_index: 0,
            prev_mvp: shift(i.saturating_sub(1)),
        }]);
        let d = vec![draw(pipe, q, shift(i), [0.9, 0.9, 0.9, 1.0])];
        img = render(&mut b, &packet(d, i), Some(&settings(true, i, false)));
    }
    save_png(&format!("{OUT}/taa_moving.png"), N as u32, N as u32, &img);
    // The quad now spans about x = -0.5 + 0.14 to 0.14: its middle is lit, far left and right are dark.
    assert!(decode(px(&img, N, 28, 32)[0]) > 0.5);
    assert!(decode(px(&img, N, 3, 32)[0]) < 0.01);
    assert!(decode(px(&img, N, 60, 32)[0]) < 0.01);
}

#[test]
fn a_scripted_sub_pixel_pan_keeps_the_edge_coverage_with_taa() {
    let Some(mut b) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    // The camera pans right by 0.2 pixel per frame: the scene moves left, and the previous
    // clip position of a point is its current one plus the step.
    let step = 0.2 / 32.0;
    let q = quad(&mut b, 30.6 / 32.0 - 1.0, -1.0, 1.0, 1.0, 0.0);
    let (mut on, mut off) = (Vec::new(), Vec::new());
    for i in 0..26u64 {
        let mvp = Mat4::from_translation(glam::Vec3::new(-step * i as f32, 0.0, 0.5));
        let d = vec![draw(pipe, q, mvp, [0.8, 0.8, 0.8, 1.0])];
        let mut p = settings(true, i, false);
        p.prev_view_proj = Mat4::from_translation(glam::Vec3::new(step, 0.0, 0.0));
        on = render(&mut b, &packet(d.clone(), i), Some(&p));
        if i == 25 {
            off = render(&mut b, &packet(d, i), Some(&settings(false, i, false)));
        }
    }
    save_png(&format!("{OUT}/taa_pan_on.png"), N as u32, N as u32, &on);
    // The edge is now at 25.6 pixels: pixel 25 is 40 percent covered.
    let (e_on, e_off) = (
        (coverage(&on, 25) - 0.4).abs(),
        (coverage(&off, 25) - 0.4).abs(),
    );
    println!("pan edge coverage error: off {e_off:.3}, taa {e_on:.3}");
    assert!(e_on < 0.2 && e_on < e_off, "taa {e_on} vs off {e_off}");
}

#[test]
fn oit_composes_with_taa() {
    use engine_render::{OitSettings, RenderBackend};
    let Some(mut b) = hardware(N as u32, N as u32) else {
        return;
    };
    let pipe = lit_pipeline(&mut b);
    let wall = quad(&mut b, -1.0, -1.0, 1.0, 1.0, 0.0);
    let glass = quad(&mut b, -0.5, -0.5, 0.5, 0.5, 0.0);
    let mut img = Vec::new();
    for i in 0..8u64 {
        b.set_transparent(
            &[draw(pipe, glass, depth(), [0.1, 0.1, 0.9, 0.5])],
            &OitSettings { enabled: true },
        );
        let opaque = vec![draw(
            pipe,
            wall,
            Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.2)),
            [0.5, 0.5, 0.5, 1.0],
        )];
        img = render(&mut b, &packet(opaque, i), Some(&settings(true, i, false)));
    }
    save_png(&format!("{OUT}/taa_oit.png"), N as u32, N as u32, &img);
    let inside = px(&img, N, 32, 32);
    let outside = px(&img, N, 4, 4);
    assert!(inside[2] > inside[0], "glass tints blue: {inside:?}");
    assert!(outside[0] > 0, "wall visible: {outside:?}");
}
