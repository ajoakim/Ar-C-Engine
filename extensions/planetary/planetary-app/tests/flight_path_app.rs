//! App-level record and replay of a flight path (headless, SDK API only).

use engine_sdk::{DQuat, DVec3, Engine, EngineConfig, NullBackend, Runtime};
use planetary_app::{AppSettings, DescentScript, FlightPath, PlanetaryApp, Replay};

const DT: f64 = 1.0 / 30.0;

fn settings() -> AppSettings {
    let mut s = AppSettings::default();
    s.terrain.cells_per_edge = 8;
    s.terrain.lod.max_level = 6;
    s.terrain.settle_each_frame = true;
    s.script = Some(DescentScript::orbit_to_surface(s.terrain.terrain.radius));
    s
}

fn fly(s: AppSettings, frames: u64) -> Vec<(DVec3, DQuat)> {
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let mut poses = Vec::new();
    for _ in 0..frames {
        rt.frame(&mut app, DT).expect("frame");
        poses.push((app.camera().position(), app.camera().orientation()));
    }
    app.shutdown();
    poses
}

#[test]
fn recorded_descent_replays_to_the_same_camera_sequence() {
    let file = std::env::temp_dir().join("arc_flight_path_app_test.path");
    let mut rec = settings();
    rec.record_path = Some(file.clone());
    let flown = fly(rec, 60);
    let text = std::fs::read_to_string(&file).expect("recorded file");
    let _ = std::fs::remove_file(&file);
    let path = FlightPath::parse(&text).expect("parse");
    assert_eq!(path.samples.len(), 60);

    let replay = |step: f64| {
        let mut s = settings();
        s.script = None;
        s.replay = Some(Replay {
            path: path.clone(),
            step,
        });
        fly(s, 60)
    };
    let a = replay(DT);
    assert_eq!(a, replay(DT), "two replays must be identical");
    for (i, (r, f)) in a.iter().zip(&flown).enumerate() {
        assert!(
            (r.0 - f.0).length() < 1e-6,
            "frame {i}: {:?} vs {:?}",
            r.0,
            f.0
        );
        assert!(r.1.dot(f.1).abs() > 1.0 - 1e-12, "frame {i}");
    }
}
