//! Putting the village together: the terrain, streets, buildings, props and trees as meshes and
//! instance batches in the scene, and the list of things that move or glow (ADR-0105, ADR-0106).

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI};

use conventional_3d::foliage::{self, FoliageMesh};
use conventional_3d::kit::{self, MeshBuilder, Parts, Surface};
use conventional_3d::mesh_lod::{LodBatch, LodMeshLevel, build_chain};
use conventional_3d::scatter::{ScatterRegion, ScatterSettings, scatter_batch};
use engine_sdk::prelude::*;
use engine_sdk::{InstanceBatch, MeshHandle, bounding_sphere};

use crate::look::Looks;
use crate::world::{self, Kind, WATER_LEVEL};

/// A mesh set that moves: item indices in `scene.items`, the pivot and the rest orientation.
#[derive(Debug, Clone)]
pub struct Mover {
    /// Indices into `scene.items`.
    pub items: Vec<usize>,
    /// Pivot in world space.
    pub pivot: DVec3,
    /// Orientation at rest.
    pub rest: Quat,
}

/// Where the tavern is and what is in it.
#[derive(Debug, Clone)]
pub struct Tavern {
    /// Middle of the footprint at ground level.
    pub at: Vec3,
    /// Yaw of the building.
    pub yaw: f32,
    /// Interior marks, in building coordinates.
    pub hearth: kit::Hearth,
    /// Half the footprint in building coordinates (x, z).
    pub half: [f32; 2],
}

impl Tavern {
    /// How far indoors a point is, 0 outside and 1 well inside (a short ramp across the walls).
    #[must_use]
    pub fn indoors(&self, p: Vec3) -> f32 {
        let l = Quat::from_rotation_y(-self.yaw) * (p - self.at);
        let d = (self.half[0] - l.x.abs()).min(self.half[1] - l.z.abs());
        let t = ((d + 0.3) / 1.2).clamp(0.0, 1.0);
        if l.y < -0.5 || l.y > 6.0 {
            0.0
        } else {
            t * t * (3.0 - 2.0 * t)
        }
    }

    /// A point given in the tavern's own coordinates, in the world.
    #[must_use]
    pub fn to_world(&self, p: Vec3) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * p + self.at
    }
}

/// What `assemble` made besides the static items.
pub struct Assembled {
    /// Trees by level of detail.
    pub lod: Vec<LodBatch>,
    /// Plain batches (grass).
    pub plain: Vec<InstanceBatch>,
    /// The mill wheel.
    pub wheel: Mover,
    /// The tavern sign.
    pub sign: Mover,
    /// Chimney tops (smoke rises there).
    pub chimneys: Vec<Vec3>,
    /// Lantern flames, windows' glow points and other fixed point lights: (position, colour, range).
    pub lamps: Vec<(Vec3, [f32; 3], f32)>,
    /// The tavern.
    pub tavern: Tavern,
    /// Static triangles drawn.
    pub triangles: usize,
}

type Statics = BTreeMap<(Surface, bool), MeshBuilder>;

fn add(statics: &mut Statics, parts: &Parts, yaw: f32, at: Vec3, burnt: bool, snow: bool) {
    for (s, m) in &parts.0 {
        // A burnt building has no lit panes.
        if burnt && *s == Surface::Window {
            continue;
        }
        if *s == Surface::Snow && !snow {
            continue;
        }
        statics
            .entry((*s, burnt))
            .or_default()
            .append(m, Quat::from_rotation_y(yaw), at);
    }
}

fn ground_at(x: f32, z: f32) -> f32 {
    world::height(x, z)
}

fn upload_foliage(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    f: &FoliageMesh,
    label: &'static str,
) -> Result<(MeshHandle, MaterialId), SdkError> {
    let tex = foliage::palette_texture(&f.palette);
    let texture = res.create_texture("palette", tex.width, tex.height, &tex.rgba8)?;
    let material = scene.add_material(Material {
        base_color: [1.0; 4],
        base_color_texture: Some(texture),
        roughness: 1.0,
        ..Material::default()
    })?;
    let mesh = res.create_lit_mesh(label, &f.mesh.vertices, &f.mesh.indices)?;
    Ok((mesh, material))
}

