//! The runtime's frame stages show up in the span ring as one call tree.
#![allow(clippy::result_large_err)]

use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime, SpanProfiler};

struct Idle;
impl App for Idle {
    fn setup(&mut self, _: &mut Resources<'_>, _: &mut SceneState) -> Result<(), SdkError> {
        Ok(())
    }
    fn update(&mut self, _: f64, _: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

#[test]
fn frame_stages_are_spans() {
    let p = SpanProfiler::new(1024);
    p.set_enabled(true);
    engine_sdk::tracing::subscriber::with_default(p.subscriber(), || {
        let mut rt =
            Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
        let mut app = Idle;
        rt.setup(&mut app).unwrap();
        for _ in 0..3 {
            rt.frame(&mut app, 0.016).unwrap();
        }
    });
    let lines = p.lines();
    let count = |n: &str| {
        lines
            .iter()
            .filter(|l| l.name == n)
            .map(|l| l.count)
            .sum::<u32>()
    };
    assert_eq!(count("app_update"), 3, "{lines:?}");
    assert_eq!(count("engine_tick"), 3);
    assert_eq!(count("engine_frame"), 3);
    // engine_frame nests under engine_tick.
    let tick = lines.iter().position(|l| l.name == "engine_tick").unwrap();
    assert_eq!(lines[tick + 1].name, "engine_frame");
    assert_eq!(lines[tick + 1].depth, lines[tick].depth + 1);
}
