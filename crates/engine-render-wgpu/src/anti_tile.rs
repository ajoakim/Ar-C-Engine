//! Parity of the anti-tiling maths (v1.37, ADR-0150): `anti_tile.wgsl` run as a compute kernel over a
//! grid of uv against the CPU twins in `engine_render` (`hex_tile`, `hex_offset`, `macro_mask`,
//! `macro_gain`), and the check that the lit shader embeds the same text.

use engine_render::{hex_tile, macro_gain, macro_mask};

fn kernel(body: &str) -> String {
    format!(
        "{}
@group(0) @binding(0) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
  if (gid.x < arrayLength(&inp)) {{
    let uv = inp[gid.x].xy;
    let t = hex_tile(uv);
    {body}
  }}
}}",
        include_str!("shaders/anti_tile.wgsl")
    )
}

/// Points over 60 by 60 texture repeats, off the lattice lines.
fn grid() -> Vec<[f32; 4]> {
    let mut v = Vec::new();
    for i in 0..60 {
        for j in 0..60 {
            v.push([i as f32 * 1.0137 - 17.3, j as f32 * 0.9871 + 3.1, 0.0, 0.0]);
        }
    }
    v
}

#[test]
fn the_anti_tiling_maths_matches_its_twins() {
    let input = grid();
    for software in [false, true] {
        let Some((device, queue, name)) = crate::test_util::device(software) else {
            println!("SKIP anti-tiling ({software}): no adapter");
            continue;
        };
        let run =
            |body: &str| crate::cloud_shape::run_kernel(&device, &queue, &kernel(body), &input);
        let weights = run("out[gid.x] = vec4<f32>(t.w, macro_mask(uv));");
        let offsets = run("out[gid.x] = vec4<f32>(t.o0, t.o1);");
        let last = run("out[gid.x] = vec4<f32>(t.o2, macro_gain(macro_mask(uv), 0.7), 0.0);");
        let (mut worst_w, mut worst_o, mut worst_m) = (0.0_f32, 0.0_f32, 0.0_f32);
        for (k, v) in input.iter().enumerate() {
            let t = hex_tile([v[0], v[1]]);
            for (c, w) in t.weights.iter().enumerate() {
                worst_w = worst_w.max((w - weights[k][c]).abs());
            }
            worst_m = worst_m
                .max((macro_mask([v[0], v[1]]) - weights[k][3]).abs())
                .max((macro_gain(macro_mask([v[0], v[1]]), 0.7) - last[k][2]).abs());
            for (c, want) in [t.offsets[0], t.offsets[1]].iter().flatten().enumerate() {
                worst_o = worst_o.max((want - offsets[k][c]).abs());
            }
            for (c, o) in t.offsets[2].iter().enumerate() {
                worst_o = worst_o.max((o - last[k][c]).abs());
            }
        }
        println!(
            "anti-tiling on {name}: weights {worst_w:e}, offsets {worst_o:e}, mask {worst_m:e} over {} points",
            input.len()
        );
        assert!(
            worst_o == 0.0,
            "{name}: the hash is integer maths, offsets {worst_o}"
        );
        assert!(
            // Weights are a ratio of seventh powers: GPU division and fused multiply-adds leave about
            // 1e-4 (a quarter of one 8-bit step), the hash and the offsets are exact.
            worst_w < 5e-4 && worst_m < 1e-4,
            "{name}: {worst_w} {worst_m}"
        );
    }
}

#[test]
fn the_lit_shader_embeds_the_anti_tiling_text() {
    assert!(
        crate::pipeline::SHADER_LIT_TEXTURED.contains(include_str!("shaders/anti_tile.wgsl")),
        "lit_textured.wgsl must contain anti_tile.wgsl verbatim"
    );
}
