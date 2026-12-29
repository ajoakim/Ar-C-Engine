//! WP4 plants (village redesign, 02 rules R23 to R28): leaf size band, leaf density, stand-off from
//! the wall, stems as 8-sided tubes, triangle budgets and the pot placement variance. The structural
//! checks also run in `street_audit` over the registered subjects.

mod support;

use conventional_3d::kit::plants::{grass_tuft, ivy, rose, shrub, window_box};

use std::collections::HashSet;

use conventional_3d::kit::audit::{Subject, run};
use conventional_3d::kit::plants::{checks, pot_positions};
use conventional_3d::kit::{MeshBuilder, Parts, RoundKind, Surface};
use engine_sdk::Vec3;

const LEAVES: [Surface; 3] = [Surface::LeafIvy, Surface::LeafRose, Surface::LeafHedge];

fn tris(p: &Parts, s: Surface) -> usize {
    p.0.get(&s).map_or(0, |m| m.triangles())
}

fn leaf_cards(p: &Parts) -> usize {
    LEAVES.iter().map(|s| tris(p, *s) / 2).sum()
}

/// Square metres of wall under the plant, counted in 0.25 m cells.
fn covered(p: &Parts) -> f32 {
    let mut cells = HashSet::new();
    for m in LEAVES.iter().filter_map(|s| p.0.get(s)) {
        for v in &m.vertices {
            cells.insert((
                (v.position[0] / 0.25).floor() as i32,
                (v.position[1] / 0.25).floor() as i32,
            ));
        }
    }
    cells.len() as f32 * 0.0625
}

#[test]
fn the_plant_checks_pass_on_every_subject() {
    for seed in [1, 2, 3, 4, 5, 6] {
        let subjects = [
            Subject::new("ivy 4x3", ivy(4.0, 3.0, seed)),
            Subject::new("ivy 1.2x2.5", ivy(1.2, 2.5, seed)),
            Subject::new("rose 3x3.5", rose(3.0, 3.5, seed)),
            Subject::new("shrub", shrub(seed, 0.4)),
            Subject::new("window box", window_box(1.2, seed)),
        ];
        let found = run(&subjects, &checks());
        assert!(found.is_empty(), "seed {seed}: {found:?}");
    }
}

#[test]
fn ivy_clings_covers_and_stays_inside_the_wall() {
    for seed in 1..6 {
        let (w, h) = (4.0, 3.0);
        let p = ivy(w, h, seed);
        let cards = leaf_cards(&p);
        let per_m2 = cards as f32 / covered(&p);
        assert!((120.0..=300.0).contains(&per_m2), "{per_m2} leaves per m2");
        // Leaves 7 to 11 cm, every vertex inside the wall rectangle, stood 6 cm off it at most.
        for v in &p.0[&Surface::LeafIvy].vertices {
            let q = Vec3::from(v.position);
            assert!(
                (0.0..=w).contains(&q.x) && (0.0..=h).contains(&q.y),
                "{q:?}"
            );
            assert!((0.0..0.06).contains(&q.z), "{q:?}");
        }
        // Stems: 8-sided tubes lying within 2 cm of the wall.
        let rounds = &p.1.rounds;
        assert!(
            !rounds.is_empty()
                && rounds
                    .iter()
                    .all(|r| r.kind == RoundKind::Stem && r.segments >= 8)
        );
        let near = p.0[&Surface::Bark]
            .vertices
            .iter()
            .map(|v| v.position[2])
            .fold(f32::MAX, f32::min);
        assert!(near < 0.02, "{near}");
        // Budget: under 2.5 k triangles per square metre of cover.
        let per = p.triangles() as f32 / covered(&p);
        assert!(per < 2500.0, "{per} triangles per m2");
    }
}

#[test]
fn ivy_leaves_are_leaf_sized_cards_of_the_atlas() {
    let p = ivy(3.0, 3.0, 9);
    let m = &p.0[&Surface::LeafIvy];
    for q in m.indices.chunks(6) {
        let v = |k: usize| &m.vertices[q[k] as usize];
        let side = (Vec3::from(v(5).position) - Vec3::from(v(0).position)).length();
        assert!((0.069..=0.111).contains(&side), "{side}");
        // One whole 1/16 cell of the atlas (alpha cuts the leaf out): never an opaque card.
        let du = v(1).uv[0] - v(0).uv[0];
        assert!((du.abs() - 1.0 / 16.0).abs() < 1e-5);
    }
}

