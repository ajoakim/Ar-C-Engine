//! Streaming lookahead (predicted view) and the per-frame upload byte cap, headless on
//! `NullBackend`. Runs in `settle_each_frame` mode so every frame is deterministic.
#![allow(clippy::result_large_err)]

use std::collections::BTreeSet;

use engine_sdk::streaming::StreamConfig;
use engine_sdk::{
    App, AppControl, DVec3, Engine, EngineConfig, NullBackend, Resources, Runtime, SceneState,
    SdkError,
};
use planetary_core::lod::{LodParams, View, is_partition};
use planetary_core::{CubeSphere, TerrainParams, Topology};
use planetary_terrain::{TAN_HALF_FOV_Y, TerrainConfig, TerrainReport, TerrainSystem};

const RADIUS: f64 = 6_371_000.0;

/// One scripted frame: where the camera is and the predicted eye (if any).
#[derive(Clone, Copy)]
struct Step {
    eye: DVec3,
    ahead: Option<DVec3>,
}

struct Harness {
    sys: TerrainSystem<CubeSphere>,
    steps: Vec<Step>,
    frame: usize,
    /// Queue order violations seen: a predicted cell started before a current one.
    order_violations: usize,
    /// Predicted-request set of the previous frame and cells that entered it, in order.
    prev_pred: BTreeSet<u64>,
    entered: Vec<u64>,
    reports: Vec<TerrainReport>,
    partition_every_frame: bool,
}

fn view_at(eye: DVec3) -> View {
    View {
        eye,
        proj_scale: 720.0 / (2.0 * TAN_HALF_FOV_Y),
        frustum: None,
    }
}

impl App for Harness {
    fn setup(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
        self.sys.setup(r, s)
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        let st = self.steps[self.frame.min(self.steps.len() - 1)];
        self.sys.set_lookahead(st.ahead.map(view_at));
        self.sys.prepare(&view_at(st.eye));
        self.frame += 1;
        let pred = self.sys.predicted_requests();
        let queue = self.sys.queue_order();
        let pred_set: BTreeSet<_> = pred.iter().copied().collect();
        // Every queued current cell starts before every queued predicted cell.
        let mut seen_pred = false;
        for c in &queue {
            if pred_set.contains(c) {
                seen_pred = true;
            } else if seen_pred {
                self.order_violations += 1;
            }
        }
        let raw: BTreeSet<u64> = pred.iter().map(|c| self.sys.topology().raw(*c)).collect();
        for r in raw.difference(&self.prev_pred) {
            self.entered.push(*r);
        }
        self.prev_pred = raw;
        AppControl::Continue
    }

    fn gpu_frame(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
        self.sys.gpu_frame(r, s)?;
        self.partition_every_frame &= is_partition(self.sys.drawn());
        self.reports.push(self.sys.report().clone());
        Ok(())
    }
}

fn cfg() -> TerrainConfig {
    TerrainConfig {
        cells_per_edge: 8,
        lod: LodParams {
            max_level: 6,
            ..Default::default()
        },
        settle_each_frame: true,
        workers: 2,
        max_requests_per_frame: 16,
        uploads_per_frame: 16,
        stream: StreamConfig {
            max_starts_per_frame: 16,
            max_completions_per_frame: 16,
            ..StreamConfig::default()
        },
        ..Default::default()
    }
}

/// A configuration whose demand is small enough to converge within a short run.
fn small_cfg() -> TerrainConfig {
    TerrainConfig {
        lod: LodParams {
            max_level: 6,
            max_leaves: 90,
            ..Default::default()
        },
        base_levels: 0,
        ..cfg()
    }
}

fn run(cfg: TerrainConfig, steps: Vec<Step>) -> Harness {
    let topo = CubeSphere::new(cfg.cells_per_edge);
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    let n = steps.len();
    let mut app = Harness {
        sys: TerrainSystem::new(cfg, topo).expect("terrain"),
        steps,
        frame: 0,
        order_violations: 0,
        prev_pred: BTreeSet::new(),
        entered: Vec::new(),
        reports: Vec::new(),
        partition_every_frame: true,
    };
    rt.setup(&mut app).expect("setup");
    for _ in 0..n {
        rt.frame(&mut app, 1.0 / 30.0).expect("frame");
    }
    app
}

fn finish(app: Harness) -> Harness {
    app
}

