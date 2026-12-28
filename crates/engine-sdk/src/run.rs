//! `run_app`: wires the platform window loop to the wgpu backend.

use std::sync::Arc;

use engine_core::{Engine, EngineConfig};
use engine_platform::{
    HandlerError, InputEvent, LoopControl, PlatformError, PlatformHandler, PlatformWindow,
    WindowConfig,
};
use engine_render::{RenderBackend, RenderTarget};
use engine_render_wgpu::WgpuBackend;
/// Whether the process expects a ray-tracing capable device (ignores surface support).
pub use engine_render_wgpu::rt::ray_tracing_device_expected;
/// Present-mode types re-exported for [`AppConfig`] (they carry no GPU API types).
pub use engine_render_wgpu::{FrameLatency, PresentConfig, PresentInfo, PresentModeSetting};

use crate::app::{App, AppControl, StartupInfo};
use crate::error::SdkError;
use crate::runtime::Runtime;

/// Configuration for [`run_app`].
#[derive(Debug, Clone, Default)]
pub struct AppConfig {
    /// Window configuration.
    pub window: WindowConfig,
    /// Engine configuration.
    pub engine: EngineConfig,
    /// Surface present mode and frame latency (default Fifo, latency 2).
    pub present: PresentConfig,
}

struct Host<A: App> {
    app: A,
    engine: Option<Engine>,
    runtime: Option<Runtime<WgpuBackend>>,
    error: Option<SdkError>,
    present: PresentConfig,
    window: Option<PlatformWindow>,
    /// The staged startup while the loading screen shows (`App::setup_slices`).
    staged: Option<crate::load::Staged>,
    /// Frames still to draw with a zero step after a staged setup (`App::warm_up_frames`).
    warm_left: u32,
    /// When the previous redraw ended and how long it took (`SceneState::host_between_ms`).
    last_redraw_end: Option<std::time::Instant>,
    last_redraw_ms: f64,
    #[cfg(feature = "egui-overlay")]
    overlay: crate::overlay::OverlayHost,
}

impl<A: App> Host<A> {
    fn start(&mut self, window: PlatformWindow) -> Result<(), SdkError> {
        let (w, h) = window.inner_size();
        let handle = window.clone();
        let refresh = handle.monitor_refresh_mhz();
        let target: Arc<dyn RenderTarget> = Arc::new(window);
        let backend = WgpuBackend::new_with(target, w, h, &self.present)?;
        engine_diagnostics::tracing::info!(adapter = %backend.adapter_summary(), "gpu adapter");
        engine_diagnostics::crash::set_adapter(&backend.adapter_summary());
        let startup = StartupInfo {
            adapter: backend.adapter_summary(),
            present: Some(backend.present_info().clone()),
            monitor_refresh_mhz: refresh,
        };
        let engine = self
            .engine
            .take()
            .ok_or_else(|| SdkError::App("window_ready called twice".into()))?;
        let mut runtime = Runtime::new(engine, backend)?;
        runtime.set_startup_info(startup);
        if self.app.setup_slices().is_empty() {
            runtime.setup(&mut self.app)?;
        } else {
            // Show the loading screen at once; the slices run from `redraw`.
            self.staged = Some(crate::load::Staged::start(&mut self.app));
            self.warm_left = self.app.warm_up_frames();
            self.runtime = Some(runtime);
            self.window = Some(handle);
            return Ok(());
        }
        self.runtime = Some(runtime);
        self.window = Some(handle);
        for _ in 0..self.app.warm_up_frames() {
            if self.redraw(0.0) == LoopControl::Exit {
                break;
            }
        }
        Ok(())
    }

    fn record(&mut self, e: SdkError) {
        if self.error.is_none() {
            self.error = Some(e);
        }
    }
}

impl<A: App> PlatformHandler for Host<A> {
    fn window_ready(&mut self, window: PlatformWindow) -> Result<(), HandlerError> {
        self.start(window).map_err(|e| Box::new(e) as HandlerError)
    }

    fn input(&mut self, event: InputEvent) {
        if let Some(staged) = self.staged.as_mut() {
            // The app is not set up yet: only the window's own events matter.
            match event {
                InputEvent::CloseRequested => staged.cancel(),
                InputEvent::Resized { width, height } => {
                    if let Some(rt) = self.runtime.as_mut() {
                        rt.backend_mut().resize(width, height);
                    }
                }
                _ => {}
            }
            return;
        }
        #[cfg(feature = "egui-overlay")]
        {
            let scale = self
                .window
                .as_ref()
                .map_or(1.0, |w| w.scale_factor() as f32);
            if self.overlay.push_input(&event, scale) {
                return;
            }
        }
        if let Some(rt) = self.runtime.as_mut() {
            rt.handle_input(&mut self.app, &event);
        }
    }