#[test]
fn rose_has_canes_nails_five_leaflets_and_cup_blooms() {
    let p = rose(3.0, 3.5, 2);
    assert!(tris(&p, Surface::Iron) > 100, "clout nails on the canes");
    let m = &p.0[&Surface::LeafRose];
    let petals = m
        .indices
        .chunks(6)
        .filter(|q| m.vertices[q[0] as usize].uv[1] >= 0.8)
        .count();
    let leaflets = m.indices.chunks(6).count() - petals;
    assert!(
        petals > 0 && petals % 10 == 0,
        "10 petal cards (20 triangles) a bloom: {petals}"
    );
    assert!(leaflets >= 60, "{leaflets}");
    assert!(p.triangles() as f32 / covered(&p) < 2500.0);
}

#[test]
fn shrub_is_a_pot_and_clusters_of_small_leaves() {
    for seed in 1..6 {
        let p = shrub(seed, 0.35);
        let branches =
            p.1.rounds
                .iter()
                .filter(|r| r.kind == RoundKind::Stem)
                .count();
        assert!((3..=5).contains(&branches), "{branches}");
        assert!(
            p.1.rounds
                .iter()
                .any(|r| r.kind == RoundKind::Pot && r.segments >= 24)
        );
        let cards = tris(&p, Surface::LeafHedge) / 2;
        assert!((200..=1000).contains(&cards), "{cards}");
        let (lo, hi) = p.0[&Surface::Tile].bounds();
        assert!(
            (0.25..=0.6).contains(&(hi.x - lo.x)),
            "pot and saucer {:?}",
            hi - lo
        );
        assert!(p.triangles() < 3500, "{}", p.triangles());
    }
}

#[test]
fn window_box_has_slats_soil_brackets_and_a_cascade() {
    let p = window_box(0.9, 3);
    let (lo, hi) = p.0[&Surface::Plank].bounds();
    assert!((hi.x - lo.x - 0.9).abs() < 1e-4);
    assert!(tris(&p, Surface::Soot) == 2 && tris(&p, Surface::Iron) > 0);
    assert!(!p.1.hangs.is_empty(), "sits on brackets");
    // Trailing strands hang 20 to 40 cm from the top edge of the box.
    let (lo, _) = p.0[&Surface::LeafIvy].bounds();
    assert!((-0.32..=-0.02).contains(&lo.y), "{lo:?}");
    assert!(p.triangles() < 2500, "{}", p.triangles());
}

#[test]
fn grass_tuft_is_twelve_blades_of_five_to_twelve_centimetres() {
    let p = grass_tuft(4);
    assert_eq!(tris(&p, Surface::Moss), 12 * 6);
    let (lo, hi) = p.bounds();
    assert!((0.05..=0.12).contains(&(hi.y - lo.y)), "{}", hi.y - lo.y);
}

#[test]
fn builders_are_deterministic_and_seeded() {
    assert_eq!(ivy(2.0, 2.0, 1), ivy(2.0, 2.0, 1));
    assert_ne!(ivy(2.0, 2.0, 1), ivy(2.0, 2.0, 2));
    assert_eq!(shrub(3, 0.3), shrub(3, 0.3));
    assert_ne!(window_box(0.8, 1), window_box(0.8, 2));
}

#[test]
fn pots_stand_in_clusters_never_in_an_even_row() {
    for seed in 1..20 {
        let xs = pot_positions(60.0, seed);
        assert!(xs.len() >= 3, "{xs:?}");
        let gaps: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
        let var = gaps.iter().map(|g| (g - mean) * (g - mean)).sum::<f32>() / gaps.len() as f32;
        assert!(var.sqrt() / mean > 0.5, "seed {seed}: gaps {gaps:?}");
        assert!(gaps.iter().any(|g| *g > 3.0) && gaps.iter().any(|g| *g < 0.6));
    }
}

// ---- pictures: `ARC_SCENE_PNG_DIR=dir cargo test --test street_plants -- close_ups` -------------

