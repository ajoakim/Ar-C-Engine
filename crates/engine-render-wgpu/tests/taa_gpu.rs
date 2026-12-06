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

const OUT: &str = "C:/Users/Arpa/AppData/Local/Temp/claude/s/201196427002/scratchpad";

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
    let (bg, fg) = (decode(px(img, N, 5, 32)[0]), decode(px(img, N, 60, 32)[0]));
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
