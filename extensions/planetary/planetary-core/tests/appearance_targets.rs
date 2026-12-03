#![allow(clippy::needless_range_loop)]
//! PLAN 12-04: the appearance morph targets built in the worker mesh job. A child vertex carries,
//! as its morph normal, what the parent-level mesh draws at the same direction: the parent's own
//! normal at a coinciding vertex, the parent normals interpolated with the position weights
//! elsewhere (cube and hex, every generator). Seam equality is checked across same-level cells.

#[path = "../../planetary-app/tests/support/parent_field.rs"]
mod parent_field;

use std::collections::BTreeMap;

use engine_sdk::DVec3;
use engine_sdk::pack_snorm16_normal;
use engine_sdk::procedural::splitmix64;
use parent_field::{ParentField, abs_pos, angle_deg, normal_of};
use planetary_core::hex::adjacency::parents;
use planetary_core::hex::mesh::{build_hex_cell, hex_morph_targets_f64};
use planetary_core::hex::{CellFrame, CellId, sample_dir};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::morph::MorphTargets;
use planetary_core::topology::cube::cube_morph_targets_f64;
use planetary_core::{
    CellMesh, CubeSphere, HexSphere, PatchId, PlanetTerrain, TerrainParams, Topology, locate,
    vertex_dir,
};

const SEED: u64 = 0x0007_5EED_2026_0001;

fn params() -> [(&'static str, TerrainParams); 3] {
    [
        ("v1", TerrainParams::default()),
        ("v2", TerrainParams::demo_v2()),
        ("v3", TerrainParams::demo_v3()),
    ]
}

fn dir_of(rng: &mut u64) -> DVec3 {
    loop {
        let mut u = || {
            *rng = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
            (splitmix64(*rng) >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        };
        let v = DVec3::new(u(), u(), u());
        if (0.01..=1.0).contains(&v.length_squared()) {
            return v.normalize();
        }
    }
}

fn cube_setup(p: TerrainParams, n: u32) -> (PlanetTerrain, CubeSphere, LodModel) {
    let t = PlanetTerrain::new(SEED, p, n).expect("terrain");
    let cube = CubeSphere::new(n);
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, cube.sample_angle0());
    (t, cube, model)
}

fn hex_setup(p: TerrainParams, n: u32) -> (PlanetTerrain, HexSphere, LodModel) {
    let t = PlanetTerrain::new(SEED, p, n).expect("terrain");
    let hex = HexSphere::new(n).expect("hex");
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, hex.sample_angle0());
    (t, hex, model)
}

fn morph_normal(m: &CellMesh, i: usize) -> DVec3 {
    let n = m.morph[i].normal;
    DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2]))
}

fn assert_unit_finite(m: &CellMesh, what: &str) {
    for (i, v) in m.morph.iter().enumerate() {
        let l = v.normal.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
        assert!(
            l.is_finite() && (l.sqrt() - 1.0).abs() < 1e-5,
            "{what}: morph normal {i} not unit: {:?}",
            v.normal
        );
    }
}

#[test]
fn roots_morph_normal_is_own_normal() {
    let (t, cube, model) = cube_setup(TerrainParams::demo_v3(), 16);
    let m = cube
        .build_mesh(cube.roots()[0], &t, &model, false, &|| false)
        .expect("root");
    for (i, v) in m.vertices.iter().enumerate() {
        assert_eq!(m.morph[i].normal, v.normal);
    }
    let (t, hex, model) = hex_setup(TerrainParams::demo_v3(), 8);
    let m = build_hex_cell(
        CellId::level_iter(0).next().unwrap(),
        &t,
        &model,
        false,
        &|| false,
    )
    .expect("hex root");
    let _ = hex;
    for (i, v) in m.vertices.iter().enumerate() {
        assert_eq!(m.morph[i].normal, v.normal);
    }
}

#[test]
fn morph_normals_are_unit_cube_and_hex_all_generators() {
    for (name, p) in params() {
        let (t, cube, model) = cube_setup(p, 16);
        let mut rng = 7;
        for _ in 0..4 {
            let c = locate(dir_of(&mut rng), 6);
            let m = cube
                .build_mesh(c, &t, &model, false, &|| false)
                .expect("cube");
            assert_unit_finite(&m, &format!("cube {name}"));
        }
        let (t, hex, model) = hex_setup(p, 8);
        let mut rng = 7;
        for _ in 0..4 {
            let c = hex.locate(dir_of(&mut rng), 6);
            let m = build_hex_cell(c, &t, &model, false, &|| false).expect("hex");
            assert_unit_finite(&m, &format!("hex {name}"));
        }
    }
}

