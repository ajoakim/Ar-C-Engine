//! FRG-01 and FRG-02: scripts read and set material state, wet and heat things and break glass;
//! the runs replay bit for bit without the script (ADR-0091, ADR-0092).

use engine_sdk::Vars;
use physics_core::{World, WorldConfig};
use physics_materials::SurfaceLibrary;
use script_core::{ScriptError, Value};
use scripted_demos::{SceneTrace, ScriptedSim, SimHost};
use std::path::{Path, PathBuf};

fn asset(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/scripts")
        .join(name)
}

fn host(surfaces: bool) -> SimHost {
    let h = SimHost::new(World::new(WorldConfig::default()), Vars::new());
    if surfaces {
        h.with_surfaces(SurfaceLibrary::starter()).unwrap()
    } else {
        h
    }
}

fn run(path: &Path, ticks: u32) -> ScriptedSim {
    let mut sim = ScriptedSim::open(path, host(true), 1).unwrap();
    for _ in 0..ticks {
        sim.tick();
    }
    assert!(sim.last_error.is_none(), "{:?}", sim.last_error);
    assert!(sim.material_error.is_none());
    sim
}

fn temp_script(tag: &str, text: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("arc-mat-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("s.rhai");
    std::fs::write(&p, text).unwrap();
    p
}

/// Final hashes of the two scripted scenes (`+ - * /` and `sqrt` only, the same on every platform).
const SLIDE_GOLDEN: u64 = 0xb400_e816_2524_9750;
const FRACTURE_GOLDEN: u64 = 0xdc44_d563_65ce_e3f9;

#[test]
fn the_slide_scene_wets_heats_and_changes_how_far_blocks_slide() {
    let sim = run(&asset("materials_slide.rhai"), 120);
    let h = sim.host.borrow();
    let x = |id: usize| h.world.bodies()[id].position.x;
    // Bodies: 0 floor, 1 dry wood, 2 wet wood, 3 felt (through the puddle), 4 hot steel.
    let (dry, wet, felt, hot) = (x(1), x(2), x(3), x(4));
    assert!(
        (dry - (-1.6 + 9.0 / (2.0 * 0.45 * 9.81))).abs() < 0.06,
        "dry {dry}"
    );
    assert!(wet > dry + 0.25, "wet wood slides farther: {wet} vs {dry}");
    // Felt on wood alone would be sqrt(0.24 * 0.45) = 0.33; the puddle lowered its grip more.
    assert!(felt > dry + 0.25, "{felt}");
    // Steel on wood is 0.47: it stops like the dry wooden block, and it is still glowing.
    assert!((hot - dry).abs() < 0.1, "{hot} {dry}");
    let m = h.materials.as_ref().unwrap();
    let id = |n: usize| physics_core::BodyId(n as u32);
    assert!(
        m.state(id(3)).unwrap().wetness > 0.3,
        "the puddle wetted the felt block"
    );
    assert!(m.state(id(4)).unwrap().heat > 600.0);
    let look = m.library().surfaces[m.surface_of(id(4)).unwrap()].look(&m.state(id(4)).unwrap());
    assert!(look.emissive[0] > 0.5);
    // The script saw the same: it printed where each block stopped (at tick 110).
    assert!(
        sim.log.iter().any(|l| l.starts_with("hot: stopped")),
        "{:?}",
        sim.log
    );
    assert_eq!(
        *sim.hashes().last().unwrap(),
        SLIDE_GOLDEN,
        "{:#018x}",
        sim.hashes().last().unwrap()
    );
}

#[test]
fn glass_balls_and_a_ceramic_plate_break_and_the_script_sees_it() {
    let mut sim = run(&asset("materials_fracture.rhai"), 90);
    let state = match sim.script_state() {
        Value::Map(m) => m,
        v => panic!("{v:?}"),
    };
    let h = sim.host.borrow();
    let get = |k: &str| {
        state
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_i64().unwrap())
            .unwrap()
    };
    // The ball set down gently stays whole; the other two and the plate broke.
    assert_eq!(get("broken"), 3);
    assert_eq!(get("shards"), 8 + 8 + 9);
    let bodies = h.world.bodies();
    assert!(!bodies[1].removed && bodies[2].removed && bodies[3].removed && bodies[4].removed);
    // 5 first bodies + 25 shards.
    assert_eq!(bodies.len(), 5 + 25);
    assert!(
        sim.log.iter().filter(|l| l.contains("broke into")).count() == 3,
        "{:?}",
        sim.log
    );
    assert_eq!(
        *sim.hashes().last().unwrap(),
        FRACTURE_GOLDEN,
        "{:#018x}",
        sim.hashes().last().unwrap()
    );
}

