use engine_sdk::DVec3;
use planetary_core::lineae::{crest_max_m, lineae_height, lineae_stain, trough_max_m};
use planetary_core::{Face, PatchId, PlanetTerrain, Surface, TerrainParams, vertex_dir};

const R: f64 = 1_560_000.0;

fn dir(i: u32) -> DVec3 {
    let t = f64::from(i) * 2.399_963;
    let z = 1.0 - 2.0 * (f64::from(i) + 0.5) / 4000.0;
    let r = (1.0 - z * z).sqrt();
    DVec3::new(r * t.cos(), r * t.sin(), z)
}

#[test]
fn lineae_are_deterministic_bounded_and_cover_a_fair_share() {
    let (hi, lo) = (crest_max_m(R), -trough_max_m(R));
    let (mut on, mut differs, mut crest, mut trough) = (0, false, false, false);
    for i in 0..4000 {
        let d = dir(i);
        let h = lineae_height(5, R, d);
        assert_eq!(h.to_bits(), lineae_height(5, R, d).to_bits());
        assert!((lo..=hi).contains(&h), "{h}");
        differs |= h != lineae_height(6, R, d);
        on += usize::from(h.abs() > 1.0);
        crest |= h > 0.3 * hi;
        trough |= h < 0.1 * lo;
        let s = lineae_stain(5, d);
        assert!((0.0..=1.0).contains(&s));
    }
    assert!(differs && crest && trough);
    assert!(on > 80 && on < 2400, "lines cover some of the sphere: {on}");
}

#[test]
fn a_ridge_crest_is_long() {
    // Walk along the sphere from the steepest sample: a crest persists over a long arc.
    let best = (0..4000)
        .map(dir)
        .max_by(|a, b| lineae_height(5, R, *a).total_cmp(&lineae_height(5, R, *b)))
        .unwrap();
    // Count directions within 0.5 rad of the crest sample that are also above half a crest.
    let near = (0..40_000)
        .map(|i| {
            let t = f64::from(i) * 2.399_963;
            let z = 1.0 - 2.0 * (f64::from(i) + 0.5) / 40_000.0;
            let r = (1.0 - z * z).sqrt();
            DVec3::new(r * t.cos(), r * t.sin(), z)
        })
        .filter(|d| (*d - best).length() > 0.25 && (*d - best).length() < 0.5)
        .filter(|d| lineae_height(5, R, *d) > 0.25 * crest_max_m(R))
        .count();
    assert!(near > 3, "crest continues a quarter radian away: {near}");
}

#[test]
fn ice_sea_level_is_below_every_height_and_relief_bounds_the_top() {
    let p = TerrainParams::ice(R);
    assert_eq!(p.surface, Surface::Ice);
    p.validate().expect("valid");
    let t = PlanetTerrain::new(11, p, 16).unwrap();
    assert!(t.seeds().lineae != 0 && t.seeds().craters != 0 && t.seeds().basins == 0);
    for i in 0..4000 {
        let h = t.sample(dir(i)).height;
        assert!(h > p.sea_level, "{h} vs {}", p.sea_level);
        assert!(h <= p.max_relief(), "{h} vs {}", p.max_relief());
    }
    assert!(p.sea_level > -1.0e5);
    // Low relief overall.
    assert!(p.max_relief() < 4000.0, "{}", p.max_relief());
}

#[test]
fn ice_craters_are_few_and_shallow() {
    let p = TerrainParams::ice(R);
    assert!((p.crater_scale - 0.12).abs() < 1e-12);
    assert_eq!(TerrainParams::rocky_airless(R).crater_scale, 1.0);
    let t = PlanetTerrain::new(2, p, 16).unwrap();
    let floor = -planetary_core::lineae::crater_floor_cap_m(R) - trough_max_m(R);
    for i in 0..4000 {
        // The surface offset (without the generator base) never drops below the cap.
        let h = t.sample(dir(i)).height;
        assert!(h > floor - 2.0 * (p.base_amplitude + p.detail_amplitude) - 2500.0);
    }
}

#[test]
fn patch_samples_match_point_samples_for_ice() {
    let t = PlanetTerrain::new(4, TerrainParams::ice(R), 16).unwrap();
    for id in [
        PatchId::new(Face::PosX, 3, 1, 1).unwrap(),
        PatchId::new(Face::NegY, 0, 0, 0).unwrap(),
    ] {
        let v = t.patch_samples(id);
        for (k, s) in v.iter().enumerate() {
            let k = k as u32;
            let p = t.sample(vertex_dir(id, 16, k % 17, k / 17));
            assert!((s.height - p.height).abs() < 1e-6);
        }
    }
}

#[test]
fn ice_mesh_column_varies_stays_in_range_and_other_surfaces_have_no_lineae() {
    use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
    let t = PlanetTerrain::new(3, TerrainParams::ice(R), 16).unwrap();
    let model = LodModel::from_terrain(&t, DEFAULT_KAPPA);
    let (mut lo, mut hi) = (1.0f32, 0.0f32);
    for id in [
        PatchId::new(Face::PosX, 1, 0, 1).unwrap(),
        PatchId::new(Face::PosZ, 1, 1, 0).unwrap(),
        PatchId::new(Face::NegX, 0, 0, 0).unwrap(),
    ] {
        let mesh = planetary_core::build_patch(&t, &model, id);
        for v in &mesh.vertices {
            assert!((0.04..=0.96).contains(&v.uv[0]), "{}", v.uv[0]);
            lo = lo.min(v.uv[0]);
            hi = hi.max(v.uv[0]);
        }
    }
    assert!(hi - lo > 0.05, "column varies: {lo}..{hi}");
    assert_eq!(
        PlanetTerrain::new(3, TerrainParams::desert(R), 16)
            .unwrap()
            .seeds()
            .lineae,
        0
    );
}
