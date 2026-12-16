//! Weighted blended OIT (Phase 27, OIT-01, OIT-02): overlapping transparent quads at different
//! depths against the CPU resolve and the sorted `over` reference, draw-order independence, and
//! the depth test against an opaque occluder. Hardware adapters only.

mod support;

use engine_render::{
    DrawCommand, Mat4, MeshHandle, OitFragment, OitSettings, PipelineId, Tonemap, oit_composite,
    over_sorted,
};
use engine_render_wgpu::WgpuBackend;
use glam::Vec4;
use support::*;

const W: usize = 96;
/// Where the pictures for the human eye go (never a checked-in path).
const OUT: &str = env!("CARGO_TARGET_TMPDIR");

/// Clip-space mapping that keeps the quad's x and y as normalised device coordinates and gives it
/// the view depth `d` (the fragment's position.w is `1 / d`) and a reverse-Z depth of `0.1 / d`.
fn at_depth(d: f32) -> Mat4 {
    Mat4::from_cols(
        Vec4::new(d, 0.0, 0.0, 0.0),
        Vec4::new(0.0, d, 0.0, 0.0),
        Vec4::ZERO,
        Vec4::new(0.0, 0.0, 0.1, d),
    )
}

struct Layer {
    rect: [f32; 4],
    depth: f32,
    color: [f32; 4],
}

const LAYERS: [Layer; 3] = [
    Layer {
        rect: [-0.6, -0.4, 0.2, 0.4],
        depth: 20.0,
        color: [0.8, 0.1, 0.1, 0.5],
    },
    Layer {
        rect: [-0.3, -0.2, 0.5, 0.6],
        depth: 40.0,
        color: [0.1, 0.7, 0.1, 0.5],
    },
    Layer {
        rect: [-0.5, -0.6, 0.4, 0.2],
        depth: 80.0,
        color: [0.1, 0.1, 0.8, 0.5],
    },
];

fn setup(b: &mut WgpuBackend) -> (PipelineId, Vec<MeshHandle>, MeshHandle) {
    let pipe = lit_pipeline(b);
    let meshes = LAYERS
        .iter()
        .map(|l| quad(b, l.rect[0], l.rect[1], l.rect[2], l.rect[3], 0.0))
        .collect();
    let wall = quad(b, -1.0, -1.0, 1.0, 1.0, 0.0);
    (pipe, meshes, wall)
}

fn opaque_wall(pipe: PipelineId, wall: MeshHandle) -> DrawCommand {
    draw(pipe, wall, at_depth(200.0), [0.3, 0.3, 0.3, 1.0])
}

fn layer_draws(pipe: PipelineId, meshes: &[MeshHandle], order: &[usize]) -> Vec<DrawCommand> {
    order
        .iter()
        .map(|&i| draw(pipe, meshes[i], at_depth(LAYERS[i].depth), LAYERS[i].color))
        .collect()
}

fn settings() -> engine_render::PostSettings {
    let mut p = post();
    p.tonemap = Tonemap::Clamp;
    p
}

