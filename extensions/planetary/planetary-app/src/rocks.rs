//! Boulders near the ground of a rocky airless planet (ADR-0179): instanced rock meshes placed by
//! `planetary_core::boulders`. Placement runs on a worker thread, so a frame never waits for it
//! (except with `settle_each_frame`, for deterministic renders).

#![allow(clippy::result_large_err)] // SdkError is the SDK-wide error type.

use std::sync::Arc;
use std::thread::JoinHandle;

use engine_sdk::procedural::{splitmix64, unit_f64};
use engine_sdk::{
    DVec3, InstanceBatch, InstanceTransform, Material, MaterialId, MeshHandle, Quat, Resources,
    SceneState, SdkError, Vec3, VertexPosNormalUv, WorldPos,
};
use planetary_core::PlanetTerrain;
use planetary_core::boulders::{BOULDER_TIERS, Boulder, boulders_around};
use planetary_terrain::{PALETTE_W, TerrainConfig, palette_rgba8_airless};

/// Rock shapes.
const VARIANTS: usize = 3;
/// Rock height over width.
const SQUASH: f32 = 0.7;
/// Rocks are sorted into lit and shaded again when the sun has turned this far (cosine, 0.5 deg).
const SUN_STEP_COS: f64 = 0.999_962;

#[derive(Clone, Copy)]
struct Shape {
    mesh: MeshHandle,
    centre: Vec3,
    radius: f32,
}

#[derive(Default)]
struct Tier {
    /// Eye (`direction`, altitude) of the rocks shown or being placed.
    at: Option<(DVec3, f64)>,
    job: Option<JoinHandle<Vec<Boulder>>>,
    rocks: Vec<Boulder>,
    /// Direction to the sun `items` were sorted for.
    sun: Option<DVec3>,
    /// Instances per bucket: `variant + VARIANTS * shaded`.
    items: Vec<(usize, Arc<[InstanceTransform]>)>,
}

pub(crate) struct Rocks {
    terrain: Arc<PlanetTerrain>,
    seed: u64,
    settle: bool,
    shapes: Vec<Shape>,
    material: Option<MaterialId>,
    tiers: [Tier; BOULDER_TIERS.len()],
}

impl Rocks {
    pub(crate) fn new(cfg: &TerrainConfig) -> Result<Self, SdkError> {
        let terrain = PlanetTerrain::new(cfg.world_seed, cfg.terrain, cfg.cells_per_edge)
            .map_err(|e| SdkError::App(format!("boulder terrain: {e}")))?;
        Ok(Self {
            terrain: Arc::new(terrain),
            seed: cfg.world_seed,
            settle: cfg.settle_each_frame,
            shapes: Vec::new(),
            material: None,
            tiers: Default::default(),
        })
    }

    pub(crate) fn setup(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        // The planet's own grey: a bright-ground texel of the middle row (rock is less dusty
        // than regolith), sRGB to linear.
        let palette = palette_rgba8_airless(self.seed);
        let row = 4 * PALETTE_W as usize;
        let mid = palette.len() / row / 2;
        let texel = palette[mid * row + 4 * (PALETTE_W as usize * 2 / 3)];
        let g = ((f32::from(texel) / 255.0 + 0.055) / 1.055).powf(2.4);
        self.material = Some(scene.add_material(Material {
            base_color: [g, g, g, 1.0],
            ..Material::default()
        })?);
        // The second set is for rocks on ground facing away from the sun: every normal is the
        // ground's, so like that ground they get no direct light, only the bounce (the engine has
        // no terrain cast shadows on instances, and a lit rock on a black slope reads as floating).
        for bucket in 0..2 * VARIANTS {
            let mut vertices = rock_mesh((bucket % VARIANTS) as u64);
            if bucket >= VARIANTS {
                for v in &mut vertices {
                    v.normal = [0.0, 1.0, 0.0];
                }
            }
            let indices: Vec<u32> = (0..vertices.len() as u32).collect();
            let mesh = resources.create_lit_mesh("boulder", &vertices, &indices)?;
            let (centre, radius) = engine_sdk::bounding_sphere(vertices.iter().map(|v| v.position));
            self.shapes.push(Shape {
                mesh,
                centre,
                radius,
            });
        }
        Ok(())
    }

