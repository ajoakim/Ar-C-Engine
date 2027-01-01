//! Putting the village together: the terrain, streets, buildings, props and trees as meshes and
//! instance batches in the scene, and the list of things that move or glow (ADR-0105, ADR-0106).

use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::FRAC_PI_2;

use conventional_3d::foliage;
use conventional_3d::import::ImportedMesh;
use conventional_3d::kit::{self, MeshBuilder, Parts, Surface, TreeKind};
use conventional_3d::mesh_lod::{LodBatch, LodMeshLevel, build_chain};
use conventional_3d::scatter::{ScatterRegion, ScatterSettings, scatter_batch, scatter_transforms};
use conventional_3d::texgen;
use engine_sdk::prelude::*;
use engine_sdk::{
    InstanceBatch, InstanceTransform, MeshHandle, PbrMap, PbrMaterialDesc, bounding_sphere,
};

use crate::look::{self, Looks};
use crate::world::{self, Kind, WATER_LEVEL};

/// Width of a ground cell in metres: big static meshes are uploaded as one item per cell, so the
/// camera and every shadow layer skip the cells they cannot see (a merged village or terrain mesh
/// has a bounding sphere that no view ever misses).
const CELL_M: f32 = 64.0;

/// Meshes below this many triangles stay one item (every item is a draw, and a frame has a cap).
const SPLIT_FROM_TRIANGLES: usize = 20_000;

/// Upload `vertices` and `indices` as one item per ground cell (by the cell of each triangle's
/// centre), each with its own bounding sphere.
fn push_cells(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    label: &'static str,
    vertices: &[VertexPosNormalUv],
    indices: &[u32],
    material: MaterialId,
    cells: bool,
) -> Result<(), SdkError> {
    let root = scene.frames.root();
    if !cells || indices.len() / 3 < SPLIT_FROM_TRIANGLES {
        let mesh = res.create_lit_mesh(label, vertices, indices)?;
        scene
            .items
            .push(RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(material));
        return Ok(());
    }
    let mut cells: BTreeMap<(i32, i32), Vec<u32>> = BTreeMap::new();
    for t in indices.as_chunks::<3>().0 {
        let p = t.map(|i| vertices[i as usize].position);
        let (x, z) = (
            (p[0][0] + p[1][0] + p[2][0]) / 3.0,
            (p[0][2] + p[1][2] + p[2][2]) / 3.0,
        );
        cells
            .entry(((x / CELL_M).floor() as i32, (z / CELL_M).floor() as i32))
            .or_default()
            .extend_from_slice(t);
    }
    for tris in cells.into_values() {
        let mut remap = BTreeMap::new();
        let mut vs = Vec::new();
        let is: Vec<u32> = tris
            .iter()
            .map(|&i| {
                *remap.entry(i).or_insert_with(|| {
                    vs.push(vertices[i as usize]);
                    vs.len() as u32 - 1
                })
            })
            .collect();
        let mesh = res.create_lit_mesh(label, &vs, &is)?;
        scene
            .items
            .push(RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(material));
    }
    Ok(())
}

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

/// How the town is dressed: the weather and how much clutter stands in the streets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dressing {
    /// Snow on the roofs and the ground.
    pub snow: bool,
    /// Rain has fallen: puddles stand on the paving.
    pub wet: bool,
    /// Street clutter density, 0 (bare streets) to 1.
    pub props: f32,
    /// Direction (x, z, unit) the camera first looks in, zero when unknown: clutter keeps out of
    /// the way of that view.
    pub view: [f32; 2],
    /// Upload big static meshes as one item per ground cell (`--no-cull` keeps them whole).
    pub cells: bool,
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

/// Which material variant a static mesh is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Variant {
    /// The surface's own material.
    Plain,
    /// The burnt variant (the barn).
    Burnt,
    /// A wall of a plastered building: its tone and whether it is on the shaded (north) side.
    Wall(u8, bool),
}

/// The merged static meshes by surface and material variant.
struct Statics {
    /// The plaster surfaces whose walls take the weathered wall materials (those with a bake).
    walls: BTreeSet<Surface>,
    /// The looks' per-surface UV scale, which the upload multiplies back in.
    uv_scale: BTreeMap<Surface, f32>,
    map: BTreeMap<(Surface, Variant), MeshBuilder>,
}

impl Statics {
    fn new(walls: BTreeSet<Surface>, uv_scale: BTreeMap<Surface, f32>) -> Self {
        Self {
            walls,
            uv_scale,
            map: BTreeMap::new(),
        }
    }
}

/// Split a plaster mesh at a placed building into weathered walls and the rest (v1.25, ADR-0136).
/// Vertical faces get wall-space UVs: `u` is the distance along the wall plus a per-building
/// offset over the wall bake's span (two periods, v1.26), `v` the height above the building's
/// ground over its period, so the
/// weathering of the wall texture lies where it belongs (damp at the foot, streaks
/// higher up) and differs from building to building. Faces looking north (-z) take the shaded
/// bake. The returned meshes are in the building's own frame, like the input: the walls by
/// shade, then everything else with its UVs untouched.
fn split_walls(m: &MeshBuilder, yaw: f32, at: Vec3) -> ([MeshBuilder; 2], MeshBuilder) {
    let rot = Quat::from_rotation_y(yaw);
    let b = |k: u32| kit::hash01((at.x * 7.3 + at.z * 13.1) as i32 as u32, 40 + k);
    let span = texgen::WALL_PERIOD_M * texgen::WALL_SPAN as f32;
    let off = b(1) * span;
    let mut walls = [MeshBuilder::new(), MeshBuilder::new()];
    let mut rest = MeshBuilder::new();
    // The height fold below is per vertex, so a long triangle that straddles it (the ear-clipped
    // face of a masonry wall) would smear the texture between its two sides: cut it there first.
    let cut = cut_at_height(m, texgen::WALL_PERIOD_M);
    let m = &cut;
    for t in m.indices.as_chunks::<3>().0 {
        let n = rot * Vec3::from_array(m.vertices[t[0] as usize].normal);
        let (dst, wall) = if n.y.abs() > 0.5 {
            (&mut rest, false)
        } else {
            (&mut walls[usize::from(n.z < -0.35)], true)
        };
        let base = dst.vertices.len() as u32;
        for &i in t {
            let mut v = m.vertices[i as usize];
            if wall {
                let p = rot * Vec3::from_array(v.position) + at;
                // Right along the wall as seen from outside (up x normal). A bulged or skewed
                // wall has a slightly different normal on every facet, and the normal of each
                // triangle gave it its own texture phase (patches with straight diagonal edges
                // in the plaster, ADR-0157): a facet within 30 degrees of a face of the box
                // takes that face's direction; round turrets and bays keep their own.
                let nl = Vec3::from_array(m.vertices[t[0] as usize].normal);
                let flat = if nl.z.abs() >= nl.x.abs() {
                    Vec3::new(0.0, 0.0, nl.z.signum())
                } else {
                    Vec3::new(nl.x.signum(), 0.0, 0.0)
                };
                let hl = nl.x.hypot(nl.z).max(1e-6);
                let nv = if nl.x.abs().max(nl.z.abs()) / hl > 0.866 {
                    rot * flat
                } else {
                    n
                };
                let u = p.x * nv.z - p.z * nv.x + off;
                // Above the period the wall mirrors back (a tall gable stays plain plaster).
                let period = texgen::WALL_PERIOD_M;
                let h = v.position[1].max(0.0);
                let h = if h > period { 2.0 * period - h } else { h };
                v.uv = [u / span, -h / period];
            }
            dst.vertices.push(v);
        }
        dst.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }
    (walls, rest)
}

/// `m` with every steep triangle that crosses the plane y = `y` cut along it (positions, normals and
/// UVs interpolated), so a per-vertex function of height that folds at `y` is exact on both sides.
fn cut_at_height(m: &MeshBuilder, y: f32) -> MeshBuilder {
    let mut out = MeshBuilder::new();
    out.vertices = m.vertices.clone();
    let lerp = |a: VertexPosNormalUv, b: VertexPosNormalUv, t: f32| {
        let l =
            |p: &[f32], q: &[f32]| std::array::from_fn::<f32, 3, _>(|i| p[i] + (q[i] - p[i]) * t);
        VertexPosNormalUv {
            position: l(&a.position, &b.position),
            normal: l(&a.normal, &b.normal),
            uv: [
                a.uv[0] + (b.uv[0] - a.uv[0]) * t,
                a.uv[1] + (b.uv[1] - a.uv[1]) * t,
            ],
        }
    };
    for t in m.indices.as_chunks::<3>().0 {
        let v = t.map(|i| m.vertices[i as usize]);
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), q| {
            (a.min(q.position[1]), b.max(q.position[1]))
        });
        if lo > y - 1e-4 || hi < y + 1e-4 || v[0].normal[1].abs() > 0.5 {
            out.indices.extend_from_slice(t);
            continue;
        }
        // Clip the triangle to each side of the plane and fan the polygons.
        for keep_below in [true, false] {
            let mut poly: Vec<VertexPosNormalUv> = Vec::new();
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                let (ia, ib) = (
                    (a.position[1] < y) == keep_below,
                    (b.position[1] < y) == keep_below,
                );
                if ia {
                    poly.push(a);
                }
                if ia != ib {
                    poly.push(lerp(
                        a,
                        b,
                        (y - a.position[1]) / (b.position[1] - a.position[1]),
                    ));
                }
            }
            let base = out.vertices.len() as u32;
            out.vertices.extend_from_slice(&poly);
            for k in 1..poly.len().saturating_sub(1) {
                out.indices
                    .extend_from_slice(&[base, base + k as u32, base + k as u32 + 1]);
            }
        }
    }
    out
}

/// Phase of the texture for the instance at `at`: houses with the same material do not repeat
/// each other's pattern (in UV units, so any repeat length works).
fn tex_offset(at: Vec3) -> [f32; 2] {
    let h = |k: u32| kit::hash01((at.x * 7.3 + at.z * 13.1) as i32 as u32, k);
    [h(1), h(2)]
}

