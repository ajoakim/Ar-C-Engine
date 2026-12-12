//! The SDK records the running frame into the crash report. One test: the hook is global.
#![allow(clippy::result_large_err)]

use engine_sdk::prelude::*;
use engine_sdk::{
    CrashConfig, Engine, EngineConfig, NullBackend, Runtime, install_crash_hook, memory,
};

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
fn report_names_the_frame_that_was_running() {
    let dir = std::env::temp_dir().join(format!("arc-sdk-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(install_crash_hook(CrashConfig {
        app: "sdk-test".into(),
        version: "0".into(),
        dir: dir.clone(),
    }));
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
    let mut app = Idle;
    rt.setup(&mut app).unwrap();
    for _ in 0..3 {
        rt.frame(&mut app, 0.016).unwrap();
    }
    memory::set("sdk_test.bytes", 7);
    assert!(std::panic::catch_unwind(|| panic!("bug in frame")).is_err());
    let report = std::fs::read_dir(&dir)
        .unwrap()
        .next()
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .expect("a report");
    assert!(report.contains("frame: 2 "), "{report}");
    assert!(report.contains("sdk_test.bytes: 7 bytes"), "{report}");
    let _ = std::fs::remove_dir_all(&dir);
}