#[test]
fn child_morph_normal_equals_parent_normal_cube() {
    let n = 16u32;
    let (t, cube, model) = cube_setup(TerrainParams::demo_v3(), n);
    let mut rng = 11;
    let (mut checked, mut worst, mut worst_q, mut children) = (0u32, 0.0f64, 0i32, 0u32);
    while children < 32 {
        let level = 4 + (children % 7) as u8;
        let c = locate(dir_of(&mut rng), level);
        let parent = c.parent().expect("parent");
        let cm = cube
            .build_mesh(c, &t, &model, false, &|| false)
            .expect("child");
        let pm = cube
            .build_mesh(parent, &t, &model, false, &|| false)
            .expect("parent");
        let (x, y) = c.xy();
        let w = n + 1;
        for j in 0..w {
            for i in 0..w {
                let (ni, nj) = ((x & 1) * n + i, (y & 1) * n + j);
                if ni & 1 == 1 || nj & 1 == 1 {
                    continue;
                }
                let pk = ((nj / 2) * w + ni / 2) as usize;
                let ck = (j * w + i) as usize;
                let (a, b) = (morph_normal(&cm, ck), normal_of(&pm, pk));
                let d = (a - b).length();
                worst = worst.max(d);
                assert!(d < 1e-5, "{c:?} vertex ({i},{j}): morph normal off by {d}");
                let (qa, qb) = (
                    pack_snorm16_normal(cm.morph[ck].normal),
                    pack_snorm16_normal(pm.vertices[pk].normal),
                );
                for q in 0..3 {
                    worst_q = worst_q.max((i32::from(qa[q]) - i32::from(qb[q])).abs());
                }
                checked += 1;
            }
        }
        children += 1;
    }
    eprintln!(
        "cube first-frame equality: {checked} coincident vertices, worst f32 difference {worst:.3e}, worst snorm16 step {worst_q}"
    );
    assert!(checked >= 100);
    assert!(worst_q <= 2, "snorm16 difference {worst_q} > 2/32767");
}

/// Hex: the morph normal equals the parent mesh normals interpolated at the child direction.
#[test]
fn child_morph_normal_matches_parent_interpolation_hex() {
    let n = 8u32;
    let (t, hex, model) = hex_setup(TerrainParams::demo_v3(), n);
    let variants = hex.index_variants();
    let all: Vec<CellId> = CellId::level_iter(6).collect();
    let (mut compared, mut skipped, mut worst, mut cells) = (0u32, 0u32, 0.0f64, 0u32);
    let mut rng = 5;
    while cells < 32 {
        let c = all[(splitmix64(rng) as usize) % all.len()];
        rng += 1;
        let cm = build_hex_cell(c, &t, &model, false, &|| false).expect("child");
        let mut ps = Vec::new();
        parents(c, &mut ps);
        let pms: Vec<CellMesh> = ps
            .iter()
            .map(|p| build_hex_cell(*p, &t, &model, false, &|| false).expect("parent"))
            .collect();
        let fields: Vec<ParentField> = pms.iter().map(|m| ParentField::new(m, &variants)).collect();
        let grid = cm
            .vertices
            .len()
            .min(CellFrame::new(c, n).sectors() as usize * ((n + 1) * (n + 2) / 2) as usize);
        for i in 0..grid {
            let d = abs_pos(&cm, i).normalize();
            let hit = fields.iter().zip(&pms).find_map(|(f, pm)| {
                f.locate(d)
                    .filter(|l| l.score >= -1e-9)
                    .map(|l| f.normal(&l, pm))
            });
            match hit {
                Some(expect) => {
                    let diff = (morph_normal(&cm, i) - expect).length();
                    worst = worst.max(diff);
                    compared += 1;
                }
                None => skipped += 1,
            }
        }
        cells += 1;
    }
    eprintln!(
        "hex parent interpolation: compared {compared}, skipped (identity/outside) {skipped}, worst {worst:.3e}"
    );
    assert!(compared > 1000);
    assert!(worst < 1e-5, "worst difference {worst}");
}

