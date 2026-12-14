//! MAT-01..03 and FRG-01..02: one definition drives contact and look, state changes both,
//! energy loss wears and heats, glass and ceramic break (ADR-0091, ADR-0092).

use physics_core::{BodyDesc, BodyId, DVec3, MaterialId, Shape, World, WorldConfig};
use physics_materials::{
    Event, MaterialError, MaterialSystem, Surface, SurfaceLibrary, SurfaceState, Zone,
};

fn idx(lib: &SurfaceLibrary, name: &str) -> usize {
    lib.index(name).unwrap()
}

fn desc(lib: &SurfaceLibrary, surf: usize, shape: Shape, at: DVec3) -> BodyDesc {
    let mut d = BodyDesc::dynamic(shape, lib.mass(surf, &shape).unwrap(), at);
    d.material = MaterialId(surf as u16);
    d
}

/// A world with a floor of surface `floor`, the system, and the floor body.
fn scene(floor: &str) -> (World, MaterialSystem, SurfaceLibrary) {
    let lib = SurfaceLibrary::starter();
    let mut w = World::new(WorldConfig::default());
    let mut sys = MaterialSystem::new(lib.clone(), &mut w).unwrap();
    let mut f = BodyDesc::fixed(Shape::Plane, DVec3::ZERO);
    f.material = MaterialId(idx(&lib, floor) as u16);
    let id = w.add(f).unwrap();
    sys.track(&w, id, idx(&lib, floor));
    (w, sys, lib)
}

fn run(w: &mut World, sys: &mut MaterialSystem, steps: u32) {
    for _ in 0..steps {
        w.step();
        sys.advance(w).unwrap();
    }
}