/// A low pass along a great circle: `n` frames, `step_m` metres per frame, `lead` frames ahead
/// for the predicted eye (`None` for no lookahead).
fn flight(n: usize, step_m: f64, alt: f64, lead: Option<usize>) -> Vec<Step> {
    let pos = |i: f64| -> DVec3 {
        let a = i * step_m / (RADIUS + alt);
        DVec3::new(a.cos(), a.sin(), 0.0) * (RADIUS + alt)
    };
    (0..n)
        .map(|i| Step {
            eye: pos(i as f64),
            ahead: lead.map(|l| pos((i + l) as f64)),
        })
        .collect()
}

fn totals(app: &Harness) -> (u64, u64, u64, u64) {
    let mut cur = 0u64;
    let mut pred = 0u64;
    let mut promoted = 0u64;
    let mut cancelled = 0u64;
    for r in &app.reports {
        cur += u64::from(r.requests_issued);
        pred += u64::from(r.pred_requests_issued);
        promoted += u64::from(r.pred_promoted);
        cancelled += u64::from(r.pred_cancelled);
    }
    (cur, pred, promoted, cancelled)
}

#[test]
fn lookahead_prefetches_cells_the_camera_reaches_later() {
    let n = 240;
    let without = finish(run(cfg(), flight(n, 3000.0, 2000.0, None)));
    let with = finish(run(cfg(), flight(n, 3000.0, 2000.0, Some(40))));
    let (cur0, pred0, ..) = totals(&without);
    let (cur1, pred1, promoted1, _) = totals(&with);
    assert_eq!(pred0, 0, "no lookahead issues no predicted request");
    assert!(pred1 > 0, "lookahead must issue predicted requests");
    // Cells prefetched while predicted (or promoted) need no request when the camera arrives.
    assert!(
        cur1 < cur0,
        "current-view requests with lookahead {cur1} !< without {cur0} (promoted {promoted1})"
    );
    assert!(with.partition_every_frame, "drawn set stays a partition");
}

#[test]
fn predicted_requests_never_start_before_current_ones_and_stay_capped() {
    let c = cfg();
    let app = finish(run(c.clone(), flight(240, 6000.0, 2000.0, Some(60))));
    assert_eq!(app.order_violations, 0, "a predicted cell started first");
    let mut any = false;
    for r in &app.reports {
        assert!(r.pred_requests_issued <= c.predict_max_requests, "{r:?}");
        assert!(r.pred_pending <= c.predict_max_pending as usize);
        assert_eq!(r.request_errors, 0);
        any |= r.pred_requests_issued > 0;
    }
    assert!(any, "the scenario never predicted anything");
}

#[test]
fn same_path_twice_gives_the_same_sequence() {
    let seq = |app: &Harness| -> Vec<(u32, u32, u32, u32, usize, usize)> {
        app.reports
            .iter()
            .map(|r| {
                (
                    r.requests_issued,
                    r.pred_requests_issued,
                    r.pred_promoted,
                    r.pred_cancelled,
                    r.pred_pending,
                    r.drawn_leaves,
                )
            })
            .collect()
    };
    let a = finish(run(cfg(), flight(160, 4000.0, 3000.0, Some(45))));
    let b = finish(run(cfg(), flight(160, 4000.0, 3000.0, Some(45))));
    assert_eq!(seq(&a), seq(&b));
    assert_eq!(a.entered, b.entered);
}

#[test]
fn a_wobbling_prediction_does_not_flap() {
    // The predicted eye jitters by a few kilometres every frame around a fixed point ahead of a
    // hovering camera: the hysteresis band plus the grace frames keep the requests stable.
    let eye = DVec3::new(RADIUS + 1500.0, 0.0, 0.0);
    let steps: Vec<Step> = (0..200)
        .map(|i| {
            let j = f64::from((i * 7919) % 13) - 6.0;
            let k = f64::from((i * 104_729) % 11) - 5.0;
            Step {
                eye,
                ahead: Some(DVec3::new(RADIUS + 1500.0, 40_000.0 + j * 150.0, k * 150.0)),
            }
        })
        .collect();
    // 11-07: pinned to v2, the terrain this scenario's distances were tuned on (the default is v3 now).
    let v2_cfg = TerrainConfig {
        terrain: TerrainParams::demo_v2(),
        ..cfg()
    };
    let app = finish(run(v2_cfg, steps));
    let (_, pred, _, cancelled) = totals(&app);
    assert!(pred > 0);
    let distinct: BTreeSet<u64> = app.entered.iter().copied().collect();
    assert_eq!(
        app.entered.len(),
        distinct.len(),
        "a predicted cell was requested twice (flapping)"
    );
    assert_eq!(
        cancelled, 0,
        "jitter cancelled {cancelled} predicted requests"
    );
}

