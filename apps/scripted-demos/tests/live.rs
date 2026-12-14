//! PLS-03 and PLS-04: the pool window with a script that owns the rules, run headless on the
//! software adapter; editing the script file while it runs changes the rules. Skipped without an
//! adapter unless `ARC_REQUIRE_ADAPTER=1`; `ARC_PHYSICS_PNG_DIR` writes the pictures.

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, InputEvent, Runtime};
use physics_demo::live::{LiveCamera, PhysicsLive};
use physics_demo::pool::SceneDesc;
use scripted_demos::{PoolScripting, ScriptedLive};
use std::path::Path;

const SIZE: (u32, u32) = (640, 360);

fn backend() -> Option<WgpuBackend> {
    match WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) {
        Ok(b) => Some(b),
        Err(e) => {
            assert!(
                std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
                "ARC_REQUIRE_ADAPTER=1 but no software adapter: {e}"
            );
            println!("SKIP scripted window: no software adapter ({e})");
            None
        }
    }
}

fn save(name: &str, rgba: &[u8]) {
    if let Ok(dir) = std::env::var("ARC_PHYSICS_PNG_DIR") {
        let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        physics_demo::Image {
            width: SIZE.0,
            height: SIZE.1,
            rgb,
        }
        .write_png(&Path::new(&dir).join(name))
        .unwrap();
    }
}

fn rules() -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/scripts/pool.rhai"))
        .unwrap()
}

fn scripted(path: &Path) -> ScriptedLive {
    let cam = physics_demo::pool::scene_camera("break");
    let inner = PhysicsLive::play(
        &SceneDesc::default(),
        LiveCamera {
            eye: cam.eye,
            target: cam.target,
            tan_half_fov: cam.tan_half_fov,
        },
        None,
    )
    .unwrap();
    let mut script = PoolScripting::open(path, 1).unwrap();
    script.autoplay = true;
    ScriptedLive::new(inner, script)
}

fn run_until_shots(rt: &mut Runtime<WgpuBackend>, app: &mut ScriptedLive, shots: usize) {
    for _ in 0..600 {
        // Eight fixed physics steps per drawn frame: the run is the same physics, and the software
        // adapter draws an eighth of the frames. It has no present to wait on, so each frame is
        // read back to keep the queue from growing without bound.
        rt.frame(app, 8.0 / 60.0).unwrap();
        let _ = rt.backend().read_offscreen_rgba8().unwrap();
        let s = app.inner().session().unwrap();
        if s.shots().len() >= shots {
            return;
        }
    }
    panic!("the script did not play {shots} shots");
}

#[test]
fn editing_the_script_while_the_window_runs_changes_the_rules() {
    let Some(backend) = backend() else { return };
    let dir = std::env::temp_dir().join(format!("arc-scripted-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pool.rhai");
    let v1 = rules().replace("status(\"player 1 to play\");", "status(\"rules v1\");");
    std::fs::write(&path, &v1).unwrap();
    let mut app = scripted(&path);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    rt.handle_input(
        &mut app,
        &InputEvent::Resized {
            width: SIZE.0,
            height: SIZE.1,
        },
    );
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    // The script racked the table with its own seed and its status is in the title.
    assert_eq!(app.inner().session().unwrap().replay().scene.seed, 7);
    let title = rt.take_window_title().expect("a title was set");
    assert!(
        title.contains("script: pool.rhai") && title.contains("rules v1"),
        "{title}"
    );
    // The script plays the break; the window ticks the physics, the script reacts at its end.
    // Shot 2 is struck when shot 1 has come to rest and the script has seen it.
    run_until_shots(&mut rt, &mut app, 2);
    save(
        "scripted_after_break.png",
        &rt.backend().read_offscreen_rgba8().unwrap(),
    );
    assert!(
        app.script.last_error.is_none(),
        "{:?}",
        app.script.last_error
    );
    let after_one = app.inner().session().unwrap().shots().len();
    assert!(
        app.script.status.contains("player"),
        "{}",
        app.script.status
    );
    assert!(
        app.inner()
            .session()
            .unwrap()
            .shots()
            .iter()
            .all(|s| s.place.is_none())
    );
    // New rule while the window runs: every shot is a foul and the cue ball goes in hand.
    let v2 = v1.replace(
        "fn on_shot_end(r) {",
        "fn on_shot_end(r) {\n    status(\"rules v2: every shot is a foul\");\n    ball_in_hand();\n    return;",
    );
    std::fs::write(&path, v2).unwrap();
    run_until_shots(&mut rt, &mut app, after_one + 1); // struck after the edited rule saw shot 2 end
    save(
        "scripted_after_edit.png",
        &rt.backend().read_offscreen_rgba8().unwrap(),
    );
    let s = app.inner().session().unwrap();
    // The shot after the edit began with a placement the script chose: its rule took effect.
    assert!(
        s.shots()[after_one..].iter().any(|s| s.place.is_some()),
        "no ball-in-hand placement after the edit: {:?}",
        &s.shots()[after_one..]
    );
    assert!(
        app.script.status.contains("rules v2"),
        "{}",
        app.script.status
    );
    // The session is an ordinary trace.
    s.replay().verify().unwrap();
    // A broken edit shows in the title and the game goes on with the last good rules.
    std::fs::write(&path, "fn on_shot_end(r) {\n  let = 3;\n}\n").unwrap();
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    let e = app
        .script
        .last_error
        .clone()
        .expect("the broken edit is reported");
    assert!(e.to_string().contains("pool.rhai:2"), "{e}");
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    let title = rt.take_window_title().unwrap_or_default();
    assert!(title.contains("SCRIPT ERROR"), "{title}");
    save(
        "scripted_error.png",
        &rt.backend().read_offscreen_rgba8().unwrap(),
    );
    std::fs::remove_dir_all(&dir).ok();
}
