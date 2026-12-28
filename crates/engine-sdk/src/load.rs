//! Staged startup (v1.44, ADR-0157): the window opens at once and shows a loading screen while the
//! app prepares itself, so the event loop keeps pumping (the window stays movable and closable)
//! instead of freezing for the seconds a big scene takes to build. Opt-in: an app that returns
//! slice names from [`App::setup_slices`] is set up one slice per window event round, and one that
//! returns a job from [`App::load_cpu`] has its CPU-only work done on a worker thread first.

use std::any::Any;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use engine_render::{Label, RenderBackend};

use crate::app::App;
use crate::error::SdkError;
use crate::runtime::Runtime;

/// What the worker job hands to the render-thread slices (they downcast it).
pub type Loaded = Box<dyn Any + Send>;

/// CPU-only work of an app, run on a worker thread: no GPU object may be touched in it.
pub type LoadJob = Box<dyn FnOnce(&LoadProgress) -> Result<Loaded, SdkError> + Send>;

/// Progress of a [`LoadJob`], shared with the loading screen, and the cancel flag the window sets.
#[derive(Debug, Default)]
pub struct LoadProgress {
    done: AtomicU32,
    total: AtomicU32,
    cancel: AtomicBool,
    name: Mutex<String>,
}

impl LoadProgress {
    /// Say how many stages the job has.
    pub fn begin(&self, total: u32) {
        self.total.store(total, Ordering::Relaxed);
    }

    /// Name the stage that starts now (the loading screen shows it).
    pub fn start(&self, name: &str) {
        let mut n = self
            .name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        name.clone_into(&mut n);
    }

    /// The current stage is done.
    pub fn finish_one(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }

    /// True once the window was closed during loading: a job returns early (see [`Self::check`]).
    #[must_use]
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// `Err` once the load was cancelled: call between stages with `?`.
    ///
    /// # Errors
    /// Returns an error when the window closed during loading.
    pub fn check(&self) -> Result<(), SdkError> {
        if self.cancelled() {
            Err(SdkError::App("loading cancelled".into()))
        } else {
            Ok(())
        }
    }

