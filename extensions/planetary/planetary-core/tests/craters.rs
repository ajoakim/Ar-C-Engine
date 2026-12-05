use engine_sdk::DVec3;
use planetary_core::craters::{CRATER_BINS, crater_depth_max_m, crater_height, crater_rim_max_m};
use planetary_core::{PlanetTerrain, Surface, TerrainParams};

const R: f64 = 1_737_000.0;

fn dir(i: u32) -> DVec3 {
    // Fibonacci-ish spread of unit directions.
    let t = f64::from(i) * 2.399_963;
    let z = 1.0 - 2.0 * (f64::from(i) + 0.5) / 4000.0;
    let r = (1.0 - z * z).sqrt();
    DVec3::new(r * t.cos(), r * t.sin(), z)
}

#[test]
fn deterministic_and_seed_dependent() {
    let mut differs = false;
    for i in 0..4000 {
        let d = dir(i);
        let a = crater_height(7, R, d);
        assert_eq!(a.to_bits(), crater_height(7, R, d).to_bits());
        differs |= a != crater_height(8, R, d);
    }
    assert!(differs);
}

#[test]
fn finite_and_bounded_for_extreme_seeds() {
    let poles = [DVec3::Z, DVec3::NEG_Z, DVec3::X, DVec3::NEG_Y];
    for seed in [0, 1, u64::MAX] {
        for d in poles.into_iter().chain((0..500).map(dir)) {
            let h = crater_height(seed, R, d);
            assert!(h.is_finite());
            assert!(h >= -crater_depth_max_m(R) && h <= crater_rim_max_m(R));
        }
    }
}

#[test]
fn bowl_and_rim_exist_and_cover_a_fair_share() {
    let (mut bowl, mut rim, mut flat) = (0, 0, 0);
    for i in 0..4000 {
        let h = crater_height(3, R, dir(i));
        if h < -1.0 {
            bowl += 1;
        } else if h > 1.0 {
            rim += 1;
        } else {
            flat += 1;
        }
    }
    assert!(bowl > 100 && rim > 50 && flat > 100, "{bowl} {rim} {flat}");
}

#[test]
fn small_craters_are_more_numerous() {
    assert!(CRATER_BINS.windows(2).all(|w| w[0].cell > w[1].cell));
}

#[test]
fn continuous_across_cell_borders() {
    for i in 0..2000 {
        let a = dir(i);
        let b = (a + DVec3::new(1e-6, -1e-6, 1e-6)).normalize();
        let dh = (crater_height(5, R, a) - crater_height(5, R, b)).abs();
        assert!(dh < 20.0, "step {dh} m at {a:?}");
    }
}

#[test]
fn airless_terrain_has_craters_and_earthlike_is_untouched() {
    let airless = TerrainParams::rocky_airless(R);
    airless.validate().unwrap();
    assert!(airless.max_relief() > TerrainParams::demo_v3().max_relief() * 0.0);
    let a = PlanetTerrain::new(9, airless, 32).unwrap();
    let a2 = PlanetTerrain::new(9, airless, 32).unwrap();
    let b = PlanetTerrain::new(10, airless, 32).unwrap();
    // Crater-free twin: same generator, crater_scale 0.
    let flat = PlanetTerrain::new(
        9,
        TerrainParams {
            crater_scale: 0.0,
            ..airless
        },
        32,
    )
    .unwrap();
    let (mut lower, mut seed_differs) = (false, false);
    for i in 0..4000 {
        let d = dir(i);
        let (s, t, u) = (a.sample(d), a2.sample(d), flat.sample(d));
        assert_eq!(s, t);
        assert_eq!(s.raw, s.height);
        lower |= s.height < u.height - 1.0;
        seed_differs |= s.height != b.sample(d).height;
    }
    assert!(lower && seed_differs);
    assert_eq!(airless.surface, Surface::Airless);
    assert_eq!(TerrainParams::demo_v3().surface, Surface::Earthlike);
    assert!(a.seeds().craters != 0);
    let e = PlanetTerrain::new(9, TerrainParams::demo_v3(), 32).unwrap();
    assert_eq!(e.seeds().craters, 0);
}

#[test]
fn patch_samples_match_point_samples_for_airless() {
    use planetary_core::{Face, PatchId, vertex_dir};
    let t = PlanetTerrain::new(4, TerrainParams::rocky_airless(R), 16).unwrap();
    let id = PatchId::new(Face::PosX, 2, 1, 1).unwrap();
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