fn forest(x: f64, z: f64) -> bool {
    let r = (x * x + z * z).sqrt();
    r > 85.0 && ((x * 0.03 + 1.0).sin() * (z * 0.027).sin() > -0.15 || r > 140.0)
}

/// Trees and grass: conifers on the hills, broadleaf trees and tufts of grass in the open.
fn foliage_layers(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    out: &mut Assembled,
) -> Result<(), SdkError> {
    let root = scene.frames.root();
    struct Layer {
        name: &'static str,
        mesh: FoliageMesh,
        region: ScatterRegion,
        settings: ScatterSettings,
        mask: fn(f64, f64) -> bool,
        lod: Option<&'static [f32]>,
    }
    let big = |r: f64| ScatterRegion {
        min: [-r, -r],
        max: [r, r],
    };
    let layers = [
        Layer {
            name: "conifer",
            mesh: foliage::conifer(10.0, 4),
            region: big(240.0),
            settings: ScatterSettings {
                seed: 11,
                cell: 7.0,
                min_spacing: 4.5,
                density: 0.9,
                scale: [0.7, 1.4],
                tilt_max: 0.04,
                ..ScatterSettings::default()
            },
            mask: |x, z| forest(x, z) && !world::in_water(x as f32, z as f32, 1.0),
            lod: Some(&[0.5, 0.2]),
        },
        Layer {
            name: "broadleaf",
            mesh: foliage::broadleaf(7.0, 6),
            region: big(110.0),
            settings: ScatterSettings {
                seed: 23,
                cell: 14.0,
                min_spacing: 9.0,
                density: 0.55,
                scale: [0.8, 1.2],
                tilt_max: 0.05,
                ..ScatterSettings::default()
            },
            mask: |x, z| {
                let r = (x * x + z * z).sqrt();
                r > 30.0
                    && !forest(x, z)
                    && !world::occupied(x as f32, z as f32, 4.0)
                    && !world::in_water(x as f32, z as f32, 1.5)
            },
            lod: Some(&[0.5, 0.2]),
        },
        Layer {
            name: "grass",
            mesh: foliage::grass_tuft(12, 0.2, 0.32),
            region: big(80.0),
            settings: ScatterSettings {
                seed: 37,
                cell: 1.0,
                min_spacing: 0.55,
                density: 0.7,
                scale: [0.7, 1.4],
                tilt_max: 0.25,
                ..ScatterSettings::default()
            },
            mask: |x, z| {
                !forest(x, z)
                    && !world::occupied(x as f32, z as f32, 0.6)
                    && !world::in_water(x as f32, z as f32, 0.3)
            },
            lod: None,
        },
    ];
    for l in layers {
        let (mesh, material) = upload_foliage(res, scene, &l.mesh, l.name)?;
        let mask = l.mask;
        let g = move |x: f64, z: f64| {
            mask(x, z)
                .then(|| f64::from(ground_at(x as f32, z as f32)))
                .filter(|h| *h > f64::from(WATER_LEVEL) + 0.2)
        };
        let batch = scatter_batch(
            mesh,
            material,
            &l.mesh.mesh,
            root,
            DVec3::ZERO,
            &l.region,
            &l.settings,
            &g,
        )
        .map_err(|e| SdkError::App(e.to_string()))?;
        let Some(ratios) = l.lod else {
            out.plain.push(batch);
            continue;
        };
        let chain = build_chain(&l.mesh.mesh, ratios).map_err(|e| SdkError::App(e.into()))?;
        let mut levels = Vec::new();
        for (k, lv) in chain.iter().enumerate() {
            let m = if k == 0 {
                mesh
            } else {
                res.create_lit_mesh(l.name, &lv.mesh.vertices, &lv.mesh.indices)?
            };
            let (bound_center, bound_radius) =
                bounding_sphere(lv.mesh.vertices.iter().map(|v| v.position));
            levels.push(LodMeshLevel {
                mesh: m,
                bound_center,
                bound_radius,
                error: lv.error,
                triangles: lv.triangles,
            });
        }
        out.lod.push(
            LodBatch::new(levels, material, batch.items).map_err(|e| SdkError::App(e.into()))?,
        );
    }
    Ok(())
}

