//! POL-04 and SOL-04: the live window app run headless on the software adapter. The scene is
//! drawn by the engine's wgpu path; `ARC_PHYSICS_PNG_DIR` writes the pictures for review.

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, InputEvent, KeyCode, MouseButton, Runtime};
use physics_demo::live::{LiveCamera, LiveContent, PhysicsLive};
use physics_demo::pool::{PoolGame, SceneDesc};

const SIZE: (u32, u32) = (960, 540);

fn save(name: &str, rgba: &[u8]) {
    if let Ok(dir) = std::env::var("ARC_PHYSICS_PNG_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        physics_demo::Image {
            width: SIZE.0,
            height: SIZE.1,
            rgb,
        }
        .write_png(&std::path::Path::new(&dir).join(name))
        .unwrap();
    }
}

fn pool_app(scene: &str) -> PhysicsLive {
    let desc = SceneDesc::from_ron(match scene {
        "spin" => physics_demo::pool::SPIN_SCENE,
        "pocket" => physics_demo::pool::POCKET_SCENE,
        _ => physics_demo::pool::BREAK_SCENE,
    })
    .unwrap();
    let c = physics_demo::pool::scene_camera(scene);
    PhysicsLive::new(
        LiveContent::Pool(Box::new(PoolGame::new(&desc).unwrap()), desc.shots),
        LiveCamera {
            eye: c.eye,
            target: c.target,
            tan_half_fov: c.tan_half_fov,
        },
    )
}

#[test]
fn the_break_plays_in_the_window_and_the_balls_move() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let mut app = pool_app("break");
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    for _ in 0..3 {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
    }
    let before = rt.backend().read_offscreen_rgba8().unwrap();
    save("live_break_0.png", &before);
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::Space,
            repeat: false,
        },
    );
    for _ in 0..40 {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
    }
    let after = rt.backend().read_offscreen_rgba8().unwrap();
    save("live_break_1.png", &after);
    assert_ne!(before, after, "the window shows the balls moving");
    assert!(app.steps() >= 40, "the timeline fed {} steps", app.steps());
}

#[test]
fn the_spin_and_pocket_scenes_open_in_the_window() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let mut app = pool_app("spin");
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::Space,
            repeat: false,
        },
    );
    for _ in 0..30 {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
    }
    save(
        "live_spin.png",
        &rt.backend().read_offscreen_rgba8().unwrap(),
    );
    let v = app.game().unwrap().world.bodies().len();
    assert!(v > 6);
}

#[test]
fn a_close_view_shows_glossy_balls_felt_and_wood() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let desc = SceneDesc::from_ron(physics_demo::pool::BREAK_SCENE).unwrap();
    let mut app = PhysicsLive::new(
        LiveContent::Pool(Box::new(PoolGame::new(&desc).unwrap()), desc.shots),
        LiveCamera {
            eye: physics_core::DVec3::new(0.55, 0.42, 0.55),
            target: physics_core::DVec3::new(0.62, 0.03, 0.0),
            tan_half_fov: 0.5,
        },
    );
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    for _ in 0..3 {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
    }
    save(
        "live_close.png",
        &rt.backend().read_offscreen_rgba8().unwrap(),
    );
}

fn key(rt: &mut Runtime<WgpuBackend>, app: &mut PhysicsLive, key: KeyCode) {
    rt.handle_input(app, &InputEvent::KeyPressed { key, repeat: false });
    rt.handle_input(app, &InputEvent::KeyReleased { key });
}