fn state_hash(w: &World, sys: &MaterialSystem) -> u64 {
    // Fold the material states into the world hash (bit patterns, FNV-1a).
    let mut h = w.state_hash();
    for id in sys.bodies() {
        let s = sys.state(id).unwrap();
        for v in [s.wetness, s.wear, s.heat, s.burnt] {
            h = (h ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

#[test]
fn the_starter_library_loads_round_trips_and_combines_pairs() {
    let lib = SurfaceLibrary::starter();
    for n in [
        "felt", "rubber", "wood", "steel", "ice", "mud", "glass", "ceramic",
    ] {
        assert!(lib.index(n).is_some(), "{n}");
    }
    assert_eq!(SurfaceLibrary::from_ron(&lib.to_ron()).unwrap(), lib);
    let t = lib.physics_table();
    let id = |n: &str| MaterialId(idx(&lib, n) as u16);
    let fr = t.pair(id("felt"), id("rubber")).kinetic_friction;
    assert!((fr - (0.24_f64 * 0.9).sqrt()).abs() < 1e-12);
    // The softer surface rules the rolling resistance; the smaller restitution wins.
    let fm = t.pair(id("felt"), id("mud"));
    assert_eq!(fm.rolling_resistance, 0.06);
    assert_eq!(fm.restitution, 0.02);
    // Density gives the mass: a steel ball of 1 cm radius.
    let m = lib
        .mass(idx(&lib, "steel"), &Shape::Sphere { radius: 0.01 })
        .unwrap();
    assert!((m - 7800.0 * 4.0 / 3.0 * std::f64::consts::PI * 1e-6).abs() < 1e-12);
}

#[test]
fn bad_files_are_refused_with_a_reason() {
    let ok = SurfaceLibrary::starter().to_ron();
    let dup = ok.replacen("\"rubber\"", "\"felt\"", 1);
    assert!(
        matches!(SurfaceLibrary::from_ron(&dup), Err(MaterialError::Invalid(m)) if m.contains("felt"))
    );
    let range = ok.replacen("roughness: 0.95", "roughness: 1.5", 1);
    assert!(matches!(
        SurfaceLibrary::from_ron(&range),
        Err(MaterialError::Invalid(_))
    ));
    let unknown = ok.replacen("pairs: []", "pairs: [(a: \"felt\", b: \"lava\", props: (static_friction: 1.0, kinetic_friction: 1.0, restitution: 0.0, restitution_fast: 0.0, restitution_speed: 1.0, rolling_resistance: 0.0, spin_friction: 0.0))]", 1);
    assert!(
        matches!(SurfaceLibrary::from_ron(&unknown), Err(MaterialError::Invalid(m)) if m.contains("lava")),
        "{unknown}"
    );
    assert!(matches!(
        SurfaceLibrary::from_ron("(surfaces: [(name: 1)])"),
        Err(MaterialError::Ron(_))
    ));
    assert!(SurfaceLibrary::from_ron("(surfaces: [])").is_err());
}

#[test]
fn state_changes_the_grip_and_the_look_together() {
    let lib = SurfaceLibrary::starter();
    let felt: &Surface = &lib.surfaces[idx(&lib, "felt")];
    let dry = SurfaceState::default();
    let wet = SurfaceState {
        wetness: 1.0,
        ..dry
    };
    // Dry and clean is exactly the file's look and grip 1.
    let l0 = felt.look(&dry);
    assert_eq!(l0.albedo, felt.appearance.albedo);
    assert_eq!(l0.roughness, felt.appearance.roughness);
    assert_eq!(felt.grip(&dry), 1.0);
    // Wet: slipperier, darker, glossier. Monotone in between.
    let lw = felt.look(&wet);
    assert!(
        felt.grip(&wet) < 0.6 && lw.albedo[1] < 0.6 * l0.albedo[1] && lw.roughness < l0.roughness
    );
    let mut prev = (1.0, f32::MAX, f32::MAX);
    for k in 0..=10 {
        let s = SurfaceState {
            wetness: f64::from(k) / 10.0,
            ..dry
        };
        let (g, a, r) = (
            felt.grip(&s),
            felt.look(&s).albedo[1],
            felt.look(&s).roughness,
        );
        assert!(g <= prev.0 && a <= prev.1 && r <= prev.2);
        prev = (g, a, r);
    }
    // Worn rubber: rougher look, less grip. Hot steel glows, cold steel does not.
    let rubber = &lib.surfaces[idx(&lib, "rubber")];
    let worn = SurfaceState { wear: 1.0, ..dry };
    assert!(
        rubber.grip(&worn) < 0.85 && rubber.look(&worn).roughness > rubber.look(&dry).roughness
    );
    let steel = &lib.surfaces[idx(&lib, "steel")];
    assert_eq!(steel.look(&dry).emissive, [0.0; 3]);
    let hot = SurfaceState { heat: 800.0, ..dry };
    let e = steel.look(&hot).emissive;
    assert!(e[0] > 0.5 && e[0] > e[1] && e[1] > e[2], "{e:?}");
    // Burnt wood is darker and the render material carries all of it.
    let wood = &lib.surfaces[idx(&lib, "wood")];
    let burnt = SurfaceState { burnt: 1.0, ..dry };
    assert!(wood.look(&burnt).albedo[0] < 0.5 * wood.look(&dry).albedo[0]);
    let m = steel.material(&hot);
    assert_eq!(m.emissive, e);
    assert_eq!(m.metallic, 1.0);
}

fn slide_distance(wet: bool) -> f64 {
    let (mut w, mut sys, lib) = scene("wood");
    let wood = idx(&lib, "wood");
    let shape = Shape::Box {
        half_extents: DVec3::new(0.1, 0.05, 0.1),
    };
    let mut d = desc(&lib, wood, shape, DVec3::new(0.0, 0.05, 0.0));
    d.linear_velocity = DVec3::new(3.0, 0.0, 0.0);
    let id = w.add(d).unwrap();
    sys.track(&w, id, wood);
    if wet {
        sys.set_state(
            id,
            SurfaceState {
                wetness: 1.0,
                ..SurfaceState::default()
            },
        );
    }
    run(&mut w, &mut sys, 600);
    let b = w.body(id).unwrap();
    assert!(b.linear_velocity.length() < 1e-3, "stopped");
    b.position.x
}

#[test]
fn a_wet_body_slides_farther_by_the_grip_the_state_gave_it() {
    let dry = slide_distance(false);
    let wet = slide_distance(true);
    // Coulomb: v^2 / (2 mu g); wood on wood mu is 0.45.
    let expect = 9.0 / (2.0 * 0.45 * 9.81);
    assert!(
        (dry - expect).abs() / expect < 0.06,
        "dry {dry} vs {expect}"
    );
    assert!(wet > 1.25 * dry, "wet {wet}, dry {dry}");
    // Deterministic: the same run twice gives the same distance bit for bit.
    assert_eq!(slide_distance(true).to_bits(), wet.to_bits());
}

fn roll(surface: &str) -> (f64, SurfaceState, f64) {
    let (mut w, mut sys, lib) = scene(surface);
    let ball = idx(&lib, "steel");
    let r = 0.03;
    let shape = Shape::Sphere { radius: r };
    let mut d = desc(&lib, ball, shape, DVec3::new(0.0, r, 0.0));
    d.linear_velocity = DVec3::new(2.0, 0.0, 0.0);
    d.angular_velocity = DVec3::new(0.0, 0.0, -2.0 / r); // rolling without slipping
    let id = w.add(d).unwrap();
    sys.track(&w, id, ball);
    let m = w.body(id).unwrap().mass;
    let ke0 = 0.5 * m * 4.0 * 1.4;
    run(&mut w, &mut sys, 6000);
    (w.body(id).unwrap().position.x, sys.state(id).unwrap(), ke0)
}

#[test]
fn rolling_resistance_costs_energy_that_wears_and_heats_the_body() {
    let (on_felt, st_felt, _) = roll("felt");
    let (on_mud, st_mud, _) = roll("mud");
    let (on_ice, st_ice, _) = roll("ice");
    // The softer the ground the sooner the ball stops (resistance: ice < felt < mud).
    assert!(
        on_ice > on_felt && on_felt > on_mud,
        "{on_ice} {on_felt} {on_mud}"
    );
    // The energy went somewhere: the steel ball wears and warms on every ground; on felt it comes to rest within the run,
    // so the wear equals the rate times the whole kinetic energy.
    let lib = SurfaceLibrary::starter();
    let steel = &lib.surfaces[idx(&lib, "steel")];
    for st in [st_felt, st_mud, st_ice] {
        assert!(st.wear > 0.0 && st.heat > 0.0);
    }
    let (_, _, ke0) = roll("felt");
    let expected = steel.wear.rate * ke0;
    assert!(
        (st_felt.wear - expected).abs() < 0.03 * expected,
        "{} vs {expected}",
        st_felt.wear
    );
}

#[test]
fn a_zone_wets_and_heats_what_is_inside_it_and_it_dries_and_cools_outside() {
    let (mut w, mut sys, lib) = scene("felt");
    let felt = idx(&lib, "felt");
    let a = w
        .add(desc(
            &lib,
            felt,
            Shape::Sphere { radius: 0.03 },
            DVec3::new(0.0, 0.03, 0.0),
        ))
        .unwrap();
    let b = w
        .add(desc(
            &lib,
            felt,
            Shape::Sphere { radius: 0.03 },
            DVec3::new(5.0, 0.03, 0.0),
        ))
        .unwrap();
    sys.track(&w, a, felt);
    sys.track(&w, b, felt);
    sys.zones.push(Zone {
        min: [-1.0, 0.0, -1.0],
        max: [1.0, 1.0, 1.0],
        water: 1.0,
        heat: 40.0,
    });
    run(&mut w, &mut sys, 480);
    let (sa, sb) = (sys.state(a).unwrap(), sys.state(b).unwrap());
    assert!(sa.wetness > 0.6 && sa.heat > 20.0, "{sa:?}");
    assert_eq!(
        sb,
        SurfaceState {
            wear: sb.wear,
            ..SurfaceState::default()
        }
    );
    // Leave the zone: it dries and cools.
    sys.zones.clear();
    run(&mut w, &mut sys, 2400);
    let sa2 = sys.state(a).unwrap();
    assert!(sa2.wetness < 0.5 * sa.wetness && sa2.heat < 0.5 * sa.heat);
    // Hot enough for long enough chars the felt for good.
    sys.zones.push(Zone {
        min: [-1.0, 0.0, -1.0],
        max: [1.0, 1.0, 1.0],
        water: 0.0,
        heat: 400.0,
    });
    run(&mut w, &mut sys, 2400);
    assert!(sys.state(a).unwrap().burnt > 0.0);
    sys.zones.clear();
    run(&mut w, &mut sys, 2400);
    assert!(sys.state(a).unwrap().burnt > 0.0, "char stays");
}

fn drop_glass(height: f64) -> (World, MaterialSystem, BodyId, Vec<Event>) {
    let (mut w, mut sys, lib) = scene("steel");
    let glass = idx(&lib, "glass");
    let id = w
        .add(desc(
            &lib,
            glass,
            Shape::Sphere { radius: 0.05 },
            DVec3::new(0.0, 0.05 + height, 0.0),
        ))
        .unwrap();
    sys.track(&w, id, glass);
    let mut events = Vec::new();
    for _ in 0..600 {
        w.step();
        sys.advance(&mut w).unwrap();
        events.extend(sys.events.iter().cloned());
    }
    (w, sys, id, events)
}

#[test]
fn glass_breaks_under_a_hard_hit_and_not_under_a_soft_one() {
    let (w, _, id, ev) = drop_glass(0.0);
    assert!(
        ev.is_empty() && !w.body(id).unwrap().removed,
        "a ball set down on the floor does not break: {ev:?}"
    );
    let (w, sys, id, ev) = drop_glass(1.0);
    let [
        Event::Fractured {
            body,
            impact,
            shards,
        },
    ] = &ev[..]
    else {
        panic!("{ev:?}")
    };
    assert_eq!(*body, id);
    assert!(*impact > 0.9);
    assert_eq!(shards.len(), 8);
    assert!(w.body(id).unwrap().removed);
    // Shards are glass, with the mass of the ball between them, and they do not break again.
    let m: f64 = shards.iter().map(|s| w.body(*s).unwrap().mass).sum();
    let lib = SurfaceLibrary::starter();
    let whole = lib
        .mass(idx(&lib, "glass"), &Shape::Sphere { radius: 0.05 })
        .unwrap();
    assert!((m - whole).abs() < 1e-9 * whole);
    assert!(
        shards
            .iter()
            .all(|s| sys.surface_of(*s) == Some(idx(&lib, "glass")))
    );
    assert!(shards.iter().all(|s| !w.body(*s).unwrap().removed));
}

#[test]
fn fracture_conserves_momentum_and_is_deterministic() {
    let run_once = || {
        let (mut w, mut sys, lib) = scene("steel");
        let glass = idx(&lib, "glass");
        let id = w
            .add(desc(
                &lib,
                glass,
                Shape::Sphere { radius: 0.05 },
                DVec3::new(0.0, 0.8, 0.0),
            ))
            .unwrap();
        sys.track(&w, id, glass);
        for _ in 0..600 {
            w.step();
            // Momentum of the tracked body right before the system looks at the step.
            let b = *w.body(id).unwrap();
            let before = b.mass * b.linear_velocity;
            sys.advance(&mut w).unwrap();
            if let Some(Event::Fractured { shards, .. }) = sys.events.first() {
                let p: DVec3 = shards
                    .iter()
                    .map(|s| {
                        let b = w.body(*s).unwrap();
                        b.mass * b.linear_velocity
                    })
                    .sum();
                assert!(
                    (p - before).length() < 1e-9 * before.length().max(1.0),
                    "{p:?} vs {before:?}"
                );
            }
        }
        state_hash(&w, &sys)
    };
    assert_eq!(run_once(), run_once());
}

#[test]
fn a_ceramic_plate_splits_into_a_grid_of_shards() {
    let (mut w, mut sys, lib) = scene("steel");
    let c = idx(&lib, "ceramic");
    let shape = Shape::Box {
        half_extents: DVec3::new(0.1, 0.02, 0.1),
    };
    let id = w
        .add(desc(&lib, c, shape, DVec3::new(0.0, 0.32, 0.0)))
        .unwrap();
    sys.track(&w, id, c);
    let mut shards = Vec::new();
    for _ in 0..400 {
        w.step();
        sys.advance(&mut w).unwrap();
        for e in &sys.events {
            let Event::Fractured { shards: s, .. } = e;
            shards.extend(s.iter().copied());
        }
    }
    assert_eq!(shards.len(), 9, "3 x 1 x 3");
    // They fell apart: not all in the original footprint any more and all above the floor.
    let xs: Vec<f64> = shards
        .iter()
        .map(|s| w.body(*s).unwrap().position.x)
        .collect();
    let spread =
        xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
    assert!(spread > 0.14, "spread {spread}");
    assert!(shards.iter().all(|s| w.body(*s).unwrap().position.y > 0.0));
}

#[test]
fn the_crate_depends_on_physics_and_the_sdk_only_and_reads_no_clock() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let mut keys = Vec::new();
    let mut in_deps = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_deps = line == "[dependencies]" || line == "[dev-dependencies]";
            continue;
        }
        if in_deps && !line.is_empty() && !line.starts_with('#') {
            keys.push(line.split(['.', '=', ' ']).next().unwrap().to_owned());
        }
    }
    keys.sort();
    assert_eq!(
        keys,
        ["engine-sdk", "physics-core", "ron", "serde", "thiserror"]
    );
    for f in [
        "lib.rs",
        "error.rs",
        "surface.rs",
        "state.rs",
        "system.rs",
        "render.rs",
    ] {
        let code = std::fs::read_to_string(root.join("src").join(f)).unwrap();
        assert!(
            !code.contains("Instant") && !code.contains("SystemTime"),
            "{f}"
        );
        for banned in [
            ".sin(", ".cos(", ".exp(", ".ln(", ".powf(", ".powi(", ".tan(",
        ] {
            assert!(!code.contains(banned), "{f}: {banned}");
        }
    }
}
