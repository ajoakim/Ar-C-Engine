//! Parity of the wind sway maths (v1.30, ADR-0143): `wind.wgsl` run as a compute kernel over a grid of
//! vertices against the CPU twins in `engine_render` (`wind_weight`, `wind_offset`), and the check
//! that the lit shader embeds the same text.

use engine_render::{WindSettings, wind_offset, wind_weight, wind_weight_low};

const TIME_S: f32 = 41.7;
const AMP: f32 = 0.35;

fn ph() -> f32 {
    WindSettings::uniform_value(Some(&WindSettings { time_s: TIME_S })) - 1.0
}

fn kernel(weight: &str) -> String {
    format!(
        "{}
@group(0) @binding(0) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
  if (gid.x < arrayLength(&inp)) {{
    let v = inp[gid.x];
    let o = wind_offset(v.xyz, v.w, {:?}, {:?}, {weight}(v.y));
    out[gid.x] = vec4<f32>(o.x, o.z, {weight}(v.y), o.y);
  }}
}}",
        include_str!("shaders/wind.wgsl"),
        ph(),
        AMP
    )
}

/// Vertices of trees and tufts over a 40 m square, with phases over a few turns.
fn grid() -> Vec<[f32; 4]> {
    let mut v = Vec::new();
    for x in -5..=5 {
        for z in -5..=5 {
            for y in 0..=10 {
                // A tree 0 to 20 m tall, and a tuft of grass 0 to 0.6 m.
                for h in [y as f32 * 2.0, y as f32 * 0.06] {
                    v.push([
                        x as f32 * 4.0,
                        h,
                        z as f32 * 4.0,
                        (x * 7 + z * 3 + y) as f32 * 0.37,
                    ]);
                }
            }
        }
    }
    v
}

#[test]
fn the_wind_maths_matches_its_twins() {
    let input = grid();
    for software in [false, true] {
        let Some((device, queue, name)) = crate::test_util::device(software) else {
            println!("SKIP wind ({software}): no adapter");
            continue;
        };
        let (mut worst, mut worst_w) = (0.0_f32, 0.0_f32);
        // The tree weight and the ground-cover weight (v1.31), each against its twin.
        for (name_fn, twin) in [
            ("wind_weight", wind_weight as fn(f32) -> f32),
            ("wind_weight_low", wind_weight_low),
        ] {
            let got = crate::cloud_shape::run_kernel(&device, &queue, &kernel(name_fn), &input);
            for (v, g) in input.iter().zip(&got) {
                let w = twin(v[1]);
                let o = wind_offset([v[0], v[1], v[2]], v[3], ph(), AMP, w);
                worst = worst.max((o[0] - g[0]).abs()).max((o[2] - g[1]).abs());
                worst_w = worst_w.max((w - g[2]).abs());
                assert_eq!(g[3], 0.0, "no vertical sway");
            }
        }
        println!(
            "wind maths on {name}: worst {worst:e} (weight {worst_w:e}) over {} vertices",
            input.len()
        );
        assert!(
            worst < 2.0e-4 && worst_w < 1.0e-5,
            "{name}: {worst} {worst_w}"
        );
    }
}

#[test]
fn the_lit_shader_embeds_the_wind_text_and_reads_it_in_both_vertex_stages() {
    let lit = crate::pipeline::SHADER_LIT_TEXTURED;
    assert!(
        lit.contains(include_str!("shaders/wind.wgsl")),
        "lit_textured.wgsl must contain wind.wgsl verbatim"
    );
    assert_eq!(
        lit.matches("wind_offset(i.pos").count(),
        2,
        "vs_main and vs_instanced"
    );
}