/// A mover made of the parts of `parts` uploaded as items at `pivot`.
fn mover(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    looks: &Looks,
    parts: &Parts,
    pivot: DVec3,
    rest: Quat,
) -> Result<Mover, SdkError> {
    let root = scene.frames.root();
    let mut items = Vec::new();
    for (s, m) in &parts.0 {
        if m.is_empty() {
            continue;
        }
        let mesh = res.create_lit_mesh("mover", &m.vertices, &m.indices)?;
        let mut item =
            RenderItem::new(mesh, WorldPos::new(root, pivot)?).with_material(looks.surface[s]);
        item.rotation = rest;
        items.push(scene.items.len());
        scene.items.push(item);
    }
    Ok(Mover { items, pivot, rest })
}

/// Build everything static and report what moves.
pub fn assemble(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    looks: &Looks,
    snow: bool,
) -> Result<Assembled, SdkError> {
    let root = scene.frames.root();
    // Terrain.
    let terrain = kit::tiled_terrain(world::HALF_EXTENT, 260, 6.0, &world::height);
    let mesh = res.create_lit_mesh("terrain", &terrain.vertices, &terrain.indices)?;
    scene
        .items
        .push(RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(looks.ground));
    // Cobbles: the square and the streets.
    let mut paving = MeshBuilder::new();
    let sq = world::SQUARE;
    let rows: Vec<[f32; 2]> = (0..=10)
        .map(|i| [0.0, sq[1] + (sq[3] - sq[1]) * i as f32 / 10.0])
        .collect();
    paving.append_at(
        &kit::ribbon(&rows, sq[2] - sq[0], 1.6, 0.05, &world::height),
        Vec3::ZERO,
    );
    for s in world::streets() {
        // Resample so the ribbon follows the ground.
        let mut pts = Vec::new();
        for w in s.points.windows(2) {
            let n = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / 2.5)
                .ceil()
                .max(1.0) as u32;
            for i in 0..n {
                let t = i as f32 / n as f32;
                pts.push([
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                ]);
            }
        }
        pts.push(*s.points.last().expect("a street has points"));
        paving.append_at(
            &kit::ribbon(&pts, s.width, 1.6, 0.04, &world::height),
            Vec3::ZERO,
        );
    }
    let mut statics = Statics::new();
    statics
        .entry((Surface::Paving, false))
        .or_default()
        .append_at(&paving, Vec3::ZERO);
    let mut out = Assembled {
        lod: Vec::new(),
        plain: Vec::new(),
        wheel: Mover {
            items: Vec::new(),
            pivot: DVec3::ZERO,
            rest: Quat::IDENTITY,
        },
        sign: Mover {
            items: Vec::new(),
            pivot: DVec3::ZERO,
            rest: Quat::IDENTITY,
        },
        chimneys: Vec::new(),
        lamps: Vec::new(),
        tavern: Tavern {
            at: Vec3::ZERO,
            yaw: 0.0,
            hearth: kit::tavern_interior(1.0, 1.0, 1.0).1,
            half: [0.0, 0.0],
        },
        triangles: 0,
    };
    let warm = [1.0, 0.55, 0.22];
    // Buildings.
    let mut wheel_at = None;
    let mut sign_at: Option<(Vec3, f32)> = None;
    for b in world::buildings() {
        let at = Vec3::new(b.at[0], ground_at(b.at[0], b.at[1]), b.at[1]);
        let rot = Quat::from_rotation_y(b.yaw);
        let place = |p: Vec3| rot * p + at;
        let mut front_light = |width: f32, depth: f32, h: f32, range: f32| {
            out.lamps
                .push((place(Vec3::new(0.0, h, depth * 0.5 + 1.6)), warm, range));
            let _ = width;
        };
        match &b.kind {
            Kind::House(spec) => {
                add(&mut statics, &kit::house(spec), b.yaw, at, false, snow);
                front_light(spec.width, spec.depth, 1.6, 7.0);
                if let Some(cx) = spec.chimney {
                    let top =
                        spec.floors as f32 * spec.storey + spec.pitch * spec.depth * 0.5 + 1.2;
                    out.chimneys.push(place(Vec3::new(cx, top, 0.0)));
                }
            }
            Kind::Barn(spec) => add(&mut statics, &kit::house(spec), b.yaw, at, true, snow),
            Kind::Church => add(&mut statics, &kit::church(), b.yaw, at, false, snow),
            Kind::Mill => {
                let (parts, axle) = kit::mill_house();
                add(&mut statics, &parts, b.yaw, at, false, snow);
                wheel_at = Some(place(axle));
            }
            Kind::Tavern(spec) => {
                let (inside, hearth) = kit::tavern_interior(spec.width, spec.depth, spec.storey);
                add(&mut statics, &kit::house(spec), b.yaw, at, false, snow);
                add(&mut statics, &inside, b.yaw, at, false, snow);
                out.tavern = Tavern {
                    at,
                    yaw: b.yaw,
                    hearth,
                    half: [spec.width * 0.5, spec.depth * 0.5],
                };
                // Firelight and the hanging lamps: the room is lit from inside against the dusk.
                out.lamps.push((
                    place(out.tavern.hearth.fire + Vec3::new(0.0, 0.7, 0.0)),
                    [1.0, 0.42, 0.12],
                    9.0,
                ));
                for l in out.tavern.hearth.lamps {
                    out.lamps.push((place(l), [0.55, 0.32, 0.15], 8.0));
                }
                out.chimneys.push(place(Vec3::new(
                    -5.1,
                    2.0 * spec.storey + spec.pitch * 5.4 + 1.2,
                    0.0,
                )));
                sign_at = Some((
                    place(Vec3::new(
                        spec.door_x + 2.6,
                        spec.storey - 0.35,
                        spec.depth * 0.5 + 1.3,
                    )),
                    b.yaw + FRAC_PI_2,
                ));
                // The bracket for the sign, fixed to the front wall.
                let (_, bracket) = kit::sign_board();
                add(
                    &mut statics,
                    &bracket,
                    b.yaw - FRAC_PI_2,
                    place(Vec3::new(
                        spec.door_x + 2.6 - 0.0,
                        spec.storey - 0.35,
                        spec.depth * 0.5 + 0.05,
                    )),
                    false,
                    snow,
                );
            }
        }
    }
    // The square: a well, stalls, lanterns and barrels.
    add(
        &mut statics,
        &kit::well(1.2),
        0.0,
        Vec3::new(0.0, ground_at(0.0, 0.0), 0.0),
        false,
        snow,
    );
    for (x, z, yaw, seed) in [
        (-8.0f32, -6.0f32, 0.3f32, 1u32),
        (-9.0, 5.5, -0.2, 2),
        (7.5, -6.5, 0.1, 3),
    ] {
        add(
            &mut statics,
            &kit::stall(2.6, 1.8, seed),
            yaw,
            Vec3::new(x, ground_at(x, z) + 0.05, z),
            false,
            snow,
        );
    }
    let (lamp_post, flame) = kit::lantern_post(3.4);
    for (x, z, yaw) in [
        (-14.0f32, -11.0f32, 0.0f32),
        (14.0, -11.0, PI),
        (-14.0, 11.0, 0.0),
        (14.0, 11.0, PI),
        (13.0, 0.0, PI),
        (-13.0, 0.0, 0.0),
    ] {
        let at = Vec3::new(x, ground_at(x, z), z);
        add(&mut statics, &lamp_post, yaw, at, false, snow);
        out.lamps.push((
            at + Quat::from_rotation_y(yaw) * flame,
            [1.0, 0.62, 0.28],
            11.0,
        ));
    }
    let barrel = kit::barrel(0.95, 0.38);
    let crate_ = kit::crate_box(0.7);
    for (i, (x, z)) in [
        (21.4f32, -7.6f32),
        (21.6, -6.6),
        (21.2, 7.4),
        (21.0, 8.4),
        (20.6, 7.6),
    ]
    .into_iter()
    .enumerate()
    {
        let p = if i % 2 == 0 { &barrel } else { &crate_ };
        add(
            &mut statics,
            p,
            i as f32 * 0.7,
            Vec3::new(x, ground_at(x, z), z),
            false,
            snow,
        );
    }
    // A bridge where the road crosses the stream, a fence round the churchyard and hay.
    let road_x = 9.6;
    let sz = world::stream_z(road_x);
    add(
        &mut statics,
        &kit::bridge(11.0, 4.4, world::PLATEAU + 0.02, 2.2),
        FRAC_PI_2,
        Vec3::new(road_x, 0.0, sz),
        false,
        snow,
    );
    let fence = kit::fence(12.0);
    for (x, z, yaw) in [
        (-4.0f32, -14.2f32, 0.0f32),
        (10.0, -14.2, 0.0),
        (-6.0f32, -44.0, 0.0),
    ] {
        add(
            &mut statics,
            &fence,
            yaw,
            Vec3::new(x, ground_at(x, z), z),
            false,
            snow,
        );
    }
    let bale = kit::hay_bale(0.6, 1.1);
    for (x, z, yaw) in [
        (36.0f32, 30.0f32, 0.3f32),
        (37.4, 31.0, 1.2),
        (36.7, 29.0, 0.7),
    ] {
        add(
            &mut statics,
            &bale,
            yaw,
            Vec3::new(x, ground_at(x, z), z),
            false,
            snow,
        );
    }
    // Upload the statics.
    for ((s, burnt), m) in statics {
        if m.is_empty() {
            continue;
        }
        out.triangles += m.triangles();
        let mat = if burnt {
            looks.burnt.get(&s).copied().unwrap_or(looks.surface[&s])
        } else {
            looks.surface[&s]
        };
        let mesh = res.create_lit_mesh("village", &m.vertices, &m.indices)?;
        scene
            .items
            .push(RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(mat));
    }
    // The wheel and the sign: parts that move.
    if let Some(p) = wheel_at {
        let wheel = kit::waterwheel(2.3, 0.7, 12);
        out.wheel = mover(
            res,
            scene,
            looks,
            &wheel,
            DVec3::new(f64::from(p.x), 1.75, f64::from(p.z)),
            Quat::IDENTITY,
        )?;
    }
    if let Some((p, yaw)) = sign_at {
        let (board, _) = kit::sign_board();
        let rest = Quat::from_rotation_y(yaw);
        out.sign = mover(
            res,
            scene,
            looks,
            &board,
            DVec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z)),
            rest,
        )?;
    }
    foliage_layers(res, scene, &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indoors_is_one_inside_the_walls_and_zero_outside_and_below_the_ground() {
        let t = Tavern {
            at: Vec3::new(10.0, 0.0, 5.0),
            yaw: 0.7,
            hearth: kit::tavern_interior(12.0, 9.0, 3.0).1,
            half: [6.0, 4.5],
        };
        let inside = t.to_world(Vec3::new(1.0, 1.6, 0.5));
        assert_eq!(t.indoors(inside), 1.0);
        assert_eq!(t.indoors(t.to_world(Vec3::new(9.0, 1.6, 0.0))), 0.0);
        assert_eq!(t.indoors(t.to_world(Vec3::new(1.0, -2.0, 0.0))), 0.0);
        let wall = t.indoors(t.to_world(Vec3::new(5.9, 1.6, 0.0)));
        assert!(wall > 0.0 && wall < 1.0, "{wall}");
    }
}
