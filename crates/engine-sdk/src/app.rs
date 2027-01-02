//! The application-facing trait and scene state.

use engine_math::{FrameRegistry, WorldPos};
use engine_platform::InputEvent;
use engine_render::{
    BufferDesc, BufferUsage, Camera, DirectionalLight, DistanceFog, IndexBufferHandle, Material,
    MaterialId, MaterialTable, MeshHandle, PostSettings, RenderBackend, RenderError, RenderItem,
    TextureDesc, TextureId, VertexLayout, VertexPosColor, VertexPosNormalUv,
    VertexPosNormalUvMorph, VertexPosNormalUvMorphColor, encode_indices,
    encode_lit_morph_color_vertices, encode_lit_morph_vertices, encode_lit_vertices,
    encode_vertices, validate_indices,
};

use engine_render_wgpu::PresentInfo;

use crate::error::SdkError;

/// What the app wants the loop to do after an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppControl {
    /// Keep running.
    Continue,
    /// Stop the loop.
    Exit,
}

/// Information about the GPU and presentation, filled by the host before `App::setup`.
/// Strings only, so apps need no GPU or windowing types. Headless runs keep the default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StartupInfo {
    /// Adapter description ("name (backend)"), empty when unknown.
    pub adapter: String,
    /// Present mode and frame latency configuration.
    pub present: Option<PresentInfo>,
    /// Monitor refresh rate in millihertz, when the platform reports it.
    pub monitor_refresh_mhz: Option<u32>,
}

/// CPU time per stage of the previous frame (milliseconds) plus the backend's own stage timings
/// and GPU pass times. Written by the runtime after each frame; read by apps for telemetry.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameTimings {
    /// `App::update` (simulation, camera, terrain prepare).
    pub update_ms: f64,
    /// `Engine::tick`.
    pub tick_ms: f64,
    /// `App::gpu_frame` (resource uploads, draw list).
    pub gpu_frame_ms: f64,
    /// Scene extraction (culling, matrices per item).
    pub extract_ms: f64,
    /// Frame packet build from the render graph.
    pub packet_ms: f64,
    /// Camera-relative extraction of the instance buckets and their upload and cull set-up
    /// (`RenderBackend::set_instances`).
    pub instances_ms: f64,
    /// `RenderBackend::submit` including present.
    pub submit_ms: f64,
    /// Backend stage timings and newest GPU pass timings.
    pub backend: engine_render::BackendTimings,
}

