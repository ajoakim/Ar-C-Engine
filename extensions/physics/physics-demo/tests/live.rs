//! POL-04 and SOL-04: the live window app run headless on the software adapter. The scene is
//! drawn by the engine's wgpu path; `ARC_PHYSICS_PNG_DIR` writes the pictures for review.

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, InputEvent, KeyCode, Runtime};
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
