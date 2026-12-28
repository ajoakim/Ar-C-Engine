//! The demonstration meadow shared by the GPU scene tests (phases 83, 84, 85, 87): rolling hills, a
//! pond basin, a conifer forest, broadleaf trees, grass and a rice patch, all scattered from seeds.
#![allow(dead_code, clippy::result_large_err)]

use conventional_3d::foliage::{self, FoliageMesh};
use conventional_3d::mesh_lod::{LodBatch, LodMeshLevel, LodView, build_chain};
use conventional_3d::procedural::{noise_texture, terrain_mesh};
use conventional_3d::scatter::{ScatterRegion, ScatterSettings, scatter_batch};
use engine_sdk::prelude::*;
use engine_sdk::{MeshHandle, bounding_sphere};

pub const WATER_LEVEL: f32 = 0.0;

/// Ground height at (x, z): hills with a pond basin around (22, -8).
pub fn height(x: f32, z: f32) -> f32 {
    let hills =
        1.6 + 2.2 * (x * 0.045 + 0.7).sin() * (z * 0.05).cos() + 0.8 * (x * 0.11 + z * 0.09).sin();
    let d2 = (x - 22.0).powi(2) + (z + 8.0).powi(2);
    hills - 6.0 * (-d2 / (2.0 * 10.0 * 10.0)).exp()
}

fn ground(x: f64, z: f64) -> Option<f64> {
    let h = f64::from(height(x as f32, z as f32));
    (h > f64::from(WATER_LEVEL) + 0.35).then_some(h)
}

pub struct Foliage {
    pub mesh: MeshHandle,
    pub batch_mesh: conventional_3d::ImportedMesh,
    pub material: MaterialId,
}

fn upload(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    f: &FoliageMesh,
    label: &'static str,
) -> Result<Foliage, SdkError> {
    let tex = foliage::palette_texture(&f.palette);
    let texture = res.create_texture("palette", tex.width, tex.height, &tex.rgba8)?;
    let material = scene.add_material(Material {
        base_color: [1.0; 4],
        base_color_texture: Some(texture),
        roughness: 1.0,
        ..Material::default()
    })?;
    let mesh = res.create_lit_mesh(label, &f.mesh.vertices, &f.mesh.indices)?;
    Ok(Foliage {
        mesh,
        batch_mesh: f.mesh.clone(),
        material,
    })
}

pub struct Layer {
    pub name: &'static str,
    pub mesh: FoliageMesh,
    pub region: ScatterRegion,
    pub settings: ScatterSettings,
    pub mask: fn(f64, f64) -> bool,
}

fn forest_mask(x: f64, z: f64) -> bool {
    (x * 0.03 + 1.0).sin() * (z * 0.027).sin() > 0.25
}
fn all(_: f64, _: f64) -> bool {
    true
}
fn rice_mask(x: f64, z: f64) -> bool {
    (38.0..72.0).contains(&x) && (14.0..44.0).contains(&z)
}

pub fn layers() -> Vec<Layer> {
    let r = |lo: f64, hi: f64| ScatterRegion {
        min: [lo, lo],
        max: [hi, hi],
    };
    vec![
        Layer {
            name: "conifer",
            mesh: foliage::conifer(9.0, 4),
            region: r(-110.0, 110.0),
            settings: ScatterSettings {
                seed: 11,
                cell: 7.0,
                min_spacing: 4.5,
                density: 0.85,
                scale: [0.7, 1.3],
                tilt_max: 0.04,
                ..ScatterSettings::default()
            },
            mask: forest_mask,
        },
        Layer {
            name: "broadleaf",
            mesh: foliage::broadleaf(6.5, 6),
            region: r(-110.0, 110.0),
            settings: ScatterSettings {
                seed: 23,
                cell: 16.0,
                min_spacing: 9.0,
                density: 0.6,
                scale: [0.8, 1.2],
                tilt_max: 0.05,
                ..ScatterSettings::default()
            },
            mask: |x, z| !forest_mask(x, z) && !rice_mask(x, z),
        },
        Layer {
            name: "grass",
            mesh: foliage::grass_tuft(14, 0.25, 0.55),
            region: ScatterRegion {
                min: [-60.0, -40.0],
                max: [60.0, 70.0],
            },
            settings: ScatterSettings {
                seed: 37,
                cell: 0.9,
                min_spacing: 0.5,
                density: 0.8,
                scale: [0.7, 1.4],
                tilt_max: 0.25,
                ..ScatterSettings::default()
            },
            mask: |x, z| !forest_mask(x, z) && !rice_mask(x, z),
        },
        Layer {
            name: "rice",
            mesh: foliage::rice_clump(12, 0.18, 0.9),
            region: ScatterRegion {
                min: [38.0, 14.0],
                max: [72.0, 44.0],
            },
            settings: ScatterSettings {
                seed: 41,
                cell: 0.7,
                min_spacing: 0.4,
                density: 1.0,
                scale: [0.9, 1.1],
                tilt_max: 0.1,
                ..ScatterSettings::default()
            },
            mask: rice_mask,
        },
    ]
}