/// Mutable scene owned by the runtime and edited by the app.
#[derive(Debug, Clone)]
pub struct SceneState {
    /// Coordinate frames.
    pub frames: FrameRegistry,
    /// The camera.
    pub camera: Camera,
    /// Items to draw.
    pub items: Vec<RenderItem>,
    /// Clear color.
    pub clear_color: [f32; 4],
    /// Material table (id 0 is the default material).
    pub materials: MaterialTable,
    /// The directional light.
    pub light: DirectionalLight,
    /// World-fixed cracked-surface detail of the lit draws (`None`, the default, draws none).
    pub surface_cracks: Option<engine_render::SurfaceCracks>,
    /// Extra lights (directional, point, spot; at most `MAX_POOL_LIGHTS`) in addition to `light`, the
    /// primary sun that casts shadows. Empty by default.
    pub lights: Vec<engine_render::Light>,
    /// Clustered culling of the point and spot lights (off by default: with more than 16 lights the
    /// shader loops over all of them).
    pub clusters: engine_render::ClusterSettings,
    /// Shadows of the most important point and spot lights (off by default).
    pub local_shadows: engine_render::LocalShadowSettings,
    /// Ambient occlusion of the lit colour (off by default; Phase 26).
    pub ao: engine_render::AoSettings,
    /// Weighted blended order-independent transparency of draws with a base-colour alpha below 1
    /// (off by default; needs `post`; Phase 27).
    pub oit: engine_render::OitSettings,
    /// Set to true for one frame when the view jumps (a camera cut, a teleport): TAA drops its
    /// history for that frame. The runtime clears it (Phase 27).
    pub taa_cut: bool,
    /// Text labels for the next frame: screen-space or anchored to a world point (billboards),
    /// drawn over the finished image (ADR-0096). The runtime takes them when it submits the frame,
    /// so an app pushes the ones it wants every frame.
    pub labels: Vec<engine_render::Label>,
    /// The text console (`` ` `` toggles it); the runtime feeds it input and draws it (ADR-0097).
    pub console: crate::Console,
    /// Draws of the first pass that moved by themselves since the last frame, so TAA gives them
    /// their own motion vectors. Cleared by the runtime after each frame.
    pub taa_motion: Vec<engine_render::DrawMotion>,
    /// Baked irradiance volume (used in place of the constant ambient when `probe_settings`
    /// enables it; Phase 26).
    pub probes: Option<engine_render::ProbeVolume>,
    /// Switch for `probes`.
    pub probe_settings: engine_render::ProbeSettings,
    /// Image-based lighting environment (diffuse irradiance and prefiltered specular; ADR-0101).
    /// Used in place of the constant ambient when `ibl.enabled`; a baked probe volume, when also
    /// enabled, still wins for the diffuse term.
    pub environment: Option<std::sync::Arc<engine_render::Environment>>,
    /// Switch and intensity for `environment`.
    pub ibl: engine_render::IblSettings,
    /// Cascaded shadows of the primary sun `light` (off by default).
    pub shadows: engine_render::ShadowSettings,
    /// Screen-space contact shadows toward the primary sun (off by default).
    pub contact_shadows: engine_render::ContactShadowSettings,
    /// Distance fog (density 0, the default, disables it).
    pub fog: DistanceFog,
    /// Post-processing (HDR scene, sky and space composite, bloom, tone mapping); `None`, the
    /// default, renders straight to the target as before.
    pub post: Option<PostSettings>,
    /// Startup information (adapter, present mode, refresh), set by the host.
    pub startup: StartupInfo,
    /// Window title requested by the app; the host applies it after the frame and clears it.
    pub window_title: Option<String>,
    /// Stage timings of the previous frame (zero before the first frame completes).
    pub timings: FrameTimings,
    /// Wall time between the end of the previous redraw and the start of this one: the platform
    /// loop, window events and the compositor (set by the host before the frame; ADR-0158).
    pub host_between_ms: f64,
    /// Wall time of the previous whole redraw (the runtime frame, the overlay and the title).
    pub host_redraw_ms: f64,
    /// Window events handled since the previous redraw: count, handler time, the slowest and what
    /// it was, and the time of the redraw request (platform loop; ADR-0158).
    pub host_events: (u32, f64, f64, String, f64),
    /// The frame timeline (ADR-0030). The runtime advances it once per frame before
    /// [`App::update`]; `update`'s `dt` is its game delta. Apps read fixed ticks, alpha and the
    /// paused flag from `timeline.last()` and may pause, step or rescale it (typically from input).
    pub timeline: engine_core::Timeline,
    /// Typed per-frame event queues (ADR-0052). Send from any callback, read with an
    /// `EventCursor` once per frame; the runtime swaps them once at the end of each frame.
    pub events: engine_core::Events,
    /// The update stage the runtime is in (`Input` outside a frame). Set before each callback.
    pub stage: engine_core::UpdateStage,
    /// What the GPU backend can do, negotiated when the runtime was created (all false for
    /// backends without compute). Apps choose their GPU or CPU path from it.
    pub caps: engine_render::GpuCapabilities,
    /// Culling inputs of this frame: when the app has NOT culled `items` itself it may put one
    /// bound per item here (index aligned) plus the frame data; a backend that can run the kernel
    /// skips the culled draws on the GPU. Cleared by the runtime after each frame.
    pub cull_frame: Option<engine_render::CullFrame>,
    /// See `cull_frame`.
    pub cull_bounds: Vec<engine_render::CullBound>,
    /// Instance buckets to draw this frame (many copies of one mesh per batch, one draw per
    /// bucket). Kept between frames: the app edits or clears them. Empty by default.
    pub instances: Vec<engine_render::InstanceBatch>,
    /// How the buckets are drawn (CPU or GPU cull, distance limit, occlusion; all off by
    /// default). `view_proj` is filled by the runtime each frame.
    pub instancing: engine_render::InstanceSettings,
    /// Runtime variables (ADR-0056). `Runtime::new` applies the `ARC_VARS` override string; modules
    /// register their variables in setup.
    pub vars: engine_core::Vars,
    /// Lines describing shader files whose last hot-reload edit failed (`ARC_SHADER_RELOAD`,
    /// ADR-0057), refreshed each frame; empty normally. Apps add them with
    /// `DiagnosticsSnapshot::note`.
    pub shader_notes: Vec<String>,
}