    /// Starts and collects placement jobs for the eye at `position`, `altitude_m` above the
    /// ground, and puts the current rocks into the scene.
    pub(crate) fn update(&mut self, position: DVec3, altitude_m: f64, scene: &mut SceneState) {
        let Some(material) = self.material else {
            return;
        };
        let radius = self.terrain.params().radius;
        let dir = position.normalize_or(DVec3::Y);
        let frame = scene.frames.root();
        let to_sun = (-scene.light.direction).as_dvec3().normalize_or(DVec3::Y);
        scene.instances.clear();
        for (tier, t) in BOULDER_TIERS.iter().zip(&mut self.tiers) {
            let moved = t.at.is_none_or(|(d, a)| {
                let step = tier.range_m / 12.0;
                (d - dir).length() * radius > step || (a - altitude_m).abs() > step
            });
            if altitude_m >= tier.range_m {
                // Too high for this tier: drop its rocks, no worker.
                *t = Tier::default();
            } else if moved && t.job.is_none() {
                t.at = Some((dir, altitude_m));
                let terrain = Arc::clone(&self.terrain);
                t.job = Some(std::thread::spawn(move || {
                    boulders_around(&terrain, dir, altitude_m, tier)
                }));
            }
            if t.job
                .as_ref()
                .is_some_and(|j| self.settle || j.is_finished())
                && let Some(job) = t.job.take()
            {
                match job.join() {
                    Ok(rocks) => {
                        t.rocks = rocks;
                        t.sun = None;
                    }
                    Err(_) => engine_sdk::tracing::warn!("boulder placement panicked"),
                }
            }
            if t.sun.is_none_or(|s| s.dot(to_sun) < SUN_STEP_COS) {
                t.sun = Some(to_sun);
                t.items = (0..2 * VARIANTS)
                    .filter_map(|bucket| {
                        let items: Vec<_> = t
                            .rocks
                            .iter()
                            .filter(|r| {
                                let shaded = usize::from(r.ground_normal.dot(to_sun) <= 0.0);
                                (r.bits % VARIANTS as u64) as usize + VARIANTS * shaded == bucket
                            })
                            .filter_map(|r| {
                                Some(transform(r, WorldPos::new(frame, r.position).ok()?))
                            })
                            .collect();
                        (!items.is_empty()).then(|| (bucket, items.into()))
                    })
                    .collect();
            }
            for (bucket, items) in &t.items {
                let s = self.shapes[*bucket];
                scene.instances.push(InstanceBatch {
                    mesh: s.mesh,
                    material,
                    bound_center: s.centre,
                    bound_radius: s.radius,
                    items: Arc::clone(items),
                    shadow_lods: Vec::new(),
                });
            }
        }
    }
}

/// Square to the ground, turned by the rock's own heading.
fn transform(r: &Boulder, position: WorldPos) -> InstanceTransform {
    let up = r.ground_normal.as_vec3();
    let yaw = (unit_f64(splitmix64(r.bits)) * std::f64::consts::TAU) as f32;
    InstanceTransform {
        position,
        rotation: Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(yaw),
        scale: Vec3::splat(r.radius_m as f32),
    }
}

/// A unit-size jagged rock: an icosahedron split once, each corner pushed in or out by a hash,
/// squashed, with one flat normal per face.
fn rock_mesh(variant: u64) -> Vec<VertexPosNormalUv> {
    let t = (1.0 + 5.0f32.sqrt()) * 0.5;
    #[rustfmt::skip]
    let corners: [[f32; 3]; 12] = [
        [-1.0, t, 0.0], [1.0, t, 0.0], [-1.0, -t, 0.0], [1.0, -t, 0.0],
        [0.0, -1.0, t], [0.0, 1.0, t], [0.0, -1.0, -t], [0.0, 1.0, -t],
        [t, 0.0, -1.0], [t, 0.0, 1.0], [-t, 0.0, -1.0], [-t, 0.0, 1.0],
    ];
    #[rustfmt::skip]
    const FACES: [[usize; 3]; 20] = [
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];
    // The push depends on the direction only, so faces sharing a corner stay closed.
    let corner = |p: Vec3| -> Vec3 {
        let d = p.normalize();
        let key = d.to_array().iter().fold(splitmix64(variant + 1), |h, v| {
            splitmix64(h ^ u64::from(((v * 1000.0).round() as i32).cast_unsigned()))
        });
        d * (0.65 + 0.6 * unit_f64(key) as f32) * Vec3::new(1.0, SQUASH, 1.0)
    };
    let mut out = Vec::with_capacity(FACES.len() * 4 * 3);
    for f in FACES {
        let [a, b, c] = f.map(|i| Vec3::from(corners[i]).normalize());
        let (ab, bc, ca) = (a + b, b + c, c + a);
        for tri in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            let mut p = tri.map(corner);
            let mut n = (p[1] - p[0]).cross(p[2] - p[0]);
            if n.dot(p[0] + p[1] + p[2]) < 0.0 {
                p.swap(1, 2);
                n = -n;
            }
            let normal = n.normalize().to_array();
            out.extend(p.map(|q| VertexPosNormalUv {
                position: q.to_array(),
                normal,
                uv: [0.0, 0.0],
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rock_faces_point_outward() {
        for v in 0..VARIANTS as u64 {
            let mesh = rock_mesh(v);
            assert_eq!(mesh.len(), 240);
            for t in mesh.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(t[i].position));
                let n = Vec3::from(t[0].normal);
                assert!(n.dot(a + b + c) > 0.0 && n.dot((b - a).cross(c - a)) > 0.0);
            }
        }
    }
}
