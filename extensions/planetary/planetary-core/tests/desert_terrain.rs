use engine_sdk::DVec3;
use planetary_core::basins::{basin_depth_max_m, basin_height};
use planetary_core::{Face, PatchId, PlanetTerrain, Surface, TerrainParams, vertex_dir};

const R: f64 = 3_390_000.0;

fn dir(i: u32) -> DVec3 {
    let t = f64::from(i) * 2.399_963;
    let z = 1.0 - 2.0 * (f64::from(i) + 0.5) / 2000.0;
    let r = (1.0 - z * z).sqrt();
    DVec3::new(r * t.cos(), r * t.sin(), z)
}

#[test]
fn basins_are_deterministic_nonpositive_bounded_and_have_flat_floors() {
    let max = basin_depth_max_m(R);
    let (mut deep, mut flat_pairs, mut differs) = (0, 0, false);
    for i in 0..2000 {
        let d = dir(i);
        let h = basin_height(5, R, d);
        assert_eq!(h.to_bits(), basin_height(5, R, d).to_bits());
        assert!((-max..=0.0).contains(&h), "{h}");
        differs |= h != basin_height(6, R, d);
        if h < -50.0 {
            deep += 1;
            // A nearby point on the same floor has the identical height (flat floor).
            let near = (d + DVec3::new(1e-4, 0.0, 0.0)).normalize();
            if (basin_height(5, R, near) - h).abs() < 1e-6 {
                flat_pairs += 1;
            }
        }
    }
    assert!(differs);
    assert!(deep > 100, "basins cover a fair share: {deep}");
    assert!(
        flat_pairs > deep / 8,
        "floors are flat: {flat_pairs}/{deep}"
    );
}

#[test]
fn desert_sea_level_is_below_every_height_and_relief_bounds_the_top() {
    let p = TerrainParams::desert(R);
    assert_eq!(p.surface, Surface::Desert);
    p.validate().expect("valid");
    let t = PlanetTerrain::new(11, p, 16).unwrap();
    assert!(t.seeds().basins != 0 && t.seeds().craters != 0);
    for i in 0..2000 {
        let h = t.sample(dir(i)).height;
        assert!(h > p.sea_level, "{h} vs {}", p.sea_level);
        assert!(h <= p.max_relief(), "{h} vs {}", p.max_relief());
    }
    assert!(
        p.sea_level > -1.0e6,
        "floor is a real bound, not a huge sentinel"
    );
}

#[test]
fn patch_samples_match_point_samples_for_desert() {
    let t = PlanetTerrain::new(4, TerrainParams::desert(R), 16).unwrap();
    for id in [
        PatchId::new(Face::PosX, 3, 1, 1).unwrap(),
        PatchId::new(Face::NegY, 0, 0, 0).unwrap(),
    ] {
        let v = t.patch_samples(id);
        assert_eq!(v.len(), 17 * 17);
        for (k, s) in v.iter().enumerate() {
            let k = k as u32;
            let p = t.sample(vertex_dir(id, 16, k % 17, k / 17));
            assert!(
                (s.height - p.height).abs() < 1e-6,
                "{} vs {}",
                s.height,
                p.height
            );
        }
    }
}

#[test]
fn desert_craters_are_lower_and_airless_params_are_unchanged() {
    let d = TerrainParams::desert(R);
    assert!((d.crater_scale - 0.35).abs() < 1e-12);
    let a = TerrainParams::rocky_airless(1_737_000.0);
    assert_eq!(a.surface, Surface::Airless);
    assert_eq!(a.crater_scale, 1.0);
    let t = PlanetTerrain::new(1, a, 16).unwrap();
    assert_eq!(t.seeds().basins, 0);
}

#[test]
fn desert_mesh_uses_the_airless_palette_column_range() {
    use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
    let t = PlanetTerrain::new(3, TerrainParams::desert(R), 16).unwrap();
    let model = LodModel::from_terrain(&t, DEFAULT_KAPPA);
    let mesh = planetary_core::build_patch(&t, &model, PatchId::new(Face::PosX, 1, 0, 1).unwrap());
    let cols: Vec<f32> = mesh.vertices.iter().map(|v| v.uv[0]).collect();
    assert!(cols.iter().all(|c| (0.04..=0.96).contains(c)), "{cols:?}");
    let (lo, hi) = cols
        .iter()
        .fold((1.0f32, 0.0f32), |(l, h), c| (l.min(*c), h.max(*c)));
    assert!(hi - lo > 0.02, "column varies: {lo}..{hi}");
}