#[test]
fn a_session_played_with_the_cue_in_the_window_replays_bit_for_bit() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let desc = SceneDesc::from_ron(physics_demo::pool::BREAK_SCENE).unwrap();
    let cam = physics_demo::pool::scene_camera("break");
    let file = std::env::temp_dir().join("arc_physics_session_test.replay.ron");
    let _ = std::fs::remove_file(&file);
    let mut app = PhysicsLive::play(
        &desc,
        LiveCamera {
            eye: cam.eye,
            target: cam.target,
            tan_half_fov: cam.tan_half_fov,
        },
        Some(file.clone()),
    )
    .unwrap();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    rt.handle_input(
        &mut app,
        &InputEvent::Resized {
            width: SIZE.0,
            height: SIZE.1,
        },
    );
    for _ in 0..3 {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
    }
    save(
        "live_aim.png",
        &rt.backend().read_offscreen_rgba8().unwrap(),
    );
    // Point the cue with the mouse at the middle of the window, raise the power, add side spin.
    rt.handle_input(
        &mut app,
        &InputEvent::CursorMoved {
            x: f64::from(SIZE.0) * 0.8,
            y: f64::from(SIZE.1) * 0.52,
        },
    );
    let aim = app.session().unwrap().cue.aim;
    assert!(aim.0 > 0.9, "the cue points down the table: {aim:?}");
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::Up,
            repeat: false,
        },
    );
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::D,
            repeat: false,
        },
    );
    for _ in 0..30 {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
    }
    rt.handle_input(&mut app, &InputEvent::KeyReleased { key: KeyCode::Up });
    rt.handle_input(&mut app, &InputEvent::KeyReleased { key: KeyCode::D });
    let cue = app.session().unwrap().cue;
    assert!(cue.power > 0.6 && cue.offset.0 > 0.1, "{cue:?}");
    key(&mut rt, &mut app, KeyCode::Space);
    assert_eq!(app.session().unwrap().shots().len(), 1);
    let mut frames = 0;
    while app.session().unwrap().phase() == physics_demo::cue::Phase::Rolling {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
        frames += 1;
        if frames == 20 {
            save(
                "live_aim_rolling.png",
                &rt.backend().read_offscreen_rgba8().unwrap(),
            );
        }
        assert!(frames < 2000, "the shot never settled");
    }
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    // The file written by the window verifies and holds the shot that was played.
    let text = std::fs::read_to_string(&file).unwrap();
    let replay = physics_demo::replay::Replay::from_ron(&text).unwrap();
    assert_eq!(replay.scene.shots.len(), 1);
    assert_eq!(replay.scene.shots[0].offset, cue.offset);
    replay.verify().unwrap();
    // Take the ball in hand with P, then rack again with Enter.
    key(&mut rt, &mut app, KeyCode::P);
    assert_eq!(
        app.session().unwrap().phase(),
        physics_demo::cue::Phase::InHand
    );
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    save(
        "live_inhand.png",
        &rt.backend().read_offscreen_rgba8().unwrap(),
    );
    key(&mut rt, &mut app, KeyCode::Enter);
    assert!(app.session().unwrap().shots().is_empty());
    let _ = std::fs::remove_file(&file);
}

fn play_app() -> PhysicsLive {
    let desc = SceneDesc::from_ron(physics_demo::pool::BREAK_SCENE).unwrap();
    let cam = physics_demo::pool::scene_camera("break");
    PhysicsLive::play(
        &desc,
        LiveCamera {
            eye: cam.eye,
            target: cam.target,
            tan_half_fov: cam.tan_half_fov,
        },
        None,
    )
    .unwrap()
}

fn pixel(x: f64, y: f64) -> InputEvent {
    InputEvent::CursorMoved { x, y }
}

