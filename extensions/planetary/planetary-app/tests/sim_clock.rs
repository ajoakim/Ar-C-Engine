//! Simulation clock behaviour of the planetary app on the SDK runtime (ADR-0030): the default
//! timeline leaves a scripted descent unchanged, and pause, single-step and time scale move
//! flight, sky and clouds together. No wall-clock time is read.

use engine_sdk::{Engine, EngineConfig, InputEvent, KeyCode, NullBackend, Runtime};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};

const DT: f64 = 1.0 / 60.0;

fn settings() -> AppSettings {
    let mut s = AppSettings {
        topology: TopologyKind::Hex,
        ..AppSettings::default()
    };
    s.terrain.cells_per_edge = 8;
    s.terrain.lod.max_level = 10;
    s.terrain.settle_each_frame = true;
    s.script = Some(DescentScript::orbit_to_surface(s.terrain.terrain.radius));
    s
}

fn runtime() -> Runtime<NullBackend> {
    Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime")
}

fn press(rt: &mut Runtime<NullBackend>, app: &mut PlanetaryApp, key: KeyCode) {
    rt.handle_input(app, &InputEvent::KeyPressed { key, repeat: false });
}

#[test]
fn default_timeline_leaves_a_scripted_descent_bit_identical() {
    let mut app = PlanetaryApp::new(settings()).expect("app");
    let mut rt = runtime();
    rt.setup(&mut app).expect("setup");
    let mut t = 0.0_f64;
    for _ in 0..120 {
        rt.frame(&mut app, DT).expect("frame");
        t += DT;
    }
    assert_eq!(app.simulated_time().to_bits(), t.to_bits());
    let script = DescentScript::orbit_to_surface(settings().terrain.terrain.radius);
    let (pos, _) = script.pose_at(t, &|d| app.surface_radius_at(d));
    assert_eq!(app.camera().position(), pos);
    app.shutdown();
}

#[test]
fn pause_step_resume_and_time_scale_drive_simulation_time() {
    let mut app = PlanetaryApp::new(settings()).expect("app");
    let mut rt = runtime();
    rt.setup(&mut app).expect("setup");
    for _ in 0..30 {
        rt.frame(&mut app, DT).expect("frame");
    }
    let t0 = app.simulated_time();
    let pos0 = app.camera().position();
    press(&mut rt, &mut app, KeyCode::P);
    for _ in 0..30 {
        rt.frame(&mut app, DT).expect("frame");
    }
    assert_eq!(app.simulated_time(), t0, "paused: simulation time holds");
    assert_eq!(app.camera().position(), pos0);

    press(&mut rt, &mut app, KeyCode::Period);
    rt.frame(&mut app, DT).expect("frame");
    let step = rt.scene().timeline.config().single_step_ns as f64 * 1.0e-9;
    assert!((app.simulated_time() - (t0 + step)).abs() < 1.0e-12);
    rt.frame(&mut app, DT).expect("frame");
    assert!(
        (app.simulated_time() - (t0 + step)).abs() < 1.0e-12,
        "one step per press"
    );

    press(&mut rt, &mut app, KeyCode::P);
    let t1 = app.simulated_time();
    rt.timeline_mut().set_time_scale(0.5);
    for _ in 0..60 {
        rt.frame(&mut app, DT).expect("frame");
    }
    assert!(
        (app.simulated_time() - t1 - 0.5).abs() < 1.0e-9,
        "half speed for one second"
    );

    // A long hitch is clamped to the default 0.25 s.
    let t2 = app.simulated_time();
    rt.timeline_mut().set_time_scale(1.0);
    rt.frame(&mut app, 30.0).expect("frame");
    assert!((app.simulated_time() - t2 - 0.25).abs() < 1.0e-9);
    app.shutdown();
}
