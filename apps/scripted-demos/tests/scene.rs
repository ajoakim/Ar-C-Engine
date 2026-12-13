//! HST-02 and HST-04: a scene script spawns bodies in the physics world, queries it, moves scene
//! entities, reads and writes `Vars` and takes input; the run replays bit for bit.

use engine_sdk::{InputEvent, KeyCode, VarDef, Vars};
use physics_core::{World, WorldConfig};
use script_core::{Reload, ScriptError, Value};
use scripted_demos::{SceneTrace, ScriptedSim, SimHost};
use std::path::{Path, PathBuf};

fn script_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/scripts/scene.rhai")
}

fn vars() -> Vars {
    let mut v = Vars::new();
    v.register(VarDef::int(
        "scene.spawn_every",
        "ticks between spawns",
        30,
        1,
        600,
    ))
    .unwrap();
    v.register(VarDef::text("scene.note", "a note the script sets", "none"))
        .unwrap();
    v
}

fn host() -> SimHost {
    SimHost::new(World::new(WorldConfig::default()), vars())
}

fn run(path: &Path, ticks: u32) -> ScriptedSim {
    let mut sim = ScriptedSim::open(path, host(), 1).unwrap();
    for _ in 0..ticks {
        sim.tick();
    }
    sim
}

/// Hash of the 600-tick run of `scene.rhai`. The step uses only `+ - * /` and `sqrt` and the
/// script only integers and the same, so the value is the same on every platform.
const GOLDEN: u64 = 0xee1e_a7a1_7883_f974;

#[test]
fn the_scene_script_spawns_removes_and_follows_and_the_run_is_reproducible() {
    let a = run(&script_path(), 600);
    let b = run(&script_path(), 600);
    assert_eq!(a.hashes(), b.hashes(), "the same script, the same hashes");
    let h = a.host.borrow();
    // Two static bodies, twenty balls and five thrown ones.
    assert_eq!(h.world.bodies().len(), 2 + 20 + 5);
    assert!(a.last_error.is_none(), "{:?}", a.last_error);
    // Balls that fell off the floor were removed by the script and are tombstones.
    let removed = h.world.bodies().iter().filter(|b| b.removed).count();
    assert!(removed > 0, "some ball left the floor");
    let p = h.entity_position(0).expect("the entity exists");
    assert!(p.length() > 0.0, "the entity follows a ball");
    assert_eq!(
        *a.hashes().last().unwrap(),
        GOLDEN,
        "golden: {:#018x}",
        a.hashes().last().unwrap()
    );
}

#[test]
fn the_trace_of_a_scripted_run_replays_without_the_script_bit_for_bit() {
    let sim = run(&script_path(), 400);
    let t = sim.trace();
    assert!(t.commands.len() > 20);
    t.verify().unwrap();
    // Through the text format too.
    let back = SceneTrace::from_ron(&t.to_ron()).unwrap();
    assert_eq!(back, t);
    back.verify().unwrap();
    // A changed command or a changed hash is found at a step.
    let mut bad = t.clone();
    if let Some((_, scripted_demos::Cmd::SpawnSphere { radius, .. })) = bad
        .commands
        .iter_mut()
        .find(|c| matches!(c.1, scripted_demos::Cmd::SpawnSphere { .. }))
    {
        *radius += 1e-6;
    }
    assert!(bad.verify().is_err());
    let mut bad = t.clone();
    bad.hashes[100] ^= 1;
    assert!(matches!(
        bad.verify(),
        Err(scripted_demos::TraceError::Diverged { step: 101, .. })
    ));
}