impl SceneState {
    /// Scene with the camera at the root origin and a dark blue clear color.
    pub fn new() -> Self {
        let frames = FrameRegistry::new();
        let origin = WorldPos::from_xyz(frames.root(), 0.0, 0.0, 0.0)
            .expect("origin is finite and root frame exists");
        Self {
            frames,
            camera: Camera::new(origin),
            items: Vec::new(),
            clear_color: [0.02, 0.02, 0.05, 1.0],
            materials: MaterialTable::new(),
            light: DirectionalLight::default(),
            surface_cracks: None,
            lights: Vec::new(),
            clusters: engine_render::ClusterSettings::default(),
            local_shadows: engine_render::LocalShadowSettings::default(),
            ao: engine_render::AoSettings::default(),
            oit: engine_render::OitSettings::default(),
            taa_cut: false,
            taa_motion: Vec::new(),
            labels: Vec::new(),
            console: crate::Console::default(),
            probes: None,
            probe_settings: engine_render::ProbeSettings::default(),
            environment: None,
            ibl: engine_render::IblSettings::default(),
            shadows: engine_render::ShadowSettings::default(),
            contact_shadows: engine_render::ContactShadowSettings::default(),
            fog: DistanceFog::default(),
            post: None,
            startup: StartupInfo::default(),
            window_title: None,
            timings: FrameTimings::default(),
            host_between_ms: 0.0,
            host_redraw_ms: 0.0,
            host_events: (0, 0.0, 0.0, String::new(), 0.0),
            timeline: engine_core::Timeline::default(),
            events: engine_core::Events::new(),
            stage: engine_core::UpdateStage::Input,
            caps: engine_render::GpuCapabilities::default(),
            cull_frame: None,
            cull_bounds: Vec::new(),
            instances: Vec::new(),
            instancing: engine_render::InstanceSettings::default(),
            vars: engine_core::Vars::new(),
            shader_notes: Vec::new(),
        }
    }

    /// Take the pending window title (once); `None` when nothing was requested.
    pub fn take_window_title(&mut self) -> Option<String> {
        self.window_title.take()
    }

    /// Add a material.
    ///
    /// # Errors
    /// Returns an error when the material has non-finite values or the table is full.
    pub fn add_material(&mut self, material: Material) -> Result<MaterialId, SdkError> {
        Ok(self.materials.add(material)?)
    }
}

impl Default for SceneState {
    fn default() -> Self {
        Self::new()
    }
}

/// GPU resource creation and destruction, available during setup and in [`App::gpu_frame`].
pub struct Resources<'a> {
    pub(crate) backend: &'a mut dyn RenderBackend,
}