fn add(statics: &mut Statics, parts: &Parts, yaw: f32, at: Vec3, burnt: bool, snow: bool) {
    for (s, m) in &parts.0 {
        // A burnt building has no lit panes.
        if burnt && *s == Surface::Window {
            continue;
        }
        if *s == Surface::Snow && !snow {
            continue;
        }
        let rot = Quat::from_rotation_y(yaw);
        let mut put = |variant: Variant, m: &MeshBuilder, shift: bool| {
            let dst = statics.map.entry((*s, variant)).or_default();
            let from = dst.vertices.len();
            dst.append(m, rot, at);
            if shift {
                let o = tex_offset(at);
                // Dressed stone is laid in world space instead: v from the world height and, on a
                // flat face, u along the wall, both over the class tile, so two buildings (or a
                // plinth, a tower and a gate wall) of the same stone share one coursing and one
                // texel density across their seams. The upload multiplies by the surface's
                // `uv_scale`, so divide it out here.
                let tile = texgen::street::class_of(*s)
                    .filter(|c| *c == texgen::street::TexClass::Ashlar)
                    .map(|c| c.spec().tile_m);
                let k = statics.uv_scale.get(s).copied().unwrap_or(1.0);
                // u on every upright triangle that faces within 30 degrees of a side of the
                // building (as `split_walls` does for plaster): along that side in world space, so
                // any yaw gives a world direction, a leaning face (a batter, a corbel) gets one,
                // and a wall end or reveal of an arched mesh no longer keeps its extrusion `u`,
                // which runs with height like `v` and smeared one line of the tile into streaks.
                // The facets of a round tower keep their own `u`: each has its own normal and
                // would shear at the joins.
                let side = |n: [f32; 3]| {
                    let h = n[0].hypot(n[2]);
                    (n[1].abs() < 0.5 && h > 1e-6 && n[0].abs().max(n[2].abs()) / h > 0.866).then(
                        || {
                            let f = if n[2].abs() >= n[0].abs() {
                                Vec3::new(0.0, 0.0, n[2].signum())
                            } else {
                                Vec3::new(n[0].signum(), 0.0, 0.0)
                            };
                            rot * f
                        },
                    )
                };
                let mut along: Vec<Option<Vec3>> =
                    m.vertices.iter().map(|v| side(v.normal)).collect();
                // A triangle takes it only if all three corners do, with one direction; a corner
                // given up spoils its other triangles too, so repeat until nothing changes.
                let mut changed = true;
                while std::mem::take(&mut changed) {
                    for t in m.indices.as_chunks::<3>().0 {
                        let a = along[t[0] as usize];
                        if t.iter().any(|&i| along[i as usize] != a) {
                            for &i in t {
                                along[i as usize] = None;
                            }
                            changed = true;
                        }
                    }
                }
                for ((v, along), src) in dst.vertices[from..].iter_mut().zip(along).zip(&m.vertices)
                {
                    v.uv = [v.uv[0] + o[0], v.uv[1] + o[1]];
                    let Some(t) = tile.filter(|_| v.normal[1].abs() < 0.5) else {
                        continue;
                    };
                    v.uv[1] = -v.position[1] / t / k;
                    if let Some(n) = along {
                        // A face of a varied stone wall keeps its panel's window (the kit's jump
                        // of `u`, recovered from the mesh's own vertex), so the tile does not
                        // repeat along the wall.
                        let phase = kit::street::panel_phase(src.uv[0] * k, src.position[0], t);
                        v.uv[0] = (v.position[0] * n.z - v.position[2] * n.x) / t / k + phase / k;
                    }
                }
            }
        };
        if !burnt && statics.walls.contains(s) {
            let tone = (kit::hash01((at.x * 7.3 + at.z * 13.1) as i32 as u32, 39)
                * f32::from(look::WALL_TONES)) as u8;
            let (walls, rest) = split_walls(m, yaw, at);
            put(Variant::Plain, &rest, true);
            for (shade, w) in walls.iter().enumerate() {
                put(
                    Variant::Wall(tone.min(look::WALL_TONES - 1), shade == 1),
                    w,
                    false,
                );
            }
        } else {
            put(
                if burnt {
                    Variant::Burnt
                } else {
                    Variant::Plain
                },
                m,
                // An emblem or stain cell is a whole picture: a phase offset would sample its
                // neighbours (a stain card showed the cream "repair" cell as a hard rectangle).
                !matches!(*s, Surface::SignBoard | Surface::Stain),
            );
        }
    }
}

fn ground_at(x: f32, z: f32) -> f32 {
    world::height(x, z)
}

/// Whether trees may stand at (x, z): outside the town, the vineyards, the castle and the water.
fn wooded(x: f64, z: f64, clear: [f32; 2]) -> bool {
    let (xf, zf) = (x as f32, z as f32);
    (xf - clear[0]).hypot(zf - clear[1]) > 18.0
        && !world::occupied(xf, zf, 5.0)
        && !world::in_water(xf, zf, 1.2)
        && world::vineyard_mask(xf, zf) < 0.05
        && world::castle_distance(xf, zf) > 16.0
        && ((xf - world::ABBEY_AT[0]).powi(2) + (zf - world::ABBEY_AT[1]).powi(2)).sqrt() > 26.0
}

/// A slow field in [0, 1] that mixes the species into groves.
fn grove(x: f64, z: f64, k: f64) -> f64 {
    0.5 + 0.25 * ((x * 0.021 + k).sin() + (z * 0.017 - k * 1.3).cos())
}

/// One species of tree as two level-of-detail batches (bark and foliage) at the same places.
#[allow(clippy::too_many_arguments)]
fn tree_layer(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    looks: &Looks,
    out: &mut Assembled,
    kind: TreeKind,
    seed: u32,
    region: f64,
    settings: ScatterSettings,
    mask: &dyn Fn(f64, f64) -> bool,
    ratios: &'static [f32],
) -> Result<(), SdkError> {
    let root = scene.frames.root();
    let t = kit::tree(kind, seed);
    let leaf_surface = if matches!(kind, TreeKind::Fir | TreeKind::Spruce | TreeKind::Cypress) {
        Surface::TreeNeedle
    } else {
        Surface::TreeLeaf
    };
    let g = move |x: f64, z: f64| {
        mask(x, z)
            .then(|| f64::from(ground_at(x as f32, z as f32)))
            .filter(|h| *h > f64::from(WATER_LEVEL) + 0.4)
    };
    let sizes = ScatterRegion {
        min: [-region, -region],
        max: [region, region],
    };
    for (mesh, surface) in [(&t.bark, Surface::Bark), (&t.leaves, leaf_surface)] {
        let handle = res.create_lit_mesh("tree", &mesh.vertices, &mesh.indices)?;
        let material = looks.surface[&surface];
        let batch = scatter_batch(
            handle,
            material,
            mesh,
            root,
            DVec3::ZERO,
            &sizes,
            &settings,
            &g,
        )
        .map_err(|e| SdkError::App(e.to_string()))?;
        if batch.items.is_empty() {
            continue;
        }
        // Leaves and needles: one tint per grove, the trees of a tint a batch of their own.
        let tinted = looks.tints.get(&surface).filter(|v| !v.is_empty());
        let groups: Vec<(MaterialId, Vec<InstanceTransform>)> = match tinted {
            Some(variants) => {
                let mut by_tint = vec![Vec::new(); variants.len()];
                for it in batch.items.iter().copied() {
                    let at = it.position.local();
                    by_tint[world::grove_tint(at.x as f32, at.z as f32, variants.len())].push(it);
                }
                variants.iter().copied().zip(by_tint).collect()
            }
            None => vec![(material, batch.items.to_vec())],
        };
        for (material, items) in groups {
            if !items.is_empty() {
                out.lod
                    .push(lod_batch(res, mesh, handle, material, items, ratios)?);
            }
        }
    }
    Ok(())
}