fn render_oit(
    b: &mut WgpuBackend,
    opaque: Vec<DrawCommand>,
    transparent: &[DrawCommand],
    on: bool,
) -> Vec<u8> {
    use engine_render::RenderBackend;
    let p = packet(opaque, 0);
    b.set_post(Some(&settings()));
    b.set_transparent(transparent, &OitSettings { enabled: on });
    b.submit(&p).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

/// The pixel of NDC `(x, y)`.
fn at(img: &[u8], x: f32, y: f32) -> [u8; 4] {
    let (px_, py) = ((x * 0.5 + 0.5) * W as f32, (0.5 - y * 0.5) * W as f32);
    px(img, W, px_ as usize, py as usize)
}

fn lin(c: [u8; 4]) -> [f32; 3] {
    [decode(c[0]), decode(c[1]), decode(c[2])]
}

fn covers(l: &Layer, x: f32, y: f32) -> bool {
    x >= l.rect[0] && x <= l.rect[2] && y >= l.rect[1] && y <= l.rect[3]
}

#[test]
fn overlapping_transparent_quads_match_the_cpu_resolve_and_approach_the_sorted_result() {
    let Some(mut b) = hardware(W as u32, W as u32) else {
        return;
    };
    let (pipe, meshes, wall) = setup(&mut b);
    // Radiance of each layer and of the wall from opaque renders (alpha 1 is exact).
    let radiance = |b: &mut WgpuBackend, i: usize| {
        let mut d = layer_draws(pipe, &meshes, &[i]);
        d[0].base_color[3] = 1.0;
        let img = render_oit(b, vec![opaque_wall(pipe, wall), d.remove(0)], &[], false);
        let l = &LAYERS[i];
        lin(at(
            &img,
            (l.rect[0] + l.rect[2]) * 0.5,
            (l.rect[1] + l.rect[3]) * 0.5,
        ))
    };
    let lit: Vec<[f32; 3]> = (0..3).map(|i| radiance(&mut b, i)).collect();
    let bg_img = render_oit(&mut b, vec![opaque_wall(pipe, wall)], &[], false);
    let bg = lin(at(&bg_img, 0.9, -0.9));
    let oit = render_oit(
        &mut b,
        vec![opaque_wall(pipe, wall)],
        &layer_draws(pipe, &meshes, &[0, 1, 2]),
        true,
    );
    save_png(&format!("{OUT}/oit_image.png"), W as u32, W as u32, &oit);
    // A CPU image of the same layers: the sorted reference and the weighted resolve.
    let mut sorted_img = vec![0u8; W * W * 4];
    let mut worst_cpu = 0.0_f32;
    let mut worst_sorted = 0.0_f32;
    for yy in 0..W {
        for xx in 0..W {
            let (nx, ny) = (
                (xx as f32 + 0.5) / W as f32 * 2.0 - 1.0,
                1.0 - (yy as f32 + 0.5) / W as f32 * 2.0,
            );
            let frags: Vec<OitFragment> = (0..3)
                .filter(|&i| covers(&LAYERS[i], nx, ny))
                .map(|i| OitFragment {
                    color: lit[i],
                    alpha: LAYERS[i].color[3],
                    view_z: LAYERS[i].depth,
                })
                .collect();
            let want = oit_composite(&frags, bg);
            let sorted = over_sorted(&frags, bg);
            let got = lin(px(&oit, W, xx, yy));
            // Skip the one-pixel border of each quad (rasterisation differs from the analytic edge).
            let edge = LAYERS.iter().any(|l| {
                let near = |a: f32, b: f32| (a - b).abs() < 3.0 / W as f32;
                (near(nx, l.rect[0]) || near(nx, l.rect[2]))
                    && ny > l.rect[1] - 0.05
                    && ny < l.rect[3] + 0.05
                    || (near(ny, l.rect[1]) || near(ny, l.rect[3]))
                        && nx > l.rect[0] - 0.05
                        && nx < l.rect[2] + 0.05
            });
            if !edge {
                let e = (0..3)
                    .map(|k| (encode(got[k]) - encode(want[k])).abs())
                    .fold(0.0, f32::max);
                worst_cpu = worst_cpu.max(e);
                let s = (0..3)
                    .map(|k| (encode(got[k]) - encode(sorted[k])).abs())
                    .fold(0.0, f32::max);
                worst_sorted = worst_sorted.max(s);
            }
            for k in 0..3 {
                sorted_img[(yy * W + xx) * 4 + k] = encode(sorted[k]).round() as u8;
            }
            sorted_img[(yy * W + xx) * 4 + 3] = 255;
        }
    }
    save_png(
        &format!("{OUT}/oit_sorted_reference.png"),
        W as u32,
        W as u32,
        &sorted_img,
    );
    println!(
        "worst error vs the CPU resolve {worst_cpu}, vs the sorted reference {worst_sorted} (of 255)"
    );
    assert!(
        worst_cpu <= 4.0,
        "GPU resolve differs from its CPU twin by {worst_cpu}"
    );
    // The documented approximation: the weights favour the near layers, so it stays near the sorted
    // result (the sorted blend of these three layers differs from an unweighted mean by far more).
    assert!(worst_sorted <= 60.0, "{worst_sorted}");
}

#[test]
fn the_draw_order_does_not_change_the_image() {
    let Some(mut b) = hardware(W as u32, W as u32) else {
        return;
    };
    let (pipe, meshes, wall) = setup(&mut b);
    let a = render_oit(
        &mut b,
        vec![opaque_wall(pipe, wall)],
        &layer_draws(pipe, &meshes, &[0, 1, 2]),
        true,
    );
    for order in [[2, 1, 0], [1, 2, 0], [0, 2, 1]] {
        let o = render_oit(
            &mut b,
            vec![opaque_wall(pipe, wall)],
            &layer_draws(pipe, &meshes, &order),
            true,
        );
        assert!(
            max_diff(&a, &o) <= 1,
            "order {order:?} differs by {}",
            max_diff(&a, &o)
        );
    }
}

#[test]
fn transparents_are_depth_tested_against_opaque_geometry_and_off_by_flag_is_unchanged() {
    let Some(mut b) = hardware(W as u32, W as u32) else {
        return;
    };
    let (pipe, meshes, wall) = setup(&mut b);
    // An opaque occluder between the green (d 40) and the blue (d 80) layer covering the left
    // half: there the blue layer must be hidden, the red and green still blend over the occluder.
    let occluder = quad(&mut b, -1.0, -1.0, 0.0, 1.0, 0.0);
    let occ = draw(pipe, occluder, at_depth(60.0), [0.9, 0.9, 0.2, 1.0]);
    let with = render_oit(
        &mut b,
        vec![opaque_wall(pipe, wall), occ.clone()],
        &layer_draws(pipe, &meshes, &[0, 1, 2]),
        true,
    );
    save_png(
        &format!("{OUT}/oit_depth_tested.png"),
        W as u32,
        W as u32,
        &with,
    );
    // Radiance of the occluder and the wall, then the CPU resolve of what each probe should see.
    let occ_only = render_oit(
        &mut b,
        vec![opaque_wall(pipe, wall), occ.clone()],
        &[],
        false,
    );
    let occ_lin = lin(at(&occ_only, -0.5, -0.8));
    let wall_lin = lin(at(&occ_only, 0.9, -0.9));
    let mut radiance = Vec::new();
    for (i, l) in LAYERS.iter().enumerate() {
        let mut d = layer_draws(pipe, &meshes, &[i]);
        d[0].base_color[3] = 1.0;
        let img = render_oit(
            &mut b,
            vec![opaque_wall(pipe, wall), d.remove(0)],
            &[],
            false,
        );
        radiance.push(lin(at(
            &img,
            (l.rect[0] + l.rect[2]) * 0.5,
            (l.rect[1] + l.rect[3]) * 0.5,
        )));
    }
    let frag = |i: usize| OitFragment {
        color: radiance[i],
        alpha: LAYERS[i].color[3],
        view_z: LAYERS[i].depth,
    };
    let close = |got: [u8; 4], want: [f32; 3]| {
        (0..3)
            .map(|k| (f32::from(got[k]) - encode(want[k])).abs())
            .fold(0.0, f32::max)
    };
    // Left of x = 0 the occluder hides the blue layer; right of it nothing does.
    let left_want = oit_composite(&[frag(0), frag(1)], occ_lin);
    let left_with_blue = oit_composite(&[frag(0), frag(1), frag(2)], occ_lin);
    let right_want = oit_composite(&[frag(0), frag(1), frag(2)], wall_lin);
    let right_without_blue = oit_composite(&[frag(0), frag(1)], wall_lin);
    let sep = |a: [f32; 3], b: [f32; 3]| {
        (0..3)
            .map(|k| (encode(a[k]) - encode(b[k])).abs())
            .fold(0.0, f32::max)
    };
    assert!(
        sep(left_want, left_with_blue) > 3.0 && sep(right_want, right_without_blue) > 3.0,
        "the probes must tell the blue layer apart: {} {}",
        sep(left_want, left_with_blue),
        sep(right_want, right_without_blue)
    );
    let (l, r) = (at(&with, -0.2, 0.0), at(&with, 0.15, -0.1));
    assert!(
        close(l, left_want) <= 3.0,
        "blue leaked through the occluder: {l:?} vs {left_want:?}"
    );
    assert!(
        close(r, right_want) <= 3.0,
        "blue missing where nothing occludes it: {r:?} vs {right_want:?}"
    );
    // Flag off: the transparent draws are ignored, the opaque frame is untouched.
    let off = render_oit(
        &mut b,
        vec![opaque_wall(pipe, wall), occ.clone()],
        &layer_draws(pipe, &meshes, &[0, 1, 2]),
        false,
    );
    let none = render_oit(&mut b, vec![opaque_wall(pipe, wall), occ], &[], true);
    assert_eq!(off, none);
}
