//! A glTF with every PBR map, built in memory (phase 86): a cube whose material has a base colour
//! map, a normal map (scale 0.8), a metallic-roughness map, an occlusion map and an emissive factor
//! with `KHR_materials_emissive_strength`.
#![allow(dead_code)]

use conventional_3d::procedural::cube_mesh;

use super::{f32_bytes, glb, pad4, png_rgba};

pub const SIZE: u32 = 8;

/// The four 8 x 8 RGBA maps: base colour, normal, metallic-roughness, occlusion.
pub fn maps() -> [Vec<u8>; 4] {
    let px = |f: &dyn Fn(u32, u32) -> [u8; 4]| -> Vec<u8> {
        (0..SIZE * SIZE)
            .flat_map(|i| f(i % SIZE, i / SIZE))
            .collect()
    };
    [
        px(&|x, y| {
            if (x + y) % 2 == 0 {
                [220, 190, 120, 255]
            } else {
                [150, 110, 60, 255]
            }
        }),
        // Tilts alternate in x by column: the surface looks ribbed.
        px(&|x, _| {
            if x % 2 == 0 {
                [190, 128, 230, 255]
            } else {
                [66, 128, 230, 255]
            }
        }),
        // Roughness (G) rises with x, metallic (B) is 1 on even rows.
        px(&|x, y| {
            [
                0,
                (60 + x * 25) as u8,
                if y % 2 == 0 { 255 } else { 40 },
                255,
            ]
        }),
        px(&|_, y| [(255 - y * 20) as u8, 0, 0, 255]),
    ]
}

pub fn glb_with_maps(maps: &[Vec<u8>; 4]) -> Vec<u8> {
    let mesh = cube_mesh(1.0);
    let mut bin = Vec::new();
    let mut views: Vec<(usize, usize)> = Vec::new();
    let mut push = |bin: &mut Vec<u8>, data: &[u8]| {
        pad4(bin);
        views.push((bin.len(), data.len()));
        bin.extend_from_slice(data);
    };
    push(
        &mut bin,
        &f32_bytes(mesh.vertices.iter().flat_map(|v| v.position)),
    );
    push(
        &mut bin,
        &f32_bytes(mesh.vertices.iter().flat_map(|v| v.normal)),
    );
    push(
        &mut bin,
        &f32_bytes(mesh.vertices.iter().flat_map(|v| v.uv)),
    );
    let idx: Vec<u8> = mesh
        .indices
        .iter()
        .flat_map(|&i| (i as u16).to_le_bytes())
        .collect();
    push(&mut bin, &idx);
    for m in maps {
        push(&mut bin, &png_rgba(SIZE, SIZE, m));
    }
    pad4(&mut bin);
    let view_json: Vec<String> = views
        .iter()
        .map(|(o, l)| format!("{{\"buffer\":0,\"byteOffset\":{o},\"byteLength\":{l}}}"))
        .collect();
    let images: Vec<String> = (4..8)
        .map(|v| format!("{{\"bufferView\":{v},\"mimeType\":\"image/png\"}}"))
        .collect();
    let json = format!(
        concat!(
            "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],",
            "\"extensionsUsed\":[\"KHR_materials_emissive_strength\"],",
            "\"nodes\":[{{\"name\":\"cube\",\"mesh\":0}}],",
            "\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,",
            "\"TEXCOORD_0\":2}},\"indices\":3,\"material\":0,\"mode\":4}}]}}],",
            "\"materials\":[{{\"pbrMetallicRoughness\":{{\"baseColorFactor\":[1,1,1,1],",
            "\"baseColorTexture\":{{\"index\":0}},\"metallicFactor\":1.0,\"roughnessFactor\":0.9,",
            "\"metallicRoughnessTexture\":{{\"index\":2}}}},",
            "\"normalTexture\":{{\"index\":1,\"scale\":0.8}},\"occlusionTexture\":{{\"index\":3}},",
            "\"emissiveFactor\":[0.2,0.1,0.0],",
            "\"extensions\":{{\"KHR_materials_emissive_strength\":{{\"emissiveStrength\":2.0}}}}}}],",
            "\"textures\":[{{\"source\":0}},{{\"source\":1}},{{\"source\":2}},{{\"source\":3}}],",
            "\"images\":[{images}],",
            "\"accessors\":[",
            "{{\"bufferView\":0,\"componentType\":5126,\"count\":24,\"type\":\"VEC3\",",
            "\"min\":[-0.5,-0.5,-0.5],\"max\":[0.5,0.5,0.5]}},",
            "{{\"bufferView\":1,\"componentType\":5126,\"count\":24,\"type\":\"VEC3\"}},",
            "{{\"bufferView\":2,\"componentType\":5126,\"count\":24,\"type\":\"VEC2\"}},",
            "{{\"bufferView\":3,\"componentType\":5123,\"count\":36,\"type\":\"SCALAR\"}}],",
            "\"bufferViews\":[{views}],",
            "\"buffers\":[{{\"byteLength\":{total}}}]}}"
        ),
        images = images.join(","),
        views = view_json.join(","),
        total = bin.len(),
    );
    glb(&json, &bin)
}