impl Resources<'_> {
    /// Upload a vertex mesh.
    ///
    /// # Errors
    /// Returns an error when the mesh is empty, too large or the backend rejects it.
    pub fn create_mesh(
        &mut self,
        label: &'static str,
        vertices: &[VertexPosColor],
    ) -> Result<MeshHandle, SdkError> {
        let Ok(vertex_count) = u32::try_from(vertices.len()) else {
            return Err(SdkError::App("mesh has too many vertices".into()));
        };
        let bytes = encode_vertices(vertices);
        let vertex_buffer = self.backend.create_buffer(
            &BufferDesc {
                label,
                usage: BufferUsage::Vertex,
            },
            &bytes,
        )?;
        Ok(MeshHandle::new(
            VertexLayout::PosColor,
            vertex_buffer,
            vertex_count,
        ))
    }

    /// Upload an indexed lit mesh (position, normal, uv; u32 indices).
    ///
    /// # Errors
    /// Returns an error when the mesh is empty, indices are out of range, or the backend
    /// rejects an upload. No buffer is leaked on failure.
    pub fn create_lit_mesh(
        &mut self,
        label: &'static str,
        vertices: &[VertexPosNormalUv],
        indices: &[u32],
    ) -> Result<MeshHandle, SdkError> {
        let Ok(vertex_count) = u32::try_from(vertices.len()) else {
            return Err(SdkError::App("mesh has too many vertices".into()));
        };
        let Ok(index_count) = u32::try_from(indices.len()) else {
            return Err(SdkError::App("mesh has too many indices".into()));
        };
        if vertices.is_empty() {
            return Err(RenderError::EmptyMesh.into());
        }
        validate_indices(indices, vertex_count)?;
        let vertex_buffer = self.backend.create_buffer(
            &BufferDesc {
                label,
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(vertices),
        )?;
        let index_buffer = match self.backend.create_buffer(
            &BufferDesc {
                label,
                usage: BufferUsage::Index,
            },
            &encode_indices(indices),
        ) {
            Ok(id) => id,
            Err(e) => {
                let _ = self.backend.destroy_buffer(vertex_buffer);
                return Err(e.into());
            }
        };
        let (centre, radius) = engine_render::bounding_sphere(vertices.iter().map(|v| v.position));
        self.backend
            .set_mesh_bounds(vertex_buffer, centre.to_array(), radius);
        Ok(
            MeshHandle::new(VertexLayout::PosNormalUv, vertex_buffer, vertex_count)
                .with_indices(index_buffer, index_count),
        )
    }

    /// Upload a static u32 index buffer that several meshes can draw ranges of.
    ///
    /// # Errors
    /// Returns an error when the list is empty, its length is not a multiple of 3, it is
    /// too large, or the backend rejects the upload.
    pub fn create_index_buffer(
        &mut self,
        label: &'static str,
        indices: &[u32],
    ) -> Result<IndexBufferHandle, SdkError> {
        let Ok(count) = u32::try_from(indices.len()) else {
            return Err(SdkError::App("index buffer has too many indices".into()));
        };
        if indices.is_empty() || !indices.len().is_multiple_of(3) {
            return Err(RenderError::InvalidIndices(
                "index count must be a positive multiple of 3",
            )
            .into());
        }
        let max_index = indices.iter().copied().max().unwrap_or(0);
        let buffer = self.backend.create_buffer(
            &BufferDesc {
                label,
                usage: BufferUsage::Index,
            },
            &encode_indices(indices),
        )?;
        Ok(IndexBufferHandle {
            buffer,
            count,
            max_index,
        })
    }

    /// Upload a lit vertex buffer without indices (draw it with
    /// `MeshHandle::with_index_range` and a shared index buffer).
    ///
    /// # Errors
    /// Returns an error when the list is empty, too large, or the backend rejects it.
    pub fn create_lit_vertices(
        &mut self,
        label: &'static str,
        vertices: &[VertexPosNormalUv],
    ) -> Result<MeshHandle, SdkError> {
        let Ok(vertex_count) = u32::try_from(vertices.len()) else {
            return Err(SdkError::App("mesh has too many vertices".into()));
        };
        if vertices.is_empty() {
            return Err(RenderError::EmptyMesh.into());
        }
        let vertex_buffer = self.backend.create_buffer(
            &BufferDesc {
                label,
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(vertices),
        )?;
        Ok(MeshHandle::new(
            VertexLayout::PosNormalUv,
            vertex_buffer,
            vertex_count,
        ))
    }

    /// Create a mesh of morph vertices (vertex buffer only; attach indices with
    /// [`MeshHandle::with_indices`] or [`MeshHandle::with_index_range`]).
    ///
    /// # Errors
    /// Returns an error when the list is empty, too large, or the backend rejects it.
    pub fn create_lit_morph_vertices(
        &mut self,
        label: &'static str,
        vertices: &[VertexPosNormalUvMorph],
    ) -> Result<MeshHandle, SdkError> {
        let Ok(vertex_count) = u32::try_from(vertices.len()) else {
            return Err(SdkError::App("mesh has too many vertices".into()));
        };
        if vertices.is_empty() {
            return Err(RenderError::EmptyMesh.into());
        }
        let vertex_buffer = self.backend.create_buffer(
            &BufferDesc {
                label,
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_vertices(vertices),
        )?;
        Ok(MeshHandle::new(
            VertexLayout::PosNormalUvMorph,
            vertex_buffer,
            vertex_count,
        ))
    }

    /// Create a mesh of colour morph vertices (see [`VertexLayout::PosNormalUvMorphColor`]);
    /// vertex buffer only, like [`Resources::create_lit_morph_vertices`].
    ///
    /// # Errors
    /// Returns an error when the list is empty, too large, or the backend rejects it.
    pub fn create_lit_morph_color_vertices(
        &mut self,
        label: &'static str,
        vertices: &[VertexPosNormalUvMorphColor],
    ) -> Result<MeshHandle, SdkError> {
        let Ok(vertex_count) = u32::try_from(vertices.len()) else {
            return Err(SdkError::App("mesh has too many vertices".into()));
        };
        if vertices.is_empty() {
            return Err(RenderError::EmptyMesh.into());
        }
        let vertex_buffer = self.backend.create_buffer(
            &BufferDesc {
                label,
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_color_vertices(vertices),
        )?;
        Ok(MeshHandle::new(
            VertexLayout::PosNormalUvMorphColor,
            vertex_buffer,
            vertex_count,
        ))
    }

    /// Destroy a shared index buffer. Meshes still drawing ranges of it become invalid.
    ///
    /// # Errors
    /// Returns an error when the buffer is unknown (e.g. double destroy).
    pub fn destroy_index_buffer(&mut self, ib: IndexBufferHandle) -> Result<(), SdkError> {
        Ok(self.backend.destroy_buffer(ib.buffer)?)
    }

    /// The kept-output compute surface of the backend (streaming stages), or `None` when the
    /// backend has no compute (the null backend, `ARC_GPU_CAPS=none`): the CPU path stays.
    pub fn compute_host(&mut self) -> Option<&mut dyn engine_render::ComputeHost> {
        self.backend.compute_host()
    }

    /// Destroy the vertex buffer and, if present and not shared, the index buffer of `mesh`.
    /// Shared index buffers are owned by the app (see [`Resources::destroy_index_buffer`]).
    /// Both destroys are attempted; the first error is returned.
    ///
    /// # Errors
    /// Returns an error when the backend does not know a buffer (e.g. double destroy).
    pub fn destroy_mesh(&mut self, mesh: MeshHandle) -> Result<(), SdkError> {
        let first = self.backend.destroy_buffer(mesh.vertex_buffer);
        let second = match mesh.index {
            Some(ix) if !ix.shared => self.backend.destroy_buffer(ix.buffer),
            _ => Ok(()),
        };
        first?;
        second?;
        Ok(())
    }

    /// Create a PBR surface material (ADR-0080): the returned id goes into
    /// `Material::base_color_texture`; the lit shader shades it with GGX specular, an optional
    /// clear coat, normal and occlusion-roughness-metallic maps and a hemispheric environment
    /// reflection (CPU twin: `engine_render::pbr_shade`).
    ///
    /// # Errors
    /// Returns an error when a map has a bad size or data length, a factor is negative or not
    /// finite, or the backend has no PBR support.
    pub fn create_pbr_material(
        &mut self,
        desc: &engine_render::PbrMaterialDesc<'_>,
    ) -> Result<TextureId, SdkError> {
        Ok(self.backend.create_pbr_material(desc)?)
    }

    /// Upload an RGBA8 (sRGB) texture of width*height*4 bytes.
    ///
    /// # Errors
    /// Returns an error when dimensions or data length are invalid.
    pub fn create_texture(
        &mut self,
        label: &'static str,
        width: u32,
        height: u32,
        rgba8: &[u8],
    ) -> Result<TextureId, SdkError> {
        Ok(self.backend.create_texture(
            &TextureDesc {
                label,
                width,
                height,
            },
            rgba8,
        )?)
    }
}

/// An application driven by the SDK runtime.
pub trait App {
    /// Create GPU resources and populate the scene.
    ///
    /// # Errors
    /// Any error aborts startup.
    fn setup(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError>;

    /// Opt in to the loading screen (v1.44, ADR-0157): the names of the slices `run_app` sets the
    /// app up in. When this is not empty the window opens at once, shows a loading screen and
    /// keeps handling events; each slice is one [`App::setup_slice`] call between event rounds, so
    /// make no slice longer than you want the window to be unresponsive. Default: empty, and
    /// [`App::setup`] runs before the window shows, as before.
    fn setup_slices(&self) -> &'static [&'static str] {
        &[]
    }

    /// CPU-only work to run on a worker thread while the loading screen shows (it must touch no GPU
    /// object); its result reaches every [`App::setup_slice`]. Used only with [`App::setup_slices`].
    fn load_cpu(&mut self) -> Option<crate::load::LoadJob> {
        None
    }

    /// Slice `n` of the setup (render thread: GPU uploads, pipeline builds). `loaded` is what the
    /// worker returned (`None` without a job). The default runs [`App::setup`] as slice 0.
    ///
    /// # Errors
    /// Any error aborts startup.
    fn setup_slice(
        &mut self,
        _n: u32,
        _loaded: &mut Option<crate::load::Loaded>,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        self.setup(resources, scene)
    }

    /// Frames `run_app` draws with a zero time step right after [`App::setup`], before the first
    /// event of the window loop (v1.41, ADR-0154): the lazily built render pipelines are made
    /// then, not in the first frame the user sees. Default 0 (the first frame builds them).
    fn warm_up_frames(&self) -> u32 {
        0
    }

    /// Handle one input event.
    fn input(&mut self, _event: &InputEvent, _scene: &mut SceneState) {}

    /// Advance the app by `dt` seconds.
    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl;

    /// Called once per frame after [`App::update`] (and the engine tick), before extraction,
    /// with GPU resource access. Use it to upload or free resources produced at runtime
    /// (e.g. streamed meshes). Default: no-op.
    ///
    /// # Errors
    /// Any error aborts the frame and is returned from `Runtime::frame`.
    fn gpu_frame(
        &mut self,
        _resources: &mut Resources<'_>,
        _scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        Ok(())
    }

    /// Debug overlay hand-off (feature `egui-overlay`): called once per frame after
    /// [`App::update`], just before submit. Return the snapshot to draw as a read-only overlay, or
    /// `None` to draw nothing. The SDK owns the egui context and the painter; the app never names
    /// egui or GPU types. Default: `None`.
    #[cfg(feature = "egui-overlay")]
    fn overlay_frame(&mut self) -> Option<engine_diagnostics::DiagnosticsSnapshot> {
        None
    }

    /// Interactive settings hand-off (feature `egui-overlay`): `Some(items)` while the app's
    /// settings menu is open, built fresh each frame from app state. The app owns the open or
    /// closed state (the SDK recreates its egui context when the renderer is rebuilt). Default:
    /// `None`.
    #[cfg(feature = "egui-overlay")]
    fn settings_menu(&mut self) -> Option<Vec<engine_diagnostics::SettingItem>> {
        None
    }

    /// The user changed the items named by `changed` (ids) in `items` this frame. Default: ignore.
    #[cfg(feature = "egui-overlay")]
    fn settings_changed(
        &mut self,
        _items: &[engine_diagnostics::SettingItem],
        _changed: &[&'static str],
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::NullBackend;

    #[test]
    fn scene_defaults_and_title_take_once() {
        let mut s = SceneState::new();
        assert_eq!(s.window_title, None);
        assert_eq!(s.startup, StartupInfo::default());
        assert!(s.startup.adapter.is_empty());
        assert_eq!(s.startup.monitor_refresh_mhz, None);
        s.window_title = Some("a".into());
        s.window_title = Some("b".into());
        assert_eq!(s.take_window_title().as_deref(), Some("b"));
        assert_eq!(s.take_window_title(), None);
    }

    fn vtx() -> [VertexPosNormalUv; 3] {
        let v = VertexPosNormalUv {
            position: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
        };
        [v, v, v]
    }

    #[test]
    fn lit_mesh_ok() {
        let mut b = NullBackend::new();
        let m = Resources { backend: &mut b }
            .create_lit_mesh("m", &vtx(), &[0, 1, 2])
            .unwrap();
        assert_eq!(m.layout, VertexLayout::PosNormalUv);
        assert_eq!(m.index.unwrap().count, 3);
        assert_eq!(b.buffer_count(), 2);
    }

    #[test]
    fn lit_mesh_bad_index_leaks_nothing() {
        let mut b = NullBackend::new();
        let err = Resources { backend: &mut b }
            .create_lit_mesh("m", &vtx(), &[0, 1, 3])
            .unwrap_err();
        assert!(matches!(
            err,
            SdkError::Render(RenderError::InvalidIndices(_))
        ));
        assert_eq!(b.buffer_count(), 0);
        let err = Resources { backend: &mut b }
            .create_lit_mesh("m", &[], &[])
            .unwrap_err();
        assert!(matches!(err, SdkError::Render(_)));
    }

    #[test]
    fn texture_ok_and_bad_length() {
        let mut b = NullBackend::new();
        let t = Resources { backend: &mut b }
            .create_texture("t", 2, 2, &[255; 16])
            .unwrap();
        assert!(t.raw() >= 3);
        let err = Resources { backend: &mut b }
            .create_texture("t", 2, 2, &[255; 15])
            .unwrap_err();
        assert!(matches!(
            err,
            SdkError::Render(RenderError::InvalidTexture(_))
        ));
    }

    #[test]
    fn scene_materials_and_light() {
        let mut s = SceneState::new();
        assert_eq!(s.light, DirectionalLight::default());
        let id = s.add_material(Material::default()).unwrap();
        assert_eq!(id.raw(), 1);
        let bad = Material {
            base_color: [f32::NAN; 4],
            base_color_texture: None,
            ..Material::default()
        };
        assert!(s.add_material(bad).is_err());
    }
}