/// Shared border vertices (same direction bits) of same-level cells carry equal morph normals.
fn border_agreement(entries: Vec<(Vec<DVec3>, MorphTargets)>) -> (usize, f64) {
    let mut seen: BTreeMap<[u64; 3], DVec3> = BTreeMap::new();
    let (mut shared, mut worst) = (0usize, 0.0f64);
    for (dirs, tg) in entries {
        for (d, nrm) in dirs.iter().zip(&tg.normal) {
            let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
            if let Some(prev) = seen.get(&key) {
                shared += 1;
                worst = worst.max((*prev - *nrm).length());
            } else {
                seen.insert(key, *nrm);
            }
        }
    }
    (shared, worst)
}

#[test]
fn morph_normals_match_across_same_level_borders_cube() {
    let n = 8u32;
    for (name, p) in params() {
        let (t, _, model) = cube_setup(p, n);
        for level in 1..=3u8 {
            let entries = PatchId::level_iter(level)
                .map(|c| {
                    let tg = cube_morph_targets_f64(&t, &model, c).expect("targets");
                    let dirs = (0..=n)
                        .flat_map(|j| (0..=n).map(move |i| (i, j)))
                        .map(|(i, j)| vertex_dir(c, n, i, j))
                        .collect();
                    (dirs, tg)
                })
                .collect();
            let (shared, worst) = border_agreement(entries);
            eprintln!("cube {name} level {level}: {shared} shared vertices, worst {worst:.3e}");
            assert!(shared > 0);
            assert!(
                worst <= 1e-6,
                "cube {name} level {level}: seam normal gap {worst}"
            );
        }
    }
}

#[test]
fn morph_normals_match_across_same_level_borders_hex() {
    let n = 4u32;
    for (name, p) in params() {
        let (t, _, model) = hex_setup(p, n);
        for level in 1..=3u8 {
            let entries = CellId::level_iter(level)
                .map(|c| {
                    let tg = hex_morph_targets_f64(c, &t, &model).expect("targets");
                    let f = CellFrame::new(c, n);
                    let mut dirs = Vec::new();
                    for k in 0..f.sectors() {
                        for s in 0..=n {
                            for tt in 0..=(n - s) {
                                dirs.push(sample_dir(f.sample(k, s, tt)));
                            }
                        }
                    }
                    (dirs, tg)
                })
                .collect();
            let (shared, worst) = border_agreement(entries);
            eprintln!("hex {name} level {level}: {shared} shared vertices, worst {worst:.3e}");
            assert!(shared > 0);
            assert!(
                worst <= 1e-6,
                "hex {name} level {level}: seam normal gap {worst}"
            );
        }
    }
}

#[test]
fn morph_normal_differs_from_own_normal_on_v3() {
    // The plan guessed a mean above 0.1 deg; the measured procedural v3 mean is about 0.05 deg
    // (12-01: p99 of the pop is 0.04 to 0.07 deg, max 1 to 1.7 deg), so the non-vacuity check is a
    // mean above 0.01 deg and a max above 0.1 deg over the sampled cells.
    let stats = |meshes: Vec<CellMesh>| {
        let (mut sum, mut max, mut count) = (0.0f64, 0.0f64, 0usize);
        for m in &meshes {
            for i in 0..m.vertices.len().min(17 * 17) {
                let a = angle_deg(normal_of(m, i), morph_normal(m, i));
                sum += a;
                max = max.max(a);
                count += 1;
            }
        }
        (sum / count as f64, max)
    };
    let (t, cube, model) = cube_setup(TerrainParams::demo_v3(), 16);
    let mut rng = 3;
    let meshes = (0..8)
        .map(|_| {
            let c = locate(dir_of(&mut rng), 6);
            cube.build_mesh(c, &t, &model, false, &|| false).unwrap()
        })
        .collect();
    let (mean, max) = stats(meshes);
    eprintln!("cube v3 angle own vs morph normal: mean {mean:.4} max {max:.4} deg");
    assert!(mean > 0.01 && max > 0.1);
    let (t, hex, model) = hex_setup(TerrainParams::demo_v3(), 16);
    let mut rng = 3;
    let meshes = (0..8)
        .map(|_| {
            let c = hex.locate(dir_of(&mut rng), 6);
            build_hex_cell(c, &t, &model, false, &|| false).unwrap()
        })
        .collect();
    let (mean, max) = stats(meshes);
    eprintln!("hex v3 angle own vs morph normal: mean {mean:.4} max {max:.4} deg");
    assert!(mean > 0.01 && max > 0.1);
}