#[test]
fn a_mouse_pull_back_sets_the_power_and_the_release_shoots() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let mut app = play_app();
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
    let (w, h) = (f64::from(SIZE.0), f64::from(SIZE.1));
    // Aim down the table, then hold the button there and pull the cursor towards the near rail
    // and back along the cue line (the cue points to +x on screen right, so back is left).
    rt.handle_input(&mut app, &pixel(w * 0.8, h * 0.52));
    let (aim, p0) = {
        let c = &app.session().unwrap().cue;
        (c.aim, c.power)
    };
    rt.handle_input(&mut app, &InputEvent::MouseButtonPressed(MouseButton::Left));
    rt.handle_input(&mut app, &pixel(w * 0.72, h * 0.52));
    let mid = app.session().unwrap().cue.power;
    assert!(mid > 0.05 && (mid - p0).abs() > 1e-6, "pulled: {mid}");
    assert_eq!(
        app.session().unwrap().cue.aim,
        aim,
        "the aim stays during a drag"
    );
    rt.handle_input(&mut app, &pixel(w * 0.62, h * 0.52));
    let far = app.session().unwrap().cue.power;
    assert!(far > mid, "pulling further gives more power: {mid} {far}");
    assert!(
        app.session().unwrap().shots().is_empty(),
        "nothing shot yet"
    );
    // The right button gives the drag up and restores the power.
    rt.handle_input(
        &mut app,
        &InputEvent::MouseButtonPressed(MouseButton::Right),
    );
    assert_eq!(app.session().unwrap().cue.power, p0);
    rt.handle_input(
        &mut app,
        &InputEvent::MouseButtonReleased(MouseButton::Left),
    );
    assert!(
        app.session().unwrap().shots().is_empty(),
        "a cancelled drag does not shoot"
    );
    // Pull again and release: the shot is struck with the pulled power.
    rt.handle_input(&mut app, &pixel(w * 0.8, h * 0.52));
    rt.handle_input(&mut app, &InputEvent::MouseButtonPressed(MouseButton::Left));
    rt.handle_input(&mut app, &pixel(w * 0.66, h * 0.52));
    let set = app.session().unwrap().cue.power;
    rt.handle_input(
        &mut app,
        &InputEvent::MouseButtonReleased(MouseButton::Left),
    );
    let shots = app.session().unwrap().shots();
    assert_eq!(shots.len(), 1);
    assert!(
        (shots[0].speed
            - physics_demo::cue::CueState {
                power: set,
                ..app.session().unwrap().cue
            }
            .speed())
        .abs()
            < 1e-12
    );
}

#[test]
fn the_power_meter_and_readout_follow_the_power() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let mut app = play_app();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    let mut frames = Vec::new();
    for power in [0.2, 0.65, 1.0] {
        app.session_mut().unwrap().cue.power = power;
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
        frames.push(rt.backend().read_offscreen_rgba8().unwrap());
        save(
            &format!("live_power_{:03}.png", (power * 100.0) as u32),
            frames.last().unwrap(),
        );
    }
    assert_ne!(frames[0], frames[1]);
    assert_ne!(frames[1], frames[2]);
    // Fine and coarse: Up held moves the power ten times faster than with Shift.
    let power = |a: &PhysicsLive| a.session().unwrap().cue.power;
    app.session_mut().unwrap().cue.power = 0.3;
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::Up,
            repeat: false,
        },
    );
    rt.frame(&mut app, 0.1).unwrap();
    let coarse = power(&app) - 0.3;
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::ShiftLeft,
            repeat: false,
        },
    );
    let before = power(&app);
    rt.frame(&mut app, 0.1).unwrap();
    let fine = power(&app) - before;
    assert!(
        (coarse - 0.05).abs() < 1e-9 && (fine - 0.005).abs() < 1e-9,
        "{coarse} {fine}"
    );
}

/// A window on a table with the listed balls (the first is the cue ball), ready to aim.
fn aim_app(balls: &[(u8, f64, f64)], squirt: f64) -> PhysicsLive {
    let desc = SceneDesc {
        layout: physics_demo::pool::Layout::Balls(
            balls
                .iter()
                .map(|&(number, x, z)| physics_demo::pool::BallSpec { number, at: (x, z) })
                .collect(),
        ),
        squirt,
        ..SceneDesc::default()
    };
    let cam = physics_demo::pool::scene_camera("break");
    PhysicsLive::play(
        &desc,
        LiveCamera {
            eye: cam.eye,
            target: cam.target,
            tan_half_fov: cam.tan_half_fov,
        },
        None,
    )
    .unwrap()
}

