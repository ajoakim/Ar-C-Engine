//! The runtime advances the scene timeline once per frame and hands `update` the game delta.
#![allow(clippy::result_large_err)]

use engine_sdk::{
    App, AppControl, Engine, EngineConfig, NullBackend, Resources, Runtime, SceneState, SdkError,
};

#[derive(Default)]
struct Probe {
    dts: Vec<f64>,
    ticks: u32,
}

impl App for Probe {
    fn setup(&mut self, _: &mut Resources<'_>, _: &mut SceneState) -> Result<(), SdkError> {
        Ok(())
    }
    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        self.dts.push(dt);
        self.ticks += scene.timeline.last().fixed_ticks;
        AppControl::Continue
    }
}

fn runtime() -> Runtime<NullBackend> {
    Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime")
}

#[test]
fn default_timeline_passes_dt_through_and_clamps_hitches() {
    let mut app = Probe::default();
    let mut rt = runtime();
    rt.setup(&mut app).unwrap();
    for dt in [1.0 / 60.0, 0.1, 7.0] {
        rt.frame(&mut app, dt).unwrap();
    }
    assert_eq!(app.dts[0].to_bits(), (1.0_f64 / 60.0).to_bits());
    assert_eq!(app.dts[1].to_bits(), 0.1_f64.to_bits());
    assert_eq!(app.dts[2], 0.25);
    assert_eq!(rt.scene().timeline.frame_index(), 3);
}

#[test]
fn fixed_steps_and_pause_are_visible_to_the_app() {
    let mut app = Probe::default();
    let mut rt = runtime();
    rt.setup(&mut app).unwrap();
    rt.timeline_mut().set_fixed_step_ns(10_000_000);
    for _ in 0..10 {
        rt.frame(&mut app, 0.025).unwrap();
    }
    assert_eq!(app.ticks, 25);
    rt.timeline_mut().set_paused(true);
    rt.frame(&mut app, 0.025).unwrap();
    assert_eq!(app.dts.last(), Some(&0.0));
    assert_eq!(app.ticks, 25);
}