fn lod_batch(
    res: &mut Resources<'_>,
    mesh: &ImportedMesh,
    handle: MeshHandle,
    material: MaterialId,
    items: Vec<engine_sdk::InstanceTransform>,
    ratios: &[f32],
) -> Result<LodBatch, SdkError> {
    let chain = build_chain(mesh, ratios).map_err(|e| SdkError::App(e.into()))?;
    let mut levels = Vec::new();
    for (k, lv) in chain.iter().enumerate() {
        let m = if k == 0 {
            handle
        } else {
            res.create_lit_mesh("tree", &lv.mesh.vertices, &lv.mesh.indices)?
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
    LodBatch::new(levels, material, items).map_err(|e| SdkError::App(e.into()))
}

/// A texels-per-colour width of the palette of a ground-cover material: the colours stay crisp
/// through the mip chain's first levels (a 4 texel palette would blur to its mean at once).
const PALETTE_SPAN: usize = 16;

/// The lit material of a ground-cover mesh (grass, flowers, climbers): its palette as the base
/// colour and a negative `sway` (v1.31, ADR-0144), so it bends from a third of a metre up. `sway`
/// is the amplitude in metres at wind 1, already times the wind strength.
fn cover_material(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    palette: &[[u8; 4]; foliage::PALETTE_LEN as usize],
    sway: f32,
) -> Result<MaterialId, SdkError> {
    let rgba8: Vec<u8> = palette
        .iter()
        .flat_map(|c| std::iter::repeat_n(*c, PALETTE_SPAN))
        .flatten()
        .collect();
    let id = res.create_pbr_material(&PbrMaterialDesc {
        alpha_cutoff: 0.0,
        parallax: 0.0,
        sway: -sway,
        anti_tile: 0.0,
        detail: 0.0,
        detail_metres: [1.0, 1.0],
        casts_shadow: true,
        label: "cover",
        base: PbrMap {
            width: foliage::PALETTE_LEN * PALETTE_SPAN as u32,
            height: 1,
            rgba8: &rgba8,
        },
        normal: None,
        orm: None,
        roughness: 0.85,
        metallic: 0.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.1,
        reflectance: 0.3,
        normal_strength: 1.0,
        occlusion_strength: 1.0,
        emissive: [0.0; 3],
    })?;
    scene.add_material(Material {
        base_color: [1.0; 4],
        base_color_texture: Some(id),
        roughness: 0.85,
        ..Material::default()
    })
}

/// Levels of a grass tuft beyond the full one: (blades, blade width times the full tuft's, error in
/// metres). Blades times width stays 12, so the cover does; the error is a quarter of the tuft's
/// radius for the middle level and its whole width for the far one (the meadow's levels, scaled to
/// this tuft).
const GRASS_LODS: [(u32, f32, f32); 2] = [(5, 2.4, 0.05), (2, 6.0, 0.22)];

/// One level of a distance chain from a mesh already uploaded as `handle`.
fn level_of(mesh: &ImportedMesh, handle: MeshHandle, error: f32) -> LodMeshLevel {
    let (bound_center, bound_radius) = bounding_sphere(mesh.vertices.iter().map(|v| v.position));
    LodMeshLevel {
        mesh: handle,
        bound_center,
        bound_radius,
        error,
        triangles: mesh.indices.len() / 3,
    }
}

/// Trees and grass: oaks, limes and poplars in the valley, firs and spruces on the hills, and
/// tufts of grass in the open.
/// How many parts `assemble_foliage` has: the loading screen runs one per window event round.
pub const FOLIAGE_PARTS: usize = 5;

/// Part `part` (below [`FOLIAGE_PARTS`]) of the trees, grass, flowers, climbers and horizon, in order
/// after `assemble` (part 0 and 1 the trees, 2 the grass and wildflowers, 3 the meadow cover, 4
/// the climbers and the horizon).
///
/// # Errors
/// A refused upload.
pub fn assemble_foliage(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    looks: &Looks,
    out: &mut Assembled,
    clear: [f32; 2],
    part: usize,
) -> Result<(), SdkError> {
    let root = scene.frames.root();
    let wind = looks.wind;
    let s = |seed: u64, cell: f64, spacing: f64, density: f32, scale: [f32; 2]| ScatterSettings {
        seed,
        cell,
        min_spacing: spacing,
        density,
        scale,
        tilt_max: 0.04,
        max_slope: 0.9,
        ..ScatterSettings::default()
    };
    const RATIOS: &[f32] = &[0.35, 0.12];
    if part == 0 {
        // Hills: firs and spruces above the valley floor, oaks and limes below and in the groves.
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Fir,
            1,
            250.0,
            s(11, 9.0, 4.6, 1.0, [0.8, 1.3]),
            &|x, z| {
                wooded(x, z, clear)
                    && (f64::from(ground_at(x as f32, z as f32)) > 14.0 || grove(x, z, 1.0) > 0.62)
            },
            RATIOS,
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Fir,
            2,
            250.0,
            s(12, 9.0, 4.6, 0.9, [0.8, 1.3]),
            &|x, z| {
                wooded(x, z, clear)
                    && (f64::from(ground_at(x as f32, z as f32)) > 14.0 || grove(x, z, 2.0) > 0.62)
            },
            RATIOS,
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Spruce,
            3,
            250.0,
            s(13, 9.0, 4.6, 0.85, [0.8, 1.25]),
            &|x, z| wooded(x, z, clear) && f64::from(ground_at(x as f32, z as f32)) > 20.0,
            RATIOS,
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Oak,
            4,
            250.0,
            s(14, 10.0, 6.0, 0.8, [0.8, 1.25]),
            &|x, z| {
                wooded(x, z, clear)
                    && f64::from(ground_at(x as f32, z as f32)) < 30.0
                    && z < 100.0
                    && grove(x, z, 3.0) > 0.42
            },
            RATIOS,
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Oak,
            5,
            250.0,
            s(15, 10.0, 6.0, 0.7, [0.8, 1.25]),
            &|x, z| {
                wooded(x, z, clear)
                    && f64::from(ground_at(x as f32, z as f32)) < 30.0
                    && z < 100.0
                    && grove(x, z, 5.0) > 0.45
            },
            RATIOS,
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Round,
            6,
            250.0,
            s(16, 10.0, 6.0, 0.75, [0.8, 1.25]),
            &|x, z| {
                wooded(x, z, clear)
                    && f64::from(ground_at(x as f32, z as f32)) < 26.0
                    && z < 100.0
                    && grove(x, z, 7.0) > 0.4
            },
            RATIOS,
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Poplar,
            7,
            140.0,
            s(17, 9.0, 6.0, 0.55, [0.9, 1.2]),
            &|x, z| {
                let d = (z as f32 - world::river_z(x as f32)).abs();
                wooded(x, z, clear) && (14.0..30.0).contains(&d) && z > 40.0
            },
            RATIOS,
        )?;
    }
    if part == 1 {
        // Variety near the town and the vineyard (v1.30): elms in loose groves, cypresses in ones and
        // twos round the terraces and the outskirts, and poplars along the lanes by the vines.
        let town = |x: f64, z: f64| (x * x + (z - 20.0) * (z - 20.0)).sqrt();
        let near_vines =
            |x: f64, z: f64| (-70.0..125.0).contains(&x) && (-150.0..-40.0).contains(&z);
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Elm,
            8,
            180.0,
            s(18, 10.0, 7.0, 0.7, [0.85, 1.2]),
            &|x, z| {
                wooded(x, z, clear)
                    && (28.0..150.0).contains(&town(x, z))
                    && f64::from(ground_at(x as f32, z as f32)) < 30.0
                    && grove(x, z, 15.0) > 0.5
            },
            RATIOS,
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Cypress,
            9,
            180.0,
            s(19, 9.0, 8.0, 0.4, [0.85, 1.25]),
            &|x, z| {
                wooded(x, z, clear)
                    && (near_vines(x, z) || (24.0..90.0).contains(&town(x, z)))
                    && grove(x, z, 11.0) > 0.5
            },
            // A cypress is thin: the usual simplification leaves only its leader (a lone cone).
            &[0.7, 0.45],
        )?;
        tree_layer(
            res,
            scene,
            looks,
            out,
            TreeKind::Poplar,
            10,
            180.0,
            s(20, 9.0, 8.0, 0.4, [0.9, 1.25]),
            &|x, z| wooded(x, z, clear) && near_vines(x, z) && grove(x, z, 13.0) > 0.5,
            RATIOS,
        )?;
    }
    // Grass tufts in the open near the town, in three palettes that follow the tone of the meadow
    // (dark and lush, plain, dry and yellow), and wildflowers in clumps of four colours.
    let open_ground = move |x: f64, z: f64| {
        (wooded(x, z, clear)
            || ((!world::built(x as f32, z as f32, 0.4) || world::verge(x as f32, z as f32))
                && !world::at_wall_foot(x as f32, z as f32, 1.1)
                && !world::in_water(x as f32, z as f32, 0.3)))
        .then(|| f64::from(ground_at(x as f32, z as f32)))
        .filter(|h| *h > f64::from(WATER_LEVEL) + 0.3)
    };
    let region = ScatterRegion {
        min: [-90.0, -70.0],
        max: [90.0, 130.0],
    };
    let mut upload = |res: &mut Resources<'_>,
                      scene: &mut SceneState,
                      tuft: &foliage::FoliageMesh,
                      settings: ScatterSettings,
                      sway: f32,
                      lods: &[(u32, f32, f32)],
                      mask: &dyn Fn(f32, f32) -> bool|
     -> Result<(), SdkError> {
        let material = cover_material(res, scene, &tuft.palette, sway * wind)?;
        let mesh = res.create_lit_mesh("grass", &tuft.mesh.vertices, &tuft.mesh.indices)?;
        let ground = |x: f64, z: f64| {
            mask(x as f32, z as f32)
                .then(|| open_ground(x, z))
                .flatten()
        };
        if !lods.is_empty() {
            // Distance levels (v1.41): the near tuft, then fewer and wider blades that keep its
            // cover (blades times width) and are picked by the size of their error on the screen.
            let mut levels = vec![level_of(&tuft.mesh, mesh, 0.0)];
            for (blades, width, error) in lods {
                let coarse = foliage::meadow_tuft(*blades, 0.2, 0.32, *width);
                let m =
                    res.create_lit_mesh("grass", &coarse.mesh.vertices, &coarse.mesh.indices)?;
                levels.push(level_of(&coarse.mesh, m, *error));
            }
            let items = scatter_transforms(root, DVec3::ZERO, &region, &settings, &ground)
                .map_err(|e| SdkError::App(e.to_string()))?;
            out.lod
                .push(LodBatch::new(levels, material, items).map_err(|e| SdkError::App(e.into()))?);
            return Ok(());
        }
        let batch = scatter_batch(
            mesh,
            material,
            &tuft.mesh,
            root,
            DVec3::ZERO,
            &region,
            &settings,
            &ground,
        )
        .map_err(|e| SdkError::App(e.to_string()))?;
        out.plain.push(batch);
        Ok(())
    };
    let grass = |seed: u64| ScatterSettings {
        seed,
        cell: 0.8,
        min_spacing: 0.4,
        density: 0.8,
        scale: [0.7, 1.4],
        tilt_max: 0.25,
        ..ScatterSettings::default()
    };
    if part == 2 {
        let mut tuft = foliage::grass_tuft(12, 0.2, 0.32);
        // Lush and dark where the meadow tone is low.
        tuft.palette = [
            [30, 46, 24, 255],
            [58, 84, 38, 255],
            [108, 128, 60, 255],
            [108, 128, 60, 255],
        ];
        upload(res, scene, &tuft, grass(37), 0.07, &GRASS_LODS, &|x, z| {
            world::meadow_tone(x, z) < 0.38
        })?;
        tuft = foliage::grass_tuft(12, 0.2, 0.32);
        upload(res, scene, &tuft, grass(38), 0.07, &GRASS_LODS, &|x, z| {
            (0.38..0.66).contains(&world::meadow_tone(x, z))
        })?;
        tuft.palette = [
            [64, 62, 30, 255],
            [118, 118, 54, 255],
            [166, 160, 88, 255],
            [166, 160, 88, 255],
        ];
        upload(res, scene, &tuft, grass(39), 0.07, &GRASS_LODS, &|x, z| {
            world::meadow_tone(x, z) >= 0.66
        })?;
        // Wildflowers: white, yellow, violet and red, each in its own clumps.
        for (k, (petals, centre)) in [
            ([236, 232, 216], [226, 180, 48]),
            ([232, 200, 70], [186, 116, 30]),
            ([142, 112, 188], [232, 212, 124]),
            ([208, 78, 88], [240, 220, 136]),
        ]
        .into_iter()
        .enumerate()
        {
            let flowers = foliage::wildflowers(7, 0.25, 0.42, petals, centre);
            upload(
                res,
                scene,
                &flowers,
                ScatterSettings {
                    seed: 50 + k as u64,
                    cell: 1.2,
                    min_spacing: 0.9,
                    density: 0.28,
                    scale: [0.8, 1.4],
                    tilt_max: 0.15,
                    ..ScatterSettings::default()
                },
                0.08,
                &[],
                &|x, z| world::flower_patch(x, z, k as u32) > 0.66,
            )?;
        }
    }
    if part == 3 {
        // Close-range cover (v1.31, ADR-0144): tall meadow grass on the slopes and in the lush patches,
        // and dense clumps of red, violet and white flowers with their own leaves, in the patches the
        // flowers already follow. They bend with the wind from a third of a metre up.
        // Tall meadow grass by distance: sixty-four thin blades close up, fourteen and three wider ones
        // further out (the level of detail picks by the size of the error on the screen).
        // Two patches of colour by the meadow's tone: olive, and a drier, yellower green.
        let palettes = [
            [
                [40, 62, 28, 255],
                [86, 118, 46, 255],
                [140, 156, 70, 255],
                [140, 156, 70, 255],
            ],
            [
                [54, 64, 28, 255],
                [110, 124, 50, 255],
                [158, 160, 76, 255],
                [158, 160, 76, 255],
            ],
        ];
        let materials = [
            cover_material(res, scene, &palettes[0], 0.14 * wind)?,
            cover_material(res, scene, &palettes[1], 0.14 * wind)?,
        ];
        let mut levels = Vec::new();
        for (blades, width, error) in [(64, 1.0, 0.0), (14, 2.1, 0.12), (3, 4.0, 0.5)] {
            let tuft = foliage::meadow_tuft(blades, 0.45, 0.8, width);
            let handle = res.create_lit_mesh("meadow", &tuft.mesh.vertices, &tuft.mesh.indices)?;
            let (bound_center, bound_radius) =
                bounding_sphere(tuft.mesh.vertices.iter().map(|v| v.position));
            levels.push(LodMeshLevel {
                mesh: handle,
                bound_center,
                bound_radius,
                error,
                triangles: tuft.mesh.indices.len() / 3,
            });
        }
        let mut meadows = Vec::new();
        for (patch, material) in materials.into_iter().enumerate() {
            let items = scatter_transforms(
                root,
                DVec3::ZERO,
                &region,
                &ScatterSettings {
                    seed: 41,
                    cell: 0.65,
                    min_spacing: 0.35,
                    density: 0.9,
                    scale: [0.6, 1.3],
                    tilt_max: 0.3,
                    ..ScatterSettings::default()
                },
                &|x, z| {
                    ((world::meadow_tone(x as f32, z as f32) >= 0.5) == (patch == 1)
                        && !world::built(x as f32, z as f32, 0.5))
                    .then(|| open_ground(x, z))
                    .flatten()
                },
            )
            .map_err(|e| SdkError::App(e.to_string()))?;
            meadows.push(
                LodBatch::new(levels.clone(), material, items)
                    .map_err(|e| SdkError::App(e.into()))?,
            );
        }
        for (k, (petals, centre)) in [
            ([196, 52, 52], [70, 30, 24]),
            ([146, 106, 196], [232, 212, 124]),
            ([238, 234, 218], [226, 180, 48]),
        ]
        .into_iter()
        .enumerate()
        {
            let mut clump = foliage::wildflowers(12, 0.5, 0.55, petals, centre);
            // A clump is flowers among leaves: the second palette colour is the stem and the leaf.
            clump.palette[0] = [46, 70, 30, 255];
            upload(
                res,
                scene,
                &clump,
                ScatterSettings {
                    seed: 60 + k as u64,
                    cell: 2.0,
                    min_spacing: 1.2,
                    density: 0.55,
                    scale: [0.9, 1.7],
                    tilt_max: 0.12,
                    ..ScatterSettings::default()
                },
                0.09,
                &[],
                &|x, z| {
                    world::flower_patch(x, z, (k as u32 + 1) % 4) > 0.5
                        || ground_at(x, z) > 4.2 && world::flower_patch(x, z, k as u32) > 0.4
                },
            )?;
        }
        out.lod.extend(meadows);
    }
    if part == 4 {
        if OLD_CLIMBERS {
            climbers(res, scene, out, wind)?;
        }
        horizon_ring(res, scene, out)?;
    }
    Ok(())
}

