//! Backend-generic frame driver shared by `run_app` and headless tests.

use engine_core::{Engine, EnginePhase};
use engine_platform::InputEvent;
use engine_render::{
    CompiledGraph, PipelineDesc, PipelineSet, RenderBackend, RenderError, RenderGraph, ShaderId,
    VertexLayout, extract,
};

use crate::app::{App, AppControl, FrameTimings, Resources, SceneState, StartupInfo};
use crate::error::SdkError;

/// Owns the engine, backend and scene and runs the per-frame path.
///
/// The backend is owned here and is never registered as an engine module.
pub struct Runtime<B: RenderBackend> {
    engine: Engine,
    backend: B,
    scene: SceneState,
    compiled: CompiledGraph,
    pipelines: PipelineSet,
    frame_index: u64,
}

impl<B: RenderBackend> Runtime<B> {
    /// Start the engine (if needed) and create the default pipeline and graph.
    ///
    /// # Errors
    /// Fails if the engine cannot reach `Running` or the backend rejects the pipeline.
    pub fn new(mut engine: Engine, mut backend: B) -> Result<Self, SdkError> {
        if engine.phase() == EnginePhase::Initialize {
            engine.initialize()?;
            engine.load()?;
            engine.start()?;
        }
        if engine.phase() != EnginePhase::Running {
            return Err(SdkError::App("engine not running".into()));
        }
        let mut pipelines = PipelineSet::new();
        let unlit = backend.create_pipeline(&PipelineDesc {
            label: "unlit_vertex_color",
            shader: ShaderId::UnlitVertexColor,
            vertex_layout: VertexLayout::PosColor,
        })?;
        pipelines.insert(VertexLayout::PosColor, unlit);
        let lit = backend.create_pipeline(&PipelineDesc {
            label: "lit_textured",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })?;
        pipelines.insert(VertexLayout::PosNormalUv, lit);
        let lit_morph = backend.create_pipeline(&PipelineDesc {
            label: "lit_textured_morph",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorph,
        })?;
        pipelines.insert(VertexLayout::PosNormalUvMorph, lit_morph);
        let lit_morph_color = backend.create_pipeline(&PipelineDesc {
            label: "lit_color_morph",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorphColor,
        })?;
        pipelines.insert(VertexLayout::PosNormalUvMorphColor, lit_morph_color);
        let compiled = RenderGraph::main_p0()
            .compile()
            .map_err(RenderError::from)?;
        let mut scene = SceneState::new();
        scene.caps = backend.capabilities();
        Ok(Self {
            engine,
            backend,
            scene,
            compiled,
            pipelines,
            frame_index: 0,
        })
    }

    /// Run the app's setup.
    ///
    /// # Errors
    /// Propagates the app's error.
    pub fn setup(&mut self, app: &mut dyn App) -> Result<(), SdkError> {
        app.setup(
            &mut Resources {
                backend: &mut self.backend,
            },
            &mut self.scene,
        )
    }

    /// Deliver one input event (resizes also reach the backend).
    pub fn handle_input(&mut self, app: &mut dyn App, event: &InputEvent) {
        if let InputEvent::Resized { width, height } = *event {
            self.backend.resize(width, height);
        }
        app.input(event, &mut self.scene);
    }

    /// One frame: advance timeline -> update -> engine tick -> gpu_frame -> extract -> graph -> submit.
    ///
    /// # Errors
    /// Propagates engine, math and render errors.
    pub fn frame(&mut self, app: &mut dyn App, dt: f64) -> Result<AppControl, SdkError> {
        self.frame_with(app, dt, |_, _| {})
    }

    /// Like [`Runtime::frame`], but calls `before_submit` with the backend and app right before
    /// the packet is submitted (not called when the frame exits early or the target is empty).
    /// `run_app` uses it to stage the debug overlay.
    ///
    /// # Errors
    /// Propagates engine, math and render errors.
    pub fn frame_with(
        &mut self,
        app: &mut dyn App,
        dt: f64,
        before_submit: impl FnOnce(&mut B, &mut dyn App),
    ) -> Result<AppControl, SdkError> {
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1.0e3;
        // The timeline turns the raw frame delta into the game delta (clamped, scaled, pausable).
        // With the default configuration this is the raw delta unchanged (ADR-0030).
        let dt = self.scene.timeline.advance(dt).game_dt;
        let t = std::time::Instant::now();
        let control = app.update(dt, &mut self.scene);
        let update_ms = ms(t);
        if control == AppControl::Exit {
            return Ok(AppControl::Exit);
        }
        let t = std::time::Instant::now();
        self.engine.tick(dt)?;
        let tick_ms = ms(t);
        let t = std::time::Instant::now();
        app.gpu_frame(
            &mut Resources {
                backend: &mut self.backend,
            },
            &mut self.scene,
        )?;
        let gpu_frame_ms = ms(t);
        let (w, h) = self.backend.size();
        if w == 0 || h == 0 {
            return Ok(AppControl::Continue);
        }
        let span = engine_diagnostics::tracing::info_span!("render_frame");
        let _guard = span.enter();
        self.scene.fog.validate()?;
        let t = std::time::Instant::now();
        let mut scene = extract(
            &self.scene.frames,
            &self.scene.camera,
            w as f32 / h as f32,
            &self.scene.items,
            self.frame_index,
            &self.scene.materials,
            &self.scene.light,
        )?;
        scene.fog = self.scene.fog;
        let extract_ms = ms(t);
        let t = std::time::Instant::now();
        let packet =
            self.compiled
                .build_frame_packet(&scene, &self.pipelines, self.scene.clear_color)?;
        let post = match &self.scene.post {
            Some(p) => {
                p.validate()?;
                let mut p = p.clone();
                p.inv_view_proj = scene.view_proj.inverse();
                p.z_near = self.scene.camera.z_near;
                Some(p)
            }
            None => None,
        };
        let packet_ms = ms(t);
        self.backend.set_post(post.as_ref());
        if self.scene.cull_bounds.len() == self.scene.items.len() {
            self.backend
                .set_cull(self.scene.cull_frame.as_ref(), &self.scene.cull_bounds);
        } else {
            self.backend.set_cull(None, &[]);
        }
        before_submit(&mut self.backend, app);
        let t = std::time::Instant::now();
        self.backend.submit(&packet)?;
        let submit_ms = ms(t);
        self.scene.cull_frame = None;
        self.scene.cull_bounds.clear();
        self.scene.timings = FrameTimings {
            update_ms,
            tick_ms,
            gpu_frame_ms,
            extract_ms,
            packet_ms,
            submit_ms,
            backend: self.backend.timings(),
        };
        self.frame_index += 1;
        Ok(AppControl::Continue)
    }

    /// Shut the engine down.
    ///
    /// # Errors
    /// Propagates lifecycle errors.
    pub fn shutdown(&mut self) -> Result<(), SdkError> {
        self.engine.shutdown()?;
        Ok(())
    }

    /// The backend.
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// The backend, mutably (window resizes, tests).
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// The engine.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Record startup information (adapter, present mode, refresh) before [`Runtime::setup`].
    pub fn set_startup_info(&mut self, info: StartupInfo) {
        self.scene.startup = info;
    }

    /// Take the window title the app requested, if any.
    pub fn take_window_title(&mut self) -> Option<String> {
        self.scene.take_window_title()
    }

    /// The frame timeline: configure the clamp, time scale or fixed step, pause, or single-step.
    pub fn timeline_mut(&mut self) -> &mut engine_core::Timeline {
        &mut self.scene.timeline
    }

    /// The scene.
    pub fn scene(&self) -> &SceneState {
        &self.scene
    }
}
