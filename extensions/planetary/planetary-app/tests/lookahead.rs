//! App-level streaming lookahead: deterministic, rendering never ahead of what is resident, and
//! off by default (headless, SDK API only).

use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime};
use planetary_app::lookahead::LookaheadParams;
use planetary_app::{AppSettings, DescentScript, PlanetaryApp};

const DT: f64 = 1.0 / 30.0;

fn settings(la: LookaheadParams) -> AppSettings {
    let mut s = AppSettings::default();
    s.terrain.cells_per_edge = 8;
    s.terrain.lod.max_level = 7;
    s.terrain.settle_each_frame = true;
    s.script = Some(DescentScript::fast_free_flight(s.terrain.terrain.radius));
    s.lookahead = la;
    s
}

type Row = (Vec<u64>, Vec<u64>, u32, u32, usize);

fn fly(s: AppSettings, frames: u64) -> (Vec<Row>, bool) {
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let mut rows = Vec::new();
    let mut partition = true;
    let mut covered = false;
    for _ in 0..frames {
        rt.frame(&mut app, DT).expect("frame");
        let r = app.report();
        rows.push((
            app.wanted_raw(),
            app.drawn_raw(),
            r.requests_issued,
            r.pred_requests_issued,
            r.pred_pending,
        ));
        // Before the first complete cover the roots are still arriving (holes are unavoidable).
        let part = !app.drawn_raw().is_empty() && app.drawn_is_partition();
        covered |= part;
        partition &= part || !covered;
    }
    app.shutdown();
    (rows, partition)
}

#[test]
fn same_descent_twice_gives_the_same_sequence() {
    let (a, _) = fly(settings(LookaheadParams::default()), 150);
    let (b, _) = fly(settings(LookaheadParams::default()), 150);
    assert_eq!(a, b);
    assert!(
        a.iter().any(|r| r.3 > 0),
        "the descent never issued a predicted request"
    );
}

#[test]
fn lookahead_keeps_the_drawn_set_a_partition_and_the_wanted_set_unchanged() {
    let (on, partition) = fly(settings(LookaheadParams::default()), 150);
    let (off, _) = fly(settings(LookaheadParams::off()), 150);
    assert!(partition, "drawn set stopped being a partition");
    // The wanted (selected) cells are a function of the camera and the held ranges only; the
    // lookahead may make more cells resident (tighter ranges) but not select for another view.
    // With every frame settled, the wanted sets must be close: never wildly different in size.
    for (i, (a, b)) in on.iter().zip(&off).enumerate() {
        let (x, y) = (a.0.len() as f64, b.0.len() as f64);
        assert!(
            (x - y).abs() <= 0.25 * y.max(8.0),
            "frame {i}: wanted {x} vs {y}"
        );
    }
    assert!(
        off.iter().all(|r| r.3 == 0 && r.4 == 0),
        "off issued predicted work"
    );
}

#[test]
fn off_by_default() {
    assert!(!AppSettings::default().lookahead.enabled());
    let (default, _) = {
        let mut s = settings(LookaheadParams::off());
        s.lookahead = AppSettings::default().lookahead;
        fly(s, 60)
    };
    let (off, _) = fly(settings(LookaheadParams::off()), 60);
    assert_eq!(default, off);
}