/// What `populate` made: instance count, and the level batches when LOD is on.
pub struct Populated {
    pub total: usize,
    pub lod: Vec<LodBatch>,
    /// Triangles of every instance at full detail.
    pub full_triangles: usize,
}

/// Ratios of the levels after the full one, per species.
fn ratios(name: &str) -> &'static [f32] {
    match name {
        "grass" | "rice" => &[0.5],
        _ => &[0.5, 0.2],
    }
}

/// Add the terrain and every layer. Without `use_lod` the layers are plain instance batches in
/// `scene.instances`; with it they are `LodBatch`es for the app to split every frame.
pub fn populate(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    use_lod: bool,
) -> Result<Populated, SdkError> {
    let root = scene.frames.root();
    let terrain = terrain_mesh(120.0, 120, &height);
    let tex = noise_texture(64, [70, 104, 48], 26);
    let tex_id = res.create_texture("ground", tex.width, tex.height, &tex.rgba8)?;
    let mat = scene.add_material(Material {
        base_color: [1.0; 4],
        base_color_texture: Some(tex_id),
        ..Material::default()
    })?;
    let mesh = res.create_lit_mesh("terrain", &terrain.vertices, &terrain.indices)?;
    scene
        .items
        .push(RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(mat));
    let mut out = Populated {
        total: 0,
        lod: Vec::new(),
        full_triangles: 0,
    };
    for l in layers() {
        let f = upload(res, scene, &l.mesh, l.name)?;
        let mask = l.mask;
        let g = move |x: f64, z: f64| if mask(x, z) { ground(x, z) } else { None };
        let batch = scatter_batch(
            f.mesh,
            f.material,
            &f.batch_mesh,
            root,
            DVec3::ZERO,
            &l.region,
            &l.settings,
            &g,
        )
        .map_err(|e| SdkError::App(e.to_string()))?;
        out.total += batch.items.len();
        out.full_triangles += batch.items.len() * l.mesh.mesh.indices.len() / 3;
        if !use_lod {
            scene.instances.push(batch);
            continue;
        }
        let chain =
            build_chain(&l.mesh.mesh, ratios(l.name)).map_err(|e| SdkError::App(e.into()))?;
        let mut levels = Vec::new();
        for (k, lv) in chain.iter().enumerate() {
            let mesh = if k == 0 {
                f.mesh
            } else {
                res.create_lit_mesh(l.name, &lv.mesh.vertices, &lv.mesh.indices)?
            };
            let (bound_center, bound_radius) =
                bounding_sphere(lv.mesh.vertices.iter().map(|v| v.position));
            levels.push(LodMeshLevel {
                mesh,
                bound_center,
                bound_radius,
                error: lv.error,
                triangles: lv.triangles,
            });
        }
        out.lod.push(
            LodBatch::new(levels, f.material, batch.items.to_vec())
                .map_err(|e| SdkError::App(e.into()))?,
        );
    }
    Ok(out)
}

/// The view the demonstration scenes select levels with: 6 px of error at most (foliage is soft).
pub fn lod_view(height_px: u32) -> LodView {
    LodView {
        pixels_per_metre: height_px as f32 / (2.0 * (Camera::DEFAULT_FOV_Y * 0.5).tan()),
        threshold_px: 6.0,
        hysteresis: 0.2,
    }
}

pub fn sky(scene: &mut SceneState) {
    scene.light = DirectionalLight {
        direction: Vec3::new(-0.55, -0.55, -0.35).normalize(),
        color: [1.0, 0.95, 0.85],
        intensity: 1.0,
        ambient: [0.4, 0.45, 0.55],
        specular: 0.0,
    };
    scene.clear_color = [0.55, 0.7, 0.88, 1.0];
}
