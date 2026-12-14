//! TXT-02: the GPU text pass against its CPU twin (ADR-0096). The frame is rendered once without
//! text and once with it; the second must equal the first with `rasterize_rgba8` applied, byte for
//! byte, including colours that go through the sRGB target (all 256 grey levels), clipping at the
//! edges, shadows and a batch larger than the first vertex buffer.

mod support;

use engine_render::{GlyphQuad, RenderBackend, TextBatch, TextRun, atlas_code, rasterize_rgba8};
use support::*;

const W: u32 = 160;
const H: u32 = 120;

fn run(
    text: &str,
    x: i32,
    y: i32,
    scale: u32,
    colour: [u8; 4],
    shadow: Option<[u8; 4]>,
) -> TextRun {
    TextRun {
        text: text.to_owned(),
        x,
        y,
        scale,
        colour,
        shadow,
    }
}

fn scene(b: &mut engine_render_wgpu::WgpuBackend) -> engine_render::FramePacket {
    let pipe = lit_pipeline(b);
    let mesh = quad(b, -0.9, -0.9, 0.9, 0.9, 0.5);
    packet(
        vec![draw(
            pipe,
            mesh,
            engine_render::Mat4::IDENTITY,
            [0.2, 0.5, 0.3, 1.0],
        )],
        0,
    )
}

fn frame(
    b: &mut engine_render_wgpu::WgpuBackend,
    p: &engine_render::FramePacket,
    t: &TextBatch,
) -> Vec<u8> {
    b.set_text(t);
    b.submit(p).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

fn check(b: &mut engine_render_wgpu::WgpuBackend, name: &str, batch: &TextBatch) -> Vec<u8> {
    let p = scene(b);
    let base = frame(b, &p, &TextBatch::default());
    let got = frame(b, &p, batch);
    let mut want = base.clone();
    let quads: Vec<GlyphQuad> = batch.quads();
    rasterize_rgba8(&quads, W, H, &mut want);
    assert_ne!(base, want, "{name}: the control draws something");
    let bad = got.iter().zip(&want).filter(|(a, b)| a != b).count();
    assert_eq!(bad, 0, "{name}: {bad} bytes differ from the CPU twin");
    got
}

#[test]
fn text_matches_the_cpu_twin_byte_for_byte() {
    let Some(mut b) = any_or_skip(W, H, "text_gpu") else {
        return;
    };
    let batch = TextBatch {
        runs: vec![
            run("POWER 100%", 4, 4, 1, [255, 255, 255, 255], None),
            run(
                "3.4 m/s",
                4,
                20,
                2,
                [250, 220, 40, 255],
                Some([0, 0, 0, 255]),
            ),
            run(
                "0123456789",
                4,
                44,
                3,
                [200, 30, 30, 255],
                Some([20, 20, 20, 255]),
            ),
            // Clipped on the right and bottom, and on the left and top.
            run("CLIPPED", 120, 100, 4, [10, 240, 240, 255], None),
            run("clipped", -12, -5, 3, [240, 10, 240, 255], None),
            run(
                "scale 5",
                4,
                80,
                5,
                [255, 255, 255, 255],
                Some([0, 0, 0, 255]),
            ),
        ],
    };
    let img = check(&mut b, "mixed", &batch);
    save_png(
        &format!("{}/text_gpu_mixed.png", env!("CARGO_TARGET_TMPDIR")),
        W,
        H,
        &img,
    );
}

#[test]
fn every_grey_level_survives_the_srgb_target_and_a_big_batch_grows_the_buffer() {
    let Some(mut b) = any_or_skip(W, H, "text_gpu_greys") else {
        return;
    };
    // 256 greys as one-glyph runs on a 16 x 16 grid of 8 x 7 cells.
    let mut runs: Vec<TextRun> = (0..=255u8)
        .map(|g| {
            let (cx, cy) = (i32::from(g % 16), i32::from(g / 16));
            run("8", 2 + cx * 9, 2 + cy * 8, 1, [g, g, g, 255], None)
        })
        .collect();
    // More than the 256 quads the buffer starts with.
    runs.extend((0..40).map(|i| run("WWWWWWWWWW", 2, 2 + i * 2, 1, [255, 0, 0, 255], None)));
    let batch = TextBatch { runs };
    assert!(batch.quads().len() > 256 + 100);
    check(&mut b, "greys", &batch);
}

#[test]
fn no_text_draws_nothing_and_a_missing_glyph_is_a_question_mark() {
    let Some(mut b) = any_or_skip(W, H, "text_gpu_empty") else {
        return;
    };
    let p = scene(&mut b);
    let a = frame(&mut b, &p, &TextBatch::default());
    let again = frame(&mut b, &p, &TextBatch::default());
    assert_eq!(a, again);
    assert_eq!(atlas_code('\u{e9}'), b'?');
    let t = TextBatch {
        runs: vec![run("\u{e9}", 10, 10, 4, [255, 255, 255, 255], None)],
    };
    let q = TextBatch {
        runs: vec![run("?", 10, 10, 4, [255, 255, 255, 255], None)],
    };
    assert_eq!(frame(&mut b, &p, &t), frame(&mut b, &p, &q));
}