/// Whether the old flat-card ivy and roses (instances turned to the walls, v1.31) are drawn: off,
/// the heroes carry `kit::plants` ivy and roses of real stems and alpha leaves (ADR-0172).
const OLD_CLIMBERS: bool = false;

/// Ivy and climbing roses on the walls (v1.31, ADR-0144): four variant meshes of ivy and of each
/// of three roses, drawn as instances turned to the face of the wall they grow on.
fn climbers(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    out: &mut Assembled,
    wind: f32,
) -> Result<(), SdkError> {
    let root = scene.frames.root();
    let petals = [[0u8; 3], [205, 32, 48], [232, 120, 150], [244, 232, 190]];
    let all = world::climbers();
    for (kind, petal) in petals.into_iter().enumerate() {
        let kind = kind as u32;
        for variant in 0..4u32 {
            let items: Vec<InstanceTransform> = all
                .iter()
                .filter(|c| c.kind == kind && c.variant == variant)
                .map(|c| {
                    let y = ground_at(c.at[0], c.at[1]) + c.lift;
                    Ok(InstanceTransform {
                        position: WorldPos::new(
                            root,
                            DVec3::new(f64::from(c.at[0]), f64::from(y), f64::from(c.at[1])),
                        )
                        .map_err(|e| SdkError::App(e.to_string()))?,
                        rotation: Quat::from_rotation_y(c.yaw),
                        scale: Vec3::splat(c.scale),
                    })
                })
                .collect::<Result<_, SdkError>>()?;
            if items.is_empty() {
                continue;
            }
            // Ivy covers a wall; a rose is a smaller, flowering patch.
            let (w, h, leaves) = if kind == 0 {
                (1.8, 2.7, 640)
            } else {
                (1.4, 2.2, 330)
            };
            let seed = 7 + variant * 31 + kind * 5;
            let patch = foliage::climber(w, h, leaves, seed, (kind > 0).then_some(petal));
            let material = cover_material(res, scene, &patch.palette, 0.03 * wind)?;
            let mesh = res.create_lit_mesh("climber", &patch.mesh.vertices, &patch.mesh.indices)?;
            let (bound_center, bound_radius) =
                bounding_sphere(patch.mesh.vertices.iter().map(|v| v.position));
            out.plain.push(InstanceBatch {
                mesh,
                material,
                bound_center,
                bound_radius,
                items: items.into(),
                shadow_lods: Vec::new(),
            });
        }
    }
    Ok(())
}

/// The far country (v1.31, ADR-0144): a ring of ground from the terrain's square out to 10 km, laid
/// on a square grid of rays so its inner edge is the terrain's own edge, with the ridges, the
/// forest, the rock and the snow massif of `world::horizon_height`. One instance; the atmosphere's
/// aerial perspective hazes it by its depth.
fn horizon_ring(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    out: &mut Assembled,
) -> Result<(), SdkError> {
    const RAYS: usize = 480;
    const RINGS: usize = 80;
    const OUTER: f32 = 40.0;
    let h = world::HALF_EXTENT;
    let mut vertices = Vec::with_capacity((RAYS + 1) * (RINGS + 1));
    for i in 0..=RAYS {
        let a = std::f32::consts::TAU * (i % RAYS) as f32 / RAYS as f32;
        let (sin, cos) = a.sin_cos();
        let edge = h / cos.abs().max(sin.abs());
        for j in 0..=RINGS {
            // Rings crowd towards the terrain, where the eye is nearest.
            let s = 1.0 + (OUTER - 1.0) * (j as f32 / RINGS as f32).powf(2.4);
            let (x, z) = (cos * edge * s, sin * edge * s);
            let y = world::horizon_height(x, z);
            // The normal from the slope over 30 m.
            let e = 30.0;
            let (dx, dz) = (
                world::horizon_height(x + e, z) - world::horizon_height(x - e, z),
                world::horizon_height(x, z + e) - world::horizon_height(x, z - e),
            );
            let n = Vec3::new(-dx, 2.0 * e, -dz).normalize();
            // The colour run is the uv: forest, rock and snow along the palette.
            let u = (world::horizon_tone(x, z, y, world::horizon_up(x, z, 150.0)) + 0.5)
                / foliage::PALETTE_LEN as f32;
            vertices.push(engine_sdk::VertexPosNormalUv {
                position: [x, y, z],
                normal: n.to_array(),
                uv: [u, 0.5],
            });
        }
    }
    let at = |i: usize, j: usize| (i * (RINGS + 1) + j) as u32;
    let mut indices = Vec::with_capacity(RAYS * RINGS * 6);
    for i in 0..RAYS {
        for j in 0..RINGS {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            for tri in [[a, b, c], [a, c, d]] {
                let p = |k: u32| Vec3::from_array(vertices[k as usize].position);
                let up = (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0])).y;
                // Counter-clockwise seen from above.
                if up >= 0.0 {
                    indices.extend_from_slice(&tri);
                } else {
                    indices.extend_from_slice(&[tri[0], tri[2], tri[1]]);
                }
            }
        }
    }
    // Forest, rock, snow, and a spare: dark hazy green (25 per cent less saturated since ADR-0166,
    // so the far hills do not read green against the sky), grey-brown rock, white snow.
    let palette = [
        [75, 100, 77, 255],
        [124, 120, 122, 255],
        [208, 214, 232, 255],
        [208, 214, 232, 255],
    ];
    let material = cover_material(res, scene, &palette, 0.0)?;
    let mesh = res.create_lit_mesh("horizon", &vertices, &indices)?;
    let (bound_center, bound_radius) = bounding_sphere(vertices.iter().map(|v| v.position));
    out.plain.push(InstanceBatch {
        mesh,
        material,
        bound_center,
        bound_radius,
        items: vec![InstanceTransform {
            position: WorldPos::new(scene.frames.root(), DVec3::ZERO)
                .map_err(|e| SdkError::App(e.to_string()))?,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }]
        .into(),
        shadow_lods: Vec::new(),
    });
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

/// How far the paving of the streets and of the square lies above the ground. One value for both:
/// the strip ends on the square's edge, and a centimetre between them opened a dark line across the
/// cobbles (the square's edge stood proud of the strip).
const PAVING_LIFT: f32 = 0.04;

/// Pave a polyline: resampled so the ribbon follows the ground.
fn pave(
    paving: &mut MeshBuilder,
    edges: &mut Parts,
    points: &[[f32; 2]],
    width: f32,
    seed: u32,
    covered: &dyn Fn(f32, f32) -> bool,
) {
    let mut pts = Vec::new();
    for w in points.windows(2) {
        let n = ((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) / 1.5)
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
    pts.push(*points.last().expect("a street has points"));
    // The strip ends exactly on the square's edge, and the kerbs and gutters line it (no grass
    // strip between the facade and the setts, 01-design-brief section 2).
    let sq = world::SQUARE;
    paving.append_at(
        &kit::street::paving(
            &pts,
            width,
            1.6,
            PAVING_LIFT,
            &world::paved_ground,
            Some(sq),
        ),
        Vec3::ZERO,
    );
    edges.place_at(
        &kit::street::road_edge_clear(
            &pts,
            width * 0.5 - 0.32,
            seed,
            PAVING_LIFT,
            &world::paved_ground,
            covered,
        ),
        Vec3::ZERO,
    );
}

/// The highest point of the chimney of a building (the highest vertex of its brick and stone).
fn chimney_top(parts: &Parts) -> Option<Vec3> {
    [Surface::Brick, Surface::Stone]
        .iter()
        .filter_map(|s| parts.0.get(s))
        .flat_map(|m| m.vertices.iter().map(|v| Vec3::from(v.position)))
        .max_by(|a, b| a.y.total_cmp(&b.y))
}

/// Remove every triangle that lies entirely beyond `x` in the part's own frame.
fn strip_beyond_x(parts: &mut Parts, x: f32) {
    for m in parts.0.values_mut() {
        let keep: Vec<u32> = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| t.iter().any(|&i| m.vertices[i as usize].position[0] <= x))
            .flatten()
            .copied()
            .collect();
        m.indices = keep;
    }
}

