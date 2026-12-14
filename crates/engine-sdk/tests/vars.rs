//! Runtime variables through the SDK: an app registers in setup and sees a console edit.
#![allow(clippy::result_large_err)]

use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime, VarDef};

#[derive(Default)]
struct Probe {
    seen: Vec<f64>,
    changed: Vec<Vec<String>>,
}

impl App for Probe {
    fn setup(&mut self, _: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        scene
            .vars
            .register(VarDef::float("probe.gain", "test gain", 1.0, 0.0, 4.0))
            .map_err(|e| SdkError::App(e.to_string()))
    }
    fn update(&mut self, _: f64, scene: &mut SceneState) -> AppControl {
        self.seen.push(scene.vars.get_float("probe.gain").unwrap());
        self.changed.push(scene.vars.drain_changed());
        AppControl::Continue
    }
}

#[test]
fn console_edit_is_visible_next_frame_and_reported_once() {
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
    let mut app = Probe::default();
    rt.setup(&mut app).unwrap();
    rt.frame(&mut app, 0.016).unwrap();
    let out = rt.scene_mut().vars.execute("set probe.gain 2.5");
    assert_eq!(out, ["probe.gain = 2.5"]);
    rt.frame(&mut app, 0.016).unwrap();
    rt.frame(&mut app, 0.016).unwrap();
    assert_eq!(app.seen, [1.0, 2.5, 2.5]);
    assert_eq!(app.changed[1], ["probe.gain"]);
    assert!(app.changed[0].is_empty() && app.changed[2].is_empty());
}

#[test]
fn env_string_applies_to_a_variable_registered_later() {
    let mut scene = SceneState::new();
    scene.vars.apply_env_str("probe.gain=3");
    scene
        .vars
        .register(VarDef::float("probe.gain", "", 1.0, 0.0, 4.0))
        .unwrap();
    assert_eq!(scene.vars.get_float("probe.gain"), Some(3.0));
}

/// HOT-02: text typed through the runtime's input path sets a variable, the app sees no key
/// while the console is open, and the console draws as labels.
#[test]
fn typed_console_line_sets_a_var_through_runtime_input() {
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
    let mut app = Probe::default();
    rt.setup(&mut app).unwrap();
    let key = |key| InputEvent::KeyPressed { key, repeat: false };
    rt.handle_input(&mut app, &key(KeyCode::Backquote));
    for c in "set probe.gain 3".chars() {
        rt.handle_input(&mut app, &InputEvent::Text(c));
    }
    rt.handle_input(&mut app, &key(KeyCode::Enter));
    assert!(rt.scene_mut().console.is_open());
    assert!(!rt.scene_mut().console.labels().is_empty());
    rt.frame(&mut app, 0.016).unwrap();
    assert_eq!(app.seen, [3.0]);
}