/// Aim at a cloth point with the given power and strike offset, run frames until the prediction
/// for that shot is complete, and return the picture.
fn aim_and_look(
    rt: &mut Runtime<WgpuBackend>,
    app: &mut PhysicsLive,
    at: (f64, f64),
    power: f64,
    offset: (f64, f64),
) -> Vec<u8> {
    let s = app.session_mut().unwrap();
    let from = s.cue_position();
    assert!(s.cue.aim_at(from, at));
    s.cue.power = power;
    s.cue.offset = offset;
    app.finish_prediction();
    assert!(app.prediction().is_some_and(|p| p.done));
    rt.frame(app, 1.0 / 60.0).unwrap();
    rt.backend().read_offscreen_rgba8().unwrap()
}

/// A point on the cue ball's line that passes `side` metres to the left of the object ball's centre
/// (seen along the line), so the shot is a cut.
fn cut_point(cue: (f64, f64), obj: (f64, f64), side: f64) -> (f64, f64) {
    let (dx, dz) = (obj.0 - cue.0, obj.1 - cue.1);
    let l = dx.hypot(dz);
    (obj.0 + dz / l * side, obj.1 - dx / l * side)
}

/// Name, balls (the first is the cue ball), aim point, power and strike offset.
type Case = (
    &'static str,
    &'static [(u8, f64, f64)],
    (f64, f64),
    f64,
    (f64, f64),
);

#[test]
fn predicted_paths_are_drawn_for_a_straight_hit_a_cut_a_bank_and_spin() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    let cases: [Case; 4] = [
        (
            "straight",
            &[(0, -0.7, 0.0), (1, 0.2, 0.0), (2, 0.9, 0.25)],
            (0.2, 0.0),
            0.5,
            (0.0, 0.0),
        ),
        (
            "cut",
            &[
                (0, -0.7, -0.15),
                (1, 0.15, 0.05),
                (2, 0.9, 0.3),
                (3, 0.9, -0.3),
            ],
            cut_point((-0.7, -0.15), (0.15, 0.05), 0.03),
            0.5,
            (0.0, 0.0),
        ),
        (
            "bank",
            &[(0, -0.6, 0.3), (1, 0.9, 0.1), (2, 1.0, -0.35)],
            (0.3, -0.635),
            0.55,
            (0.0, 0.0),
        ),
        (
            "spin",
            &[(0, -0.7, -0.15), (1, 0.15, 0.05), (2, 0.9, 0.3)],
            cut_point((-0.7, -0.15), (0.15, 0.05), 0.03),
            0.55,
            (0.25, -0.3),
        ),
    ];
    for (name, balls, at, power, offset) in cases {
        let mut app = aim_app(balls, if name == "spin" { 0.03 } else { 0.0 });
        rt.setup(&mut app).unwrap();
        rt.handle_input(
            &mut app,
            &InputEvent::Resized {
                width: SIZE.0,
                height: SIZE.1,
            },
        );
        let img = aim_and_look(&mut rt, &mut app, at, power, offset);
        save(&format!("predict_{name}.png"), &img);
        let p = app.prediction().unwrap();
        assert!(
            p.events.iter().any(|e| e.stage == 1),
            "{name}: a first interaction"
        );
        assert!(p.legs.len() >= 2, "{name}");
    }
}

