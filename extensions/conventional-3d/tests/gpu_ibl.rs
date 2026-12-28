//! Image-based lighting in a scene (Phase 85, ADR-0101): a sheet of spheres, dielectric and metal,
//! roughness 0 to 1, lit by a sky environment. The environment changes the picture, smooth metal
//! mirrors the sky and rough metal shows the blurred average, and with `ARC_SCENE_PNG_DIR` set the
//! picture is written for inspection. Skips without an adapter unless `ARC_REQUIRE_ADAPTER=1`.
#![allow(clippy::result_large_err)]

mod support;

use std::sync::Arc;

use conventional_3d::procedural::sphere_mesh;
use engine_sdk::prelude::*;
use engine_sdk::{Environment, IblSettings, PbrMap, PbrMaterialDesc, SkyGradient};
use support::shot::render;

const ROUGHNESS: [f32; 6] = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0];

struct Sheet {
    ibl: bool,
}

fn pixel_map(rgba: [u8; 4]) -> Vec<u8> {
    rgba.iter().copied().cycle().take(4 * 4 * 4).collect()
}

impl App for Sheet {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let sphere = sphere_mesh(0.45, 24, 48);
        let mesh = res.create_lit_mesh("sphere", &sphere.vertices, &sphere.indices)?;
        for (row, (colour, metal)) in [([205u8, 120, 70, 255], 0.0f32), ([235, 200, 130, 255], 1.0)]
            .into_iter()
            .enumerate()
        {
            let base = pixel_map(colour);
            for (col, r) in ROUGHNESS.iter().enumerate() {
                let tex = res.create_pbr_material(&PbrMaterialDesc {
                    alpha_cutoff: 0.0,
                    parallax: 0.0,
                    sway: 0.0,
                    anti_tile: 0.0,
                    detail: 0.0,
                    detail_metres: [1.0, 1.0],
                    casts_shadow: true,
                    label: "sheet",
                    base: PbrMap {
                        width: 4,
                        height: 4,
                        rgba8: &base,
                    },
                    normal: None,
                    orm: None,
                    roughness: *r,
                    metallic: metal,
                    clearcoat: 0.0,
                    clearcoat_roughness: 0.1,
                    reflectance: 0.5,
                    normal_strength: 1.0,
                    occlusion_strength: 1.0,
                    emissive: [0.0; 3],
                })?;
                let mat = scene.add_material(Material {
                    base_color: [1.0; 4],
                    base_color_texture: Some(tex),
                    ..Material::default()
                })?;
                let at = DVec3::new(col as f64 - 2.5, 0.55 - row as f64, 0.0);
                scene
                    .items
                    .push(RenderItem::new(mesh, WorldPos::new(root, at)?).with_material(mat));
            }
        }
        let s = SkyGradient {
            zenith: Vec3::new(0.18, 0.38, 0.85),
            horizon: Vec3::new(0.85, 0.88, 0.92),
            ground: Vec3::new(0.22, 0.18, 0.12),
            sun_dir: Vec3::new(0.55, 0.5, 0.65).normalize(),
            sun: Vec3::new(4.0, 3.4, 2.6),
            sun_sharpness: 30.0,
        };
        scene.environment = Some(Arc::new(
            Environment::from_radiance(&|d| s.radiance(d))
                .map_err(|e| SdkError::App(e.to_string()))?,
        ));
        scene.ibl = IblSettings {
            enabled: self.ibl,
            intensity: 1.0,
        };
        scene.light = DirectionalLight {
            direction: -s.sun_dir,
            color: [1.0, 0.93, 0.82],
            intensity: 0.9,
            ambient: [0.1, 0.12, 0.15],
            specular: 0.0,
        };
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        scene.camera = Camera::new(WorldPos::new(root, DVec3::new(0.0, 0.0, 4.2))?);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

#[test]
fn the_environment_lights_the_sphere_sheet() {
    let Some((_, on)) = render("gpu_ibl", "ibl_sheet", (1200, 600), (600, 300), 3, |_| {
        Sheet { ibl: true }
    }) else {
        return;
    };
    let (_, off) = render(
        "gpu_ibl",
        "ibl_sheet_off",
        (1200, 600),
        (600, 300),
        3,
        |_| Sheet { ibl: false },
    )
    .expect("adapter");
    let share = on.diff_share(&off, 12);
    println!(
        "ibl on versus off: {:.1} percent of channels differ",
        share * 100.0
    );
    assert!(
        share > 0.03,
        "the environment should change the sheet: {share}"
    );
    // Column centres of the metal row (screen y at 3/4 of the height).
    let (w, h) = on.size;
    // Camera at z = 4.2, 60 degrees: the view is 2 * 4.2 * tan(30) = 4.85 m high and 2:1 wide.
    let half_h = 4.2 * (std::f32::consts::FRAC_PI_6).tan();
    let at = |col: usize| {
        let x = 0.5 + (col as f32 - 2.5) / (4.0 * half_h);
        let y = 0.5 + 0.45 / (2.0 * half_h);
        on.pixel((x * w as f32) as u32, (y * h as f32) as u32)
    };
    let mirror = at(0);
    let rough = at(5);
    println!("metal roughness 0 centre {mirror:?}, roughness 1 centre {rough:?}");
    assert_ne!(mirror, rough, "roughness changes the reflection");
    // The mirror-like sphere's centre reflects the horizon (bright, bluish); the rough one's is
    // the sky-and-ground average, warmer and darker (gold tint of the metal).
    assert!(mirror[2] > rough[2], "{mirror:?} vs {rough:?}");
}