    fn redraw(&mut self, dt: f64) -> LoopControl {
        let Some(rt) = self.runtime.as_mut() else {
            return LoopControl::Continue;
        };
        if let Some(staged) = self.staged.as_mut() {
            return match staged.step(rt, &mut self.app) {
                Ok(false) => LoopControl::Continue,
                Ok(true) => {
                    self.staged = None;
                    LoopControl::Continue
                }
                Err(e) => {
                    engine_diagnostics::tracing::error!(error = %e, "loading failed");
                    self.record(e);
                    LoopControl::Exit
                }
            };
        }
        let dt = if self.warm_left > 0 {
            self.warm_left -= 1;
            0.0
        } else {
            dt
        };
        let redraw_start = std::time::Instant::now();
        let between = self.last_redraw_end.map_or(0.0, |t| {
            redraw_start.duration_since(t).as_secs_f64() * 1.0e3
        });
        {
            let scene = rt.scene_mut();
            scene.host_between_ms = between;
            scene.host_redraw_ms = self.last_redraw_ms;
            let e = engine_platform::take_event_stats();
            scene.host_events = (e.events, e.total_ms, e.worst_ms, e.worst, e.wait_ms);
        }
        #[cfg(feature = "egui-overlay")]
        let result = {
            let overlay = &mut self.overlay;
            let scale = self
                .window
                .as_ref()
                .map_or(1.0, |w| w.scale_factor() as f32);
            rt.frame_with(&mut self.app, dt, |backend, app| {
                overlay.stage(backend, app, scale, dt);
            })
        };
        #[cfg(not(feature = "egui-overlay"))]
        let result = rt.frame(&mut self.app, dt);
        let end = std::time::Instant::now();
        self.last_redraw_ms = end.duration_since(redraw_start).as_secs_f64() * 1.0e3;
        self.last_redraw_end = Some(end);
        match result {
            Ok(control) => {
                if let (Some(title), Some(window)) = (rt.take_window_title(), self.window.as_ref())
                {
                    window.set_title(&title);
                }
                match control {
                    AppControl::Continue => LoopControl::Continue,
                    AppControl::Exit => LoopControl::Exit,
                }
            }
            Err(e) => {
                engine_diagnostics::tracing::error!(error = %e, "frame failed");
                self.record(e);
                LoopControl::Exit
            }
        }
    }

    fn exiting(&mut self) {
        if let Some(staged) = self.staged.as_mut() {
            staged.cancel();
        }
        if let Some(rt) = self.runtime.as_mut()
            && let Err(e) = rt.shutdown()
        {
            self.record(e);
        }
    }
}

/// Install the crash-report panic hook unless `ARC_CRASH_REPORT=0`; reports go to
/// `ARC_CRASH_DIR` (default `crash-reports`).
fn install_crash_reports() {
    if std::env::var("ARC_CRASH_REPORT").is_ok_and(|v| v == "0") {
        return;
    }
    let dir = std::env::var_os("ARC_CRASH_DIR").map_or_else(|| "crash-reports".into(), Into::into);
    engine_diagnostics::install_crash_hook(engine_diagnostics::CrashConfig {
        app: std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "app".into()),
        version: env!("CARGO_PKG_VERSION").into(),
        dir,
    });
}

/// Open a window and run `app` on the wgpu backend until it exits.
///
/// # Errors
/// Returns the first error from startup, a frame, shutdown or the platform loop.
pub fn run_app<A: App>(app: A, config: AppConfig) -> Result<(), SdkError> {
    let mut engine = Engine::new(config.engine);
    if let Err(e) = engine.install_diagnostics() {
        engine_diagnostics::tracing::warn!(error = %e, "diagnostics already installed");
    }
    install_crash_reports();
    let mut host = Host {
        app,
        engine: Some(engine),
        runtime: None,
        error: None,
        present: config.present,
        window: None,
        staged: None,
        warm_left: 0,
        last_redraw_end: None,
        last_redraw_ms: 0.0,
        #[cfg(feature = "egui-overlay")]
        overlay: crate::overlay::OverlayHost::default(),
    };
    match engine_platform::run(config.window, &mut host) {
        Ok(()) => {}
        Err(PlatformError::Handler(e)) => {
            return Err(match e.downcast::<SdkError>() {
                Ok(sdk) => *sdk,
                Err(other) => SdkError::Platform(PlatformError::Handler(other)),
            });
        }
        Err(e) => return Err(SdkError::Platform(e)),
    }
    match host.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_present_config_is_fifo_two() {
        assert_eq!(AppConfig::default().present, PresentConfig::default());
        assert_eq!(AppConfig::default().present.frame_latency.get(), 2);
    }
}
