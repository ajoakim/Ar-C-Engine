//! Backend-generic frame driver shared by `run_app` and headless tests.

use engine_core::{Engine, EnginePhase, UpdateStage};
use engine_math::{FrameRegistry, WorldPos};
use engine_platform::InputEvent;
use engine_render::{
    CompiledGraph, PipelineDesc, PipelineId, PipelineSet, RenderBackend, RenderError, RenderGraph,
    ShaderId, VertexLayout, build_shadow_frame_cached, extract, extract_instances, extract_lights,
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
    /// Pipeline of the instance buckets (lit layout, per-instance model matrices), created on
    /// the first frame that has buckets so apps without instancing pay nothing.
    instanced: Option<PipelineId>,
    instance_models: engine_render::InstanceModelCache,
    frame_index: u64,
    /// Camera position and backend size of the previous frame (post history reprojection).
    prev_camera: Option<(WorldPos, (u32, u32))>,
    prev_view_proj: Option<engine_render::Mat4>,
    shadow_cache: engine_render::ShadowCache,
    local_shadow_cache: engine_render::LocalShadowCache,
}

/// Movement of the camera since the previous frame (subtracted in f64, then cast) and whether
/// temporal history is unusable (first frame, resize, or a position that cannot be compared).
fn camera_motion(
    frames: &FrameRegistry,
    prev: &mut Option<(WorldPos, (u32, u32))>,
    cur: WorldPos,
    size: (u32, u32),
) -> ([f32; 3], bool) {
    let last = prev.replace((cur, size));
    match last {
        Some((p, s)) if s == size => match frames.delta(p, cur) {
            Ok(d) => (d.as_vec3().to_array(), false),
            Err(_) => ([0.0; 3], true),
        },
        _ => ([0.0; 3], true),
    }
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
            double_sided: false,
            label: "unlit_vertex_color",
            shader: ShaderId::UnlitVertexColor,
            vertex_layout: VertexLayout::PosColor,
        })?;
        pipelines.insert(VertexLayout::PosColor, unlit);
        let lit = backend.create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit_textured",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })?;
        pipelines.insert(VertexLayout::PosNormalUv, lit);
        let lit_morph = backend.create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit_textured_morph",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorph,
        })?;
        pipelines.insert(VertexLayout::PosNormalUvMorph, lit_morph);
        let lit_morph_color = backend.create_pipeline(&PipelineDesc {
            double_sided: false,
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
        match std::env::var("ARC_VARS") {
            Ok(text) => scene.vars.apply_env_str(&text),
            Err(std::env::VarError::NotUnicode(_)) => scene
                .vars
                .note_rejected("ARC_VARS", "not valid UTF-8, ignored"),
            Err(std::env::VarError::NotPresent) => {}
        }
        Ok(Self {
            engine,
            backend,
            scene,
            compiled,
            pipelines,
            instanced: None,
            instance_models: engine_render::InstanceModelCache::default(),
            frame_index: 0,
            prev_camera: None,
            prev_view_proj: None,
            shadow_cache: engine_render::ShadowCache::default(),
            local_shadow_cache: engine_render::LocalShadowCache::default(),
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

    /// Run slice `n` of the app's staged setup (see [`App::setup_slices`]).
    ///
    /// # Errors
    /// Propagates the app's error.
    pub fn setup_slice(
        &mut self,
        app: &mut dyn App,
        n: u32,
        loaded: &mut Option<crate::load::Loaded>,
    ) -> Result<(), SdkError> {
        app.setup_slice(
            n,
            loaded,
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
        if self.scene.console.handle(event, &mut self.scene.vars) {
            return;
        }
        self.scene.stage = UpdateStage::Input;
        app.input(event, &mut self.scene);
    }

    /// One frame: advance timeline -> update -> engine tick -> gpu_frame -> extract -> graph -> submit,
    /// then swap the event queues (stage order: ADR-0052).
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
        engine_diagnostics::crash::set_frame(self.frame_index, dt);
        let result = self.run_stages(app, dt, before_submit);
        // One swap per frame on every exit path (early exit, empty target, error): events of
        // this frame become last frame's and last frame's are dropped (ADR-0052).
        self.scene.events.swap();
        self.scene.stage = UpdateStage::Input;
        result
    }

    /// The stages of one frame, in the declared order.
    fn run_stages(
        &mut self,
        app: &mut dyn App,
        dt: f64,
        before_submit: impl FnOnce(&mut B, &mut dyn App),
    ) -> Result<AppControl, SdkError> {
        let ms = |t: std::time::Instant| t.elapsed().as_secs_f64() * 1.0e3;
        // The timeline turns the raw frame delta into the game delta (clamped, scaled, pausable).
        // With the default configuration this is the raw delta unchanged (ADR-0030).
        self.scene.stage = UpdateStage::PreSimulation;
        let dt = self.scene.timeline.advance(dt).game_dt;
        self.scene.stage = UpdateStage::Simulation;
        let t = std::time::Instant::now();
        let control = engine_diagnostics::tracing::info_span!("app_update")
            .in_scope(|| app.update(dt, &mut self.scene));
        let update_ms = ms(t);
        if control == AppControl::Exit {
            return Ok(AppControl::Exit);
        }
        self.scene.stage = UpdateStage::PostSimulation;
        let t = std::time::Instant::now();
        engine_diagnostics::tracing::info_span!("engine_tick").in_scope(|| self.engine.tick(dt))?;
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
        if self.scene.materials.has_double_sided() && !self.pipelines.has_two_sided() {
            // Cull-free twins of the lit pipelines, built once when the first double-sided material
            // appears (a startup cost no other scene pays).
            for (label, layout) in [
                ("lit_textured_two_sided", VertexLayout::PosNormalUv),
                (
                    "lit_textured_morph_two_sided",
                    VertexLayout::PosNormalUvMorph,
                ),
                (
                    "lit_color_morph_two_sided",
                    VertexLayout::PosNormalUvMorphColor,
                ),
            ] {
                let id = self.backend.create_pipeline(&PipelineDesc {
                    label,
                    shader: ShaderId::LitTextured,
                    vertex_layout: layout,
                    double_sided: true,
                })?;
                self.pipelines.insert_two_sided(layout, id);
            }
        }
        self.scene.stage = UpdateStage::Extract;
        let span = engine_diagnostics::tracing::info_span!("render_frame");
        let _guard = span.enter();
        self.scene.fog.validate()?;
        let t = std::time::Instant::now();
        let extract_span = engine_diagnostics::tracing::info_span!("extract").entered();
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
        scene.lights = extract_lights(&self.scene.frames, &self.scene.camera, &self.scene.lights)?;
        drop(extract_span);
        let extract_ms = ms(t);
        let t = std::time::Instant::now();
        self.scene.stage = UpdateStage::Render;
        let packet_span = engine_diagnostics::tracing::info_span!("build_packet").entered();
        let mut packet =
            self.compiled
                .build_frame_packet(&scene, &self.pipelines, self.scene.clear_color)?;
        // Transparent draws leave the packet for the OIT pass; without the HDR chain they stay
        // where they are and draw like opaque ones.
        let mut transparent = Vec::new();
        if self.scene.oit.enabled && self.scene.post.is_some() {
            self.scene.oit.validate()?;
            for pass in &mut packet.passes {
                let (t, o): (Vec<_>, Vec<_>) = std::mem::take(&mut pass.draws)
                    .into_iter()
                    .partition(|d| d.base_color[3] < 1.0 || d.blend);
                pass.draws = o;
                transparent.extend(t);
            }
        }
        let post = match &self.scene.post {
            Some(p) => {
                p.validate()?;
                let mut p = p.clone();
                p.inv_view_proj = scene.view_proj.inverse();
                p.view_proj = scene.view_proj;
                p.z_near = self.scene.camera.z_near;
                // The denoiser needs a new sampling pattern every frame; without it the frame
                // counter stays the app's (0 keeps stills reproducible).
                if let Some(r) = p.ray_tracing.as_mut().filter(|r| r.denoise) {
                    r.frame = self.frame_index as u32;
                }
                (p.camera_motion_m, p.history_reset) = camera_motion(
                    &self.scene.frames,
                    &mut self.prev_camera,
                    self.scene.camera.position,
                    (w, h),
                );
                p.frame_index = self.frame_index;
                p.prev_view_proj = self.prev_view_proj.unwrap_or(scene.view_proj);
                let far = p.taa.is_some_and(|t| {
                    t.cut_distance_m > 0.0
                        && p.camera_motion_m.iter().map(|v| v * v).sum::<f32>().sqrt()
                            > t.cut_distance_m
                });
                p.history_reset |= self.scene.taa_cut || far || self.prev_view_proj.is_none();
                Some(p)
            }
            None => None,
        };
        self.prev_view_proj = Some(scene.view_proj);
        self.scene.taa_cut = false;
        self.backend
            .set_motion(&std::mem::take(&mut self.scene.taa_motion));
        drop(packet_span);
        let packet_ms = ms(t);
        self.backend.set_post(post.as_ref());
        self.backend
            .set_surface_cracks(self.scene.surface_cracks.as_ref());
        let mut labels = std::mem::take(&mut self.scene.labels);
        labels.extend(self.scene.console.labels());
        let text = engine_render::layout_labels(
            &labels,
            &self.scene.frames,
            &self.scene.camera,
            scene.view_proj,
            (w, h),
        )?;
        self.backend.set_text(&text);
        self.backend.set_lights(&scene.lights);
        let shadows = if self.scene.shadows.enabled || self.scene.contact_shadows.enabled {
            Some(build_shadow_frame_cached(
                &mut self.shadow_cache,
                &self.scene.shadows,
                &self.scene.contact_shadows,
                &self.scene.camera,
                self.scene.camera.position.local(),
                w as f32 / h as f32,
                self.scene.light.direction,
                scene.view_proj,
            )?)
        } else {
            None
        };
        self.backend.set_shadows(shadows.as_ref());
        let aspect = w as f32 / h as f32;
        let lighting = engine_render::LightingFrame {
            cluster: if self.scene.clusters.enabled {
                Some(engine_render::ClusterFrame::of(
                    &self.scene.camera,
                    aspect,
                    &self.scene.clusters,
                )?)
            } else {
                None
            },
            probes: match (&self.scene.probes, self.scene.probe_settings.enabled) {
                (Some(v), true) => Some(engine_render::ProbeFrame::of(
                    v,
                    self.scene.camera.position.local(),
                    &self.scene.probe_settings,
                )?),
                _ => None,
            },
            ibl: match (&self.scene.environment, self.scene.ibl.enabled) {
                (Some(e), true) => Some(engine_render::IblFrame::of(e, &self.scene.ibl)?),
                _ => None,
            },
            ao: if self.scene.ao.enabled {
                Some(engine_render::AoFrame::of(
                    &self.scene.camera,
                    aspect,
                    &self.scene.ao,
                )?)
            } else {
                None
            },
            local_shadows: if self.scene.local_shadows.enabled {
                Some(engine_render::build_local_shadow_frame_cached(
                    &mut self.local_shadow_cache,
                    &self.scene.local_shadows,
                    &scene.lights,
                    self.scene.camera.position.local(),
                )?)
            } else {
                None
            },
        };
        self.backend.set_lighting(&lighting);
        self.backend.set_transparent(&transparent, &self.scene.oit);
        // The bounds index every draw of the full list: partitioning transparents out breaks it.
        if self.scene.cull_bounds.len() == self.scene.items.len() && transparent.is_empty() {
            self.backend
                .set_cull(self.scene.cull_frame.as_ref(), &self.scene.cull_bounds);
        } else {
            self.backend.set_cull(None, &[]);
        }
        if self.instanced.is_none() && !self.scene.instances.is_empty() {
            self.instanced = self
                .backend
                .create_pipeline(&PipelineDesc { double_sided: false,
                    label: "lit_instanced",
                    shader: ShaderId::LitInstanced,
                    vertex_layout: VertexLayout::PosNormalUv,
                })
                .inspect_err(|e| {
                    engine_diagnostics::tracing::warn!(error = %e, "instanced pipeline unavailable");
                })
                .ok();
        }
        let t = std::time::Instant::now();
        match self.instanced.filter(|_| !self.scene.instances.is_empty()) {
            Some(pipeline) => {
                let (batches, model_offset) = extract_instances(
                    &self.scene.frames,
                    &self.scene.camera,
                    &self.scene.instances,
                    &self.scene.materials,
                    pipeline,
                    &mut self.instance_models,
                )?;
                let settings = engine_render::InstanceSettings {
                    view_proj: scene.view_proj,
                    model_offset,
                    ..self.scene.instancing
                };
                self.backend.set_instances(&batches, &settings);
            }
            None => self.backend.set_instances(&[], &self.scene.instancing),
        }
        let instances_ms = ms(t);
        before_submit(&mut self.backend, app);
        let t = std::time::Instant::now();
        engine_diagnostics::tracing::info_span!("submit")
            .in_scope(|| self.backend.submit(&packet))?;
        let submit_ms = ms(t);
        self.scene.cull_frame = None;
        self.scene.cull_bounds.clear();
        self.scene.timings = FrameTimings {
            update_ms,
            tick_ms,
            gpu_frame_ms,
            extract_ms,
            instances_ms,
            packet_ms,
            submit_ms,
            backend: self.backend.timings(),
        };
        self.scene.shader_notes = self.backend.shader_notes();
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

    /// The update stage being run (`Input` between frames).
    pub fn stage(&self) -> UpdateStage {
        self.scene.stage
    }

    /// The frame timeline: configure the clamp, time scale or fixed step, pause, or single-step.
    pub fn timeline_mut(&mut self) -> &mut engine_core::Timeline {
        &mut self.scene.timeline
    }

    /// The scene.
    pub fn scene(&self) -> &SceneState {
        &self.scene
    }

    /// The scene, mutable (for example to run a variable console command between frames).
    pub fn scene_mut(&mut self) -> &mut SceneState {
        &mut self.scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_math::DVec3;

    #[test]
    fn camera_motion_is_an_f64_difference_and_resets_on_first_frame_and_resize() {
        let frames = FrameRegistry::new();
        let at =
            |x: f64, y: f64, z: f64| WorldPos::new(frames.root(), DVec3::new(x, y, z)).unwrap();
        let mut prev = None;
        let a = at(6.4e6 + 0.1, 0.0, 0.0);
        assert_eq!(
            camera_motion(&frames, &mut prev, a, (64, 64)),
            ([0.0; 3], true)
        );
        let b = at(6.4e6 + 0.1 + 1000.25, 0.0, -3.5);
        let (m, reset) = camera_motion(&frames, &mut prev, b, (64, 64));
        assert!(!reset);
        assert!(
            (m[0] - 1000.25).abs() < 1e-3 && m[1] == 0.0 && (m[2] + 3.5).abs() < 1e-3,
            "{m:?}"
        );
        assert!(
            camera_motion(&frames, &mut prev, b, (32, 32)).1,
            "resize resets"
        );
        assert!(!camera_motion(&frames, &mut prev, b, (32, 32)).1);
    }
}
