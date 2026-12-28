//! glTF PBR materials on import (Phase 86, ADR-0102): a glTF cube with a base colour, normal,
//! metallic-roughness and occlusion map and an emissive factor is imported, uploaded and drawn; the
//! picture equals the one of the same maps handed to `create_pbr_material` by hand, and differs
//! from the same glTF with its maps removed. Skips without an adapter unless
//! `ARC_REQUIRE_ADAPTER=1`; `ARC_SCENE_PNG_DIR` writes the pictures.
#![allow(clippy::result_large_err)]

mod support;

use std::sync::Arc;

use conventional_3d::procedural::cube_mesh;
use conventional_3d::scene_builder::upload_model;
use conventional_3d::{ImportLimits, decode_image, import_gltf_slice};
use engine_sdk::prelude::*;
use engine_sdk::{Environment, IblSettings, PbrMap, PbrMaterialDesc, SkyGradient};
use support::gltf_pbr::{glb_with_maps, maps};
use support::shot::render;

enum Source {
    Gltf(Vec<u8>),
    Hand,
}

struct Cube(Source);

fn pbr_map(t: &conventional_3d::ImportedTexture) -> PbrMap<'_> {
    PbrMap {
        width: t.width,
        height: t.height,
        rgba8: &t.rgba8,
    }
}

fn tex(png: &[u8]) -> conventional_3d::ImportedTexture {
    decode_image(png, &ImportLimits::default()).expect("decode")
}

impl App for Cube {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let at = WorldPos::new(root, DVec3::ZERO)?;
        let (mesh, material) = match &self.0 {
            Source::Gltf(bytes) => {
                let model = import_gltf_slice(bytes).map_err(|e| SdkError::App(e.to_string()))?;
                scene_check(&model);
                upload_model(res, scene, &model)?.meshes[0]
            }
            Source::Hand => {
                let m = maps();
                let t = |i: usize| {
                    let png =
                        support::png_rgba(support::gltf_pbr::SIZE, support::gltf_pbr::SIZE, &m[i]);
                    tex(&png)
                };
                let (base, normal, mr, occ) = (t(0), t(1), t(2), t(3));
                // glTF packs occlusion (R of its own texture) and roughness and metallic (G, B of
                // another); the engine reads one map with R, G, B in that order.
                let orm: Vec<u8> = occ
                    .rgba8
                    .chunks(4)
                    .zip(mr.rgba8.chunks(4))
                    .flat_map(|(o, m)| [o[0], m[1], m[2], 255])
                    .collect();
                let id = res.create_pbr_material(&PbrMaterialDesc {
                    alpha_cutoff: 0.0,
                    parallax: 0.0,
                    sway: 0.0,
                    anti_tile: 0.0,
                    detail: 0.0,
                    detail_metres: [1.0, 1.0],
                    casts_shadow: true,
                    label: "hand",
                    base: pbr_map(&base),
                    normal: Some(pbr_map(&normal)),
                    orm: Some(PbrMap {
                        width: 8,
                        height: 8,
                        rgba8: &orm,
                    }),
                    roughness: 0.9,
                    metallic: 1.0,
                    clearcoat: 0.0,
                    clearcoat_roughness: 0.1,
                    reflectance: 0.5,
                    normal_strength: 0.8,
                    occlusion_strength: 1.0,
                    emissive: [0.4, 0.2, 0.0],
                })?;
                let material = scene.add_material(Material {
                    base_color: [1.0; 4],
                    base_color_texture: Some(id),
                    ..Material::default()
                })?;
                let cube = cube_mesh(1.0);
                (
                    res.create_lit_mesh("cube", &cube.vertices, &cube.indices)?,
                    material,
                )
            }
        };
        let mut item = RenderItem::new(mesh, at).with_material(material);
        item.rotation = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(-0.35);
        scene.items.push(item);
        let s = SkyGradient {
            zenith: Vec3::new(0.2, 0.4, 0.9),
            horizon: Vec3::new(0.8, 0.85, 0.9),
            ground: Vec3::new(0.2, 0.17, 0.12),
            sun_dir: Vec3::new(0.5, 0.6, 0.6).normalize(),
            sun: Vec3::new(3.0, 2.6, 2.0),
            sun_sharpness: 25.0,
        };
        scene.environment = Some(Arc::new(
            Environment::from_radiance(&|d| s.radiance(d))
                .map_err(|e| SdkError::App(e.to_string()))?,
        ));
        scene.ibl = IblSettings {
            enabled: true,
            intensity: 1.0,
        };
        scene.light = DirectionalLight {
            direction: -s.sun_dir,
            color: [1.0, 0.95, 0.85],
            intensity: 0.8,
            ambient: [0.1, 0.1, 0.1],
            specular: 0.0,
        };
        scene.clear_color = [0.4, 0.55, 0.75, 1.0];
        scene.camera = Camera::new(WorldPos::new(root, DVec3::new(0.0, 0.0, 2.6))?);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn scene_check(model: &conventional_3d::ImportedModel) {
    assert_eq!(model.textures.len(), 4);
    let m = &model.materials[0];
    assert!(
        m.normal_texture.is_some()
            && m.metallic_roughness_texture.is_some()
            && m.occlusion_texture.is_some()
    );
    assert!((m.normal_scale - 0.8).abs() < 1e-6);
    // 0.2, 0.1, 0 times the KHR_materials_emissive_strength of 2.
    assert!(
        (m.emissive[0] - 0.4).abs() < 1e-6
            && (m.emissive[1] - 0.2).abs() < 1e-6
            && m.emissive[2] == 0.0
    );
}

fn shot(name: &str, source: Source) -> Option<support::shot::Shot> {
    render("gpu_materials", name, (640, 480), (320, 240), 3, |_| {
        Cube(source)
    })
    .map(|(_, s)| s)
}

#[test]
fn an_imported_gltf_material_draws_like_the_same_maps_by_hand() {
    let all = maps();
    let Some(gltf) = shot("gltf_pbr_import", Source::Gltf(glb_with_maps(&all))) else {
        return;
    };
    let hand = shot("gltf_pbr_hand", Source::Hand).expect("adapter");
    let share = gltf.diff_share(&hand, 2);
    println!(
        "imported versus hand-built: {:.4} percent of channels differ by more than 2",
        share * 100.0
    );
    assert!(
        share < 0.0005,
        "the import should equal the hand-built material: {share}"
    );
    // Control: the same cube with its maps replaced by flat ones looks different.
    let flat: [Vec<u8>; 4] = std::array::from_fn(|i| {
        let px = match i {
            0 => [220, 190, 120, 255],
            1 => [128, 128, 255, 255],
            2 => [0, 230, 255, 255],
            _ => [255, 0, 0, 255],
        };
        px.iter().copied().cycle().take(8 * 8 * 4).collect()
    });
    let plain = shot("gltf_pbr_flat_maps", Source::Gltf(glb_with_maps(&flat))).expect("adapter");
    let far = gltf.diff_share(&plain, 12);
    println!(
        "with maps versus flat maps: {:.1} percent of channels differ",
        far * 100.0
    );
    assert!(far > 0.01, "the maps should show in the picture: {far}");
}
