//! The generic model viewer (`village --model`): a synthetic textured quad, written as a `.glb`
//! by this test, imports with its texture averaged down to the cap and renders framed in the
//! middle of the picture. The render skips without an adapter unless `ARC_REQUIRE_ADAPTER=1`.
#![allow(clippy::result_large_err)]

use village_demo::headless::backend;
use village_demo::modelview::{ModelOptions, hide, limits, render_model};
use village_demo::scene::Options;

fn png(w: u32, h: u32) -> Vec<u8> {
    let rgba: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let c = if (i % w / 8 + i / w / 8).is_multiple_of(2) {
                230
            } else {
                30
            };
            [c, 120, 255 - c, 255]
        })
        .collect();
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut wr| wr.write_image_data(&rgba))
        .expect("png");
    out
}

/// A 2 m square standing in the XY plane with a 64 x 32 base-colour map.
fn glb() -> Vec<u8> {
    let pos: [[f32; 3]; 4] = [
        [-1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 2.0, 0.0],
        [-1.0, 2.0, 0.0],
    ];
    let uv: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let mut bin: Vec<u8> = pos.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
    bin.extend(uv.iter().flatten().flat_map(|f| f.to_le_bytes()));
    bin.extend([0u16, 1, 2, 0, 2, 3].iter().flat_map(|i| i.to_le_bytes()));
    let image = png(64, 32);
    let image_at = bin.len();
    bin.extend(&image);
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"quad_lod1","mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2,"material":0}}]}}],
"materials":[{{"pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}},"metallicFactor":0.0,"roughnessFactor":0.6}}}}],
"textures":[{{"source":0}}],"images":[{{"bufferView":3,"mimeType":"image/png"}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-1,0,0],"max":[1,2,0]}},
{{"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"}},
{{"bufferView":2,"componentType":5123,"count":6,"type":"SCALAR"}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":32}},
{{"buffer":0,"byteOffset":80,"byteLength":12}},{{"buffer":0,"byteOffset":{image_at},"byteLength":{}}}],
"buffers":[{{"byteLength":{}}}]}}"#,
        image.len(),
        bin.len()
    );
    let mut js = json.into_bytes();
    while !js.len().is_multiple_of(4) {
        js.push(b' ');
    }
    let total = 12 + 8 + js.len() + 8 + bin.len();
    let mut out = Vec::new();
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((js.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(&js);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(&bin);
    out
}

/// One file per call: the tests run in parallel, and a shared path is rewritten under a reader.
fn file() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let p = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("quad-{n}.glb"));
    std::fs::write(&p, glb()).expect("write glb");
    p
}

#[test]
fn a_texture_over_the_cap_is_averaged_down_keeping_its_shape() {
    let p = file();
    let m = conventional_3d::import_gltf_path_with(&p, &limits(16)).expect("import");
    assert_eq!((m.textures[0].width, m.textures[0].height), (16, 8));
    let m = conventional_3d::import_gltf_path_with(&p, &limits(2048)).expect("import");
    assert_eq!((m.textures[0].width, m.textures[0].height), (64, 32));
}

#[test]
fn a_model_is_framed_and_lit_in_the_middle_of_the_picture() {
    if backend((16, 16)).is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "no adapter"
        );
        println!("SKIP: no adapter");
        return;
    }
    let view = ModelOptions {
        path: file(),
        yaw_deg: 20.0,
        dist: None,
        max_tex: 2048,
        hide: Vec::new(),
        metallic: None,
        exposure_ev: 0.0,
    };
    let opts = Options {
        size: (160, 90),
        sun_deg: 38.0,
        ..Options::default()
    };
    let (f, tris) = render_model(view, opts, 1).expect("render");
    assert_eq!(tris, 2);
    let px = |x: u32, y: u32| {
        let i = ((y * f.size.0 + x) * 4) as usize;
        [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
    };
    // The sky at the corner differs from the textured quad in the middle.
    assert_ne!(px(2, 2), px(80, 45), "nothing is drawn in the middle");
}

#[test]
fn nodes_are_hidden_by_name_with_their_children() {
    let mut m = conventional_3d::import_gltf_path_with(&file(), &limits(64)).expect("import");
    assert_eq!(hide(&mut m, &["_tri".into()]), 0);
    assert_eq!(m.nodes[0].meshes.len(), 1);
    assert_eq!(hide(&mut m, &["_tri".into(), "_lod1".into()]), 1);
    assert!(m.nodes[0].meshes.is_empty());
}
