//! Parity of the close-range detail maths (v1.44, ADR-0157): `detail.wgsl` (after `anti_tile.wgsl`,
//! whose value noise it reads) run as a compute kernel over a grid of positions in metres against
//! the CPU twins in `engine_render`, and the check that the lit shader embeds the same text.

use engine_render::{detail_fade, detail_gain, detail_height, detail_slope};

fn kernel(body: &str) -> String {
    format!(
        "{}
{}
@group(0) @binding(0) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
  if (gid.x < arrayLength(&inp)) {{
    let p = inp[gid.x].xy;
    let d = inp[gid.x].z;
    {body}
  }}
}}",
        include_str!("shaders/anti_tile.wgsl"),
        include_str!("shaders/detail.wgsl")
    )
}

/// Points over 8 by 8 metres, off the lattice lines, with a distance 0 to 12 m in the third slot.
fn grid() -> Vec<[f32; 4]> {
    let mut v = Vec::new();
    for i in 0..60 {
        for j in 0..60 {
            v.push([
                i as f32 * 0.1337 - 3.1,
                j as f32 * 0.1291 + 0.7,
                (i * 60 + j) as f32 * 12.0 / 3600.0,
                0.0,
            ]);
        }
    }
    v
}

#[test]
fn the_detail_maths_matches_its_twins() {
    let input = grid();
    for software in [false, true] {
        let Some((device, queue, name)) = crate::test_util::device(software) else {
            println!("SKIP detail ({software}): no adapter");
            continue;
        };
        let run =
            |body: &str| crate::cloud_shape::run_kernel(&device, &queue, &kernel(body), &input);
        let a =
            run("out[gid.x] = vec4<f32>(detail_height(p), detail_gain(p), detail_fade(d), 0.0);");
        let b = run("out[gid.x] = vec4<f32>(detail_slope(p, 0.7), 0.0, 0.0);");
        let mut worst = 0.0_f32;
        for (k, v) in input.iter().enumerate() {
            let p = [v[0], v[1]];
            let s = detail_slope(p, 0.7);
            for (got, want) in [
                (a[k][0], detail_height(p)),
                (a[k][1], detail_gain(p)),
                (a[k][2], detail_fade(v[2])),
                (b[k][0], s[0]),
                (b[k][1], s[1]),
            ] {
                worst = worst.max((got - want).abs());
            }
        }
        println!(
            "detail on {name}: worst {worst:e} over {} points",
            input.len()
        );
        assert!(worst < 2e-4, "{name}: {worst}");
    }
}

#[test]
fn the_lit_shader_embeds_the_detail_text() {
    assert!(
        crate::pipeline::SHADER_LIT_TEXTURED.contains(include_str!("shaders/detail.wgsl")),
        "lit_textured.wgsl must contain detail.wgsl verbatim"
    );
}