use conventional_3d::import::ImportedTexture;
use conventional_3d::texgen::leaf_atlas::{LeafKind, maps};
use engine_sdk::prelude::*;
use engine_sdk::{PbrMap, PbrMaterialDesc};
use support::shot::render;

fn map(t: &ImportedTexture) -> PbrMap<'_> {
    PbrMap {
        width: t.width,
        height: t.height,
        rgba8: &t.rgba8,
    }
}

struct Pic {
    parts: Vec<(Parts, Vec3)>,
    cam: Vec3,
    look: Vec3,
    wall: Option<(f32, f32)>,
    fov: f32,
}

fn solid(scene: &mut SceneState, c: [f32; 3], rough: f32) -> MaterialId {
    scene
        .add_material(Material {
            base_color: [c[0], c[1], c[2], 1.0],
            roughness: rough,
            ..Material::default()
        })
        .expect("material")
}

impl App for Pic {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let atlas = |res: &mut Resources<'_>, scene: &mut SceneState, kind| {
            let m = maps(kind, 7);
            let id = res
                .create_pbr_material(&PbrMaterialDesc {
                    label: "leaf atlas",
                    base: map(&m.albedo),
                    normal: Some(map(&m.normal)),
                    orm: Some(map(&m.orm)),
                    roughness: 1.0,
                    metallic: 0.0,
                    clearcoat: 0.0,
                    clearcoat_roughness: 0.1,
                    reflectance: 0.5,
                    normal_strength: 1.0,
                    occlusion_strength: 1.0,
                    emissive: [0.0; 3],
                    alpha_cutoff: 0.5,
                    parallax: 0.0,
                    sway: 0.0,
                    anti_tile: 0.0,
                    detail: 0.0,
                    detail_metres: [1.0, 1.0],
                    casts_shadow: false,
                })
                .expect("atlas");
            scene
                .add_material(Material {
                    base_color: [1.0; 4],
                    base_color_texture: Some(id),
                    double_sided: true,
                    ..Material::default()
                })
                .expect("leaf material")
        };
        let ivy_m = atlas(res, scene, LeafKind::Ivy);
        let rose_m = atlas(res, scene, LeafKind::Rose);
        let hedge_m = atlas(res, scene, LeafKind::Hedge);
        let mats: Vec<(Surface, MaterialId)> = vec![
            (Surface::LeafIvy, ivy_m),
            (Surface::LeafRose, rose_m),
            (Surface::LeafHedge, hedge_m),
            (Surface::Bark, solid(scene, [0.06, 0.04, 0.025], 0.9)),
            (Surface::Iron, solid(scene, [0.03, 0.03, 0.03], 0.5)),
            (Surface::Plank, solid(scene, [0.12, 0.07, 0.035], 0.8)),
            (Surface::Soot, solid(scene, [0.025, 0.018, 0.012], 1.0)),
            (Surface::Tile, solid(scene, [0.35, 0.12, 0.06], 0.8)),
            (Surface::Moss, solid(scene, [0.1, 0.2, 0.04], 0.95)),
        ];
        let spawn = |res: &mut Resources<'_>, scene: &mut SceneState, p: &Parts, at: Vec3| {
            for (s, m) in &p.0 {
                if m.is_empty() {
                    continue;
                }
                let mat = mats.iter().find(|(k, _)| k == s).expect("material").1;
                let mesh = res
                    .create_lit_mesh("part", &m.vertices, &m.indices)
                    .expect("mesh");
                let at = WorldPos::new(root, DVec3::from(at)).expect("pos");
                scene
                    .items
                    .push(RenderItem::new(mesh, at).with_material(mat));
            }
        };
        for (p, at) in std::mem::take(&mut self.parts) {
            spawn(res, scene, &p, at);
        }
        let plaster = solid(scene, [0.35, 0.3, 0.22], 0.9);
        let ground = solid(scene, [0.14, 0.12, 0.1], 1.0);
        let quad = |res: &mut Resources<'_>, scene: &mut SceneState, q: [Vec3; 4], m| {
            let mut b = MeshBuilder::new();
            b.quad(q, 1.0);
            let mesh = res
                .create_lit_mesh("bg", &b.vertices, &b.indices)
                .expect("mesh");
            let at = WorldPos::new(root, DVec3::ZERO).expect("pos");
            scene.items.push(RenderItem::new(mesh, at).with_material(m));
        };
        let v = Vec3::new;
        if let Some((w, h)) = self.wall {
            quad(
                res,
                scene,
                [
                    v(-2.0, -0.0, 0.0),
                    v(w + 2.0, 0.0, 0.0),
                    v(w + 2.0, h + 1.0, 0.0),
                    v(-2.0, h + 1.0, 0.0),
                ],
                plaster,
            );
        }
        quad(
            res,
            scene,
            [
                v(-6.0, 0.0, 8.0),
                v(8.0, 0.0, 8.0),
                v(8.0, 0.0, -0.0),
                v(-6.0, 0.0, 0.0),
            ],
            ground,
        );
        scene.light = DirectionalLight {
            direction: v(-0.35, -0.5, -0.8).normalize(),
            color: [1.0, 0.93, 0.8],
            intensity: 1.6,
            ambient: [0.35, 0.4, 0.5],
            specular: 0.5,
        };
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        let mut cam = Camera::new(WorldPos::new(root, DVec3::from(self.cam))?);
        let f = (self.look - self.cam).normalize();
        cam.orientation = Quat::from_rotation_arc(-Vec3::Z, f);
        cam.fov_y_radians = self.fov.to_radians();
        scene.camera = cam;
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn pic(name: &str, parts: Vec<(Parts, Vec3)>, cam: Vec3, look: Vec3, wall: Option<(f32, f32)>) {
    if std::env::var("ARC_SCENE_PNG_DIR").is_err() {
        return;
    }
    let _ = render("street_plants", name, (1280, 720), (640, 360), 3, |_| Pic {
        parts,
        cam,
        look,
        wall,
        fov: 60.0,
    });
}