/// The redesigned kit puts every UV in repeats of its texture class; the village's per-surface
/// `uv_scale` is for the old kit's metres. Dividing by it here makes the upload's multiply give
/// the class repeat back.
fn class_units(parts: &Parts, looks: &Looks) -> Parts {
    let mut out = parts.clone();
    for (s, m) in &mut out.0 {
        let k = looks.uv_scale.get(s).copied().unwrap_or(1.0);
        if k != 1.0 && k > 0.0 {
            for v in &mut m.vertices {
                v.uv = [v.uv[0] / k, v.uv[1] / k];
            }
        }
    }
    out
}

/// A kit part placed in the town, waiting to be merged into the statics.
pub struct Placed {
    parts: Parts,
    yaw: f32,
    at: Vec3,
    burnt: bool,
    /// Its plaster stays plain (the tavern's shell is walked into and seen from both sides).
    plain: bool,
    /// Built by the redesigned kit (`kit::hero`, `kit::street`): its UVs are in repeats of the
    /// texture class and need no per-surface scale of the old kit (`class_units`).
    new: bool,
}

/// The buildings of the town as geometry: pure CPU work (about two seconds), so a loading screen
/// does it on a worker thread (ADR-0157) and `assemble` only merges it.
pub struct Houses {
    placed: Vec<Placed>,
    lamps: Vec<(Vec3, [f32; 3], f32)>,
    chimneys: Vec<Vec3>,
    tavern: Tavern,
    wheel_at: Option<Vec3>,
    sign_at: Option<(Vec3, f32)>,
}

/// Build every building of the town (kit geometry and the lights they carry).
#[must_use]
pub fn houses() -> Houses {
    let warm = [1.0, 0.55, 0.22];
    let mut placed: Vec<Placed> = Vec::new();
    let mut lights = Vec::new();
    let mut chimneys = Vec::new();
    let mut tavern = Tavern {
        at: Vec3::ZERO,
        yaw: 0.0,
        hearth: kit::tavern_interior(1.0, 1.0, 1.0).1,
        half: [0.0, 0.0],
    };
    let mut wheel_at = None;
    let mut sign_at: Option<(Vec3, f32)> = None;
    macro_rules! put {
        ($parts:expr, $yaw:expr, $at:expr, $burnt:expr) => {
            placed.push(Placed {
                parts: $parts,
                yaw: $yaw,
                at: $at,
                burnt: $burnt,
                plain: false,
                new: false,
            })
        };
    }
    // The same for a part of the redesigned kit.
    macro_rules! put_new {
        ($parts:expr, $yaw:expr, $at:expr) => {
            placed.push(Placed {
                parts: $parts,
                yaw: $yaw,
                at: $at,
                burnt: false,
                plain: false,
                new: true,
            })
        };
    }
    for (n, b) in world::buildings().iter().enumerate() {
        let at = Vec3::new(b.at[0], ground_at(b.at[0], b.at[1]), b.at[1]);
        let rot = Quat::from_rotation_y(b.yaw);
        let place = |p: Vec3| rot * p + at;
        match &b.kind {
            Kind::House(spec) => {
                let (kind, lot, seed) = world::hero_of(b).expect("a house is a hero");
                let (mut parts, lamps) = kit::hero::hero(kind, &lot, seed);
                // Ivy or a climbing rose on a front corner of some houses (R24, R25): the plant
                // grows from the ground up the wall plane, 6 cm out at the most.
                let w = lot.width.clamp(5.5, 9.5);
                let front = lot.depth * 0.5;
                // The plant stands where no window, door or open shutter of the wall is in its
                // way (R36), the corner first; none grows if the wall has no such stretch.
                // The plant's own extent counts, not its nominal width: ivy leans and spreads.
                let clear = |plant: &kit::Parts, from: f32, step: f32| {
                    let (lo, hi) = plant.bounds();
                    (0..24).map(|i| from + step * i as f32).find(|x| {
                        x + lo.x >= -w * 0.5 + 0.15
                            && x + hi.x <= w * 0.5 - 0.15
                            && parts.1.keepouts.iter().all(|(klo, khi)| {
                                klo.y > 3.8 || x + hi.x < klo.x - 0.1 || x + lo.x > khi.x + 0.1
                            })
                    })
                };
                match (kit::hash01(spec.seed, 810) * 100.0) as u32 {
                    0..22 => {
                        let plant = kit::plants::ivy(1.5, 3.6, spec.seed);
                        if let Some(x) = clear(&plant, -w * 0.5 + 0.15, 0.2) {
                            parts.place_at(&plant, Vec3::new(x, 0.0, front + 0.01));
                        }
                    }
                    22..32 => {
                        let plant = kit::plants::rose(1.3, 3.0, spec.seed);
                        if let Some(x) = clear(&plant, w * 0.5 - 1.45, -0.2) {
                            parts.place_at(&plant, Vec3::new(x, 0.0, front + 0.01));
                        }
                    }
                    _ => {}
                }
                if let Some(top) = chimney_top(&parts)
                    && n % 3 == 0
                {
                    chimneys.push(place(top + Vec3::Y * 0.15));
                }
                put_new!(parts, b.yaw, at);
                for l in lamps {
                    lights.push((place(l), [1.0, 0.6, 0.26], 8.0));
                }
                // The glow of the lit windows on the street in front.
                if kit::hash01(spec.seed, 77) > 0.35 {
                    lights.push((place(Vec3::new(0.0, 2.4, lot.depth * 0.5 + 1.6)), warm, 9.0));
                }
            }
            Kind::Barn(spec) => put!(kit::house(spec), b.yaw, at, true),
            Kind::Church => {
                let (kind, lot, seed) = world::hero_of(b).expect("the church is a hero");
                let (parts, lamps) = kit::hero::hero(kind, &lot, seed);
                for l in lamps {
                    lights.push((place(l), [1.0, 0.6, 0.26], 8.0));
                }
                put_new!(parts, b.yaw, at);
            }
            Kind::Rathaus => {
                let (kind, lot, seed) = world::hero_of(b).expect("the Rathaus is a hero");
                let (parts, lamps) = kit::hero::hero(kind, &lot, seed);
                for l in lamps {
                    lights.push((place(l), [1.0, 0.6, 0.26], 8.0));
                }
                if let Some(top) = chimney_top(&parts) {
                    chimneys.push(place(top + Vec3::Y * 0.15));
                }
                put_new!(parts, b.yaw, at);
            }
            Kind::Gate(g) if g[2] > 12.0 => {
                // The town gate: the hero tower with a 5 m wing of wall on each side.
                let (kind, lot, seed) = world::hero_of(b).expect("the town gate is a hero");
                let (parts, lamps) = kit::hero::hero(kind, &lot, seed);
                for l in lamps {
                    lights.push((place(l), [1.0, 0.6, 0.26], 8.0));
                }
                lights.push((place(Vec3::new(0.0, 4.2, -g[1] * 0.5 + 0.2)), warm, 9.0));
                lights.push((place(Vec3::new(0.0, 3.6, g[1] * 0.5 + 0.6)), warm, 8.0));
                put_new!(parts, b.yaw, at);
            }
            Kind::Gate(g) => {
                put_new!(
                    kit::street::gate_tower(g[0], g[1], g[2], 3.4, n as u32),
                    b.yaw,
                    at
                );
                lights.push((place(Vec3::new(0.0, 3.4, g[1] * 0.5 + 0.6)), warm, 8.0));
            }
            Kind::Tower(t, _) => {
                put_new!(
                    kit::street::round_tower(t[0], t[1], t[2], Surface::Ashlar, n as u32),
                    b.yaw,
                    at
                );
            }
            Kind::Wall(len, h) => {
                put_new!(
                    kit::street::town_wall_at(*len, *h, n as u32, at.y),
                    b.yaw,
                    at - rot * Vec3::new(*len * 0.5, 0.0, 0.0)
                );
                put!(
                    kit::wall_moss(*len, n as u32),
                    b.yaw,
                    at - rot * Vec3::new(*len * 0.5, 0.0, 0.0),
                    false
                );
            }
            Kind::LaneArch => put!(
                kit::lane_arch(3.8, world::LANE_ARCH_DEPTH),
                b.yaw,
                at,
                false
            ),
            Kind::Stair(rise) => put!(kit::exterior_stair(*rise, 1.6), b.yaw, at, false),
            Kind::RoseBed(len) => put!(kit::rose_bed(*len, n as u32), b.yaw, at, false),
            Kind::Pergola(len) => put!(kit::pergola(*len, 3), b.yaw, at, false),
            Kind::Jetty(len) => {
                // Its middle is the footprint's; it stands on the water line, not the bank.
                let origin = at - rot * Vec3::new(0.0, 0.0, *len * 0.5);
                let origin = Vec3::new(origin.x, WATER_LEVEL, origin.z);
                put!(kit::jetty(*len), b.yaw, origin, false);
            }
            Kind::SteppedStreet(len) => {
                // Sampled from the terrain along its axis (cells of 0.5 m), relative to its middle.
                let n = (*len / 0.5).ceil() as usize;
                let cell = *len / n as f32;
                // The highest ground across the whole width (the street is 3.4 m wide and the slope
                // falls sideways too), on the terrain mesh, so no tread is buried under a bank.
                let ground: Vec<f32> = (0..=n)
                    .map(|i| {
                        let z = (i as f32 - n as f32 * 0.5) * cell;
                        [-1.7f32, -0.85, 0.0, 0.85, 1.7]
                            .iter()
                            .map(|&x| {
                                let p = at + rot * Vec3::new(x, 0.0, z);
                                world::ground_mesh(p.x, p.z)
                            })
                            .fold(f32::MIN, f32::max)
                            - at.y
                    })
                    .collect();
                put!(kit::stepped_street(&ground, cell), b.yaw, at, false);
            }
            Kind::Reeds(seed) => put!(kit::reeds(*seed), b.yaw, at, false),
            Kind::Mill => {
                // The hero mill with its own wheel taken out: the wheel turns (a mover), so it
                // is built apart, on the same axle, from the old kit's water wheel.
                let (kind, lot, seed) = world::hero_of(b).expect("the mill is a hero");
                let (mut parts, lamps) = kit::hero::hero(kind, &lot, seed);
                strip_beyond_x(&mut parts, lot.width * 0.5 + 0.08);
                for l in lamps {
                    lights.push((place(l), [1.0, 0.6, 0.26], 8.0));
                }
                if let Some(top) = chimney_top(&parts) {
                    chimneys.push(place(top + Vec3::Y * 0.15));
                }
                wheel_at = Some(place(Vec3::new(lot.width * 0.5 + 0.75, 2.15, -0.8)));
                put_new!(parts, b.yaw, at);
            }
            Kind::Tavern(spec) => {
                let ts = world::tavern_town_spec();
                let (inside, hearth) = kit::tavern_interior(spec.width, spec.depth, spec.storey);
                // The tavern is walked into and its shell is one mesh seen from both sides, so
                // its plaster stays plain: the weathering is for outer walls.
                for parts in [kit::townhouse(&ts).0, inside] {
                    placed.push(Placed {
                        parts,
                        yaw: b.yaw,
                        at,
                        burnt: false,
                        plain: true,
                        new: false,
                    });
                }
                tavern = Tavern {
                    at,
                    yaw: b.yaw,
                    hearth,
                    half: [spec.width * 0.5, spec.depth * 0.5],
                };
                // Firelight and the hanging lamps: the room is lit from inside against the dusk.
                lights.push((
                    place(tavern.hearth.fire + Vec3::new(0.0, 0.7, 0.0)),
                    [1.0, 0.42, 0.12],
                    9.0,
                ));
                for l in tavern.hearth.lamps {
                    lights.push((place(l), [0.55, 0.32, 0.15], 8.0));
                }
                chimneys.push(place(Vec3::new(-5.1, ts.ridge_height() + 1.9, 0.0)));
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
                put!(
                    bracket,
                    b.yaw - FRAC_PI_2,
                    place(Vec3::new(
                        spec.door_x + 2.6,
                        spec.storey - 0.35,
                        spec.depth * 0.5 + 0.05,
                    )),
                    false
                );
            }
        }
    }
    Houses {
        placed,
        lamps: lights,
        chimneys,
        tavern,
        wheel_at,
        sign_at,
    }
}