#[test]
fn queries_vars_entities_and_input_reach_the_script() {
    let dir = tempdir("queries");
    let path = dir.join("q.rhai");
    std::fs::write(
        &path,
        r#"
fn on_init() {
    spawn_box(0.0, -0.5, 0.0, 5.0, 0.5, 5.0, 0.0, "default");
    this.ball = spawn_sphere(0.0, 1.0, 0.0, 0.1, 1.0, "default");
    this.seen = 0;
}
fn on_tick(step) {
    if step == 90 {
        // The ball has landed: a ray from above hits it, an overlap finds it, a contact exists.
        let hit = ray_cast(0.0, 3.0, 0.0, 0.0, -1.0, 0.0, 10.0);
        this.hit_body = hit.body;
        this.hit_y = hit.point[1];
        this.near = overlap_sphere(0.0, 0.1, 0.0, 0.05);
        this.contacts = contacts().len();
        var_set("scene.note", "landed");
        entity_despawn(this.e);
    }
}
fn on_input(kind, name) {
    if kind == "key_down" { this.seen += 1; this.last = name; }
    if key_held("Space") { this.space = true; }
}
fn make() { this.e = entity_spawn(1.0, 2.0, 3.0); }
"#,
    )
    .unwrap();
    let mut sim = ScriptedSim::open(&path, host(), 1000).unwrap();
    sim.host.borrow_mut().held.clear();
    for _ in 0..100 {
        sim.tick();
    }
    assert!(
        sim.last_error.is_some(),
        "this.e is not defined: the call failed"
    );
    // The error names the file and line; the failed call was rolled back (note unchanged).
    let e = sim.last_error.clone().unwrap();
    assert!(e.to_string().contains("q.rhai:"), "{e}");
    assert_eq!(sim.host.borrow().vars.get_text("scene.note"), Some("none"));
    std::fs::remove_dir_all(&dir).ok();

    // The same script without the faulty line works.
    let dir = tempdir("queries2");
    let path = dir.join("q.rhai");
    std::fs::write(
        &path,
        r#"
fn on_init() {
    spawn_box(0.0, -0.5, 0.0, 5.0, 0.5, 5.0, 0.0, "default");
    this.ball = spawn_sphere(0.0, 1.0, 0.0, 0.1, 1.0, "default");
    this.e = entity_spawn(1.0, 2.0, 3.0);
    this.seen = 0;
}
fn on_tick(step) {
    if step == 150 {
        let hit = ray_cast(0.0, 3.0, 0.0, 0.0, -1.0, 0.0, 10.0);
        this.hit_body = hit.body;
        this.hit_y = hit.point[1];
        this.near = overlap_sphere(0.0, 0.1, 0.0, 0.05);
        this.is_gone = is_removed(this.ball);
        var_set("scene.note", "landed");
        entity_set(this.e, 4.0, 5.0, 6.0);
    }
}
fn on_input(kind, name) {
    if kind == "key_down" { this.seen += 1; this.last = name; }
    if key_held("Space") { this.space = true; }
}
"#,
    )
    .unwrap();
    let mut sim = ScriptedSim::open(&path, host(), 1000).unwrap();
    assert_eq!(
        sim.host.borrow().entity_position(0).unwrap().to_array(),
        [1.0, 2.0, 3.0]
    );
    sim.input(&InputEvent::KeyPressed {
        key: KeyCode::Space,
        repeat: false,
    });
    for _ in 0..200 {
        sim.tick();
    }
    assert!(sim.last_error.is_none(), "{:?}", sim.last_error);
    let st = sim.script_state();
    assert_eq!(
        st.get("hit_body"),
        Some(&Value::Int(1)),
        "the ball is body 1"
    );
    let y = st.get("hit_y").and_then(Value::as_f64).unwrap();
    assert!(
        (y - 0.2).abs() < 5e-3,
        "the ray hits the top of the resting ball: {y}"
    );
    assert_eq!(st.get("near"), Some(&Value::Array(vec![Value::Int(1)])));
    assert_eq!(st.get("is_gone"), Some(&Value::Bool(false)));
    assert_eq!(st.get("seen"), Some(&Value::Int(1)));
    assert_eq!(st.get("last").and_then(Value::as_str), Some("Space"));
    assert_eq!(
        sim.host.borrow().vars.get_text("scene.note"),
        Some("landed")
    );
    assert_eq!(
        sim.host.borrow().entity_position(0).unwrap().to_array(),
        [4.0, 5.0, 6.0]
    );
    // Releasing the key clears it.
    sim.input(&InputEvent::KeyReleased {
        key: KeyCode::Space,
    });
    assert!(sim.host.borrow().held.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

fn tempdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("arc-scripted-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_runaway_script_is_stopped_the_world_keeps_stepping_and_a_fix_is_hot_reloaded() {
    let dir = tempdir("reload");
    let path = dir.join("r.rhai");
    std::fs::write(
        &path,
        "fn on_init() { spawn_sphere(0.0, 1.0, 0.0, 0.1, 1.0, \"default\"); }\n\
         fn on_tick(step) { spawn_sphere(0.0, 5.0, 0.0, 0.1, 1.0, \"default\"); loop { this.x = 1; } }\n",
    )
    .unwrap();
    let mut sim = ScriptedSim::open(&path, host(), 1).unwrap();
    for _ in 0..5 {
        sim.tick();
    }
    assert!(
        matches!(sim.last_error, Some(ScriptError::Budget { .. })),
        "{:?}",
        sim.last_error
    );
    // Nothing the aborted ticks asked for was applied; the world kept stepping.
    assert_eq!(sim.host.borrow().world.bodies().len(), 1);
    assert_eq!(sim.host.borrow().world.step_count(), 5);
    // Fix the file: the next poll swaps it in, the error clears, spawning works.
    std::fs::write(
        &path,
        "fn on_init() { }\nfn on_tick(step) { if step == 6 { spawn_sphere(0.0, 5.0, 0.0, 0.1, 1.0, \"default\"); } }\n",
    )
    .unwrap();
    assert_eq!(sim.poll_reload(), Reload::Reloaded);
    assert!(sim.last_error.is_none());
    for _ in 0..4 {
        sim.tick();
    }
    assert_eq!(sim.host.borrow().world.bodies().len(), 2);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_host_refuses_what_a_script_may_not_do() {
    let dir = tempdir("refuse");
    let path = dir.join("x.rhai");
    for (src, what) in [
        (
            "fn on_init() { spawn_sphere(0.0, 0.0, 0.0, -1.0, 1.0, \"default\"); }",
            "radius",
        ),
        (
            "fn on_init() { spawn_sphere(0.0, 0.0, 0.0, 1.0, 1.0, \"lava\"); }",
            "unknown material",
        ),
        ("fn on_init() { impulse(9, 0.0, 1.0, 0.0); }", "no body 9"),
        ("fn on_init() { var_set(\"nope\", 1); }", "unknown variable"),
        (
            "fn on_init() { var_get(\"scene.spawn_every\"); var_set(\"scene.spawn_every\", 0); }",
            "",
        ),
        ("fn on_init() { body_pos(0); }", "no body 0"),
    ] {
        std::fs::write(&path, src).unwrap();
        let r = ScriptedSim::open(&path, host(), 1);
        match r {
            Err(e) => assert!(e.to_string().contains(what), "{src}: {e}"),
            Ok(_) => {
                // `var_set` out of range is only found when the buffered command is applied:
                // it is refused there with a message, never half applied.
                assert!(src.contains("spawn_every"), "{src} should have failed");
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}
