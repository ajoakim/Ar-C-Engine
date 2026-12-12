//! Update stage order and typed event delivery through the runtime (ADR-0052).
#![allow(clippy::result_large_err)]

use engine_sdk::{
    App, AppControl, Engine, EngineConfig, EventCursor, InputEvent, KeyCode, NullBackend,
    Resources, Runtime, SceneState, SdkError, UpdateStage,
};

#[derive(Clone, Debug, PartialEq)]
struct Ping {
    from: UpdateStage,
    n: u32,
}

#[derive(Default)]
struct Probe {
    log: Vec<UpdateStage>,
    cursor: EventCursor,
    seen: Vec<Ping>,
    n: u32,
    exit_on: Option<u32>,
    frames: u32,
}

impl Probe {
    fn ping(&mut self, scene: &mut SceneState) {
        self.log.push(scene.stage);
        scene.events.send(Ping {
            from: scene.stage,
            n: self.n,
        });
        self.n += 1;
    }
}

impl App for Probe {
    fn setup(&mut self, _: &mut Resources<'_>, _: &mut SceneState) -> Result<(), SdkError> {
        Ok(())
    }
    fn input(&mut self, _: &InputEvent, scene: &mut SceneState) {
        self.ping(scene);
    }
    fn update(&mut self, _: f64, scene: &mut SceneState) -> AppControl {
        self.ping(scene);
        // The reader runs in the Simulation stage, once per frame.
        let q = scene.events.queue_mut::<Ping>();
        self.seen.extend(q.read(&mut self.cursor).cloned());
        self.frames += 1;
        if Some(self.frames) == self.exit_on {
            AppControl::Exit
        } else {
            AppControl::Continue
        }
    }
    fn gpu_frame(&mut self, _: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        self.ping(scene);
        Ok(())
    }
}

fn runtime() -> Runtime<NullBackend> {
    Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime")
}

#[test]
fn callbacks_run_in_declared_stage_order() {
    let mut app = Probe::default();
    let mut rt = runtime();
    rt.setup(&mut app).unwrap();
    rt.handle_input(
        &mut app,
        &InputEvent::KeyPressed {
            key: KeyCode::Space,
            repeat: false,
        },
    );
    rt.frame(&mut app, 0.016).unwrap();
    assert_eq!(
        app.log,
        [
            UpdateStage::Input,
            UpdateStage::Simulation,
            UpdateStage::PostSimulation
        ]
    );
    assert_eq!(rt.stage(), UpdateStage::Input);
    let order: Vec<_> = app.log.iter().map(|s| s.index()).collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn events_from_every_stage_arrive_once_and_none_are_lost() {
    let mut app = Probe::default();
    let mut rt = runtime();
    rt.setup(&mut app).unwrap();
    for _ in 0..20 {
        rt.handle_input(
            &mut app,
            &InputEvent::KeyPressed {
                key: KeyCode::Space,
                repeat: false,
            },
        );
        rt.frame(&mut app, 0.016).unwrap();
    }
    // Per frame: input and update events are read in that frame's update; the gpu_frame event is
    // read in the next frame's update (last-frame-read). Only the final gpu_frame event is unread.
    assert_eq!(app.n, 60);
    assert_eq!(app.seen.len(), 59);
    let ids: Vec<u32> = app.seen.iter().map(|p| p.n).collect();
    assert_eq!(ids, (0..59).collect::<Vec<_>>());
    assert_eq!(app.cursor.missed(), 0);
    assert_eq!(app.seen[0].from, UpdateStage::Input);
    assert_eq!(app.seen[2].from, UpdateStage::PostSimulation);
}

#[test]
fn early_exit_still_swaps_once() {
    let mut app = Probe {
        exit_on: Some(1),
        ..Probe::default()
    };
    let mut rt = runtime();
    rt.setup(&mut app).unwrap();
    assert_eq!(rt.frame(&mut app, 0.016).unwrap(), AppControl::Exit);
    let q = rt.scene().events.queue::<Ping>().unwrap();
    assert_eq!(q.iter_previous().count(), 1);
    assert_eq!(q.iter_current().count(), 0);
    assert_eq!(rt.stage(), UpdateStage::Input);
}