/// Build everything static and report what moves. `night` (0 by day, 1 at night) scales the
/// lights that burn in the windows and lanterns.
pub fn assemble(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    looks: &Looks,
    dress: Dressing,
    night: f32,
    clear: [f32; 2],
    prebuilt: Option<Houses>,
) -> Result<Assembled, SdkError> {
    let snow = dress.snow;
    let root = scene.frames.root();
    // Terrain.
    let terrain = kit::tiled_terrain(
        world::HALF_EXTENT,
        world::TERRAIN_CELLS,
        6.0 / looks.ground_uv,
        &world::height,
    );
    // The meadow: triangles by tone of the ground under them, each tone its own tint of the ground
    // texture, so patches of lush and dry grass break up the tiling photograph.
    let tones = looks.ground_tones.len();
    // The castle's rock is two more buckets, dry earth and mud, and the bare stone by tone, all by
    // `castle_rock`.
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); tones + 2];
    let mut rock_tris: Vec<Vec<u32>> = vec![Vec::new(); looks.rock.len()];
    for t in terrain.indices.as_chunks::<3>().0 {
        let p = |i: u32| terrain.vertices[i as usize].position;
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let (x, z) = ((a[0] + b[0] + c[0]) / 3.0, (a[2] + b[2] + c[2]) / 3.0);
        // A fine noise ragged the borders, so the bands read as patches and not as triangle steps.
        let rock = world::castle_rock(x, z) + 0.16 * (world::ground_noise(x, z, 1.7, 77) - 0.5);
        if rock > 0.5 {
            // Patches of one tone about 12 m across, so the face is not one grey.
            let tone = (world::ground_noise(x, z, 12.0, 91) * rock_tris.len() as f32) as usize;
            let last = rock_tris.len() - 1;
            rock_tris[tone.min(last)].extend_from_slice(t);
            continue;
        }
        let slot = if rock > 0.4 {
            tones + 1
        } else if rock > 0.2 {
            tones
        } else {
            // Bare earth in patches about 6 m across, and along the kerbs, where it thins out to the
            // grass within three metres (so the strip does not stop at the stone like a lawn).
            let worn = 0.3 * (1.0 - world::paving_distance(x, z) / 3.0).clamp(0.0, 1.0);
            if world::ground_noise(x, z, 6.0, 53) + worn > 0.8 {
                tones
            } else {
                (world::meadow_tone(x, z) * (tones - 1) as f32).round() as usize
            }
        };
        buckets[slot].extend_from_slice(t);
    }
    for (material, indices) in looks
        .ground_tones
        .iter()
        .chain([&looks.soil, &looks.mud])
        .zip(&buckets)
    {
        if indices.is_empty() {
            continue;
        }
        let mut remap = vec![u32::MAX; terrain.vertices.len()];
        let mut vertices = Vec::new();
        let indices: Vec<u32> = indices
            .iter()
            .map(|&i| {
                let slot = &mut remap[i as usize];
                if *slot == u32::MAX {
                    *slot = vertices.len() as u32;
                    vertices.push(terrain.vertices[i as usize]);
                }
                *slot
            })
            .collect();
        push_cells(
            res,
            scene,
            "terrain",
            &vertices,
            &indices,
            *material,
            dress.cells,
        )?;
    }
    // Footpaths (v1.34): trodden earth with edges that wander along the path and fade out to the
    // meadow (the blended pass, alpha from the texture's across-the-path ramp), so the dirt reads
    // as worn into the grass and not as a dark polygon laid on it.
    for (n, p) in world::footpaths().iter().enumerate() {
        let m = kit::worn_path(
            &p.points,
            p.width + 0.9,
            n as u32 * 2 + 1,
            3.0,
            0.07,
            &world::paved_ground,
        );
        let mesh = res.create_lit_mesh("footpath", &m.vertices, &m.indices)?;
        scene.items.push(
            RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(looks.path),
        );
    }
    // The verge: a band of worn earth along each kerb, 1.3 m wide with wandering edges that fade
    // into the meadow (the same blended pass as the footpaths), so the grass does not stop at the
    // kerb in a ruled line. It runs only where the strip beside the kerb is meadow (`verge`): not
    // across a junction, a doorstep or a footpath.
    {
        let mut m = MeshBuilder::new();
        let mut seed = 101u32;
        for st in world::streets() {
            for side in [-1.0f32, 1.0] {
                let mut run: Vec<[f32; 2]> = Vec::new();
                let mut flush = |run: &mut Vec<[f32; 2]>, seed: &mut u32| {
                    if run.len() >= 5 {
                        *seed += 2;
                        m.append_at(
                            &kit::worn_path(run, 1.3, *seed, 3.0, 0.07, &world::paved_ground),
                            Vec3::ZERO,
                        );
                    }
                    run.clear();
                };
                for w in st.points.windows(2) {
                    let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                    let l = d[0].hypot(d[1]).max(1e-4);
                    let n = [-d[1] / l * side, d[0] / l * side];
                    for k in 0..l.ceil() as u32 {
                        let t = k as f32 / l;
                        let off = st.width * 0.5 + 0.65;
                        let p = [
                            w[0][0] + d[0] * t + n[0] * off,
                            w[0][1] + d[1] * t + n[1] * off,
                        ];
                        if world::verge(p[0], p[1]) && !world::at_wall_foot(p[0], p[1], 1.1) {
                            run.push(p);
                        } else {
                            flush(&mut run, &mut seed);
                        }
                    }
                }
                flush(&mut run, &mut seed);
            }
        }
        if !m.indices.is_empty() {
            let mesh = res.create_lit_mesh("verge", &m.vertices, &m.indices)?;
            scene.items.push(
                RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(looks.verge),
            );
        }
    }
    // The bank: a strip of wet earth along the waterline, so the water meets the ground in a
    // shore and not at a straight pale edge (fixlist 091, 094, 132).
    {
        let mut m = MeshBuilder::new();
        let tile = 6.0 / looks.ground_uv;
        for (a, b) in world::shore_segments() {
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0].hypot(d[1]);
            if l < 1e-4 {
                continue;
            }
            let n = [-d[1] / l * 0.9, d[0] / l * 0.9];
            let up = |p: [f32; 2]| Vec3::new(p[0], world::ground_mesh(p[0], p[1]) + 0.04, p[1]);
            let q = [
                up([a[0] - n[0], a[1] - n[1]]),
                up([a[0] + n[0], a[1] + n[1]]),
                up([b[0] + n[0], b[1] + n[1]]),
                up([b[0] - n[0], b[1] - n[1]]),
            ];
            m.quad_uv(q, Vec3::Y, q.map(|p| [p.x / tile, p.z / tile]));
        }
        let mesh = res.create_lit_mesh("bank", &m.vertices, &m.indices)?;
        scene.items.push(
            RenderItem::new(mesh, WorldPos::new(root, DVec3::ZERO)?).with_material(looks.mud),
        );
    }
    // The bare rock: each triangle on its own vertices with UVs projected along its dominant axis
    // (the strata keep horizontal on a steep face, which the terrain's top-down UVs would smear),
    // grouped by tone.
    for (j, tri) in rock_tris.iter().enumerate() {
        if tri.is_empty() {
            continue;
        }
        let mut vertices = Vec::with_capacity(tri.len() * 3);
        for t in tri.as_chunks::<3>().0 {
            let p = t.map(|i| terrain.vertices[i as usize]);
            let (a, b, c) = (
                Vec3::from(p[0].position),
                Vec3::from(p[1].position),
                Vec3::from(p[2].position),
            );
            let n = (b - a).cross(c - a).normalize_or_zero();
            for mut v in p {
                let q = Vec3::from(v.position);
                let uv = if n.y.abs() >= n.x.abs().max(n.z.abs()) * 0.8 {
                    [q.x, q.z]
                } else if n.x.abs() > n.z.abs() {
                    [q.z, -q.y]
                } else {
                    [q.x, -q.y]
                };
                v.uv = [uv[0] / look::ROCK_PERIOD_M, uv[1] / look::ROCK_PERIOD_M];
                vertices.push(v);
            }
        }
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        push_cells(
            res,
            scene,
            "crag",
            &vertices,
            &indices,
            looks.rock[j],
            dress.cells,
        )?;
    }
    // Cobbles: the square and the streets.
    let mut paving = MeshBuilder::new();
    let mut edges = Parts::new();
    let sq = world::SQUARE;
    paving.append_at(
        &kit::street::plaza_paving(sq, 1.6, 1.6, PAVING_LIFT, &world::paved_ground),
        Vec3::ZERO,
    );
    for (i, s) in world::streets().iter().enumerate() {
        let covered =
            |x: f32, z: f32| world::on_other_street(i, x, z) || world::on_stepped_street(x, z);
        pave(
            &mut paving,
            &mut edges,
            &s.points,
            s.width,
            11 + i as u32,
            &covered,
        );
    }
    let mut statics = Statics::new(
        looks.walls.keys().map(|k| k.0).collect(),
        looks.uv_scale.clone(),
    );
    statics
        .map
        .entry((Surface::Paving, Variant::Plain))
        .or_default()
        .append_at(&paving, Vec3::ZERO);
    add(
        &mut statics,
        &class_units(&edges, looks),
        0.0,
        Vec3::ZERO,
        false,
        snow,
    );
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
    let lit = |k: f32| if night > 0.05 { k * night } else { 0.0 };
    let _ = lit;
    let houses = prebuilt.unwrap_or_else(houses);
    let (wheel_at, sign_at) = (houses.wheel_at, houses.sign_at);
    for p in houses.placed {
        let walls = p.plain.then(|| std::mem::take(&mut statics.walls));
        let parts = if p.new {
            class_units(&p.parts, looks)
        } else {
            p.parts
        };
        add(&mut statics, &parts, p.yaw, p.at, p.burnt, snow);
        if let Some(w) = walls {
            statics.walls = w;
        }
    }
    out.lamps = houses.lamps;
    out.chimneys = houses.chimneys;
    out.tavern = houses.tavern;
    // The square: the fountain, the post lamps at its edge (R15, R34) and the street dressing:
    // clusters of barrels, crates, shrubs and firewood against the facades, stalls and benches.
    let g0 = |x: f32, z: f32| Vec3::new(x, ground_at(x, z), z);
    add(
        &mut statics,
        &class_units(&kit::street::fountain(2.4), looks),
        0.0,
        g0(0.0, 0.0),
        false,
        snow,
    );
    let lamp_post = class_units(&kit::street::lamp_post(), looks);
    for [x, z] in world::POST_LAMPS {
        let at = g0(x, z);
        add(&mut statics, &lamp_post, 0.0, at, false, snow);
        out.lamps
            .push((at + Vec3::Y * 3.3, [1.0, 0.62, 0.28], 11.0));
    }
    for (i, f) in world::fixtures().iter().enumerate() {
        // A lower density keeps a subset of the dressing.
        if kit::hash01(f.seed, 9100 + i as u32) >= dress.props
            || world::blocks_view(f.at, clear, dress.view)
        {
            continue;
        }
        let parts = match f.what {
            world::Fixture::Prop(kind) => kit::street::prop(kind, f.seed),
            world::Fixture::Stall => kit::street::market_stall(2.8, 1.8, f.seed),
        };
        add(
            &mut statics,
            &class_units(&parts, looks),
            f.yaw,
            g0(f.at[0], f.at[1]),
            false,
            snow,
        );
    }
    // Puddles after rain: thin mirrors on the paving.
    if dress.wet {
        for p in world::puddles() {
            let (at, r, seed) = (p.at, p.radii, p.seed);
            let (s, c) = p.yaw.sin_cos();
            let mut parts = kit::Parts::new();
            let m = parts.on(Surface::Puddle);
            kit::ragged_patch(
                m,
                Vec3::new(at[0], 0.0, at[1]),
                Vec3::new(s, 0.0, c),
                Vec3::new(c, 0.0, -s),
                r[1],
                r[0],
                14,
                seed,
                1.0,
            );
            // Standing water is level. The paving is a flat strip between the heights of its two
            // edges, so the ground under a puddle can differ from it by a few centimetres; the
            // water lies above the highest of them.
            let level = m
                .vertices
                .iter()
                .map(|v| ground_at(v.position[0], v.position[2]))
                .fold(f32::MIN, f32::max);
            for v in &mut m.vertices {
                v.position[1] = level + 0.085;
            }
            add(&mut statics, &parts, 0.0, Vec3::ZERO, false, snow);
        }
    }
    // One string of bunting across each main street (R31), hung from the facades.
    for (k, (a, b)) in world::bunting().into_iter().enumerate() {
        let ga = |p: [f32; 3]| Vec3::new(p[0], ground_at(p[0], p[2]) + p[1], p[2]);
        let parts = kit::cloth::bunting(ga(a), ga(b), 5 + k as u32);
        add(
            &mut statics,
            &class_units(&parts, looks),
            0.0,
            Vec3::ZERO,
            false,
            snow,
        );
    }
    // The bridge with its parapets, at the river.
    let (spans, span) = world::BRIDGE_SPANS;
    add(
        &mut statics,
        &class_units(
            &kit::street::bridge(spans, span, 5.4, world::PLATEAU + 0.12),
            looks,
        ),
        FRAC_PI_2,
        Vec3::new(
            world::BRIDGE_X,
            world::WATER_LEVEL,
            world::river_z(world::BRIDGE_X),
        ),
        false,
        snow,
    );
    // The castle on its hill and the vineyards on the terraces.
    let ch = world::CASTLE_HILL;
    add(
        &mut statics,
        &kit::castle().scaled(1.3),
        0.6,
        g0(ch[0], ch[1]),
        false,
        snow,
    );
    let ab = world::ABBEY_AT;
    add(
        &mut statics,
        &kit::abbey_ruin().scaled(1.2),
        -FRAC_PI_2,
        g0(ab[0], ab[1]),
        false,
        snow,
    );
    // Boulders: the crag's rock bake, a tone each, one mesh per tone.
    let mut rocks: Vec<MeshBuilder> = looks.rock.iter().map(|_| MeshBuilder::new()).collect();
    for (x, z, yaw, r, seed) in world::castle_rocks() {
        let Some(m) = kit::boulder(seed, r).0.remove(&Surface::CastleStone) else {
            continue;
        };
        let tone = ((kit::hash01(seed, 7) * rocks.len() as f32) as usize).min(rocks.len() - 1);
        let dst = &mut rocks[tone];
        let from = dst.vertices.len();
        dst.append(
            &m,
            Quat::from_rotation_y(yaw),
            Vec3::new(x, g0(x, z).y - 0.15 * r, z),
        );
        // The kit's UVs are in 2.2 m units; the bake covers `ROCK_PERIOD_M`, offset per boulder.
        let (k, o) = (
            2.2 / look::ROCK_PERIOD_M,
            [kit::hash01(seed, 8), kit::hash01(seed, 9)],
        );
        for v in &mut dst.vertices[from..] {
            v.uv = [v.uv[0] * k + o[0], v.uv[1] * k + o[1]];
        }
    }
    for (m, material) in rocks.iter().zip(&looks.rock) {
        if m.is_empty() {
            continue;
        }
        out.triangles += m.triangles();
        push_cells(
            res,
            scene,
            "boulders",
            &m.vertices,
            &m.indices,
            *material,
            dress.cells,
        )?;
    }
    for (i, (x, z, yaw, _row)) in world::vine_rows().into_iter().enumerate() {
        add(
            &mut statics,
            &kit::vine_row(world::VINE_LEN, i as u32),
            yaw,
            g0(x, z),
            false,
            snow,
        );
    }
    // A fence round the churchyard.
    let fence = kit::fence(12.0);
    for (x, z, yaw) in [(-8.0f32, -37.0f32, 0.0f32), (6.0, -37.0, 0.0)] {
        add(&mut statics, &fence, yaw, g0(x, z), false, snow);
    }
    // Upload the statics.
    for ((s, variant), m) in statics.map {
        if m.is_empty() {
            continue;
        }
        out.triangles += m.triangles();
        let mut m = m;
        // A wall's UVs are already in repeats of its bake.
        if !matches!(variant, Variant::Wall(..)) {
            let k = looks.uv_scale.get(&s).copied().unwrap_or(1.0);
            for v in &mut m.vertices {
                v.uv = [v.uv[0] * k, v.uv[1] * k];
            }
        }
        let mat = match variant {
            Variant::Plain => looks.surface[&s],
            Variant::Burnt => looks.burnt.get(&s).copied().unwrap_or(looks.surface[&s]),
            Variant::Wall(tone, shade) => looks.walls[&(s, tone, shade)],
        };
        push_cells(
            res,
            scene,
            "village",
            &m.vertices,
            &m.indices,
            mat,
            dress.cells,
        )?;
    }
    // The wheel and the sign: parts that move.
    if let Some(p) = wheel_at {
        let wheel = kit::waterwheel(1.8, 1.9, 20);
        out.wheel = mover(
            res,
            scene,
            looks,
            &wheel,
            DVec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z)),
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
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grass_levels_keep_the_cover_and_lose_triangles() {
        let tris = |m: &foliage::FoliageMesh| m.mesh.indices.len() / 3;
        let mut last = tris(&foliage::grass_tuft(12, 0.2, 0.32));
        let mut last_error = 0.0;
        for (blades, width, error) in GRASS_LODS {
            let coarse = foliage::meadow_tuft(blades, 0.2, 0.32, width);
            // Blades times width is the tuft's cover: 12 thin blades or two wide ones.
            let cover = blades as f32 * width;
            assert!(
                (cover - 12.0).abs() <= 2.5,
                "{blades} blades: cover {cover}"
            );
            assert!(tris(&coarse) < last, "{blades} blades");
            assert!(error > last_error && error < 0.2 * 1.2, "error {error}");
            (last, last_error) = (tris(&coarse), error);
        }
    }

    /// Every stone triangle of the town has the texel density of its class and a real UV area: a
    /// face whose `u` and `v` both ran with height (a wall end, a reveal) sampled one line of the
    /// stone tile and smeared it into streaks, and a face on the wrong tile showed as speckle.
    #[test]
    fn stone_faces_keep_their_class_texel_density() {
        use texgen::street::{TexClass, class_of};
        let mut statics = Statics::new(BTreeSet::new(), BTreeMap::new());
        for p in houses().placed {
            if p.new {
                add(&mut statics, &p.parts, p.yaw, p.at, p.burnt, false);
            }
        }
        let mut bad = Vec::new();
        for ((s, _), m) in &statics.map {
            let Some(c) = class_of(*s)
                .filter(|c| matches!(c, TexClass::Ashlar | TexClass::Quoin))
                // Chimney stacks (`Stone`) and the irregular rubble keep their own fine tile.
                .filter(|_| !matches!(*s, Surface::Stone | Surface::RubbleFill))
            else {
                continue;
            };
            let tile = c.spec().tile_m;
            for t in m.indices.as_chunks::<3>().0 {
                let v = t.map(|i| m.vertices[i as usize]);
                let p = v.map(|q| Vec3::from_array(q.position));
                let area = (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5;
                let (a, b) = (
                    [v[1].uv[0] - v[0].uv[0], v[1].uv[1] - v[0].uv[1]],
                    [v[2].uv[0] - v[0].uv[0], v[2].uv[1] - v[0].uv[1]],
                );
                let ua = (a[0] * b[1] - a[1] * b[0]).abs() * 0.5;
                // The upright faces, which `add` lays in world space (a sill top keeps the kit's).
                if area < 2e-3 || v[0].normal[1].abs() >= 0.5 {
                    continue;
                }
                // Texels per metre against the class's: 1 is exact.
                let density = (ua / area).sqrt() * tile;
                if !(0.6..=1.7).contains(&density) {
                    bad.push((*s, density, p[0]));
                }
            }
        }
        assert!(
            bad.is_empty(),
            "{} faces off density, first {:?}",
            bad.len(),
            bad.first()
        );
    }

    #[test]
    fn the_layout_is_built_once_and_shared() {
        // Every query of the meadow's mask asks for the buildings and streets: they must not be
        // rebuilt each time (a village start-up spent 8 s on it).
        assert!(std::ptr::eq(world::buildings(), world::buildings()));
        assert!(std::ptr::eq(world::streets(), world::streets()));
        assert!(std::ptr::eq(world::footpaths(), world::footpaths()));
    }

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

    #[test]
    fn walls_take_wall_space_uvs_and_north_walls_the_shaded_bake() {
        let mut m = MeshBuilder::new();
        // A south wall (normal +z), a north wall (-z) and a roof-like face, all at height 3 to 5.
        m.quad(
            [
                Vec3::new(0.0, 3.0, 1.0),
                Vec3::new(2.0, 3.0, 1.0),
                Vec3::new(2.0, 5.0, 1.0),
                Vec3::new(0.0, 5.0, 1.0),
            ],
            1.0,
        );
        m.quad(
            [
                Vec3::new(2.0, 3.0, -1.0),
                Vec3::new(0.0, 3.0, -1.0),
                Vec3::new(0.0, 5.0, -1.0),
                Vec3::new(2.0, 5.0, -1.0),
            ],
            1.0,
        );
        m.quad(
            [
                Vec3::new(0.0, 5.0, 1.0),
                Vec3::new(2.0, 5.0, 1.0),
                Vec3::new(2.0, 5.0, -1.0),
                Vec3::new(0.0, 5.0, -1.0),
            ],
            1.0,
        );
        let (walls, rest) = split_walls(&m, 0.0, Vec3::new(10.0, 0.0, 4.0));
        assert_eq!((walls[0].triangles(), walls[1].triangles()), (2, 2));
        assert_eq!(rest.triangles(), 2);
        let p = texgen::WALL_PERIOD_M;
        // The height over the period runs down the picture, like the kit's own UVs.
        for w in &walls {
            let mut vs: Vec<f32> = w.vertices.iter().map(|v| v.uv[1]).collect();
            vs.sort_by(f32::total_cmp);
            assert!((vs[0] + 5.0 / p).abs() < 1e-5 && (vs[3] + 3.0 / p).abs() < 1e-5);
            // Two metres along the wall is two metres over the period.
            let us: Vec<f32> = w.vertices.iter().map(|v| v.uv[0]).collect();
            let span = us.iter().cloned().fold(f32::MIN, f32::max)
                - us.iter().cloned().fold(f32::MAX, f32::min);
            assert!(
                (span - 2.0 / (p * texgen::WALL_SPAN as f32)).abs() < 1e-5,
                "{span}"
            );
        }
        // The roof-like face keeps its own UVs.
        assert_eq!(rest.vertices[0].uv, m.vertices[8].uv);
        // Another building gets another offset into the bake.
        let (other, _) = split_walls(&m, 0.0, Vec3::new(-23.0, 0.0, 7.0));
        assert_ne!(other[0].vertices[0].uv[0], walls[0].vertices[0].uv[0]);
    }

    /// The ground the paving lies on is the terrain mesh itself, not the analytic height.
    #[test]
    fn ground_mesh_is_the_height_of_the_terrain_mesh() {
        let t = kit::tiled_terrain(
            world::HALF_EXTENT,
            world::TERRAIN_CELLS,
            1.0,
            &world::height,
        );
        let side = world::TERRAIN_CELLS + 1;
        let step = 2.0 * world::HALF_EXTENT / world::TERRAIN_CELLS as f32;
        for (x, z) in [
            (-24.0f32, 44.3f32),
            (-23.1, 47.9),
            (0.3, 12.2),
            (31.7, -9.4),
        ] {
            let (i, j) = (
                ((x + world::HALF_EXTENT) / step) as u32,
                ((z + world::HALF_EXTENT) / step) as u32,
            );
            // Of the quad's two triangles, the one holding the point.
            let q = [
                j * side + i,
                j * side + i + 1,
                (j + 1) * side + i,
                (j + 1) * side + i + 1,
            ];
            let mut best = f32::MAX;
            let mut got = 0.0;
            for tri in t.indices.as_chunks::<3>().0 {
                if !tri.iter().all(|k| q.contains(k)) {
                    continue;
                }
                let p = tri.map(|k| t.vertices[k as usize].position);
                let (a, b, c) = ([p[0][0], p[0][2]], [p[1][0], p[1][2]], [p[2][0], p[2][2]]);
                let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
                let w0 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (z - c[1])) / det;
                let w1 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (z - c[1])) / det;
                let w2 = 1.0 - w0 - w1;
                let outside = (-w0).max(-w1).max(-w2);
                if outside < best {
                    best = outside;
                    got = w0 * p[0][1] + w1 * p[1][1] + w2 * p[2][1];
                }
            }
            assert!(best < 1e-3, "{x} {z}");
            assert!((world::ground_mesh(x, z) - got).abs() < 1e-3, "{x} {z}");
        }
    }

    /// Paving lies on the terrain mesh, and higher where the ground curves (the fall to the mill's
    /// terrace), where the grass's relief showed through the cobbles (fixlist 091, 093).
    #[test]
    fn paving_rides_higher_on_curving_ground_and_not_on_flat_ground() {
        assert!((world::paved_ground(0.0, 30.0) - world::ground_mesh(0.0, 30.0)).abs() < 1e-3);
        let up = world::paved_ground(-24.0, 43.5) - world::ground_mesh(-24.0, 43.5);
        assert!((0.02..0.12).contains(&up), "{up}");
    }

    /// At a junction the kerbs belong to the street that runs through it: no kerbstone or gutter of
    /// one street stands in the middle of another (fixlist 089, 097, 098).
    #[test]
    fn kerbs_do_not_cross_another_streets_carriageway() {
        let (mut crossing, mut kerbs) = (0, 0);
        for (i, s) in world::streets().iter().enumerate() {
            let (mut paving, mut edges) = (MeshBuilder::new(), Parts::new());
            let covered =
                |x: f32, z: f32| world::on_other_street(i, x, z) || world::on_stepped_street(x, z);
            pave(
                &mut paving,
                &mut edges,
                &s.points,
                s.width,
                11 + i as u32,
                &covered,
            );
            for m in edges.0.values() {
                for v in &m.vertices {
                    kerbs += 1;
                    // Well inside another street's paved band (its kerb line is not).
                    let inside = world::streets().iter().enumerate().any(|(j, o)| {
                        j != i
                            && o.points.windows(2).any(|w| {
                                let (d, q) = (
                                    [w[1][0] - w[0][0], w[1][1] - w[0][1]],
                                    [v.position[0] - w[0][0], v.position[2] - w[0][1]],
                                );
                                let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]))
                                    .clamp(0.0, 1.0);
                                (q[0] - d[0] * t).hypot(q[1] - d[1] * t) < o.width * 0.5 - 1.2
                            })
                    });
                    crossing += usize::from(inside);
                }
            }
        }
        assert!(kerbs > 1000);
        assert_eq!(
            crossing, 0,
            "{crossing} kerb vertices lie on another street"
        );
    }

    /// A tall masonry face is ear-clipped into long triangles; the height fold of the wall UVs is
    /// per vertex, so a triangle straddling it smeared the texture (the gate tower looked draped).
    /// Every point of the face must take the UV of its own height.
    #[test]
    fn a_long_triangle_across_the_height_fold_keeps_the_texture_exact() {
        let p = texgen::WALL_PERIOD_M;
        let mut m = MeshBuilder::new();
        let h = 3.0 * p;
        m.quad(
            [
                Vec3::new(0.0, 0.0, 1.0),
                Vec3::new(4.0, 0.0, 1.0),
                Vec3::new(4.0, h, 1.0),
                Vec3::new(0.0, h, 1.0),
            ],
            1.0,
        );
        let (walls, _) = split_walls(&m, 0.0, Vec3::new(10.0, 0.0, 4.0));
        let expect = |y: f32| if y > p { (y - 2.0 * p) / p } else { -y / p };
        for w in &walls {
            for t in w.indices.as_chunks::<3>().0 {
                for &i in t {
                    let v = &w.vertices[i as usize];
                    assert!((v.uv[1] - expect(v.position[1])).abs() < 1e-4);
                }
                // No triangle straddles the fold.
                let ys = t.map(|i| w.vertices[i as usize].position[1]);
                let (lo, hi) = ys
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(a, b), &y| (a.min(y), b.max(y)));
                assert!(!(lo < p - 1e-4 && hi > p + 1e-4), "{lo} {hi}");
            }
        }
    }

    /// A bulged wall has a slightly different normal on each facet; the texture must still run on
    /// across the edge between two facets (ADR-0157: the plaster showed patches with straight
    /// diagonal edges because every triangle took its own phase from its own normal).
    #[test]
    fn wall_uvs_run_on_across_facets_with_different_normals() {
        let mut m = MeshBuilder::new();
        let tilted = Vec3::new(0.14, 0.0, 0.99).normalize();
        let quad = |x0: f32, x1: f32| {
            [
                Vec3::new(x0, 3.0, 1.0),
                Vec3::new(x1, 3.0, 1.0),
                Vec3::new(x1, 5.0, 1.0),
                Vec3::new(x0, 5.0, 1.0),
            ]
        };
        let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        m.quad_uv(quad(0.0, 2.0), Vec3::Z, uv);
        m.quad_uv(quad(2.0, 4.0), tilted, uv);
        m.quad_uv(quad(4.0, 6.0), Vec3::new(-0.1, 0.0, 0.995).normalize(), uv);
        let (walls, _) = split_walls(&m, 0.4, Vec3::new(10.0, 0.0, 4.0));
        let w = &walls[0];
        let rot = Quat::from_rotation_y(0.4);
        let key = |v: &engine_sdk::VertexPosNormalUv| {
            let p = rot * Vec3::from_array(v.position);
            ((p.x * 1000.0).round() as i32, (p.y * 1000.0).round() as i32)
        };
        let mut seen: BTreeMap<(i32, i32), f32> = BTreeMap::new();
        let mut shared = 0;
        for v in &w.vertices {
            if let Some(u) = seen.insert(key(v), v.uv[0]) {
                shared += 1;
                assert!(
                    (u - v.uv[0]).abs() < 1e-6,
                    "u differs at one point: {u} {}",
                    v.uv[0]
                );
            }
        }
        assert!(shared >= 4, "the facets share an edge");
    }
}
