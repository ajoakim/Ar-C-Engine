use planetary_app::{AppSettings, DEFAULT_PLANET_SEED, PlanetaryApp, parse_generated};
use planetary_core::{Archetype, PlanetProfile, Surface};

fn airless() -> PlanetProfile {
    PlanetProfile::from_seed(3, Some(Archetype::RockyAirless))
}

#[test]
fn flags_pick_seed_and_archetype() {
    assert_eq!(parse_generated(None, None), Ok(None));
    let p = parse_generated(Some(5), None).unwrap().unwrap();
    assert_eq!(p, PlanetProfile::from_seed(5, None));
    let p = parse_generated(None, Some("ice")).unwrap().unwrap();
    assert_eq!((p.seed, p.archetype), (DEFAULT_PLANET_SEED, Archetype::Ice));
    let p = parse_generated(Some(9), Some("desert")).unwrap().unwrap();
    assert_eq!((p.seed, p.archetype), (9, Archetype::Desert));
}

#[test]
fn unknown_archetype_names_the_valid_ones() {
    let e = parse_generated(None, Some("nope")).unwrap_err();
    assert!(
        e.contains("\"nope\"") && e.contains("rocky-airless, desert, ice"),
        "{e}"
    );
}

#[test]
fn set_generated_takes_radius_seed_and_surface_from_the_profile() {
    let mut s = AppSettings::default();
    let g = airless();
    s.set_generated(&g).unwrap();
    assert_eq!(s.terrain.world_seed, g.seed);
    assert_eq!(s.terrain.terrain.surface, Surface::Airless);
    assert!((s.terrain.terrain.radius - g.radius_earth * 6_371_000.0).abs() < 1e-6);
    assert_eq!(s.start_altitude, s.terrain.terrain.radius);
}

#[test]
fn a_dataset_planet_rejects_a_generated_one() {
    let mut s = AppSettings {
        dataset_dir: Some("somewhere".into()),
        ..AppSettings::default()
    };
    assert!(
        s.set_generated(&airless())
            .unwrap_err()
            .contains("--dataset")
    );
}

#[test]
fn airless_world_disables_sky_rows_but_not_sun_or_rt() {
    let mut s = AppSettings {
        post: true,
        ..AppSettings::default()
    };
    s.set_generated(&airless()).unwrap();
    let app = PlanetaryApp::new(s).expect("app");
    let items = app.settings_items();
    let get = |id: &str| items.iter().find(|i| i.id == id).expect("row");
    for id in ["atmosphere", "haze", "clouds", "cloud_quality"] {
        assert_eq!(get(id).disabled, Some("airless world"), "{id}");
    }
    assert_eq!(get("sun").disabled, None);
    assert_ne!(get("rt_shadows").disabled, Some("airless world"));
    assert_ne!(get("exposure_ev").disabled, Some("airless world"));
}

fn desert() -> PlanetProfile {
    PlanetProfile::from_seed(2, Some(Archetype::Desert))
}

#[test]
fn set_generated_builds_a_desert_planet() {
    let mut s = AppSettings::default();
    let g = desert();
    s.set_generated(&g).unwrap();
    assert_eq!(s.terrain.terrain.surface, Surface::Desert);
    assert_eq!(s.terrain.world_seed, g.seed);
    assert!((s.terrain.terrain.radius - g.radius_earth * 6_371_000.0).abs() < 1e-6);
}

#[test]
fn desert_world_forces_clouds_off_but_keeps_atmosphere_and_haze() {
    let mut s = AppSettings {
        post: true,
        atmosphere: true,
        haze: true,
        clouds: true,
        ..AppSettings::default()
    };
    s.set_generated(&desert()).unwrap();
    let app = PlanetaryApp::new(s).expect("app");
    let items = app.settings_items();
    let get = |id: &str| items.iter().find(|i| i.id == id).expect("row");
    for id in ["clouds", "cloud_quality"] {
        assert_eq!(get(id).disabled, Some("no clouds"), "{id}");
    }
    for id in ["atmosphere", "haze"] {
        assert_eq!(get(id).disabled, None, "{id}");
    }
    assert!(matches!(
        get("clouds").value,
        engine_sdk::SettingValue::Bool(false)
    ));
    assert!(matches!(
        get("atmosphere").value,
        engine_sdk::SettingValue::Bool(true)
    ));
}

#[test]
fn set_generated_builds_an_ice_planet_with_airless_forcing_and_specular() {
    let g = PlanetProfile::from_seed(4, Some(Archetype::Ice));
    let mut s = AppSettings {
        post: true,
        atmosphere: true,
        haze: true,
        clouds: true,
        ..AppSettings::default()
    };
    s.set_generated(&g).unwrap();
    assert_eq!(s.terrain.terrain.surface, Surface::Ice);
    assert_eq!(s.terrain.world_seed, g.seed);
    let items = PlanetaryApp::new(s).expect("app").settings_items();
    for id in ["atmosphere", "haze", "clouds"] {
        let i = items.iter().find(|i| i.id == id).expect("row");
        assert!(
            matches!(i.value, engine_sdk::SettingValue::Bool(false)),
            "{id}"
        );
        assert_eq!(i.disabled, Some("airless world"), "{id}");
    }
}

#[test]
fn a_seed_with_no_archetype_still_picks_all_three_and_each_builds() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..64 {
        let g = parse_generated(Some(seed), None).unwrap().unwrap();
        let mut s = AppSettings::default();
        s.set_generated(&g).unwrap();
        seen.insert(g.archetype.name());
        let want = match g.archetype {
            Archetype::RockyAirless => Surface::Airless,
            Archetype::Desert => Surface::Desert,
            Archetype::Ice => Surface::Ice,
        };
        assert_eq!(s.terrain.terrain.surface, want, "seed {seed}");
    }
    assert_eq!(seen.len(), 3, "{seen:?}");
}

#[test]
fn airless_forcing_is_unchanged_by_the_desert_arm() {
    let mut s = AppSettings {
        post: true,
        atmosphere: true,
        haze: true,
        clouds: true,
        ..AppSettings::default()
    };
    s.set_generated(&airless()).unwrap();
    let items = PlanetaryApp::new(s).expect("app").settings_items();
    for id in ["atmosphere", "haze", "clouds"] {
        let i = items.iter().find(|i| i.id == id).expect("row");
        assert!(
            matches!(i.value, engine_sdk::SettingValue::Bool(false)),
            "{id}"
        );
    }
}