    /// Finished stages over all, 0 to 1 (0 before [`Self::begin`]).
    #[must_use]
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed);
        if t == 0 {
            0.0
        } else {
            (self.done.load(Ordering::Relaxed) as f32 / t as f32).min(1.0)
        }
    }

    fn stage(&self) -> String {
        self.name
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

/// An app that does nothing, to draw loading frames with while the real one is not ready.
struct Idle;

impl App for Idle {
    fn setup(
        &mut self,
        _: &mut crate::app::Resources<'_>,
        _: &mut crate::app::SceneState,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    fn update(&mut self, _: f64, _: &mut crate::app::SceneState) -> crate::app::AppControl {
        crate::app::AppControl::Continue
    }
}

/// The labels of the loading screen for a `size` pixel target: a title, the stage, and a bar of
/// `fraction` (0 to 1) in the 5 by 7 font (`=` filled, `-` empty), centred, scaled to the height.
#[must_use]
pub fn loading_labels(fraction: f32, stage: &str, size: (u32, u32)) -> Vec<Label> {
    const WIDTH: usize = 40;
    let f = fraction.clamp(0.0, 1.0);
    let filled = (f * WIDTH as f32).round() as usize;
    let bar = format!(
        "[{}{}] {:3.0}%",
        "=".repeat(filled),
        "-".repeat(WIDTH - filled),
        f * 100.0
    );
    let (w, h) = (size.0 as f32, size.1 as f32);
    let k = (size.1 / 270).clamp(1, 4);
    let at = |text: String, y: f32, scale: u32, colour: [u8; 4]| {
        let mut l = Label::screen(text, w * 0.5, h * y);
        l.size = engine_render::LabelSize::Scale(scale);
        l.colour = colour;
        l
    };
    vec![
        at("LOADING".into(), 0.38, 3 * k, [240, 240, 240, 255]),
        at(stage.into(), 0.50, k, [190, 190, 205, 255]),
        at(bar, 0.58, k, [240, 200, 120, 255]),
    ]
}

/// Draw one loading frame (title, `stage`, a bar of `fraction`) on `rt`, as the window does while an
/// app loads. Replaces the scene's labels and clear colour.
///
/// # Errors
/// A render error.
pub fn show_loading<B: RenderBackend>(
    rt: &mut Runtime<B>,
    fraction: f32,
    stage: &str,
) -> Result<(), SdkError> {
    let size = rt.backend().size();
    rt.scene_mut().labels = loading_labels(fraction, stage, size);
    rt.scene_mut().clear_color = [0.02, 0.02, 0.03, 1.0];
    rt.frame(&mut Idle, 0.0).map(|_| ())
}

/// The state of a staged startup: the worker, what it returned and the slice to run next.
pub(crate) struct Staged {
    progress: Arc<LoadProgress>,
    worker: Option<JoinHandle<Result<Loaded, SdkError>>>,
    loaded: Option<Loaded>,
    names: &'static [&'static str],
    slice: usize,
}

impl Staged {
    /// Start the worker (when the app has a job) and plan the slices.
    pub(crate) fn start(app: &mut dyn App) -> Self {
        let progress = Arc::new(LoadProgress::default());
        let worker = app.load_cpu().map(|job| {
            let p = Arc::clone(&progress);
            std::thread::Builder::new()
                .name("load".into())
                .spawn(move || job(&p))
                .expect("spawn the load thread")
        });
        Self {
            progress,
            worker,
            loaded: None,
            names: app.setup_slices(),
            slice: 0,
        }
    }

    /// What the bar shows: the worker's half and the slices' half (a whole half when there is
    /// no worker).
    fn fraction(&self) -> f32 {
        let slices = self.slice as f32 / self.names.len().max(1) as f32;
        match &self.worker {
            Some(_) => 0.5 * self.progress.fraction() + 0.5 * slices,
            None => slices,
        }
    }

    fn label(&self) -> String {
        if self.worker.is_some() {
            return self.progress.stage();
        }
        self.names
            .get(self.slice)
            .copied()
            .unwrap_or("Starting")
            .to_owned()
    }

    /// Draw one loading frame, then do at most one unit of work: poll the worker, or run one
    /// slice. Returns true once the app is set up.
    ///
    /// # Errors
    /// The worker's or a slice's error, or a render error.
    pub(crate) fn step<B: RenderBackend>(
        &mut self,
        rt: &mut Runtime<B>,
        app: &mut dyn App,
    ) -> Result<bool, SdkError> {
        show_loading(rt, self.fraction(), &self.label())?;
        if let Some(w) = &self.worker {
            if w.is_finished() {
                let w = self.worker.take().expect("checked above");
                self.loaded = Some(
                    w.join()
                        .map_err(|_| SdkError::App("the load thread panicked".into()))??,
                );
            }
            return Ok(false);
        }
        if self.slice < self.names.len() {
            rt.setup_slice(app, self.slice as u32, &mut self.loaded)?;
            self.slice += 1;
        }
        Ok(self.slice >= self.names.len())
    }

    /// The window closed: tell the worker to stop and wait for it (it checks between stages).
    pub(crate) fn cancel(&mut self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{AppControl, Resources, SceneState};
    use engine_core::{Engine, EngineConfig};
    use engine_render::NullBackend;
    use std::time::{Duration, Instant};

    /// A slow loader: a worker of `ms` milliseconds in 10 ms stages and three slices of 40 ms.
    struct Slow {
        ms: u64,
        ran: Vec<u32>,
        saw_loaded: bool,
        worker_saw_cancel: Arc<AtomicBool>,
        /// Time spent inside the app's own slices, so a test can tell it from engine overhead.
        in_app: Duration,
    }

    impl App for Slow {
        fn setup(&mut self, _: &mut Resources<'_>, _: &mut SceneState) -> Result<(), SdkError> {
            Ok(())
        }
        fn update(&mut self, _: f64, _: &mut SceneState) -> AppControl {
            AppControl::Continue
        }
        fn setup_slices(&self) -> &'static [&'static str] {
            &["one", "two", "three"]
        }
        fn load_cpu(&mut self) -> Option<LoadJob> {
            let ms = self.ms;
            let seen = Arc::clone(&self.worker_saw_cancel);
            Some(Box::new(move |p| {
                p.begin((ms / 10) as u32);
                for i in 0..ms / 10 {
                    if p.cancelled() {
                        seen.store(true, Ordering::Relaxed);
                        return p.check().map(|()| Box::new(()) as Loaded);
                    }
                    p.start(&format!("stage {i}"));
                    std::thread::sleep(Duration::from_millis(10));
                    p.finish_one();
                }
                Ok(Box::new(42_u32))
            }))
        }
        fn setup_slice(
            &mut self,
            n: u32,
            loaded: &mut Option<Loaded>,
            _: &mut Resources<'_>,
            _: &mut SceneState,
        ) -> Result<(), SdkError> {
            self.saw_loaded |= loaded
                .as_ref()
                .and_then(|l| l.downcast_ref::<u32>())
                .is_some_and(|v| *v == 42);
            let t = Instant::now();
            std::thread::sleep(Duration::from_millis(40));
            self.in_app += t.elapsed();
            self.ran.push(n);
            Ok(())
        }
    }

    fn runtime() -> Runtime<NullBackend> {
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap()
    }

    fn slow(ms: u64) -> Slow {
        Slow {
            ms,
            ran: Vec::new(),
            saw_loaded: false,
            worker_saw_cancel: Arc::default(),
            in_app: Duration::ZERO,
        }
    }

    /// The window loop gets control back within 100 ms at every step of a load that takes a
    /// second: the worker never blocks a step and a slice here is 40 ms. A step is timed
    /// without the app's own slice (a sleep a busy CI runner can overshoot by 100 ms+), so
    /// the bound is on what the engine adds.
    #[test]
    fn event_pumping_never_stalls_more_than_100_ms_during_a_slow_load() {
        let mut rt = runtime();
        let mut app = slow(800);
        let mut staged = Staged::start(&mut app);
        let (mut worst, mut steps) = (Duration::ZERO, 0);
        let begun = Instant::now();
        loop {
            let (t, app_before) = (Instant::now(), app.in_app);
            let done = staged.step(&mut rt, &mut app).unwrap();
            worst = worst.max(t.elapsed().saturating_sub(app.in_app - app_before));
            steps += 1;
            if done {
                break;
            }
            // The window loop: other events run here, a frame's time at most.
            std::thread::sleep(Duration::from_millis(2));
            assert!(
                begun.elapsed() < Duration::from_secs(10),
                "load never finished"
            );
        }
        assert!(worst < Duration::from_millis(100), "a step took {worst:?}");
        assert!(steps > 10, "only {steps} steps: the loop was blocked");
        assert_eq!(app.ran, [0, 1, 2]);
        assert!(app.saw_loaded, "the worker's result reached the slices");
    }

    /// Closing the window during the load stops the worker between its stages and joins it.
    #[test]
    fn closing_during_the_load_cancels_the_worker_cleanly() {
        let mut rt = runtime();
        let mut app = slow(60_000);
        let mut staged = Staged::start(&mut app);
        for _ in 0..3 {
            assert!(!staged.step(&mut rt, &mut app).unwrap());
        }
        let t = Instant::now();
        staged.cancel();
        assert!(
            t.elapsed() < Duration::from_millis(500),
            "cancel took {:?}",
            t.elapsed()
        );
        assert!(staged.worker.is_none());
        assert!(app.worker_saw_cancel.load(Ordering::Relaxed));
        assert!(app.ran.is_empty(), "no slice runs after the cancel");
    }

    #[test]
    fn the_loading_screen_names_the_stage_and_fills_the_bar() {
        let l = loading_labels(0.5, "bricks", (960, 540));
        assert_eq!(l.len(), 3);
        assert_eq!(l[1].text, "bricks");
        assert_eq!(l[2].text.matches('=').count(), 20);
        assert!(l[2].text.ends_with(" 50%"));
        assert_eq!(
            loading_labels(2.0, "x", (960, 540))[2]
                .text
                .matches('=')
                .count(),
            40
        );
        // A glyph exists for every character of the bar.
        assert!(
            l[2].text
                .chars()
                .all(|c| engine_render::atlas_code(c) != b'?')
        );
    }
}