#[test]
fn a_scripted_run_with_state_and_fracture_replays_without_the_script() {
    for (name, ticks) in [
        ("materials_slide.rhai", 120),
        ("materials_fracture.rhai", 90),
    ] {
        let sim = run(&asset(name), ticks);
        let t = sim.trace();
        assert!(t.surfaces.is_some());
        t.verify().unwrap_or_else(|e| panic!("{name}: {e}"));
        // Through the text format too.
        let back = SceneTrace::from_ron(&t.to_ron()).unwrap();
        assert_eq!(back, t);
        back.verify().unwrap();
        // A trace whose recorded state is altered is caught.
        let mut bad = t.clone();
        bad.hashes[ticks as usize / 2] ^= 1;
        assert!(bad.verify().is_err());
        // Taking the library away makes the replay differ (the surface state mattered).
        let mut plain = t.clone();
        plain.surfaces = None;
        assert!(plain.verify().is_err(), "{name}");
    }
}

#[test]
fn state_set_by_a_script_is_read_back_and_bad_calls_are_errors() {
    let p = temp_script(
        "rw",
        r#"
fn on_init() {
    spawn_sphere(0.0, 0.05, 0.0, 0.05, 1.0, "rubber");
    this.seen = [];
}
fn on_tick(step) {
    if step == 1 {
        set_wetness(0, 0.5);
        set_wear(0, 0.25);
        set_heat(0, 100.0);
    }
    if step == 3 {
        this.seen = [wetness(0), wear(0), heat(0), surface_of(0), look(0).roughness];
    }
}
fn on_reload() {}
"#,
    );
    let mut sim = ScriptedSim::open(&p, host(true), 1).unwrap();
    for _ in 0..5 {
        sim.tick();
    }
    assert!(sim.last_error.is_none(), "{:?}", sim.last_error);
    let st = sim.script_state();
    let Value::Map(m) = st else { panic!() };
    let Some((_, Value::Array(seen))) = m.iter().find(|(k, _)| k == "seen") else {
        panic!()
    };
    let f = |i: usize| seen[i].as_f64().unwrap();
    assert!((f(0) - 0.5).abs() < 0.05 && (f(1) - 0.25).abs() < 1e-3 && f(2) > 50.0);
    assert_eq!(seen[3].as_str(), Some("rubber"));
    assert!(
        f(4) < 0.75,
        "wet rubber is glossier than the 0.85 of dry rubber: {}",
        f(4)
    );
    // A body without a surface state, and a world without a library, are refused with a message.
    for (tag, text, surfaces, needle) in [
        (
            "untracked",
            "fn on_tick(s) { wetness(0); }",
            true,
            "no surface state",
        ),
        (
            "nolib",
            "fn on_tick(s) { add_zone(0.0,0.0,0.0,1.0,1.0,1.0,0.5,0.0); }",
            false,
            "no surface library",
        ),
        (
            "water",
            "fn on_tick(s) { add_zone(0.0,0.0,0.0,1.0,1.0,1.0,2.0,0.0); }",
            true,
            "between 0 and 1",
        ),
        (
            "surf",
            "fn on_tick(s) { density(\"lava\"); }",
            true,
            "unknown surface",
        ),
    ] {
        let p = temp_script(tag, text);
        let mut h = host(surfaces);
        // A body added behind the library's back has no surface state.
        h.world
            .add(physics_core::BodyDesc::dynamic(
                physics_core::Shape::Sphere { radius: 0.1 },
                1.0,
                physics_core::DVec3::new(0.0, 1.0, 0.0),
            ))
            .unwrap();
        let mut sim = ScriptedSim::open(&p, h, 1).unwrap();
        sim.tick();
        sim.tick();
        match &sim.last_error {
            Some(ScriptError::Host { message, .. }) => {
                assert!(message.contains(needle), "{tag}: {message}")
            }
            e => panic!("{tag}: {e:?}"),
        }
    }
}
