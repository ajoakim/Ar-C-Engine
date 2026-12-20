//! Parity of the ground cloud shadow maths (v1.29, ADR-0142): `cloud_shadow.wgsl` run as a compute
//! kernel over a grid of points and optical depths against the CPU twins in `engine_render`
//! (`cloud_shadow_uv`, `cloud_shadow_edge`, `cloud_shadow_transmit`, `cloud_shadow_ambient`), and the check that the forward
//! lit shader embeds the same text as the mask pass.

use engine_render::{
    CLOUD_SHADOW_FLOOR, cloud_shadow_ambient, cloud_shadow_basis, cloud_shadow_edge,
    cloud_shadow_transmit, cloud_shadow_uv,
};

const SUN: [f32; 3] = [0.6, 0.64, 0.48];
const INV_EXTENT: f32 = 1.0 / 6000.0;

fn kernel(ambient: bool) -> String {
    let (e1, e2) = cloud_shadow_basis(SUN);
    format!(
        "{}
@group(0) @binding(0) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {{
  if (gid.x < arrayLength(&inp)) {{
    let v = inp[gid.x];
    let uv = cloud_shadow_uv(v.xyz, vec3<f32>({:?}, {:?}, {:?}), vec3<f32>({:?}, {:?}, {:?}), {:?});
    out[gid.x] = vec4<f32>(uv.x, uv.y, cloud_shadow_edge(uv), {});
  }}
}}",
        include_str!("shaders/cloud_shadow.wgsl"),
        e1[0],
        e1[1],
        e1[2],
        e2[0],
        e2[1],
        e2[2],
        INV_EXTENT,
        if ambient {
            "cloud_shadow_ambient(cloud_shadow_transmit(v.w))"
        } else {
            "cloud_shadow_transmit(v.w)"
        }
    )
}

/// Points over a 9 km square at heights from -200 to 600 m, and optical depths 0 to 40.
fn grid() -> Vec<[f32; 4]> {
    let mut v = Vec::new();
    for x in -9..=9 {
        for z in -9..=9 {
            for (k, y) in [-200.0f32, 0.0, 150.0, 600.0].into_iter().enumerate() {
                v.push([
                    x as f32 * 500.0,
                    y,
                    z as f32 * 500.0,
                    (x + 9) as f32 * 2.2 + k as f32,
                ]);
            }
        }
    }
    v
}

#[test]
fn the_cloud_shadow_maths_matches_its_twins() {
    let input = grid();
    let (src, src_ambient) = (kernel(false), kernel(true));
    let (e1, e2) = cloud_shadow_basis(SUN);
    for software in [false, true] {
        let Some((device, queue, name)) = crate::test_util::device(software) else {
            println!("SKIP cloud_shadow ({software}): no adapter");
            continue;
        };
        let got = crate::cloud_shape::run_kernel(&device, &queue, &src, &input);
        let got_ambient = crate::cloud_shape::run_kernel(&device, &queue, &src_ambient, &input);
        let mut worst = 0.0_f32;
        for ((v, g), a) in input.iter().zip(&got).zip(&got_ambient) {
            let uv = cloud_shadow_uv([v[0], v[1], v[2]], e1, e2, INV_EXTENT);
            worst = worst.max((uv[0] - g[0]).abs()).max((uv[1] - g[1]).abs());
            worst = worst.max((cloud_shadow_edge(uv) - g[2]).abs());
            worst = worst.max((cloud_shadow_transmit(v[3]) - g[3]).abs());
            worst = worst.max((cloud_shadow_ambient(cloud_shadow_transmit(v[3])) - a[3]).abs());
        }
        println!(
            "cloud shadow maths on {name}: worst {worst:e} over {} points",
            input.len()
        );
        assert!(worst < 1.0e-4, "{name}: {worst}");
    }
}

#[test]
fn the_lit_shader_embeds_the_mask_passs_text_and_the_floor_matches() {
    let snippet = include_str!("shaders/cloud_shadow.wgsl");
    assert!(
        crate::pipeline::SHADER_LIT_TEXTURED.contains(snippet),
        "lit_textured.wgsl must contain cloud_shadow.wgsl verbatim"
    );
    assert!(
        snippet.contains(&format!("{CLOUD_SHADOW_FLOOR:.2} + ")),
        "the floor constant"
    );
    assert_eq!(engine_render::CLOUD_SHADOW_RES, 256);
}