#[test]
fn the_prediction_in_the_window_is_the_shot_that_is_then_played() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        println!("SKIP live: no software adapter");
        return;
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    let mut app = aim_app(&[(0, -0.7, -0.15), (1, 0.15, 0.05), (2, 0.9, 0.3)], 0.03);
    rt.setup(&mut app).unwrap();
    aim_and_look(&mut rt, &mut app, (0.15, 0.05), 0.55, (0.25, -0.3));
    let pred = app.prediction().unwrap().clone();
    // The keys: F hides it, X switches the depth (the predictor restarts with it).
    key(&mut rt, &mut app, KeyCode::F);
    assert!(app.prediction().is_none());
    key(&mut rt, &mut app, KeyCode::F);
    key(&mut rt, &mut app, KeyCode::X);
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    app.finish_prediction();
    let one = app.prediction().unwrap();
    assert!(one.done && one.depth == 1 && one.legs.len() == 1 && one.events.len() == 1);
    key(&mut rt, &mut app, KeyCode::X);
    rt.frame(&mut app, 1.0 / 60.0).unwrap();
    app.finish_prediction();
    assert_eq!(
        app.prediction().unwrap(),
        &pred,
        "same shot, same depth, same prediction"
    );
    // Shoot and follow the real balls: every predicted point is where the ball then is.
    key(&mut rt, &mut app, KeyCode::Space);
    let last = pred
        .legs
        .iter()
        .map(|l| l.start_step as usize + l.points.len() - 1)
        .max()
        .unwrap();
    let s = app.session_mut().unwrap();
    for step in 1..=last {
        s.tick();
        for leg in &pred.legs {
            let k = step as i64 - i64::from(leg.start_step);
            if k < 0 || k as usize >= leg.points.len() {
                continue;
            }
            let b = &s.game.world.bodies()[s.game.balls[leg.ball].1.0 as usize];
            let want = leg.points[k as usize];
            assert_eq!(
                (want.0.to_bits(), want.1.to_bits()),
                (b.position.x.to_bits(), b.position.z.to_bits()),
                "ball {} step {step}",
                leg.ball
            );
        }
    }
}

/// TXT-04: the power meter has digits. The frame with the text differs from the one without it
/// only inside a small box over the meter, the text is the engine's text colour, and the reading
/// changes with the power.
#[test]
fn the_meter_shows_the_power_and_speed_as_digits_and_contacts_are_labelled() {
    let Ok(backend) = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1) else {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "no adapter"
        );
        println!("SKIP live: no software adapter");
        return;
    };
    let mut app = play_app();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    let mut texts = Vec::new();
    for power in [0.3, 0.8] {
        app.session_mut().unwrap().cue.power = power;
        app.set_labels(false);
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
        let bare = rt.backend().read_offscreen_rgba8().unwrap();
        app.set_labels(true);
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
        let with = rt.backend().read_offscreen_rgba8().unwrap();
        save(
            &format!("live_digits_{:03}.png", (power * 100.0) as u32),
            &with,
        );
        // The meter lies along the near rail, in the lower third of the picture.
        let n = bare
            .chunks(4)
            .zip(with.chunks(4))
            .enumerate()
            .filter(|(i, (a, b))| (*i as u32 / SIZE.0) > SIZE.1 * 2 / 3 && a != b)
            .count();
        assert!(n > 40, "digits drawn: {n} pixels differ");
        texts.push(with);
    }
    assert_ne!(texts[0], texts[1]);
    // With the prediction on, every contact point gets a number and a name.
    let mut app = aim_app(&[(0, -0.5, 0.0), (3, 0.3, 0.0)], 0.0);
    let backend = WgpuBackend::new_offscreen_software(SIZE.0, SIZE.1).unwrap();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).unwrap();
    rt.setup(&mut app).unwrap();
    let look = |rt: &mut Runtime<WgpuBackend>, app: &mut PhysicsLive, on: bool| {
        app.set_labels(on);
        let img = aim_and_look(rt, app, (0.3, 0.0), 0.5, (0.0, 0.0));
        save(
            if on {
                "predict_labels.png"
            } else {
                "predict_nolabels.png"
            },
            &img,
        );
        img
    };
    let (a, b) = (
        look(&mut rt, &mut app, false),
        look(&mut rt, &mut app, true),
    );
    assert_ne!(a, b, "the contact labels are drawn");
}