#[test]
fn close_ups() {
    let v = Vec3::new;
    pic(
        "ivy_1m",
        vec![(ivy(4.0, 3.0, 1), Vec3::ZERO)],
        v(2.0, 1.7, 1.0),
        v(2.0, 1.6, 0.0),
        Some((4.0, 3.0)),
    );
    pic(
        "ivy_05m",
        vec![(ivy(4.0, 3.0, 1), Vec3::ZERO)],
        v(2.0, 1.3, 0.5),
        v(2.0, 1.3, 0.0),
        Some((4.0, 3.0)),
    );
    pic(
        "ivy_3m",
        vec![(ivy(4.0, 3.0, 1), Vec3::ZERO)],
        v(2.0, 1.7, 3.5),
        v(2.0, 1.6, 0.0),
        Some((4.0, 3.0)),
    );
    pic(
        "rose_1m",
        vec![(rose(3.0, 3.5, 1), Vec3::ZERO)],
        v(1.5, 1.7, 1.2),
        v(1.5, 1.8, 0.0),
        Some((3.0, 3.5)),
    );
    pic(
        "rose_05m",
        vec![(rose(3.0, 3.5, 1), Vec3::ZERO)],
        v(1.5, 1.7, 0.6),
        v(1.5, 1.7, 0.0),
        Some((3.0, 3.5)),
    );
    pic(
        "shrub_1m",
        vec![(shrub(1, 0.35), v(0.0, 0.0, 1.0))],
        v(0.0, 1.5, 2.2),
        v(0.0, 0.4, 1.0),
        None,
    );
    pic(
        "shrub_2m",
        vec![
            (shrub(3, 0.35), v(0.0, 0.0, 1.0)),
            (shrub(5, 0.3), v(0.9, 0.0, 1.1)),
        ],
        v(0.4, 1.7, 3.2),
        v(0.4, 0.4, 1.0),
        None,
    );
    pic(
        "box_05m",
        vec![(window_box(0.9, 1), v(0.0, 1.0, 0.0))],
        v(0.0, 1.5, 0.8),
        v(0.0, 1.0, 0.0),
        Some((1.0, 2.5)),
    );
    pic(
        "grass",
        vec![
            (grass_tuft(1), v(0.0, 0.0, 0.4)),
            (grass_tuft(2), v(0.12, 0.0, 0.42)),
        ],
        v(0.05, 0.5, 0.9),
        v(0.05, 0.0, 0.4),
        None,
    );
}
