//! Closing the real window during a staged load (ADR-0157, ADR-0163): `run_app` opens the window
//! at once, the worker is slow, and the window is closed from outside with `taskkill` (no `/F`: it
//! posts WM_CLOSE to the process's windows, the same message the close button sends, so winit
//! delivers `CloseRequested` to the host). The worker must see the cancel, no slice may run and
//! `run_app` must return `Ok` promptly.
//!
//! Runs on Windows only (the closer is `taskkill`) and needs a display and an adapter: without
//! them the test prints why and passes. It has its own `main` because winit wants the main thread.

#![allow(clippy::result_large_err)]

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use engine_sdk::{
        App, AppConfig, AppControl, LoadJob, Loaded, Resources, SceneState, SdkError, run_app,
    };

    static STARTED: AtomicBool = AtomicBool::new(false);
    static SAW_CANCEL: AtomicBool = AtomicBool::new(false);
    static SLICE_RAN: AtomicBool = AtomicBool::new(false);
    static DONE: AtomicBool = AtomicBool::new(false);

    struct Slow;

    impl App for Slow {
        fn setup(&mut self, _: &mut Resources<'_>, _: &mut SceneState) -> Result<(), SdkError> {
            Ok(())
        }
        fn update(&mut self, _: f64, _: &mut SceneState) -> AppControl {
            AppControl::Continue
        }
        fn setup_slices(&self) -> &'static [&'static str] {
            &["one", "two"]
        }
        fn load_cpu(&mut self) -> Option<LoadJob> {
            Some(Box::new(|p| {
                p.begin(6000);
                STARTED.store(true, Ordering::SeqCst);
                for i in 0..6000 {
                    if p.cancelled() {
                        SAW_CANCEL.store(true, Ordering::SeqCst);
                        return p.check().map(|()| Box::new(()) as Loaded);
                    }
                    p.start(&format!("stage {i}"));
                    std::thread::sleep(Duration::from_millis(10));
                    p.finish_one();
                }
                Ok(Box::new(()))
            }))
        }
        fn setup_slice(
            &mut self,
            _: u32,
            _: &mut Option<Loaded>,
            _: &mut Resources<'_>,
            _: &mut SceneState,
        ) -> Result<(), SdkError> {
            SLICE_RAN.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    pub fn run() {
        // A watchdog: a hang is a failure, not a stuck CI job.
        std::thread::spawn(|| {
            let t = Instant::now();
            while !DONE.load(Ordering::SeqCst) {
                assert!(
                    t.elapsed() < Duration::from_secs(120),
                    "run_app never returned"
                );
                std::thread::sleep(Duration::from_millis(200));
            }
        });
        // The closer: once the load is running, ask the process's windows to close until it ends
        // (a try before the window exists does nothing).
        let pid = std::process::id().to_string();
        let closer = std::thread::spawn(move || {
            let t = Instant::now();
            while !STARTED.load(Ordering::SeqCst) {
                if DONE.load(Ordering::SeqCst) || t.elapsed() > Duration::from_secs(60) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::sleep(Duration::from_millis(500));
            while !DONE.load(Ordering::SeqCst) {
                let _ = std::process::Command::new("taskkill")
                    .args(["/PID", &pid])
                    .output();
                std::thread::sleep(Duration::from_millis(500));
            }
        });
        let result = run_app(Slow, AppConfig::default());
        DONE.store(true, Ordering::SeqCst);
        closer.join().expect("the closer thread");
        if !STARTED.load(Ordering::SeqCst) {
            println!("skipped: no display or adapter for a window ({result:?})");
            return;
        }
        result.expect("closing the window during the load is a clean exit");
        assert!(
            SAW_CANCEL.load(Ordering::SeqCst),
            "the worker never saw the cancel"
        );
        assert!(
            !SLICE_RAN.load(Ordering::SeqCst),
            "a slice ran after the close"
        );
        println!("window close during the load: ok");
    }
}

fn main() {
    #[cfg(windows)]
    imp::run();
    #[cfg(not(windows))]
    println!("skipped: the closer is taskkill (Windows only)");
}