#[test]
fn a_stale_prediction_is_cancelled_after_the_grace_frames() {
    // One upload per frame (byte cap below a cell): predicted work piles up awaiting upload.
    let mut c = small_cfg();
    c.upload_bytes_per_frame = 1;
    c.predict_grace_frames = 2;
    let eye = DVec3::new(RADIUS + 1500.0, 0.0, 0.0);
    let spots = [
        DVec3::new(RADIUS + 1500.0, 90_000.0, 0.0),
        DVec3::new(RADIUS + 1500.0, -90_000.0, 0.0),
        DVec3::new(RADIUS + 1500.0, 0.0, 90_000.0),
    ];
    // Converge on the current view first (one upload per frame), then predict a different spot
    // every 5 frames (the previous spot's unfinished requests go stale), then stop predicting.
    let mut steps: Vec<Step> = (0..150).map(|_| Step { eye, ahead: None }).collect();
    steps.extend((0..60).map(|i| Step {
        eye,
        ahead: Some(spots[(i / 5) % 3]),
    }));
    steps.extend((0..8).map(|_| Step { eye, ahead: None }));
    let app = finish(run(c.clone(), steps));
    let during: usize = app.reports[150..210]
        .iter()
        .map(|r| r.pred_pending)
        .max()
        .unwrap();
    assert!(
        during >= 3,
        "too little outstanding while predicted ({during})"
    );
    let (_, _, _, cancelled) = totals(&app);
    assert!(cancelled > 0, "stale predicted work was never cancelled");
    let last = app.reports.last().unwrap();
    assert_eq!(last.pred_pending, 0, "predicted work outlived its grace");
}

#[test]
fn upload_byte_cap_spreads_a_burst_and_always_admits_one() {
    // Eight uploads per frame allowed by count; the byte cap is about two cells.
    let base = TerrainConfig {
        uploads_per_frame: 8,
        max_requests_per_frame: 16,
        ..small_cfg()
    };
    let steps = |n: usize| -> Vec<Step> {
        (0..n)
            .map(|_| Step {
                eye: DVec3::new(RADIUS + 3000.0, 0.0, 0.0),
                ahead: None,
            })
            .collect()
    };
    let free = finish(run(base.clone(), steps(120)));
    let max_free = free
        .reports
        .iter()
        .map(|r| r.stream.uploaded_bytes)
        .max()
        .unwrap();
    let cell = free
        .reports
        .iter()
        .filter(|r| r.stream.uploads > 0)
        .map(|r| r.stream.uploaded_bytes / u64::from(r.stream.uploads))
        .max()
        .unwrap();
    assert!(
        free.reports.iter().any(|r| r.stream.uploads > 2),
        "the scenario has no burst to spread (max {max_free} bytes)"
    );
    let cap = 2 * cell + cell / 2;
    let capped = finish(run(
        TerrainConfig {
            upload_bytes_per_frame: cap,
            ..base
        },
        steps(240),
    ));
    let mut deferred = 0u32;
    // Base-level cells (here: the six roots, which arrive in the first frames) are never capped.
    for r in capped.reports.iter().skip(12) {
        assert!(
            r.stream.uploaded_bytes <= cap || r.stream.uploads == 1,
            "frame uploaded {} bytes in {} uploads over the cap {cap}",
            r.stream.uploaded_bytes,
            r.stream.uploads
        );
        deferred += r.upload_deferred;
    }
    assert!(deferred > 0, "the cap never deferred an upload");
    assert!(capped.partition_every_frame);
    // Everything still arrives.
    let last = capped.reports.last().unwrap();
    assert_eq!(last.drawn_leaves, last.wanted_leaves, "did not converge");
    // A cap smaller than one cell still makes progress: one upload per frame.
    let tiny = finish(run(
        TerrainConfig {
            upload_bytes_per_frame: 1,
            uploads_per_frame: 8,
            ..small_cfg()
        },
        steps(400),
    ));
    assert!(tiny.reports.iter().skip(12).all(|r| r.stream.uploads <= 1));
    let last = tiny.reports.last().unwrap();
    assert_eq!(last.drawn_leaves, last.wanted_leaves, "tiny cap stalled");
}
