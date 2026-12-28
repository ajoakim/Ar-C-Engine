//! glTF `alphaMode` and `doubleSided` on import (ADR-0127): a quad built in memory is imported,
//! uploaded and drawn. A mask cuts its transparent half out of the picture (an opaque twin shows
//! it), a double-sided quad seen from behind is lit like its front (a single-sided one vanishes),
//! and a blended quad with the alpha in its texture lets the background through while the same quad
//! opaque does not. Skips without an adapter unless `ARC_REQUIRE_ADAPTER=1`;
//! `ARC_SCENE_PNG_DIR` writes the pictures.
#![allow(clippy::result_large_err)]

mod support;

use conventional_3d::import_gltf_slice;
use conventional_3d::scene_builder::upload_model;
use engine_sdk::PostSettings;
use engine_sdk::prelude::*;
use support::shot::{Shot, render};
use support::{f32_bytes, glb, pad4, png_rgba};

const CLEAR: [f32; 4] = [0.1, 0.2, 0.6, 1.0];

/// A 1.5 m quad in the XY plane facing +Z; the base-colour map is 8 x 8 with `texel(x)` per column.
fn quad_glb(material: &str, texel: impl Fn(u32) -> [u8; 4]) -> Vec<u8> {
    let pos: [[f32; 3]; 4] = [
        [-0.75, -0.75, 0.0],
        [0.75, -0.75, 0.0],
        [0.75, 0.75, 0.0],
        [-0.75, 0.75, 0.0],
    ];
    let uv: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let mut bin = Vec::new();
    let mut views = Vec::new();
    let mut push = |bin: &mut Vec<u8>, data: &[u8]| {
        pad4(bin);
        views.push((bin.len(), data.len()));
        bin.extend_from_slice(data);
    };
    push(&mut bin, &f32_bytes(pos.iter().flatten().copied()));
    push(
        &mut bin,
        &f32_bytes([[0.0f32, 0.0, 1.0]; 4].iter().flatten().copied()),
    );
    push(&mut bin, &f32_bytes(uv.iter().flatten().copied()));
    push(
        &mut bin,
        &[0u16, 1, 2, 0, 2, 3]
            .iter()
            .flat_map(|i| i.to_le_bytes())
            .collect::<Vec<u8>>(),
    );
    let px: Vec<u8> = (0..64).flat_map(|i| texel(i % 8)).collect();
    push(&mut bin, &png_rgba(8, 8, &px));
    pad4(&mut bin);
    let views: Vec<String> = views
        .iter()
        .map(|(o, l)| format!("{{\"buffer\":0,\"byteOffset\":{o},\"byteLength\":{l}}}"))
        .collect();
    let json = format!(
        concat!(
            "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],",
            "\"nodes\":[{{\"mesh\":0}}],",
            "\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1,",
            "\"TEXCOORD_0\":2}},\"indices\":3,\"material\":0}}]}}],",
            "\"materials\":[{material}],\"textures\":[{{\"source\":0}}],",
            "\"images\":[{{\"bufferView\":4,\"mimeType\":\"image/png\"}}],",
            "\"accessors\":[",
            "{{\"bufferView\":0,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\",",
            "\"min\":[-0.75,-0.75,0],\"max\":[0.75,0.75,0]}},",
            "{{\"bufferView\":1,\"componentType\":5126,\"count\":4,\"type\":\"VEC3\"}},",
            "{{\"bufferView\":2,\"componentType\":5126,\"count\":4,\"type\":\"VEC2\"}},",
            "{{\"bufferView\":3,\"componentType\":5123,\"count\":6,\"type\":\"SCALAR\"}}],",
            "\"bufferViews\":[{views}],\"buffers\":[{{\"byteLength\":{total}}}]}}"
        ),
        material = material,
        views = views.join(","),
        total = bin.len(),
    );
    glb(&json, &bin)
}

/// A material with the base-colour map and the extra keys (`alphaMode`, `doubleSided`).
fn material(extra: &str) -> String {
    format!(
        "{{\"pbrMetallicRoughness\":{{\"baseColorTexture\":{{\"index\":0}},\"metallicFactor\":0.0,\"roughnessFactor\":0.9}}{extra}}}"
    )
}

struct Quad {
    glb: Vec<u8>,
    yaw: f32,
    blend_chain: bool,
}

