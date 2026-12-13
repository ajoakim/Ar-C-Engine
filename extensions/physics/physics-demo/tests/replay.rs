//! GAT-01: replay traces. The three shipped scenes have golden trace files
//! (`assets/pool/*.replay.ron`); replaying the recorded inputs reproduces every per-step state
//! hash bit for bit, and each changed parameter is detected. `ARC_UPDATE_GOLDENS=1` rewrites the
//! files (review the pictures first: `scripts/update-physics-goldens.sh`).

use physics_demo::pool::{BREAK_SCENE, BallSpec, Layout, POCKET_SCENE, SPIN_SCENE, SceneDesc};
use physics_demo::replay::{Replay, ReplayError, record};
use std::path::PathBuf;

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets/pool")
        .join(format!("{name}.replay.ron"))
}

fn scenes() -> [(&'static str, SceneDesc); 3] {
    [
        ("break", SceneDesc::from_ron(BREAK_SCENE).unwrap()),
        ("spin", SceneDesc::from_ron(SPIN_SCENE).unwrap()),
        ("pocket", SceneDesc::from_ron(POCKET_SCENE).unwrap()),
    ]
}

fn golden(name: &str) -> Replay {
    Replay::from_ron(&std::fs::read_to_string(golden_path(name)).unwrap()).unwrap()
}

#[test]
fn update_goldens_when_asked() {
    if std::env::var("ARC_UPDATE_GOLDENS").is_err() {
        return;
    }
    for (name, scene) in scenes() {
        std::fs::write(golden_path(name), record(&scene).unwrap().to_ron()).unwrap();
    }
}

#[test]
fn the_golden_traces_replay_bit_for_bit_and_equal_a_fresh_recording() {
    for (name, scene) in scenes() {
        let g = golden(name);
        g.verify().unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(g, record(&scene).unwrap(), "{name}: the golden is stale");
        assert!(g.hashes.len() > 100, "{name}: a real trace");
        // Inputs and order are in the file: the recorded rack is the seed's rack.
        assert_eq!(g.scene, scene);
        assert_eq!(
            g.order.len(),
            if name == "break" { 16 } else { g.order.len() }
        );
    }
    // The break pockets a ball and the record keeps who, where and when.
    assert_eq!(golden("break").pocketed.len(), 1);
}

#[test]
fn recording_twice_and_through_the_file_format_gives_the_same_trace() {
    let (_, scene) = &scenes()[2];
    let a = record(scene).unwrap();
    assert_eq!(a, record(scene).unwrap());
    assert_eq!(Replay::from_ron(&a.to_ron()).unwrap(), a);
}

#[test]
fn every_changed_parameter_is_caught_against_the_golden() {
    let g = golden("break");
    let mut controls: Vec<(&str, Replay)> = Vec::new();
    let mut c = |name, f: &dyn Fn(&mut Replay)| {
        let mut r = g.clone();
        f(&mut r);
        controls.push((name, r));
    };
    c("shot speed", &|r| r.scene.shots[0].speed += 1e-9);
    c("shot aim", &|r| r.scene.shots[0].aim.1 += 1e-6);
    c("strike offset", &|r| r.scene.shots[0].offset.0 = 0.01);
    c("elevation", &|r| r.scene.shots[0].elevation = 0.01);
    c("table nose height", &|r| r.scene.table.nose_height += 1e-6);
    c("pocket size", &|r| r.scene.table.corner_half += 1e-3);
    c("seed", &|r| r.scene.seed += 1);
    c("shot dropped", &|r| r.scene.shots.clear());
    c("layout", &|r| {
        r.scene.layout = Layout::Balls(vec![BallSpec {
            number: 0,
            at: (0.0, 0.0),
        }]);
    });
    c("one hash bit", &|r| r.hashes[200] ^= 1);
    c("truncated trace", &|r| r.hashes.truncate(300));
    c("extra step", &|r| r.hashes.push(0));
    c("pocket record", &|r| r.pocketed[0].2 += 1);
    assert!(controls.len() >= 9);
    for (name, r) in controls {
        assert!(r.verify().is_err(), "the change `{name}` went unnoticed");
    }
    // The error says what and where.
    let mut r = g.clone();
    r.scene.shots[0].speed += 1e-9;
    assert!(matches!(
        r.verify(),
        Err(ReplayError::Diverged { step: 1, .. })
    ));
    let mut r = g.clone();
    r.scene.seed += 1;
    assert!(matches!(r.verify(), Err(ReplayError::Order { .. })));
    let mut r = g.clone();
    r.hashes[200] ^= 1;
    assert!(matches!(
        r.verify(),
        Err(ReplayError::Diverged { step: 201, .. })
    ));
}

#[test]
fn bad_files_are_errors_not_panics() {
    assert!(matches!(Replay::from_ron("("), Err(ReplayError::Ron(_))));
    let text = std::fs::read_to_string(golden_path("pocket")).unwrap();
    let v2 = text.replacen("version: 1", "version: 2", 1);
    assert!(matches!(
        Replay::from_ron(&v2),
        Err(ReplayError::Version(2))
    ));
    let extra = text.replacen("version: 1,", "version: 1, bogus: 3,", 1);
    assert!(Replay::from_ron(&extra).is_err());
}