impl App for Quad {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let model = import_gltf_slice(&self.glb).map_err(|e| SdkError::App(e.to_string()))?;
        let (mesh, mat) = upload_model(res, scene, &model)?.meshes[0];
        let mut item = RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(mat);
        item.rotation = Quat::from_rotation_y(self.yaw);
        scene.items.push(item);
        scene.light = DirectionalLight {
            direction: Vec3::new(0.0, 0.0, -1.0),
            color: [1.0; 3],
            intensity: 1.0,
            ambient: [0.1; 3],
            specular: 0.0,
        };
        scene.clear_color = CLEAR;
        scene.camera = Camera::new(WorldPos::new(root, DVec3::new(0.0, 0.0, 2.6))?);
        if self.blend_chain {
            scene.post = Some(PostSettings::default());
            scene.oit.enabled = true;
        }
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn shot(name: &str, glb: Vec<u8>, yaw: f32, blend_chain: bool) -> Option<Shot> {
    render("gpu_alpha", name, (640, 480), (320, 240), 3, |_| Quad {
        glb,
        yaw,
        blend_chain,
    })
    .map(|(_, s)| s)
}

fn is_clear(p: [u8; 4], bg: [u8; 4]) -> bool {
    p[..3]
        .iter()
        .zip(&bg[..3])
        .all(|(a, b)| a.abs_diff(*b) <= 2)
}

/// Left half opaque red, right half transparent green.
fn half(x: u32) -> [u8; 4] {
    if x < 4 {
        [230, 20, 20, 255]
    } else {
        [20, 230, 20, 0]
    }
}

#[test]
fn a_mask_cuts_the_transparent_texels_out_and_opaque_keeps_them() {
    let m = material(",\"alphaMode\":\"MASK\",\"alphaCutoff\":0.5");
    let Some(masked) = shot("alpha_mask", quad_glb(&m, half), 0.0, false) else {
        return;
    };
    let opaque_m = material("");
    let opaque = shot("alpha_opaque", quad_glb(&opaque_m, half), 0.0, false).expect("adapter");
    let (w, h) = masked.size;
    let bg = masked.pixel(2, 2);
    let (left, right) = (
        masked.pixel(w * 3 / 8, h / 2),
        masked.pixel(w * 5 / 8, h / 2),
    );
    println!("mask: left {left:?} right {right:?} background {bg:?}");
    assert!(
        !is_clear(left, bg) && left[0] > left[1],
        "the opaque half stays red: {left:?}"
    );
    assert!(
        is_clear(right, bg),
        "the transparent half is cut out: {right:?} vs {bg:?}"
    );
    let right_opaque = opaque.pixel(w * 5 / 8, h / 2);
    assert!(
        !is_clear(right_opaque, bg) && right_opaque[1] > right_opaque[0],
        "OPAQUE ignores the alpha and draws the green half: {right_opaque:?}"
    );
}

#[test]
fn a_double_sided_quad_seen_from_behind_is_lit_like_its_front() {
    let flat = |_| [200, 160, 90, 255];
    let two = material(",\"doubleSided\":true");
    let one = material("");
    let Some(front) = shot("two_sided_front", quad_glb(&one, flat), 0.0, false) else {
        return;
    };
    let back_two = shot(
        "two_sided_back",
        quad_glb(&two, flat),
        std::f32::consts::PI,
        false,
    )
    .expect("adapter");
    let back_one = shot(
        "one_sided_back",
        quad_glb(&one, flat),
        std::f32::consts::PI,
        false,
    )
    .expect("adapter");
    let (w, h) = front.size;
    let bg = front.pixel(2, 2);
    let c = |s: &Shot| s.pixel(w / 2, h / 2);
    println!(
        "front {:?} back double-sided {:?} back single-sided {:?}",
        c(&front),
        c(&back_two),
        c(&back_one)
    );
    assert!(!is_clear(c(&front), bg));
    assert!(
        is_clear(c(&back_one), bg),
        "a single-sided quad is culled from behind"
    );
    let share = front.diff_share(&back_two, 2);
    assert!(
        share < 0.001,
        "the back face with its normal flipped equals the front: {share}"
    );
}

#[test]
fn a_blended_quad_shows_the_background_through_its_texture_alpha() {
    let half_alpha = |_| [220, 40, 40, 128];
    let blend = material(",\"alphaMode\":\"BLEND\"");
    let opaque = material("");
    let Some(b) = shot("alpha_blend", quad_glb(&blend, half_alpha), 0.0, true) else {
        return;
    };
    let o = shot(
        "alpha_blend_opaque_twin",
        quad_glb(&opaque, half_alpha),
        0.0,
        true,
    )
    .expect("adapter");
    let (w, h) = b.size;
    let (pb, po, bg) = (b.pixel(w / 2, h / 2), o.pixel(w / 2, h / 2), b.pixel(2, 2));
    println!("blend {pb:?} opaque {po:?} background {bg:?}");
    // The post chain's background is black here, so half coverage makes the quad about half as
    // bright as its opaque twin (which the blend flag, not the factor alpha of 1, alone causes).
    assert!(
        pb[0] > bg[0] && u32::from(pb[0]) * 10 < u32::from(po[0]) * 9,
        "the blended quad is dimmer than the opaque one but not gone: {pb:?} {po:?} {bg:?}"
    );
}

/// A masked quad one metre above a ground plane, a slanted sun and the cascaded shadows on: the
/// quad's left half is opaque, its right half cut out.
struct ShadowQuad {
    glb: Vec<u8>,
    /// Draw the quad as a one-instance bucket instead of a scene item.
    instanced: bool,
}

impl ShadowQuad {
    const SUN: Vec3 = Vec3::new(0.7, -0.7, 0.0);
    const CAM_Y: f64 = 8.0;
}

impl App for ShadowQuad {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let model = import_gltf_slice(&self.glb).map_err(|e| SdkError::App(e.to_string()))?;
        let (mesh, mat) = upload_model(res, scene, &model)?.meshes[0];
        // The quad faces +Z; turned about X it lies flat facing up, left half at -X.
        let at = WorldPos::new(root, DVec3::new(0.0, 1.0, 0.0))?;
        let turn = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        if self.instanced {
            scene.instances.push(engine_sdk::InstanceBatch {
                mesh,
                material: mat,
                bound_center: Vec3::ZERO,
                bound_radius: 1.5,
                items: vec![engine_sdk::InstanceTransform {
                    position: at,
                    rotation: turn,
                    scale: Vec3::ONE,
                }]
                .into(),
                shadow_lods: Vec::new(),
            });
        } else {
            let mut item = RenderItem::new(mesh, at).with_material(mat);
            item.rotation = turn;
            scene.items.push(item);
        }
        let plane = conventional_3d::procedural::plane_mesh(40.0);
        let ground = res.create_lit_mesh("ground", &plane.vertices, &plane.indices)?;
        let ground_mat = scene.add_material(Material {
            base_color: [0.6, 0.6, 0.6, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        scene.items.push(
            RenderItem::new(ground, WorldPos::new(root, DVec3::ZERO)?).with_material(ground_mat),
        );
        scene.light = DirectionalLight {
            direction: Self::SUN.normalize(),
            color: [1.0; 3],
            intensity: 1.0,
            ambient: [0.1; 3],
            specular: 0.0,
        };
        scene.shadows = engine_sdk::ShadowSettings {
            enabled: true,
            ..engine_sdk::ShadowSettings::default()
        };
        scene.clear_color = CLEAR;
        scene.camera = Camera::new(WorldPos::new(root, DVec3::new(0.0, Self::CAM_Y, 0.0))?);
        scene.camera.orientation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

/// Mean luminance of the 3 x 3 patch where the ground point `(x, 0, 0)` shows.
fn ground_luma(s: &Shot, x: f32) -> f32 {
    let root = engine_sdk::FrameRegistry::new().root();
    let mut cam =
        Camera::new(WorldPos::new(root, DVec3::new(0.0, ShadowQuad::CAM_Y, 0.0)).unwrap());
    cam.orientation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let vp = cam.projection(s.size.0 as f32 / s.size.1 as f32).unwrap() * cam.view();
    let c = vp * Vec3::new(x, -(ShadowQuad::CAM_Y as f32), 0.0).extend(1.0);
    let px = ((c.x / c.w * 0.5 + 0.5) * s.size.0 as f32) as u32;
    let py = ((0.5 - c.y / c.w * 0.5) * s.size.1 as f32) as u32;
    let mut sum = 0.0;
    for dy in 0..3 {
        for dx in 0..3 {
            let p = s.pixel(px - 1 + dx, py - 1 + dy);
            sum += 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
        }
    }
    sum / 9.0
}

fn shadow_shot(name: &str, mat: &str, instanced: bool) -> Option<Shot> {
    render("gpu_alpha", name, (640, 480), (320, 240), 3, |_| {
        ShadowQuad {
            glb: quad_glb(mat, half),
            instanced,
        }
    })
    .map(|(_, s)| s)
}

#[test]
fn a_masked_quad_casts_the_shadow_of_its_cut_out_not_of_its_whole_quad() {
    for instanced in [false, true] {
        masked_shadow_check(instanced);
    }
}

fn masked_shadow_check(instanced: bool) {
    // The sun slants one metre along +X per metre of height: the opaque half (x -0.75..0) shades
    // the ground at x 0.25..1.0, the cut-out half (x 0..0.75) would shade x 1.0..1.75 if solid.
    let masked = material(",\"alphaMode\":\"MASK\",\"alphaCutoff\":0.5");
    let tag = if instanced { "_inst" } else { "" };
    let Some(m) = shadow_shot(&format!("alpha_mask_shadow{tag}"), &masked, instanced) else {
        return;
    };
    let solid = shadow_shot(
        &format!("alpha_opaque_shadow{tag}"),
        &material(""),
        instanced,
    )
    .expect("adapter");
    let (lit, under_opaque, under_cut) = (2.0, 0.6, 1.4);
    let (l, a, b) = (
        ground_luma(&m, lit),
        ground_luma(&m, under_opaque),
        ground_luma(&m, under_cut),
    );
    let (ls, bs) = (ground_luma(&solid, lit), ground_luma(&solid, under_cut));
    println!(
        "masked: lit {l} behind opaque half {a} behind cut-out {b}; solid: lit {ls} behind cut-out {bs}"
    );
    assert!(a < l * 0.5, "the opaque half shades the ground: {a} vs {l}");
    assert!(
        b > l * 0.85,
        "the cut-out half lets the sun through: {b} vs {l}"
    );
    assert!(
        bs < ls * 0.5,
        "without the mask the whole quad shades: {bs} vs {ls}"
    );
}
