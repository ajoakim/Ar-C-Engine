//! `WgpuBackend`: the wgpu implementation of the engine `RenderBackend` trait.

use crate::frame_counters::QueueCounted as _;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use engine_render::{
    BackendTimings, BufferDesc, BufferId, BufferUsage, CullBound, CullFrame, DrawCommand,
    ExtractedBatch, ExtractedLight, FramePacket, GpuCapabilities, GpuPassTimings, InstanceSettings,
    LightingFrame, MAX_DRAWS_PER_FRAME, MAX_LIGHTS, PipelineDesc, PipelineId, PostSettings,
    RenderBackend, RenderError, RenderTarget, ResourceTable, ShaderId, ShadowFrame, TextureDesc,
    TextureId,
};
use wgpu::util::DeviceExt;

use crate::caps::{CapPolicy, negotiate};
use crate::compute::{
    AsyncReadback, BufferPool, CullRun, GpuCuller, INDIRECT_ARGS_BYTES, KernelCache,
};
use crate::frame_graph::{self, FrameFlags, FrameGraph, InstPlan};
use crate::gpu_timing::{MAX_TIMED_PASSES, PassTs, Stamps, TsRing, ticks_ms};
use crate::instancing::{InstFrame, Instancer};
use crate::lighting::{
    ClusterCuller, ExtUniform, LightingBuffers, MODE_POOL, MODE_UNIFORM, light_gpu, pool_order,
};
use crate::pipeline::{
    BindGroupLayouts, DEPTH_FORMAT, DRAW_UNIFORM_BYTES, DRAW_UNIFORM_STRIDE, DrawUniform,
    FRAME_UNIFORM_BYTES, FrameUniform, LIGHTS_UNIFORM_BYTES, LightsUniform, RenderSources,
    SHADOW_UNIFORM_BYTES, ShadowUniform, create_bind_group_layouts, create_render_pipeline,
    draw_uniform_offset, uniform_buffer_size, uses_texture,
};
use crate::post::{HDR_FORMAT, PostChain, PostCtx, PostPlan};
use crate::present::{PresentConfig, PresentInfo, resolve_present_mode};
use crate::shadow::{CASCADE_STRIDE, CasterKind, ContactState, ContactUniform, ShadowState};
use crate::target::Target;
use crate::tile_decode::TileDecodeRun;

fn glam_vec3(x: f32, y: f32) -> engine_render::Mat4 {
    // A translation helper without importing glam into this crate's public surface.
    engine_render::Mat4::from_cols_array(&[
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, 0.0, 1.0,
    ])
}

/// Round to the nearest half float (ties away from zero; overflow to infinity).
fn f32_to_f16(v: f32) -> u16 {
    let b = v.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x007f_ffff;
    if exp == 255 {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let ne = exp - 127 + 15;
    if ne >= 31 {
        return sign | 0x7c00;
    }
    if ne <= 0 {
        if ne < -10 {
            return sign;
        }
        let m = (man | 0x0080_0000) >> (1 - ne);
        return sign | ((m + 0x1000) >> 13) as u16;
    }
    // A carry out of the mantissa increments the exponent, which is the correct rounding.
    sign | (((ne as u32) << 10) + ((man + 0x1000) >> 13)) as u16
}

/// Decode an IEEE half-precision float.
fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let frac = f32::from(h & 0x3ff);
    match exp {
        0 => sign * frac * 2.0f32.powi(-24),
        31 => {
            if frac == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => sign * (1.0 + frac / 1024.0) * 2.0f32.powi(exp - 15),
    }
}

/// Transmittance and multiple-scattering tables read back as rgba f32 texels.
pub type AtmosphereTables = (Vec<[f32; 4]>, Vec<[f32; 4]>);

fn backend_err(e: impl std::fmt::Display) -> RenderError {
    RenderError::Backend(e.to_string())
}

/// First asynchronous GPU error (uncaptured validation/OOM error or device loss), reported by
/// the next `submit` instead of wgpu's default panic.
/// One software device at a time (Phase 81, ADR-0098). WARP (`d3d10warp.dll`) corrupts memory on its
/// own worker threads, with an access violation, when two devices of one process render at the same
/// time (reproduced in about 3 of 100 cold launches of a test that renders on four threads). A
/// software backend therefore holds this gate from creation to drop; a thread that already holds it
/// (a test comparing two software backends) passes through, other threads wait.
static SOFTWARE_GATE: (
    Mutex<(Option<std::thread::ThreadId>, usize)>,
    std::sync::Condvar,
) = (Mutex::new((None, 0)), std::sync::Condvar::new());

pub(crate) struct SoftwareGate;

impl SoftwareGate {
    pub(crate) fn enter() -> Self {
        let me = std::thread::current().id();
        let mut st = SOFTWARE_GATE
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while st.1 > 0 && st.0 != Some(me) {
            st = SOFTWARE_GATE
                .1
                .wait(st)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *st = (Some(me), st.1 + 1);
        Self
    }
}

impl Drop for SoftwareGate {
    fn drop(&mut self) {
        let mut st = SOFTWARE_GATE
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.1 -= 1;
        if st.1 == 0 {
            st.0 = None;
            SOFTWARE_GATE.1.notify_all();
        }
    }
}

type ErrorSlot = Arc<Mutex<Option<RenderError>>>;

fn store_error(slot: &ErrorSlot, err: RenderError) {
    tracing::error!(error = %err, "wgpu asynchronous error");
    if let Ok(mut g) = slot.lock()
        && g.is_none()
    {
        *g = Some(err);
    }
}

type TexView = (wgpu::Texture, wgpu::TextureView);

/// A pipeline in the display format plus, built on first use, one in the HDR scene format.
struct PipelineEntry {
    desc: PipelineDesc,
    textured: bool,
    ldr: wgpu::RenderPipeline,
    hdr: Option<wgpu::RenderPipeline>,
}

/// Rebuilds the table pipelines whose shader is the file text `old` with `new` (ADR-0065). Every
/// affected pipeline (LDR and, where built, HDR) is built inside one validation error scope and
/// swapped together only if all pass, so a bad edit leaves every old pipeline in place. Returns how
/// many pipelines were swapped; `Ok(0)` when no table shader is that file.
fn reload_render_pipelines(
    device: &wgpu::Device,
    pipelines: &mut HashMap<PipelineId, PipelineEntry>,
    src: &mut RenderSources,
    color_format: wgpu::TextureFormat,
    layouts: &BindGroupLayouts,
    old: &str,
    new: &str,
) -> Result<usize, String> {
    let shaders = [ShaderId::UnlitVertexColor, ShaderId::LitTextured];
    let hit: Vec<ShaderId> = shaders.into_iter().filter(|s| src.is(*s, old)).collect();
    if hit.is_empty() {
        return Ok(0);
    }
    crate::shader_reload::validate_wgsl(new)?;
    let mut next = src.clone();
    for s in &hit {
        next.set(*s, new);
    }
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut built = Vec::new();
    let mut failed = None;
    for (id, e) in pipelines.iter() {
        // LitInstanced shares the lit file.
        let shader = if e.desc.shader == ShaderId::LitInstanced {
            ShaderId::LitTextured
        } else {
            e.desc.shader
        };
        if !hit.contains(&shader) {
            continue;
        }
        let ldr = create_render_pipeline(device, &e.desc, color_format, layouts, &next);
        let hdr = e
            .hdr
            .as_ref()
            .map(|_| create_render_pipeline(device, &e.desc, HDR_FORMAT, layouts, &next))
            .transpose();
        match (ldr, hdr) {
            (Ok(l), Ok(h)) => built.push((*id, l, h)),
            (Err(e), _) | (_, Err(e)) => {
                failed = Some(e.to_string());
                break;
            }
        }
    }
    if let Some(e) = pollster::block_on(scope.pop()) {
        return Err(e.to_string());
    }
    if let Some(e) = failed {
        return Err(e);
    }
    let n = built.len();
    for (id, ldr, hdr) in built {
        if let Some(e) = pipelines.get_mut(&id) {
            e.ldr = ldr;
            e.hdr = hdr;
        }
    }
    *src = next;
    Ok(n)
}

/// Whether draws with `texture` are drawn into the shadow maps (a plain or unknown texture is).
fn casts_shadow(textures: &HashMap<TextureId, GpuTexture>, texture: Option<TextureId>) -> bool {
    texture
        .and_then(|t| textures.get(&t))
        .is_none_or(|g| g.casts_shadow)
}

fn is_masked(textures: &HashMap<TextureId, GpuTexture>, texture: Option<TextureId>) -> bool {
    texture
        .and_then(|t| textures.get(&t))
        .is_some_and(|g| g.alpha_cutoff > 0.0)
}

struct GpuTexture {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    /// The normal and occlusion maps of a PBR material (kept alive with it).
    extras: Vec<wgpu::Texture>,
    /// glTF `MASK` cutoff of a PBR material (0 = none): the shadow pass discards below it.
    alpha_cutoff: f32,
    /// Whether draws with this material go into the shadow maps (`PbrMaterialDesc::casts_shadow`).
    casts_shadow: bool,
}

#[allow(clippy::too_many_arguments)]
fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    binds: &crate::pbr_tex::TexBinds,
    sampler: &wgpu::Sampler,
    label: &str,
    width: u32,
    height: u32,
    data: &[u8],
) -> GpuTexture {
    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        extent,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = binds.group(device, layout, label, &view, sampler, None);
    GpuTexture {
        texture,
        bind_group,
        extras: Vec::new(),
        alpha_cutoff: 0.0,
        casts_shadow: true,
    }
}

/// (resolution, layers) of the cascade map and of the local atlas the frame group points at.
type MapKeys = (Option<(u32, u32)>, Option<(u32, u32)>);

/// Acceleration structures and the visibility pass of an active ray-tracing device.
struct RtState {
    scene: crate::rt::RtScene,
    trace: Option<crate::rt::RtTrace>,
}

fn ms_since(t: std::time::Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1.0e3
}

/// Instance options shared by every device the engine opens. `WGPU_DX12_COMPILER=fxc|dxc` is
/// honoured everywhere. The software-adapter constructor (`software`) also reads `WGPU_BACKEND` and
/// the other wgpu variables and defaults the DX12 compiler to FXC, the one the hosted Windows
/// runners use: wgpu's `Auto` takes any `dxcompiler.dll` on the PATH, which made test results
/// depend on unrelated installed software (a DXC 1.8.2505 build crashes compiling the colour-morph
/// lit pipeline, Phase 47). Hardware and window devices keep wgpu's default, because FXC caps DX12
/// at shader model 5.1 and drops the subgroup and ray query features there.
pub(crate) fn instance_descriptor(software: bool) -> wgpu::InstanceDescriptor {
    let mut d = if software {
        wgpu::InstanceDescriptor::new_without_display_handle_from_env()
    } else {
        wgpu::InstanceDescriptor::new_without_display_handle()
    };
    if let Some(c) = wgpu::Dx12Compiler::from_env() {
        d.backend_options.dx12.shader_compiler = c;
    } else if software {
        d.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    }
    d
}

/// Frames the CPU may record ahead of the GPU before it waits for the oldest one.
const MAX_FRAMES_IN_FLIGHT: usize = 3;

/// wgpu-backed renderer. Its public API exposes no wgpu types.
pub struct WgpuBackend {
    instance: wgpu::Instance,
    target: Option<Arc<dyn RenderTarget>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    color_format: wgpu::TextureFormat,
    offscreen: Option<TexView>,
    depth: Option<TexView>,
    /// Size of `depth` (the internal render size while TAA upscales).
    depth_size: (u32, u32),
    size: (u32, u32),
    table: ResourceTable,
    buffers: HashMap<BufferId, wgpu::Buffer>,
    /// Local bounding sphere per vertex buffer (`RenderBackend::set_mesh_bounds`).
    mesh_bounds: HashMap<BufferId, ([f32; 3], f32)>,
    /// Shadow layers skip draws outside their frustum (`InstanceSettings::shadow_cull`).
    shadow_cull_items: bool,
    /// Camera view-projection while scene-pass draws are frustum culled (`InstanceSettings::draw_cull`).
    draw_cull_vp: Option<engine_render::Mat4>,
    pipelines: HashMap<PipelineId, PipelineEntry>,
    post: Option<PostSettings>,
    surface_cracks: Option<engine_render::SurfaceCracks>,
    post_chain: Option<PostChain>,
    /// Grade, TAA and upscale passes after the composite (Phase 27), built on first use.
    finish: Option<crate::finish::FinishChain>,
    /// Weighted blended OIT targets and pipelines (Phase 27), built on first use.
    oit: Option<crate::oit::OitState>,
    /// Froxel fog state, built on the first frame that asks for it (Phase 28).
    fog: Option<crate::fog::FogState>,
    /// Water plane state, built on the first frame that asks for it (Phase 87).
    water: Option<crate::water::WaterState>,
    /// Screen-space reflection pass (v1.22), built on the first frame that asks for it.
    ssr: Option<crate::ssr::SsrState>,
    /// Light shaft pass (v1.22), built on the first frame that asks for it.
    shafts: Option<crate::shafts::ShaftsState>,
    /// Intensity of the image-based lighting environment of the current frame (0 = none).
    ibl_intensity: f32,
    /// Draws that moved by themselves since the last frame (one-shot, Phase 27).
    motion_in: Vec<engine_render::DrawMotion>,
    /// Transparent draws for the next submit (one-shot).
    transparent_in: Option<(Vec<DrawCommand>, engine_render::OitSettings)>,
    /// Test switch: pretend compute is absent for the histogram exposure (the fallback path).
    hist_off: bool,
    /// Pretend the adapter has no compute for the atmosphere and fog kernels (tests of the fallbacks).
    cs_off: bool,
    /// Resident decoded tiles (Phase 29), created on request; `None` until then.
    tile_store: Option<(
        crate::tile_decode::TileStore,
        crate::tile_decode::TileStoreConfig,
    )>,
    /// Whether the tile decode kernel may be used: off under `ARC_GPU_CAPS=none` and `ARC_GPU_DECODE=0`.
    tile_decode_on: bool,
    /// Kept outputs and timing of extension-supplied compute programs (Phase 30).
    programs: crate::program::ProgramState,
    /// Whether programs may run: off under `ARC_GPU_CAPS=none`.
    programs_on: bool,
    /// Fences of the streaming stage (Phase 32).
    stage: crate::stage::StageState,
    tile_arrays: crate::tile_array::TileArrays,
    /// Ray tracing state (ADR-0029); `Some` only when the device was opened with ray query.
    rt: Option<RtState>,
    layouts: BindGroupLayouts,
    uniform_buffer: wgpu::Buffer,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    /// Extra lights uniform (group 0, binding 1) and shadow uniform (binding 2).
    lights_buffer: wgpu::Buffer,
    shadow_buffer: wgpu::Buffer,
    /// Stand-in depth array while no shadow map exists, and the comparison sampler.
    #[allow(dead_code)] // keeps the stand-in texture alive for the frame bind group
    shadow_dummy: (wgpu::Texture, wgpu::TextureView),
    shadow_sampler: wgpu::Sampler,
    /// Shadow pipelines and map, built on the first frame with shadows.
    shadow: Option<ShadowState>,
    contact: Option<ContactState>,
    ao: Option<crate::ao::AoState>,
    /// Id of the probe volume currently in the storage buffer.
    probes_uploaded: u64,
    /// Id of the image-based lighting environment currently in its storage buffer.
    ibl_uploaded: u64,
    /// The frame bind group points at the real shadow map (rebuilt when the map changes).
    frame_group_map: Option<MapKeys>,
    /// Storage buffers behind the Phase 26 lighting bindings of the frame group.
    lighting_buffers: LightingBuffers,
    /// Stand-in for the local shadow atlas while none exists.
    #[allow(dead_code)] // keeps the stand-in texture alive for the frame bind group
    local_dummy: (wgpu::Texture, wgpu::TextureView),
    /// The ground cloud shadow mask, its window uniform (`e1`, `e2`, 1 / side; zero when off) and
    /// the view the lit shader reads (v1.29, ADR-0142).
    cloud_mask: (wgpu::Texture, wgpu::TextureView, wgpu::Buffer),
    /// The cluster-cull kernel, built when the adapter can run it.
    cluster_culler: Option<ClusterCuller>,
    /// Phase 26 features of the next submit (one-shot).
    lighting_in: LightingFrame,
    /// Lights and shadows set for the next submit (one-shot).
    lights: Vec<ExtractedLight>,
    shadow_in: Option<ShadowFrame>,
    draw_bind_group: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    textures: HashMap<TextureId, GpuTexture>,
    default_texture: GpuTexture,
    tex_binds: crate::pbr_tex::TexBinds,
    gpu_error: ErrorSlot,
    present_info: PresentInfo,
    /// GPU timestamps around the scene pass (begin, end); `None` without timestamp queries.
    /// One timestamp ring for every graph pass of the frame (names stored per slot).
    frame_ts: Option<TsRing>,
    /// Compiled pass order of the frame (cached by flags).
    frame_graph: FrameGraph,
    /// CPU time per stage of the last submit.
    cpu_timings: BackendTimings,
    /// View-projection of every local shadow tile of the frame (the shadow caster cull).
    local_tile_vps: Vec<engine_render::Mat4>,
    /// Which of `local_tile_vps` are drawn this frame (the others keep their last map).
    local_redraw: Vec<bool>,
    /// Submissions of the last frames not yet waited for (see [`MAX_FRAMES_IN_FLIGHT`]).
    in_flight: std::collections::VecDeque<wgpu::SubmissionIndex>,
    /// Negotiated adapter capabilities.
    caps: GpuCapabilities,
    /// The culling kernel, built when the adapter can run it.
    culler: Option<GpuCuller>,
    /// Compute pipelines and scratch buffers shared by every compute kernel.
    #[allow(dead_code)]
    // kernels live in `Instancer` and `GpuCuller`; the cache is kept for later ones
    kernels: KernelCache,
    /// Opt-in shader hot reload (`ARC_SHADER_RELOAD`, ADR-0057); `None` costs nothing.
    shader_reload: Option<crate::shader_reload::ShaderReload>,
    /// WGSL behind the table pipelines; replaced by shader hot reload (ADR-0065).
    render_src: RenderSources,
    pool: BufferPool,
    /// Culling inputs of the next submit (see `RenderBackend::set_cull`).
    cull_frame: Option<CullFrame>,
    cull_bounds: Vec<CullBound>,
    cull_draws: Vec<(u32, u32)>,
    /// Asynchronous readback of the kernel's arguments (visible counts for telemetry).
    cull_rb: Option<AsyncReadback>,
    cull_rb_slot: Option<usize>,
    cull_stats: (u32, u32),
    /// Instance buffers, the cull and the depth pyramid (Phase 24).
    inst: Instancer,
    /// Instance buckets prepared by `set_instances` for the next submit.
    inst_frame: Option<InstFrame>,
    /// Issue runs of identical buckets with one multi-draw call (default off, see ADR-0036).
    multi_draw: bool,
    /// The last frame culled its instances on the GPU (the visible count is read back).
    inst_gpu: bool,
    /// Staging of all per-draw uniforms (one upload per frame).
    uniform_staging: Vec<u8>,
    /// Upload the per-draw uniforms with one write (default) instead of one write per draw.
    batch_uniforms: bool,
    #[cfg(feature = "egui-overlay")]
    overlay: crate::overlay::OverlayState,
    text: crate::text_pass::TextState,
    /// Last field: dropped after the device. `Some` only for software offscreen backends.
    software_gate: Option<SoftwareGate>,
}

impl WgpuBackend {
    /// Create a backend presenting to a window target.
    pub fn new(
        target: Arc<dyn RenderTarget>,
        width: u32,
        height: u32,
    ) -> Result<Self, RenderError> {
        Self::new_with(target, width, height, &PresentConfig::default())
    }

    /// Create a backend presenting to a window target with an explicit present configuration.
    /// An unsupported mode falls back to Fifo with a logged warning.
    pub fn new_with(
        target: Arc<dyn RenderTarget>,
        width: u32,
        height: u32,
        present: &PresentConfig,
    ) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(instance_descriptor(false));
        let surface = instance
            .create_surface(Target(target.clone()))
            .map_err(backend_err)?;
        // `ARC_RT=1` asks for the experimental ray tracing device (ADR-0029).
        let want_rt = crate::rt::ray_tracing_requested();
        let rt_adapter = if want_rt {
            crate::rt::pick_adapter(&instance).filter(|a| a.is_surface_supported(&surface))
        } else {
            None
        };
        let adapter = match rt_adapter {
            Some(a) => a,
            None => pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            }))
            .map_err(backend_err)?,
        };
        let caps = surface.get_capabilities(&adapter);
        let color_format = caps
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| RenderError::Backend("surface reports no formats".into()))?;
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto);
        let resolved = resolve_present_mode(present.mode, &caps.present_modes);
        if resolved.fell_back {
            tracing::warn!(
                requested = present.mode.name(),
                supported = ?caps.present_modes,
                "requested present mode unsupported, falling back to Fifo"
            );
        }
        let info = PresentInfo {
            requested: present.mode,
            active: format!("{:?}", resolved.active),
            supported: caps
                .present_modes
                .iter()
                .map(|m| format!("{m:?}"))
                .collect(),
            frame_latency: present.frame_latency.get(),
            fell_back: resolved.fell_back,
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: color_format,
            width,
            height,
            present_mode: resolved.active,
            desired_maximum_frame_latency: present.frame_latency.get(),
            alpha_mode,
            color_space: wgpu::SurfaceColorSpace::Auto,
            view_formats: vec![],
        };
        let mut backend = Self::with_device(
            instance,
            adapter,
            color_format,
            (width, height),
            Some(target),
            Some(surface),
            Some(config),
            want_rt,
            CapPolicy::from_env(),
        )?;
        backend.present_info = info;
        backend.reconfigure()?;
        tracing::info!(adapter = %backend.adapter_summary(), ?color_format, present = ?backend.present_info, "wgpu backend ready");
        Ok(backend)
    }

    /// Create a backend rendering into an offscreen texture (tests, headless CI).
    pub fn new_offscreen(width: u32, height: u32) -> Result<Self, RenderError> {
        Self::new_offscreen_with(width, height, &PresentConfig::default())
    }

    /// Offscreen backend that accepts a present configuration and ignores it (no surface).
    pub fn new_offscreen_with(
        width: u32,
        height: u32,
        present: &PresentConfig,
    ) -> Result<Self, RenderError> {
        Self::new_offscreen_policy(width, height, present, false, false, CapPolicy::from_env())
    }

    /// Offscreen backend that requests no optional device feature (the all-off capability set
    /// every fallback must work on; same as `ARC_GPU_CAPS=none`).
    pub fn new_offscreen_no_optional(width: u32, height: u32) -> Result<Self, RenderError> {
        Self::new_offscreen_policy(
            width,
            height,
            &PresentConfig::default(),
            false,
            false,
            CapPolicy::None,
        )
    }

    /// Offscreen backend on the software (fallback) adapter only: WARP on Windows, lavapipe on
    /// Linux. Used by the image-diff regression tests so goldens never come from a hardware GPU.
    /// `WGPU_BACKEND` is honoured. Returns an error (never panics) when no fallback adapter exists.
    pub fn new_offscreen_software(width: u32, height: u32) -> Result<Self, RenderError> {
        Self::new_offscreen_policy(
            width,
            height,
            &PresentConfig::default(),
            true,
            false,
            CapPolicy::from_env(),
        )
    }

    /// Offscreen backend on a hardware adapter that reports ray query, with the experimental ray
    /// tracing device features enabled (ADR-0029). Returns an error (never panics) when this build
    /// lacks the `raytracing` feature or no adapter qualifies; callers should then skip.
    /// `ARC_RT_BACKEND=dx12|vulkan` picks the API (default: Vulkan first).
    pub fn new_offscreen_ray_tracing(width: u32, height: u32) -> Result<Self, RenderError> {
        if !crate::rt::ray_tracing_available() {
            return Err(RenderError::Backend(
                "built without the `raytracing` feature".into(),
            ));
        }
        let b = Self::new_offscreen_policy(
            width,
            height,
            &PresentConfig::default(),
            false,
            true,
            CapPolicy::from_env(),
        )?;
        if b.rt.is_none() {
            return Err(RenderError::Backend(
                "ray tracing device unavailable".into(),
            ));
        }
        Ok(b)
    }

    /// True when the device was opened with ray query and ray tracing effects can run.
    pub fn ray_tracing_active(&self) -> bool {
        self.rt.is_some()
    }

    /// Acceleration structure counters of the last frame traced; `None` without ray tracing.
    pub fn rt_stats(&self) -> Option<crate::rt::RtStats> {
        self.rt.as_ref().map(|r| r.scene.stats())
    }

    /// Bytes the device has allocated (all resources, including acceleration structures), when the
    /// backend can report it (Vulkan).
    pub fn gpu_allocated_bytes(&self) -> Option<u64> {
        self.device
            .generate_allocator_report()
            .map(|r| r.total_allocated_bytes)
    }

    fn new_offscreen_policy(
        width: u32,
        height: u32,
        present: &PresentConfig,
        software: bool,
        rt: bool,
        policy: CapPolicy,
    ) -> Result<Self, RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::Backend(
                "offscreen size must be non-zero".into(),
            ));
        }
        let gate = software.then(SoftwareGate::enter);
        let instance = wgpu::Instance::new(instance_descriptor(software));
        let adapter = if rt {
            crate::rt::pick_adapter(&instance).ok_or_else(|| {
                RenderError::Backend("no hardware adapter reports ray query".into())
            })?
        } else {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: None,
                force_fallback_adapter: software,
                ..Default::default()
            }))
            .map_err(|e| {
                if software {
                    RenderError::Backend(format!("no software (fallback) adapter: {e}"))
                } else {
                    backend_err(e)
                }
            })?
        };
        let color_format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut backend = Self::with_device(
            instance,
            adapter,
            color_format,
            (width, height),
            None,
            None,
            None,
            rt,
            policy,
        )?;
        backend.present_info = PresentInfo::offscreen(present);
        backend.software_gate = gate;
        backend.reconfigure()?;
        tracing::info!(adapter = %backend.adapter_summary(), ?color_format, software, "wgpu offscreen backend ready");
        Ok(backend)
    }

    #[allow(clippy::too_many_arguments)]
    fn with_device(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        color_format: wgpu::TextureFormat,
        size: (u32, u32),
        target: Option<Arc<dyn RenderTarget>>,
        surface: Option<wgpu::Surface<'static>>,
        surface_config: Option<wgpu::SurfaceConfiguration>,
        want_rt: bool,
        policy: CapPolicy,
    ) -> Result<Self, RenderError> {
        // Experimental hardware ray tracing (ADR-0029): only when asked for, built with the
        // `raytracing` feature and reported by the adapter; otherwise this is the raster device.
        let req = crate::caps::device_request(&adapter, policy, want_rt);
        let (required_features, required_limits, experimental_features) =
            (req.features, req.limits, req.experimental);
        let rt_token = req.rt_active;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features,
            required_limits,
            experimental_features,
            ..wgpu::DeviceDescriptor::default()
        }))
        .map_err(backend_err)?;
        let gpu_error: ErrorSlot = Arc::new(Mutex::new(None));
        let slot = gpu_error.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            store_error(&slot, RenderError::Backend(format!("gpu error: {e}")));
        }));
        let slot = gpu_error.clone();
        let stage = crate::stage::StageState::default();
        let lost_flag = stage.lost_flag();
        device.set_device_lost_callback(move |reason, msg| {
            lost_flag.store(1, std::sync::atomic::Ordering::Release);
            store_error(&slot, RenderError::DeviceLost(format!("{reason:?}: {msg}")));
        });
        if u64::from(device.limits().min_uniform_buffer_offset_alignment) > DRAW_UNIFORM_STRIDE {
            return Err(RenderError::Backend(
                "device uniform offset alignment exceeds draw uniform stride".into(),
            ));
        }
        let layouts = create_bind_group_layouts(&device);
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("draw-uniforms"),
            size: uniform_buffer_size(),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("draw-uniform-group"),
            layout: &layouts.draw,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(DRAW_UNIFORM_BYTES),
                }),
            }],
        });
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame-uniform"),
            size: FRAME_UNIFORM_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let lights_buffer = uniform("lights-uniform", LIGHTS_UNIFORM_BYTES);
        let shadow_buffer = uniform("shadow-uniform", SHADOW_UNIFORM_BYTES);
        let shadow_dummy = crate::shadow::dummy_shadow_view(&device);
        let shadow_sampler = crate::shadow::comparison_sampler(&device);
        let lighting_buffers = LightingBuffers::new(&device);
        let local_dummy = crate::shadow::dummy_shadow_view(&device);
        let cloud_mask = crate::post::cloud_shadow_mask(&device);
        let frame_bind_group = crate::shadow::frame_group(
            &device,
            &layouts,
            &crate::shadow::FrameResources {
                frame: &frame_buffer,
                lights: &lights_buffer,
                shadow: &shadow_buffer,
                shadow_view: &shadow_dummy.1,
                cmp: &shadow_sampler,
                lighting: &lighting_buffers,
                local_view: &local_dummy.1,
                cloud_params: &cloud_mask.2,
                cloud_mask: &cloud_mask.1,
            },
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("base-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let tex_binds = crate::pbr_tex::TexBinds::new(&device, &queue);
        let default_texture = upload_texture(
            &device,
            &queue,
            &layouts.texture,
            &tex_binds,
            &sampler,
            "default-white",
            1,
            1,
            &[255, 255, 255, 255],
        );
        let frame_ts = TsRing::new(&device, &queue, "frame", 2 * MAX_TIMED_PASSES as u32);
        let mut caps = negotiate(&adapter, &device);
        if policy == CapPolicy::None {
            caps.storage_rgba8 = false;
        }
        tracing::info!(capabilities = ?caps.summary_lines(), "gpu capabilities negotiated");
        let mut kernels = KernelCache::default();
        let mut pool = BufferPool::default();
        let culler = caps
            .gpu_cull()
            .then(|| GpuCuller::new(&device, &mut kernels, &mut pool));
        let cull_rb = culler.is_some().then(|| {
            AsyncReadback::new(
                &device,
                "cull",
                MAX_DRAWS_PER_FRAME as u64 * INDIRECT_ARGS_BYTES,
                3,
            )
        });
        let inst = Instancer::new(&device, &mut kernels, &layouts, &caps);
        let cluster_culler = (caps.compute
            && caps.max_workgroup_size_x >= 64
            && caps.max_invocations_per_workgroup >= 64
            && caps.max_storage_buffers_per_stage >= 3)
            .then(|| ClusterCuller::new(&device, &mut kernels, &lighting_buffers));
        Ok(Self {
            instance,
            target,
            surface,
            surface_config,
            adapter,
            device,
            queue,
            color_format,
            offscreen: None,
            depth: None,
            depth_size: (0, 0),
            size,
            table: ResourceTable::new(),
            buffers: HashMap::new(),
            mesh_bounds: HashMap::new(),
            shadow_cull_items: false,
            draw_cull_vp: None,
            pipelines: HashMap::new(),
            post: None,
            surface_cracks: None,
            post_chain: None,
            finish: None,
            oit: None,
            fog: None,
            water: None,
            ssr: None,
            shafts: None,
            ibl_intensity: 0.0,
            motion_in: Vec::new(),
            transparent_in: None,
            hist_off: false,
            cs_off: false,
            tile_store: None,
            tile_decode_on: policy != CapPolicy::None
                && std::env::var("ARC_GPU_DECODE").map_or(true, |v| v != "0"),
            programs: crate::program::ProgramState::default(),
            programs_on: policy != CapPolicy::None,
            stage,
            tile_arrays: crate::tile_array::TileArrays::default(),
            rt: rt_token.map(|_| RtState {
                scene: crate::rt::RtScene::default(),
                trace: None,
            }),
            layouts,
            uniform_buffer,
            frame_buffer,
            frame_bind_group,
            lights_buffer,
            shadow_buffer,
            shadow_dummy,
            shadow_sampler,
            shadow: None,
            contact: None,
            ao: None,
            probes_uploaded: 0,
            ibl_uploaded: 0,
            frame_group_map: None,
            lighting_buffers,
            local_dummy,
            cloud_mask,
            cluster_culler,
            lighting_in: LightingFrame::default(),
            lights: Vec::new(),
            shadow_in: None,
            draw_bind_group,
            sampler,
            textures: HashMap::new(),
            default_texture,
            tex_binds,
            gpu_error,
            present_info: PresentInfo::offscreen(&PresentConfig::default()),
            frame_ts,
            frame_graph: FrameGraph::default(),
            cpu_timings: BackendTimings::default(),
            local_tile_vps: Vec::new(),
            local_redraw: Vec::new(),
            in_flight: std::collections::VecDeque::new(),
            caps,
            culler,
            kernels,
            shader_reload: crate::shader_reload::ShaderReload::from_env(),
            render_src: RenderSources::default(),
            pool,
            cull_frame: None,
            cull_bounds: Vec::new(),
            cull_draws: Vec::new(),
            cull_rb,
            cull_rb_slot: None,
            cull_stats: (0, 0),
            inst,
            inst_frame: None,
            inst_gpu: false,
            multi_draw: false,
            uniform_staging: Vec::new(),
            batch_uniforms: std::env::var_os("ARC_PER_DRAW_UNIFORMS").is_none(),
            #[cfg(feature = "egui-overlay")]
            overlay: crate::overlay::OverlayState::default(),
            text: crate::text_pass::TextState::default(),
            software_gate: None,
        })
    }

    /// Point the frame bind group at the current cascade map and local atlas (or their stand-ins).
    fn rebuild_frame_group(&mut self) {
        let state = self.shadow.as_ref();
        let map = state.and_then(|s| s.map.as_ref());
        let local = state.and_then(|s| s.local.as_ref());
        let key = (
            map.map(|m| (m.resolution, m.layers)),
            local.map(|m| (m.resolution, m.layers)),
        );
        if self.frame_group_map == Some(key) {
            return;
        }
        self.frame_bind_group = crate::shadow::frame_group(
            &self.device,
            &self.layouts,
            &crate::shadow::FrameResources {
                frame: &self.frame_buffer,
                lights: &self.lights_buffer,
                shadow: &self.shadow_buffer,
                shadow_view: map.map_or(&self.shadow_dummy.1, |m| &m.array_view),
                cmp: &self.shadow_sampler,
                lighting: &self.lighting_buffers,
                local_view: local.map_or(&self.local_dummy.1, |m| &m.array_view),
                cloud_params: &self.cloud_mask.2,
                cloud_mask: &self.cloud_mask.1,
            },
        );
        self.frame_group_map = Some(key);
    }

    /// Upload the extra lights, the Phase 26 lighting extension and the shadow uniform, allocate
    /// the shadow map and local atlas when they are on and point the frame bind group at them.
    /// Returns whether the cascade pass runs this frame, the number of clusters the cull pass
    /// covers (`None` without clustering) and the local atlas tiles to render.
    fn prepare_lighting(
        &mut self,
        lights: &[ExtractedLight],
        frame: Option<&ShadowFrame>,
        lighting: &LightingFrame,
    ) -> (bool, Option<u32>, usize) {
        // More than 16 lights, clustering or shadowed local lights use the storage pool (mode 1
        // loops over it, mode 2 reads the cluster lists); up to 16 lights without those keep the
        // uniform loop.
        let local = lighting
            .local_shadows
            .as_ref()
            .filter(|l| l.settings.enabled && !l.slots.is_empty());
        let use_pool = lights.len() > MAX_LIGHTS || lighting.cluster.is_some() || local.is_some();
        let mut ext = ExtUniform::empty();
        let mut cluster_cells = None;
        let mut local_tiles = 0usize;
        if use_pool {
            self.queue.write_buffer_counted(
                &self.lights_buffer,
                0,
                bytemuck::bytes_of(&LightsUniform::from_lights(&[])),
            );
            let (ordered, n_dir, to_pool) = pool_order(lights);
            let mut gpu: Vec<crate::pipeline::LightGpu> = ordered.iter().map(light_gpu).collect();
            ext.mode = [MODE_POOL, gpu.len() as u32, n_dir as u32, 0];
            if let Some(l) = local {
                let state = self
                    .shadow
                    .get_or_insert_with(|| ShadowState::new(&self.device, &self.layouts));
                state.ensure_local(&self.device, l.settings.resolution, l.tiles.len() as u32);
                if let Some(map) = state.local.as_ref() {
                    for (i, m) in l.tiles.iter().take(map.layers as usize).enumerate() {
                        self.queue.write_buffer_counted(
                            &map.cascade_buffer,
                            i as u64 * CASCADE_STRIDE,
                            bytemuck::bytes_of(&m.to_cols_array_2d()),
                        );
                    }
                    self.queue.write_buffer_counted(
                        &self.lighting_buffers.local_vp,
                        0,
                        bytemuck::cast_slice(
                            &l.tiles
                                .iter()
                                .map(|m| m.to_cols_array_2d())
                                .collect::<Vec<_>>(),
                        ),
                    );
                    local_tiles = l.tiles.len().min(map.layers as usize);
                    self.local_tile_vps.clear();
                    self.local_tile_vps.extend(l.tiles.iter().take(local_tiles));
                    self.local_redraw.clear();
                    self.local_redraw.extend(l.redraw.iter().take(local_tiles));
                    ext.local = [
                        l.slots.len() as f32,
                        1.0 / l.settings.resolution as f32,
                        l.settings.depth_bias,
                        l.settings.strength,
                    ];
                    ext.local2 = [
                        l.settings.normal_bias,
                        l.settings.resolution as f32,
                        0.0,
                        0.0,
                    ];
                    for (s, slot) in l.slots.iter().take(4).enumerate() {
                        let pool_index = to_pool[slot.light];
                        gpu[pool_index as usize].cone[2] = 1.0;
                        ext.slot_light[s] = pool_index;
                        ext.slot_tile[s] = slot.first_tile;
                        let params = [
                            engine_render::LOCAL_SHADOW_NEAR,
                            slot.far,
                            slot.tan_half,
                            slot.first_tile as f32,
                        ];
                        match s {
                            0 => ext.slot0 = params,
                            1 => ext.slot1 = params,
                            2 => ext.slot2 = params,
                            _ => ext.slot3 = params,
                        }
                    }
                }
            }
            if !gpu.is_empty() {
                self.queue.write_buffer_counted(
                    &self.lighting_buffers.pool,
                    0,
                    bytemuck::cast_slice(&gpu),
                );
            }
            if let (Some(cf), Some(_)) = (lighting.cluster.as_ref(), self.cluster_culler.as_ref()) {
                ext.set_cluster(cf);
                cluster_cells = Some(cf.settings.cell_count() as u32);
            }
        } else {
            self.queue.write_buffer_counted(
                &self.lights_buffer,
                0,
                bytemuck::bytes_of(&LightsUniform::from_lights(lights)),
            );
        }
        debug_assert!(use_pool || ext.mode[0] == MODE_UNIFORM);
        if let Some(p) = lighting.probes.as_ref() {
            let v = &p.volume;
            if self.probes_uploaded != v.id {
                let words: Vec<[f32; 16]> = v
                    .coeffs
                    .iter()
                    .map(|sh| {
                        std::array::from_fn(|i| if i % 4 < 3 { sh[i / 4][i % 4] } else { 0.0 })
                    })
                    .collect();
                self.queue.write_buffer_counted(
                    &self.lighting_buffers.probes,
                    0,
                    bytemuck::cast_slice(&words),
                );
                self.probes_uploaded = v.id;
            }
            // 1: the volume replaces the ambient; 2: it is added to it and fades outside the grid.
            ext.mode[3] = if p.fade > 0.0 { 2 } else { 1 };
            ext.probe_origin = [p.origin_rel.x, p.origin_rel.y, p.origin_rel.z, v.spacing];
            ext.probe_dims = [v.dims[0], v.dims[1], v.dims[2], 0];
            ext.probe_params = [p.strength, 0.0, p.fade, 0.0];
        }
        self.ibl_intensity = 0.0;
        if let Some(ibl) = lighting.ibl.as_ref() {
            self.ibl_intensity = ibl.intensity;
            if self.ibl_uploaded != ibl.env.id() {
                self.queue.write_buffer_counted(
                    &self.lighting_buffers.ibl,
                    0,
                    bytemuck::cast_slice(&ibl.env.gpu_words()),
                );
                self.ibl_uploaded = ibl.env.id();
            }
            ext.probe_params[1] = ibl.intensity;
        }
        self.queue
            .write_buffer_counted(&self.lighting_buffers.ext, 0, bytemuck::bytes_of(&ext));
        let mut uniform = <ShadowUniform as bytemuck::Zeroable>::zeroed();
        let mut active = false;
        if let Some(f) = frame.filter(|f| f.settings.enabled && !f.cascades.is_empty()) {
            let state = self
                .shadow
                .get_or_insert_with(|| ShadowState::new(&self.device, &self.layouts));
            state.ensure_map(&self.device, f.settings.resolution, f.cascades.len() as u32);
            if let Some(map) = state.map.as_ref() {
                for (i, c) in f.cascades.iter().take(map.layers as usize).enumerate() {
                    self.queue.write_buffer_counted(
                        &map.cascade_buffer,
                        i as u64 * CASCADE_STRIDE,
                        bytemuck::bytes_of(&c.view_proj.to_cols_array_2d()),
                    );
                }
                uniform = ShadowUniform::from_frame(f);
                active = true;
            }
        }
        self.rebuild_frame_group();
        self.queue
            .write_buffer_counted(&self.shadow_buffer, 0, bytemuck::bytes_of(&uniform));
        (active, cluster_cells, local_tiles)
    }

    /// Pass `contact-shadows`: darken the lit scene colour where a short ray toward the sun
    /// passes behind the depth buffer.
    fn record_contact(
        &mut self,
        f: &ShadowFrame,
        hdr: bool,
        color_view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) -> Result<(), RenderError> {
        let (w, h) = self.render_size();
        let Some(depth) = self.depth.as_ref() else {
            return Err(RenderError::Backend("depth target missing".into()));
        };
        let state = self
            .contact
            .get_or_insert_with(|| ContactState::new(&self.device));
        let c = &f.contact;
        let uniform = ContactUniform {
            view_proj: f.view_proj.to_cols_array_2d(),
            inv_view_proj: f.view_proj.inverse().to_cols_array_2d(),
            light_dir: [f.light_dir.x, f.light_dir.y, f.light_dir.z, 0.0],
            params: [c.ray_length, c.steps as f32, c.thickness, c.strength],
            screen: [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32],
        };
        self.queue
            .write_buffer_counted(&state.uniform, 0, bytemuck::bytes_of(&uniform));
        let (view, format) = match (&self.post_chain, hdr) {
            (Some(chain), true) => (chain.scene_view(), HDR_FORMAT),
            _ => (color_view, self.color_format),
        };
        let group = state.bind_group(&self.device, &depth.1);
        let pipeline = state.pipeline(&self.device, format);
        let pass_ts = stamps.pass(frame_graph::CONTACT);
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("contact-shadows"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                |(set, b, e)| wgpu::RenderPassTimestampWrites {
                    query_set: set,
                    beginning_of_pass_write_index: b,
                    end_of_pass_write_index: e,
                },
            ),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
        Ok(())
    }

    /// Build the depth-only caster pipelines the packet's draws and instance buckets need.
    fn ensure_caster_pipelines(
        &mut self,
        packet: &FramePacket,
        inst: Option<&InstFrame>,
    ) -> Result<(), RenderError> {
        let Some(state) = self.shadow.as_mut() else {
            return Ok(());
        };
        let caster = |entry: &PipelineEntry, layout| {
            (entry.desc.shader == ShaderId::LitTextured)
                .then(|| CasterKind::of(layout, false))
                .flatten()
        };
        for d in packet.passes.iter().flat_map(|p| p.draws.iter()) {
            if let Some(kind) = self
                .pipelines
                .get(&d.pipeline)
                .and_then(|e| caster(e, d.mesh.layout))
            {
                let kind = if is_masked(&self.textures, d.texture) {
                    kind.masked()
                } else {
                    kind
                };
                state.ensure_pipeline(&self.device, kind)?;
            }
        }
        for b in inst.iter().flat_map(|i| i.draws.iter()) {
            let kind = if is_masked(&self.textures, b.texture) {
                CasterKind::MaskedInstanced
            } else {
                CasterKind::Instanced
            };
            state.ensure_pipeline(&self.device, kind)?;
        }
        Ok(())
    }

    /// Whether `texture` is a PBR material with an alpha cutoff (its casters discard in the shadow
    /// pass).
    fn is_masked(&self, texture: Option<TextureId>) -> bool {
        is_masked(&self.textures, texture)
    }

    /// Draw every caster (every lit draw of the packet and every instance of every bucket, not
    /// only the camera-visible ones) into the depth-only pass `rp`, whose group 0 is set.
    #[allow(clippy::too_many_arguments)]
    fn draw_casters(
        &self,
        rp: &mut wgpu::RenderPass<'_>,
        state: &ShadowState,
        packet: &FramePacket,
        inst: Option<&InstFrame>,
        layer: Option<usize>,
        frame: Option<&engine_render::InstanceCullFrame>,
        lods: &[Option<usize>],
    ) {
        let caster = |entry: &PipelineEntry, layout| {
            (entry.desc.shader == ShaderId::LitTextured)
                .then(|| CasterKind::of(layout, false))
                .flatten()
        };
        let mut last: Option<CasterKind> = None;
        let mut last_index_buffer: Option<BufferId> = None;
        for (this, d) in packet
            .passes
            .iter()
            .flat_map(|p| p.draws.iter())
            .enumerate()
        {
            // A draw whose bounding sphere is outside the layer's frustum shades nothing there.
            if let (Some(fr), Some((c, r))) = (frame, self.mesh_bounds.get(&d.mesh.vertex_buffer))
                && !engine_render::instance_visible(fr, (*c).into(), *r, &d.model)
            {
                continue;
            }
            if !casts_shadow(&self.textures, d.texture) {
                continue;
            }
            let Some(entry) = self.pipelines.get(&d.pipeline) else {
                continue;
            };
            let Some(kind) = caster(entry, d.mesh.layout) else {
                continue;
            };
            let kind = if self.is_masked(d.texture) {
                kind.masked()
            } else {
                kind
            };
            let (Some(pipeline), Some(vb)) = (
                state.pipeline(kind),
                self.buffers.get(&d.mesh.vertex_buffer),
            ) else {
                continue;
            };
            if last != Some(kind) {
                rp.set_pipeline(pipeline);
                last = Some(kind);
            }
            rp.set_bind_group(
                1,
                &self.draw_bind_group,
                &[draw_uniform_offset(this) as u32],
            );
            if kind == CasterKind::Masked
                && let Some(t) = d.texture.and_then(|t| self.textures.get(&t))
            {
                rp.set_bind_group(2, &t.bind_group, &[]);
            }
            rp.set_vertex_buffer(0, vb.slice(..));
            match d.mesh.index {
                Some(ix) => {
                    let Some(ib) = self.buffers.get(&ix.buffer) else {
                        continue;
                    };
                    if last_index_buffer != Some(ix.buffer) {
                        rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        last_index_buffer = Some(ix.buffer);
                    }
                    {
                        crate::frame_counters::draw(ix.count, 1);
                        rp.draw_indexed(ix.first..ix.first + ix.count, 0, 0..1)
                    };
                }
                None => {
                    crate::frame_counters::draw(d.mesh.vertex_count, 1);
                    rp.draw(0..d.mesh.vertex_count, 0..1)
                }
            }
        }
        if let Some(inst) = inst {
            let mut last: Option<CasterKind> = None;
            for (k, b) in inst.draws.iter().enumerate() {
                if let Some(fr) = frame
                    && !engine_render::instance_visible(
                        fr,
                        b.bound.0.into(),
                        b.bound.1,
                        &engine_render::Mat4::IDENTITY,
                    )
                {
                    continue;
                }
                if !casts_shadow(&self.textures, b.texture) {
                    continue;
                }
                let masked = self.is_masked(b.texture);
                let kind = if masked {
                    CasterKind::MaskedInstanced
                } else {
                    CasterKind::Instanced
                };
                let Some(pipeline) = state.pipeline(kind) else {
                    continue;
                };
                if last != Some(kind) {
                    rp.set_pipeline(pipeline);
                    last = Some(kind);
                }
                // The layer's own cull result, or every instance in order.
                let group = layer
                    .and_then(|l| self.inst.shadow_group(l))
                    .unwrap_or(&self.inst.identity_group);
                if masked {
                    let Some(t) = b.texture.and_then(|t| self.textures.get(&t)) else {
                        continue;
                    };
                    rp.set_bind_group(
                        1,
                        &self.inst.batch_group,
                        &[(k as u64 * DRAW_UNIFORM_STRIDE) as u32],
                    );
                    rp.set_bind_group(2, &t.bind_group, &[]);
                    rp.set_bind_group(3, group, &[]);
                } else {
                    rp.set_bind_group(2, group, &[]);
                }
                // A far cascade draws the bucket's proxy where `lods` says so.
                let mesh = lods
                    .get(k)
                    .copied()
                    .flatten()
                    .and_then(|c| b.lods.get(c))
                    .map_or(b.mesh, |l| l.1);
                let Some(ix) = mesh.index else { continue };
                let (Some(vb), Some(ib)) = (
                    self.buffers.get(&mesh.vertex_buffer),
                    self.buffers.get(&ix.buffer),
                ) else {
                    continue;
                };
                rp.set_vertex_buffer(0, vb.slice(..));
                rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                match (layer, self.inst.shadow_args()) {
                    // Triangles of a culled layer are not counted: the count stays on the GPU.
                    (Some(l), Some(args)) if self.inst.shadow_group(l).is_some() => {
                        crate::frame_counters::draw(ix.count, 0);
                        rp.draw_indexed_indirect(
                            args,
                            l as u64 * crate::instancing::ARGS_STRIDE
                                + k as u64 * crate::compute::INDIRECT_ARGS_BYTES,
                        );
                    }
                    _ => {
                        crate::frame_counters::draw(ix.count, b.count);
                        rp.draw_indexed(
                            ix.first..ix.first + ix.count,
                            0,
                            b.start..b.start + b.count,
                        );
                    }
                }
            }
        }
    }

    /// One depth-only pass per layer of `map` (`n` layers from `first`), each over every caster.
    /// The stamps bracket the whole group as one graph pass named by `pass_ts`.
    #[allow(clippy::too_many_arguments, clippy::needless_range_loop)]
    fn record_layers(
        &self,
        local: bool,
        vps: &[engine_render::Mat4],
        packet: &FramePacket,
        inst: Option<&InstFrame>,
        culled: bool,
        draw: &[bool],
        lods: &[Vec<Option<usize>>],
        encoder: &mut wgpu::CommandEncoder,
        pass_ts: Option<&PassTs>,
    ) {
        let Some(state) = self.shadow.as_ref() else {
            return;
        };
        let Some(map) = (if local {
            state.local.as_ref()
        } else {
            state.map.as_ref()
        }) else {
            return;
        };
        let n = vps.len().min(map.layers as usize);
        let on = |c: usize| draw.get(c).copied().unwrap_or(true);
        // The stamps bracket the layers that are drawn; with none drawn they are written alone.
        let (first, last) = ((0..n).find(|&c| on(c)), (0..n).rev().find(|&c| on(c)));
        if first.is_none()
            && let Some(t) = pass_ts
        {
            t.stamp_begin(encoder);
            t.stamp_end(encoder);
        }
        for c in (0..n).filter(|&c| on(c)) {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(if local {
                    "local-shadow-tile"
                } else {
                    "shadow-cascade"
                }),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &map.layer_views[c],
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: pass_ts
                    .and_then(|t| t.writes(Some(c) == first, Some(c) == last))
                    .map(|(set, b, e)| wgpu::RenderPassTimestampWrites {
                        query_set: set,
                        beginning_of_pass_write_index: b,
                        end_of_pass_write_index: e,
                    }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let offset = (c as u64 * CASCADE_STRIDE) as u32;
            rp.set_bind_group(0, &map.cascade_group, &[offset]);
            let frame = self
                .shadow_cull_items
                .then(|| engine_render::InstanceCullFrame::new(&vps[c], 0.0));
            self.draw_casters(
                &mut rp,
                state,
                packet,
                inst,
                culled.then_some(c),
                frame.as_ref(),
                lods.get(c).map_or(&[], Vec::as_slice),
            );
        }
    }

    /// Pass `shadow-cascades`: one depth-only render pass per cascade over every lit draw of the
    /// packet and every instance of every bucket (not only the camera-visible ones).
    fn record_shadows(
        &mut self,
        f: &ShadowFrame,
        packet: &FramePacket,
        inst: Option<&InstFrame>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) -> Result<(), RenderError> {
        self.ensure_caster_pipelines(packet, inst)?;
        if f.cascades.is_empty() || self.shadow.as_ref().is_none_or(|s| s.map.is_none()) {
            return Ok(());
        }
        let vps: Vec<engine_render::Mat4> = f.cascades.iter().map(|c| c.view_proj).collect();
        // A cached cascade is skipped once its layer holds a drawn map.
        let draw: Vec<bool> = {
            let drawn = self.shadow.as_ref().map(|s| s.drawn);
            (0..vps.len())
                .map(|c| f.redraw[c] || !drawn.is_some_and(|d| d[c]))
                .collect()
        };
        // The proxy of each bucket in each cascade (ADR-0154), from the nearest receiver the
        // cascade serves.
        let lods: Vec<Vec<Option<usize>>> = (0..vps.len())
            .map(|c| {
                let near = f.nearest_receiver(c);
                inst.map_or_else(Vec::new, |i| {
                    i.draws
                        .iter()
                        .map(|d| {
                            let mut errors = [f32::INFINITY; engine_render::MAX_SHADOW_LODS];
                            for (e, l) in errors.iter_mut().zip(&d.lods) {
                                *e = l.2;
                            }
                            engine_render::shadow_lod_choice(
                                &errors[..d.lods.len()],
                                near,
                                f.settings.lod_angle,
                            )
                        })
                        .collect()
                })
            })
            .collect();
        let culled = self.cull_shadow_casters(&vps, &draw, inst, &lods, encoder, stamps);
        let pass_ts = stamps.pass(frame_graph::SHADOW);
        self.record_layers(
            false,
            &vps,
            packet,
            inst,
            culled,
            &draw,
            &lods,
            encoder,
            pass_ts.as_ref(),
        );
        if let Some(s) = self.shadow.as_mut() {
            for (c, d) in draw.iter().enumerate() {
                s.drawn[c] |= *d;
            }
        }
        Ok(())
    }

    /// Cull the instances against each shadow layer's frustum (timed as `shadow-cull`); `true`
    /// when the layers then draw their own visible lists.
    fn cull_shadow_casters(
        &mut self,
        vps: &[engine_render::Mat4],
        draw: &[bool],
        inst: Option<&InstFrame>,
        lods: &[Vec<Option<usize>>],
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) -> bool {
        let Some(f) = inst.filter(|f| f.shadow_cull) else {
            return false;
        };
        let ts = stamps.pass("shadow-cull");
        if let Some(t) = &ts {
            t.stamp_begin(encoder);
        }
        let on = self.inst.record_shadow_cull(
            &self.device,
            &self.queue,
            &self.layouts,
            f,
            vps,
            draw,
            lods,
            encoder,
        );
        if let Some(t) = &ts {
            t.stamp_end(encoder);
        }
        on
    }

    /// Pass `local-shadows`: one depth-only pass per atlas tile of the shadowed point and spot
    /// lights.
    fn record_local_shadows(
        &mut self,
        tiles: usize,
        packet: &FramePacket,
        inst: Option<&InstFrame>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) -> Result<(), RenderError> {
        self.ensure_caster_pipelines(packet, inst)?;
        if tiles == 0 || self.shadow.as_ref().is_none_or(|s| s.local.is_none()) {
            return Ok(());
        }
        let vps: Vec<engine_render::Mat4> =
            self.local_tile_vps.iter().take(tiles).copied().collect();
        // A cached tile is skipped once its layer holds a drawn map.
        let draw: Vec<bool> = (0..vps.len())
            .map(|t| {
                let drawn = self.shadow.as_ref().map(|s| &s.local_drawn);
                self.local_redraw.get(t).copied().unwrap_or(true)
                    || !drawn.is_some_and(|d| d.get(t).copied().unwrap_or(false))
            })
            .collect();
        let culled = self.cull_shadow_casters(&vps, &draw, inst, &[], encoder, stamps);
        let pass_ts = stamps.pass(frame_graph::LOCAL_SHADOW);
        self.record_layers(
            true,
            &vps,
            packet,
            inst,
            culled,
            &draw,
            &[],
            encoder,
            pass_ts.as_ref(),
        );
        if let Some(s) = self.shadow.as_mut() {
            s.local_drawn.resize(draw.len(), false);
            for (t, d) in draw.iter().enumerate() {
                s.local_drawn[t] |= *d;
            }
        }
        Ok(())
    }

    /// The configured present mode, supported modes and frame latency.
    pub fn present_info(&self) -> &PresentInfo {
        &self.present_info
    }

    /// GPU time of the post passes of the last frame rendered with post; `None` when the device
    /// has no timestamp queries or no such frame exists yet.
    pub fn post_timings(&mut self) -> Option<crate::post::PostTimings> {
        let ring = self.frame_ts.as_mut()?;
        for _ in 0..200 {
            let _ = self.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_millis(50)),
            });
            let _ = ring.collect();
            if !ring.any_pending() {
                break;
            }
        }
        let (r, period) = ring.collect()?;
        let list = r.pass_ms(period);
        let ms = |n: &str| list.iter().find(|(k, _)| *k == n).map_or(0.0, |(_, v)| *v);
        Some(crate::post::PostTimings {
            sky_ms: ms("sky"),
            bloom_ms: ms("bloom"),
            composite_ms: ms("composite"),
            clouds_ms: ms("clouds"),
            glare_ms: ms("glare"),
            rt_ms: ms("rt-trace"),
            denoise_ms: ms("denoise"),
        })
    }

    /// Read the atmosphere tables back (transmittance then multiple scattering, rgba f32 per
    /// texel, row 0 first), for tests. `None` until a frame with an atmosphere has been
    /// rendered.
    pub fn read_atmosphere_tables(&self) -> Option<AtmosphereTables> {
        let chain = self.post_chain.as_ref()?;
        let (t, m) = chain.table_textures();
        Some((self.read_rgba16f(t)?, self.read_rgba16f(m)?))
    }

    /// Read back the compute-built sky-view table (96x48 texels, rgb sky radiance per unit sun
    /// irradiance), for tests. `None` until a frame with `compute_tables` ran on a device with
    /// compute.
    pub fn read_skyview_table(&self) -> Option<Vec<[f32; 4]>> {
        let chain = self.post_chain.as_ref()?;
        self.read_rgba16f(chain.skyview_texture()?)
    }

    /// Read back the sky irradiance table (32x32 texels, rgb per unit sun irradiance), for tests.
    pub fn read_irradiance_table(&self) -> Option<Vec<[f32; 4]>> {
        let chain = self.post_chain.as_ref()?;
        self.read_rgba16f(chain.irradiance_texture())
    }

    /// Read back the integrated fog volume (scattering rgb and transmittance per froxel, grid
    /// `[x, y, z]` and element `(z * y_count + y) * x_count + x`), for tests. `None` before a
    /// frame with fog ran.
    pub fn read_fog_volume(&self) -> Option<([u32; 3], Vec<[f32; 4]>)> {
        let fog = self.fog.as_ref()?;
        let grid = fog.grid();
        let size = u64::from(grid[0]) * u64::from(grid[1]) * u64::from(grid[2]) * 16;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fog-readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fog-readback"),
            });
        encoder.copy_buffer_to_buffer(fog.volume(), 0, &staging, 0, size);
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .ok()?;
        rx.recv().ok()?.ok()?;
        let out: Vec<[f32; 4]> = {
            let view = staging.slice(..).get_mapped_range().ok()?;
            let floats: &[f32] = bytemuck::cast_slice(&view);
            floats.as_chunks::<4>().0.to_vec()
        };
        staging.unmap();
        Some((grid, out))
    }

    /// Read back the cloud cover map (red = cover, green = convective, RGBA8), row 0 first, with
    /// its size, for tests. `None` until a frame with clouds has been rendered.
    pub fn read_cloud_map(&self) -> Option<(u32, u32, Vec<[u8; 4]>)> {
        let chain = self.post_chain.as_ref()?;
        let t = chain.cloud_texture();
        let raw = self.read_texture_raw(t, 4)?;
        let px = raw.as_chunks::<4>().0.to_vec();
        Some((t.width(), t.height(), px))
    }

    fn read_rgba16f(&self, texture: &wgpu::Texture) -> Option<Vec<[f32; 4]>> {
        let raw = self.read_texture_raw(texture, 8)?;
        Some(
            raw.as_chunks::<8>()
                .0
                .iter()
                .map(|px| {
                    let c = |i: usize| f16_to_f32(u16::from_le_bytes([px[2 * i], px[2 * i + 1]]));
                    [c(0), c(1), c(2), c(3)]
                })
                .collect(),
        )
    }

    /// Tightly packed texel bytes of a texture, row 0 first.
    fn read_texture_raw(&self, texture: &wgpu::Texture, bytes_per_texel: u32) -> Option<Vec<u8>> {
        let (w, h) = (texture.width(), texture.height());
        let unpadded = bytes_per_texel * w;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("table-readback"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("table-readback"),
            });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .ok()?;
        rx.recv().ok()?.ok()?;
        let mut out = Vec::with_capacity((unpadded * h) as usize);
        {
            let view = staging.slice(..).get_mapped_range().ok()?;
            for row in view.chunks(padded as usize).take(h as usize) {
                out.extend_from_slice(&row[..unpadded as usize]);
            }
        }
        staging.unmap();
        Some(out)
    }

    /// Watches the `*.wgsl` files of `dirs` like `ARC_SHADER_RELOAD` does (ADR-0057, ADR-0065),
    /// scanning every `every_frames` calls of `submit` (or of [`Self::poll_shader_reload`]); the
    /// files as they are now are the baseline. Replaces a watcher from the environment.
    pub fn watch_shaders(&mut self, dirs: &[std::path::PathBuf], every_frames: u32) {
        self.shader_reload = Some(crate::shader_reload::ShaderReload::new(
            crate::shader_reload::ShaderWatcher::with_dirs(dirs.to_vec(), every_frames),
        ));
    }

    /// Counts one frame of shader hot reload and applies the edits found: compute kernels, and the
    /// lit and unlit render pipelines, swap on a valid edit and keep the old pipeline on an error
    /// (shown by `shader_notes`). `submit` calls this; a headless host that never submits (the
    /// compute runner of the material lab) calls it itself. Returns how many edited files were
    /// processed (0 when nothing changed or the watcher is off).
    pub fn poll_shader_reload(&mut self) -> usize {
        let Some(mut r) = self.shader_reload.take() else {
            return 0;
        };
        let (device, kernels, layouts, color_format) = (
            &self.device,
            &self.kernels,
            &self.layouts,
            self.color_format,
        );
        let (pipelines, src) = (&mut self.pipelines, &mut self.render_src);
        let n = r.step(device, kernels, &mut |old, new| {
            reload_render_pipelines(device, pipelines, src, color_format, layouts, old, new)
        });
        self.shader_reload = Some(r);
        n
    }

    /// Human-readable adapter description: "name (backend)".
    pub fn adapter_summary(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} ({:?})", info.name, info.backend)
    }

    /// Adapter, driver, device features and the transparency accumulator formats, for the log of
    /// a test that compares renders (Phase 112).
    pub fn describe_device(&self) -> String {
        let info = self.adapter.get_info();
        let oit = self
            .oit
            .as_ref()
            .map_or_else(|| "not built yet".to_owned(), |o| o.describe_formats());
        format!(
            "adapter {} ({:?}, {:?}) driver `{}` `{}`\nfeatures {:?}\noit accumulators {oit}",
            info.name,
            info.backend,
            info.device_type,
            info.driver,
            info.driver_info,
            self.device.features()
        )
    }

    /// Read the offscreen color target back as tightly packed RGBA8 (sRGB-encoded), row 0 = top.
    pub fn read_offscreen_rgba8(&self) -> Result<Vec<u8>, RenderError> {
        let (w, h) = self.size;
        let (texture, _) = match &self.offscreen {
            Some(t) if w > 0 && h > 0 => t,
            _ => {
                return Err(RenderError::Backend(
                    "readback requires an offscreen backend".into(),
                ));
            }
        };
        let unpadded = 4 * w;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback"),
            });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            // Waits for every frame still queued ahead of the copy, so no fixed cap fits: a slow
            // software adapter can legitimately be many seconds behind. The CI job timeout is the hang guard.
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(backend_err)?;
        rx.recv().map_err(backend_err)?.map_err(backend_err)?;
        let mut out = Vec::with_capacity(unpadded as usize * h as usize);
        {
            let view = staging.slice(..).get_mapped_range().map_err(backend_err)?;
            for row in view.chunks(padded as usize).take(h as usize) {
                out.extend_from_slice(&row[..unpadded as usize]);
            }
        }
        staging.unmap();
        Ok(out)
    }

    fn make_texture(
        &self,
        label: &str,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> TexView {
        self.make_texture_sized(label, self.size, format, usage)
    }

    fn make_texture_sized(
        &self,
        label: &str,
        size: (u32, u32),
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> TexView {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view)
    }

    /// (Re)create size-dependent resources. No-op for zero-sized targets.
    fn reconfigure(&mut self) -> Result<(), RenderError> {
        let (w, h) = self.size;
        if w == 0 || h == 0 {
            return Ok(());
        }
        if let (Some(surface), Some(config)) = (&self.surface, &mut self.surface_config) {
            config.width = w;
            config.height = h;
            surface.configure(&self.device, config);
        } else {
            self.offscreen = Some(self.make_texture(
                "offscreen-color",
                self.color_format,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            ));
        }
        self.depth = Some(self.make_texture(
            "depth",
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        ));
        self.depth_size = self.size;
        self.post_chain = None;
        Ok(())
    }

    fn recreate_surface(&mut self) -> Result<(), RenderError> {
        if let Some(target) = &self.target {
            let surface = self
                .instance
                .create_surface(Target(target.clone()))
                .map_err(backend_err)?;
            self.surface = Some(surface);
            self.reconfigure()?;
        }
        Ok(())
    }

    /// Takes the stored asynchronous GPU error, if any.
    fn take_gpu_error(&self) -> Result<(), RenderError> {
        match self.gpu_error.lock().ok().and_then(|mut g| g.take()) {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Build the post chain for the current size and the HDR variant of every pipeline a draw
    /// uses (compiled on first use, so apps that never enable post pay nothing).
    /// The TAA jitter as a clip-space translation for the frame being prepared (`None` without
    /// TAA): the draws' matrices are multiplied by it, the culling and shadows are not.
    /// The size the scene is drawn at: the display size, or the smaller TAA render size.
    fn render_size(&self) -> (u32, u32) {
        self.post
            .as_ref()
            .and_then(|p| p.taa)
            .map_or(self.size, |t| t.internal_size(self.size))
    }

    /// The depth buffer follows the render size (it changes with the TAA render scale).
    fn ensure_depth(&mut self) {
        let want = self.render_size();
        if self.depth_size != want && want.0 > 0 && want.1 > 0 {
            self.depth = Some(self.make_texture_sized(
                "depth",
                want,
                DEPTH_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            ));
            self.depth_size = want;
        }
    }

    fn jitter_matrix(&self) -> Option<engine_render::Mat4> {
        let p = self.post.as_ref()?;
        let t = p.taa?;
        let internal = t.internal_size(self.size);
        let j = engine_render::jitter_pixels(p.frame_index, t.phases());
        let c = engine_render::jitter_clip(j, internal);
        Some(glam_vec3(c[0], c[1]))
    }

    fn prepare_post(&mut self, packet: &FramePacket) -> Result<(), RenderError> {
        let internal = self.render_size();
        if self.post_chain.as_ref().map(PostChain::size) != Some(internal) {
            self.post_chain = Some(PostChain::new(&self.device, internal, self.color_format));
        }
        for pass in &packet.passes {
            for d in &pass.draws {
                if let Some(entry) = self.pipelines.get_mut(&d.pipeline)
                    && entry.hdr.is_none()
                {
                    entry.hdr = Some(create_render_pipeline(
                        &self.device,
                        &entry.desc,
                        HDR_FORMAT,
                        &self.layouts,
                        &self.render_src,
                    )?);
                }
            }
        }
        Ok(())
    }

    fn render(
        &mut self,
        packet: &FramePacket,
        color_view: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        self.ensure_depth();
        let hdr = self.post.is_some();
        let jitter = self.jitter_matrix();
        let motion = std::mem::take(&mut self.motion_in);
        let taa_cfg = self.post.as_ref().and_then(|p| p.taa);
        let mut timings = BackendTimings::default();
        if hdr {
            let t = std::time::Instant::now();
            self.prepare_post(packet)?;
            timings.hdr_compile_ms = ms_since(t);
        }
        // One-shot: the buckets belong to this submit only. They need a scene pass to draw over.
        let inst_frame = self.inst_frame.take().filter(|_| !packet.passes.is_empty());
        if let Some(f) = &inst_frame {
            if hdr {
                for d in &f.draws {
                    if let Some(entry) = self.pipelines.get_mut(&d.pipeline)
                        && entry.hdr.is_none()
                    {
                        entry.hdr = Some(create_render_pipeline(
                            &self.device,
                            &entry.desc,
                            HDR_FORMAT,
                            &self.layouts,
                            &self.render_src,
                        )?);
                    }
                }
            }
            self.inst_gpu = f.gpu;
            timings.instances_total = f.live;
            timings.instance_draws = f.draws.len() as u32 * if f.occlusion { 2 } else { 1 };
            if !f.gpu {
                timings.instances_visible = f.draws.iter().map(|d| d.visible).sum();
            }
        }
        let shadow_frame = self.shadow_in.take();
        let lights = std::mem::take(&mut self.lights);
        let has_casters = packet.passes.iter().any(|p| !p.draws.is_empty()) || inst_frame.is_some();
        let lighting = std::mem::take(&mut self.lighting_in);
        let (shadow_active, cluster_cells, local_tiles) =
            self.prepare_lighting(&lights, shadow_frame.as_ref(), &lighting);
        let shadow_on = shadow_active && has_casters;
        let contact_on =
            !packet.passes.is_empty() && shadow_frame.as_ref().is_some_and(|f| f.contact.enabled);
        let ao_frame = lighting
            .ao
            .filter(|a| a.settings.enabled && !packet.passes.is_empty());
        if let Some(a) = ao_frame.as_ref() {
            let (device, size) = (&self.device, self.render_size());
            let state = self
                .ao
                .get_or_insert_with(|| crate::ao::AoState::new(device));
            state.ensure(device, size);
            state.write(&self.queue, a);
        }
        // Transparent draws take the uniform slots after the packet's own draws; only pipelines
        // with an `fs_oit` variant qualify. They have a budget of their own (the table holds
        // two budgets): the packet's draws must not shrink it, or the same view would lose
        // transparent draws when the opaque list grows (the uncovered village vs the culled one).
        let scene_total: usize = packet.passes.iter().map(|p| p.draws.len()).sum();
        let transparent: Vec<DrawCommand> = match self.transparent_in.take() {
            Some((draws, _)) if hdr && !packet.passes.is_empty() => draws
                .into_iter()
                .filter(|d| {
                    self.pipelines
                        .get(&d.pipeline)
                        .is_some_and(|e| crate::pipeline::oit_supported(&e.desc))
                })
                .take(MAX_DRAWS_PER_FRAME)
                .collect(),
            _ => Vec::new(),
        };
        let t_uniforms = std::time::Instant::now();
        let mut draw_index = 0usize;
        self.queue.write_buffer_counted(
            &self.frame_buffer,
            0,
            bytemuck::bytes_of(&{
                let mut u = FrameUniform::from_frame(
                    &packet.light,
                    &packet.fog,
                    hdr && self.post.as_ref().is_some_and(|p| p.atmosphere.is_some()),
                );
                // The wind time for the vertex sway (0 without wind).
                u.light_color[3] = engine_render::WindSettings::uniform_value(
                    self.post.as_ref().and_then(|p| p.wind.as_ref()),
                );
                if let Some(c) = &self.surface_cracks {
                    let ([x, y, z], [r, g, b]) = (c.anchor, c.tint);
                    u.cracks = [x, y, z, c.strength];
                    u.crack_tint = [r, g, b, 0.0];
                    let [r, g, b] = c.groove;
                    u.crack_groove = [r, g, b, c.lip];
                }
                u
            }),
        );
        // Upload all per-draw uniforms first (bounded by validate_packet). One write of the whole
        // table by default: the per-draw `write_buffer` calls cost about 4 us each (plan 16-01).
        if self.batch_uniforms {
            let stride = DRAW_UNIFORM_STRIDE as usize;
            let total = scene_total + transparent.len();
            self.uniform_staging.clear();
            self.uniform_staging.resize(total * stride, 0);
            for (i, d) in packet
                .passes
                .iter()
                .flat_map(|p| p.draws.iter())
                .chain(transparent.iter())
                .enumerate()
            {
                let u = DrawUniform::from_draw_jittered(d, jitter.as_ref());
                let bytes = bytemuck::bytes_of(&u);
                self.uniform_staging[i * stride..i * stride + bytes.len()].copy_from_slice(bytes);
            }
            if total > 0 {
                self.queue
                    .write_buffer_counted(&self.uniform_buffer, 0, &self.uniform_staging);
            }
        } else {
            for d in packet
                .passes
                .iter()
                .flat_map(|p| p.draws.iter())
                .chain(transparent.iter())
            {
                self.queue.write_buffer_counted(
                    &self.uniform_buffer,
                    draw_uniform_offset(draw_index),
                    bytemuck::bytes_of(&DrawUniform::from_draw_jittered(d, jitter.as_ref())),
                );
                draw_index += 1;
            }
        }
        timings.uniforms_ms = ms_since(t_uniforms);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        if let Some(f) = &inst_frame {
            self.inst.record_rebase(&self.device, &mut encoder, f);
        }
        let t_scene = std::time::Instant::now();
        let frame_slot = self.frame_ts.as_mut().and_then(TsRing::begin_frame);
        let mut stamps = match (self.frame_ts.as_ref(), frame_slot) {
            (Some(t), Some(i)) => t.stamps(i),
            _ => Stamps::none(),
        };
        let want_rt = self
            .post
            .as_ref()
            .is_some_and(|p| p.ray_tracing.is_some_and(|r| r.any()));
        let rt_possible = hdr && want_rt && self.rt.is_some();
        let plan = match (self.post_chain.as_mut(), self.post.as_ref()) {
            (Some(chain), Some(post)) if hdr => {
                chain.plan(post, rt_possible, self.caps.compute && !self.hist_off)
            }
            _ => PostPlan::default(),
        };
        // The ground cloud shadow window (v1.29): zero (off) unless the pass runs this frame.
        let window = match (self.post.as_ref(), plan.cloud_shadow) {
            (Some(p), true) => crate::post::cloud_shadow_window(p),
            _ => [0.0; 8],
        };
        self.queue
            .write_buffer_counted(&self.cloud_mask.2, 0, bytemuck::cast_slice(&window));
        // Froxel fog (Phase 28): needs the HDR chain and compute; otherwise it is skipped.
        let fog_cfg: Option<engine_render::FogSettings> =
            self.post.as_ref().and_then(|p| p.fog.clone()).filter(|f| {
                let ok = f.validate().is_ok();
                if !ok {
                    tracing::warn!("fog settings out of range, fog skipped");
                }
                ok && hdr && self.caps.compute && !self.cs_off
            });
        match (&fog_cfg, self.fog.as_ref().map(crate::fog::FogState::grid)) {
            (Some(f), Some(g)) if g != f.grid => self.fog = None,
            (None, Some(_)) => {
                if let Some(s) = self.fog.as_mut() {
                    s.invalidate();
                }
            }
            _ => {}
        }
        if let Some(f) = &fog_cfg
            && self.fog.is_none()
        {
            self.fog = Some(crate::fog::FogState::new(&self.device, HDR_FORMAT, f.grid));
        }
        let fog_size = self.render_size();
        // Water plane (Phase 87): needs the HDR chain.
        let water_cfg: Option<engine_render::WaterSettings> = self
            .post
            .as_ref()
            .and_then(|p| p.water.clone())
            .filter(|w| {
                let ok = w.validate().is_ok();
                if !ok {
                    tracing::warn!("water settings out of range, water skipped");
                }
                ok && hdr
            });
        if water_cfg.is_some() && self.water.is_none() {
            self.water = Some(crate::water::WaterState::new(&self.device, HDR_FORMAT));
        }
        // Screen-space reflections (v1.22): need the HDR chain and the sky probe they replace.
        let ssr_cfg: Option<engine_render::ScreenSpaceReflections> = self
            .post
            .as_ref()
            .and_then(|p| p.ssr)
            .filter(|s| s.is_active() && hdr && self.ibl_intensity > 0.0);
        if ssr_cfg.is_some() && self.ssr.is_none() {
            self.ssr = Some(crate::ssr::SsrState::new(&self.device, HDR_FORMAT));
        }
        // Light shafts (v1.22): need the HDR chain and the sun in front of the camera.
        let shafts_cfg: Option<(engine_render::LightShafts, [f32; 2])> = self
            .post
            .as_ref()
            .and_then(|p| p.shafts.map(|s| (s, p.view_proj)))
            .filter(|(s, _)| s.is_active() && hdr)
            .and_then(|(s, vp)| {
                let (w, h) = self.render_size();
                s.sun_pixel(
                    &engine_render::ShaftFrame { view_proj: vp },
                    w as usize,
                    h as usize,
                )
                .map(|px| (s, px))
            });
        if shafts_cfg.is_some() && self.shafts.is_none() {
            self.shafts = Some(crate::shafts::ShaftsState::new(&self.device, HDR_FORMAT));
        }
        let flags = FrameFlags {
            shafts: shafts_cfg.is_some(),
            fog: fog_cfg.is_some(),
            water: water_cfg.is_some(),
            ssr: ssr_cfg.is_some(),
            size: self.render_size(),
            hdr,
            cull: self.culler.is_some() && self.cull_frame.is_some(),
            inst: inst_frame
                .as_ref()
                .map_or_else(InstPlan::default, |f| InstPlan {
                    draw: true,
                    gpu_cull: f.gpu,
                    occlusion: f.occlusion,
                }),
            shadow: shadow_on,
            contact: contact_on,
            ao: ao_frame.is_some(),
            oit: !transparent.is_empty(),
            finish: frame_graph::FinishPlan {
                grade: hdr && self.post.as_ref().is_some_and(|p| p.grade.is_active()),
                taa: hdr && taa_cfg.is_some(),
                dof: hdr
                    && self
                        .post
                        .as_ref()
                        .is_some_and(|p| p.dof.is_some_and(|d| d.is_active())),
            },
            cluster: cluster_cells.is_some(),
            local_shadow: local_tiles > 0 && has_casters,
            rt: rt_possible,
            post: plan,
            #[cfg(feature = "egui-overlay")]
            overlay: self.overlay.has_pending(),
            #[cfg(not(feature = "egui-overlay"))]
            overlay: false,
            text: self.text.has_pending(),
        };
        // The composite writes the LDR intermediate while a finishing pass follows it.
        let finish_view: Option<wgpu::TextureView> = if flags.finish.any() {
            let format = self.color_format;
            let size = self.render_size();
            let device = &self.device;
            Some(
                self.finish
                    .get_or_insert_with(|| crate::finish::FinishChain::new(format))
                    .ldr_view(device, size),
            )
        } else {
            None
        };
        let post_out: &wgpu::TextureView = finish_view.as_ref().unwrap_or(color_view);
        // TAA: the motion vectors and the history at their sizes, and whether last frame's
        // output may be read (first frame, resize, scale change and reset all say no).
        let internal = self.render_size();
        let mut taa_valid = false;
        let mut taa_target: Option<wgpu::TextureView> = None;
        if let (true, Some(t)) = (flags.finish.taa, taa_cfg) {
            let (size, device) = (self.size, &self.device);
            let reset = self.post.as_ref().is_some_and(|p| p.history_reset);
            let finish = self.finish.as_mut().expect("finish chain exists");
            if flags.finish.grade || flags.finish.dof {
                taa_target = Some(finish.ldr_b_view(device, size));
            }
            let state = finish.taa_state(device);
            state.ensure(device, internal, size);
            taa_valid = state.tracker.update(
                engine_render::HistoryKey {
                    display: size,
                    internal,
                },
                reset,
            );
            let _ = t;
        } else if let Some(state) = self.finish.as_mut().and_then(|f| f.taa.as_mut()) {
            state.tracker.clear();
        }
        if !transparent.is_empty() {
            let size = self.render_size();
            let state = self
                .oit
                .get_or_insert_with(|| crate::oit::OitState::new(&self.device, HDR_FORMAT));
            state.ensure(&self.device, size);
            for d in &transparent {
                if let Some(e) = self.pipelines.get(&d.pipeline) {
                    state.pipeline(&self.device, d.pipeline, &e.desc, &self.layouts)?;
                }
            }
        }
        let order = self
            .frame_graph
            .order(flags)
            .map_err(RenderError::Backend)?;
        let (mut cull_active, mut traced) = (false, false);
        // Overlay uploads that must be submitted before the frame's own buffer.
        #[allow(unused_mut)]
        let mut extra_buffers: Vec<wgpu::CommandBuffer> = Vec::new();
        // Runs one post pass method with the frame's post context (ray tracing inputs exist only
        // when the acceleration structure was built this frame).
        macro_rules! post_pass {
            ($method:ident $(, $arg:expr)*) => {{
                let (Some(chain), Some(post), Some(depth)) = (
                    self.post_chain.as_mut(),
                    self.post.as_ref(),
                    self.depth.as_ref(),
                ) else {
                    return Err(RenderError::Backend("post chain missing".into()));
                };
                let rt = match (self.rt.as_ref(), traced) {
                    (Some(RtState { scene, trace }), true) => trace.as_ref().zip(scene.tlas()),
                    _ => None,
                };
                let ctx = PostCtx {
                    device: &self.device,
                    queue: &self.queue,
                    post,
                    depth: &depth.1,
                    out: post_out,
                    rt,
                    compute: self.caps.compute && !self.cs_off,
                };
                chain.$method(&ctx, &mut encoder, &mut stamps $(, $arg)*);
            }};
        }
        let mut t_post = std::time::Instant::now();
        for pass_name in order {
            let t_pass = std::time::Instant::now();
            match pass_name {
                frame_graph::CULL => {
                    cull_active = self.record_cull(packet, &mut encoder, &mut stamps);
                }
                frame_graph::LOCAL_SHADOW => {
                    self.record_local_shadows(
                        local_tiles,
                        packet,
                        inst_frame.as_ref(),
                        &mut encoder,
                        &mut stamps,
                    )?;
                }
                frame_graph::CLUSTER_CULL => {
                    if let (Some(cells), Some(culler)) =
                        (cluster_cells, self.cluster_culler.as_ref())
                    {
                        let pass_ts = stamps.pass(frame_graph::CLUSTER_CULL);
                        let ts = pass_ts.as_ref().map(|t| (&t.set, t.begin, t.end));
                        culler.record(&mut encoder, cells, ts);
                    }
                }
                frame_graph::SHADOW => {
                    if let Some(f) = shadow_frame.as_ref() {
                        self.record_shadows(
                            f,
                            packet,
                            inst_frame.as_ref(),
                            &mut encoder,
                            &mut stamps,
                        )?;
                    }
                }
                frame_graph::CONTACT => {
                    if let Some(f) = shadow_frame.as_ref() {
                        self.record_contact(f, hdr, color_view, &mut encoder, &mut stamps)?;
                    }
                }
                frame_graph::AO_DEPTH | frame_graph::AO | frame_graph::AO_DENOISE => {
                    let (stage, name) = match pass_name {
                        frame_graph::AO_DEPTH => (crate::ao::Stage::Depth, frame_graph::AO_DEPTH),
                        frame_graph::AO => (crate::ao::Stage::Ao, frame_graph::AO),
                        _ => (crate::ao::Stage::Denoise, frame_graph::AO_DENOISE),
                    };
                    if let (Some(state), Some(depth)) = (self.ao.as_mut(), self.depth.as_ref()) {
                        let pass_ts = stamps.pass(name);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        state.record_stage(&self.device, &mut encoder, stage, &depth.1, ts);
                    }
                }
                frame_graph::AO_APPLY => {
                    if let (Some(state), Some(depth), Some(a)) =
                        (self.ao.as_mut(), self.depth.as_ref(), ao_frame.as_ref())
                    {
                        let (view, format) = match (&self.post_chain, hdr) {
                            (Some(chain), true) => (chain.scene_view(), HDR_FORMAT),
                            _ => (color_view, self.color_format),
                        };
                        let pass_ts = stamps.pass(frame_graph::AO_APPLY);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        let _ = a;
                        state.record_apply(&self.device, &mut encoder, view, format, &depth.1, ts);
                    }
                }
                frame_graph::CLOUD_SHADOW => {
                    post_pass!(cloud_shadow, &self.cloud_mask.1, &self.cloud_mask.2)
                }
                frame_graph::SCENE => {
                    let last_pass = packet.passes.len().saturating_sub(1);
                    let scene_ts = (!packet.passes.is_empty())
                        .then(|| stamps.pass("scene"))
                        .flatten();
                    let mut index = 0usize;
                    for (pass_no, pass) in packet.passes.iter().enumerate() {
                        let depth_view = if pass.depth_target.is_some() {
                            Some(
                                &self
                                    .depth
                                    .as_ref()
                                    .ok_or_else(|| {
                                        RenderError::Backend("depth target missing".into())
                                    })?
                                    .1,
                            )
                        } else {
                            None
                        };
                        // With post the sky and space are composited later: the scene clears to black.
                        let [r, g, b, a] = if hdr { [0.0; 4] } else { pass.clear_color };
                        let scene_view = match (&self.post_chain, hdr) {
                            (Some(chain), true) => chain.scene_view(),
                            _ => color_view,
                        };
                        let color_op = wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: f64::from(r),
                                g: f64::from(g),
                                b: f64::from(b),
                                a: f64::from(a),
                            }),
                            store: wgpu::StoreOp::Store,
                        };
                        let attach = |view| wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: color_op,
                        };
                        let first = Some(attach(scene_view));
                        // The HDR scene pass has a second target: shading normal and material id.
                        let second = match (&self.post_chain, hdr) {
                            (Some(chain), true) => Some(attach(chain.gbuf_view())),
                            _ => None,
                        };
                        let attachments = [first, second];
                        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some(&pass.name),
                            color_attachments: if hdr {
                                &attachments[..]
                            } else {
                                &attachments[..1]
                            },
                            depth_stencil_attachment: depth_view.map(|view| {
                                wgpu::RenderPassDepthStencilAttachment {
                                    view,
                                    depth_ops: Some(wgpu::Operations {
                                        load: wgpu::LoadOp::Clear(pass.clear_depth),
                                        store: wgpu::StoreOp::Store,
                                    }),
                                    stencil_ops: None,
                                }
                            }),
                            timestamp_writes: scene_ts
                                .as_ref()
                                .and_then(|t| t.writes(pass_no == 0, pass_no == last_pass))
                                .map(|(set, b, e)| wgpu::RenderPassTimestampWrites {
                                    query_set: set,
                                    beginning_of_pass_write_index: b,
                                    end_of_pass_write_index: e,
                                }),
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        rp.set_bind_group(0, &self.frame_bind_group, &[]);
                        let args = if cull_active {
                            self.culler.as_ref().map(GpuCuller::args)
                        } else {
                            None
                        };
                        // Per-pass state the draws of the pass share: skip the redundant calls.
                        let mut last_pipeline: Option<PipelineId> = None;
                        let mut last_texture: Option<Option<TextureId>> = None;
                        let mut last_index_buffer: Option<BufferId> = None;
                        let camera_cull = self
                            .draw_cull_vp
                            .map(|vp| engine_render::InstanceCullFrame::new(&vp, 0.0));
                        for d in &pass.draws {
                            if let (Some(fr), Some((c, r))) =
                                (&camera_cull, self.mesh_bounds.get(&d.mesh.vertex_buffer))
                                && !engine_render::instance_visible(fr, (*c).into(), *r, &d.model)
                            {
                                index += 1;
                                continue;
                            }
                            let entry = self
                                .pipelines
                                .get(&d.pipeline)
                                .ok_or_else(|| RenderError::Backend("pipeline missing".into()))?;
                            let textured = &entry.textured;
                            let pipeline = if hdr {
                                entry.hdr.as_ref().ok_or_else(|| {
                                    RenderError::Backend("hdr pipeline missing".into())
                                })?
                            } else {
                                &entry.ldr
                            };
                            let buffer = self
                                .buffers
                                .get(&d.mesh.vertex_buffer)
                                .ok_or_else(|| RenderError::Backend("buffer missing".into()))?;
                            let offset =
                                u32::try_from(draw_uniform_offset(index)).map_err(|_| {
                                    RenderError::Backend("uniform offset overflow".into())
                                })?;
                            if last_pipeline != Some(d.pipeline) {
                                rp.set_pipeline(pipeline);
                                last_pipeline = Some(d.pipeline);
                            }
                            rp.set_bind_group(1, &self.draw_bind_group, &[offset]);
                            if *textured && last_texture != Some(d.texture) {
                                last_texture = Some(d.texture);
                                let bg = match d.texture {
                                    Some(t) => {
                                        &self
                                            .textures
                                            .get(&t)
                                            .ok_or_else(|| {
                                                RenderError::Backend("texture missing".into())
                                            })?
                                            .bind_group
                                    }
                                    None => &self.default_texture.bind_group,
                                };
                                rp.set_bind_group(2, bg, &[]);
                            }
                            rp.set_vertex_buffer(0, buffer.slice(..));
                            match d.mesh.index {
                                Some(ix) => {
                                    let ib = self.buffers.get(&ix.buffer).ok_or_else(|| {
                                        RenderError::Backend("index buffer missing".into())
                                    })?;
                                    if last_index_buffer != Some(ix.buffer) {
                                        rp.set_index_buffer(
                                            ib.slice(..),
                                            wgpu::IndexFormat::Uint32,
                                        );
                                        last_index_buffer = Some(ix.buffer);
                                    }
                                    match args {
                                        Some(a) => {
                                            crate::frame_counters::draw(ix.count, 1);
                                            rp.draw_indexed_indirect(
                                                a,
                                                index as u64 * INDIRECT_ARGS_BYTES,
                                            )
                                        }
                                        None => {
                                            crate::frame_counters::draw(ix.count, 1);
                                            rp.draw_indexed(ix.first..ix.first + ix.count, 0, 0..1)
                                        }
                                    }
                                }
                                None => {
                                    crate::frame_counters::draw(d.mesh.vertex_count, 1);
                                    rp.draw(0..d.mesh.vertex_count, 0..1)
                                }
                            }
                            index += 1;
                        }
                    }
                    timings.scene_encode_ms = ms_since(t_scene);
                    t_post = std::time::Instant::now();
                }
                frame_graph::INST_CULL => {
                    if let Some(f) = &inst_frame {
                        let pass_ts = stamps.pass(frame_graph::INST_CULL);
                        let ts = pass_ts.as_ref().map(|t| (&t.set, t.begin, t.end));
                        self.inst.record_cull(&self.device, &mut encoder, f, 0, ts);
                        if !f.occlusion {
                            self.inst.record_readback(&mut encoder, f);
                        }
                    }
                }
                frame_graph::INST_DRAW | frame_graph::INST_DRAW_LATE => {
                    if let Some(f) = &inst_frame {
                        let late = pass_name == frame_graph::INST_DRAW_LATE;
                        self.record_instance_draw(
                            f,
                            usize::from(late),
                            pass_name,
                            hdr,
                            color_view,
                            &mut encoder,
                            &mut stamps,
                        )?;
                    }
                }
                frame_graph::DEPTH_PYRAMID => {
                    if let (Some(_), Some(depth)) = (&inst_frame, self.depth.as_ref()) {
                        let pass_ts = stamps.pass(frame_graph::DEPTH_PYRAMID);
                        if let Some(t) = &pass_ts {
                            t.stamp_begin(&mut encoder);
                        }
                        self.inst
                            .record_pyramid(&self.device, &mut encoder, &depth.1);
                        if let Some(t) = &pass_ts {
                            t.stamp_end(&mut encoder);
                        }
                    }
                }
                frame_graph::OCC_CULL => {
                    if let Some(f) = &inst_frame {
                        let pass_ts = stamps.pass(frame_graph::OCC_CULL);
                        let ts = pass_ts.as_ref().map(|t| (&t.set, t.begin, t.end));
                        self.inst.record_cull(&self.device, &mut encoder, f, 1, ts);
                        self.inst.record_readback(&mut encoder, f);
                    }
                }
                frame_graph::AS_BUILD => {
                    if let Some(rt) = self.rt.as_mut() {
                        if rt.trace.as_ref().map(crate::rt::RtTrace::size) != Some(internal) {
                            rt.trace = Some(crate::rt::RtTrace::new(&self.device, internal));
                        }
                        let draws: Vec<&engine_render::DrawCommand> = packet
                            .passes
                            .iter()
                            .flat_map(|p| p.draws.iter())
                            .chain(packet.rt_only_draws.iter())
                            .filter(|d| crate::rt::casts(d.mesh.layout) && d.mesh.vertex_count >= 3)
                            .collect();
                        // The `as-build` stamps bracket the BLAS and TLAS builds (empty compute passes:
                        // pass-boundary stamps need no encoder-level timestamp feature).
                        let as_ts: Option<PassTs> = (!packet.passes.is_empty())
                            .then(|| stamps.pass("as-build"))
                            .flatten();
                        if let Some(t) = &as_ts {
                            t.stamp_begin(&mut encoder);
                        }
                        traced = rt.scene.prepare(
                            &self.device,
                            &mut encoder,
                            &draws,
                            &self.buffers,
                            self.post
                                .as_ref()
                                .is_some_and(|p| p.ray_tracing.is_some_and(|r| r.morph_blas)),
                        );
                        if let Some(t) = &as_ts {
                            t.stamp_end(&mut encoder);
                        }
                    }
                }
                frame_graph::VELOCITY => {
                    if let (Some(finish), Some(depth), Some(post)) = (
                        self.finish.as_mut(),
                        self.depth.as_ref(),
                        self.post.as_ref(),
                    ) {
                        let state = finish.taa_state(&self.device);
                        let pass_ts = stamps.pass(frame_graph::VELOCITY);
                        if let Some(t) = &pass_ts {
                            t.stamp_begin(&mut encoder);
                        }
                        state.record_static(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            &depth.1,
                            &crate::taa::VelocityInputs {
                                inv_view_proj: post.inv_view_proj,
                                prev_view_proj: post.prev_view_proj,
                                motion: post.camera_motion_m,
                                size: internal,
                                jitter_ndc: jitter.map_or([0.0; 2], |j| [j.w_axis.x, j.w_axis.y]),
                            },
                        );
                        // Draws that moved by themselves get their own vectors on top.
                        let mut objs = Vec::new();
                        let mut moving = Vec::new();
                        for m in motion.iter().take(crate::taa::MAX_MOVING) {
                            let Some(d) = packet
                                .passes
                                .first()
                                .and_then(|p| p.draws.get(m.draw_index as usize))
                            else {
                                continue;
                            };
                            let Some(stride) =
                                crate::pipeline::position_first_stride(d.mesh.layout)
                            else {
                                continue;
                            };
                            let j = jitter.map_or(d.mvp, |j| j * d.mvp);
                            objs.push(crate::taa::ObjUniform {
                                mvp_jittered: j.to_cols_array_2d(),
                                mvp: d.mvp.to_cols_array_2d(),
                                prev_mvp: m.prev_mvp.to_cols_array_2d(),
                            });
                            moving.push((d, stride));
                        }
                        if !objs.is_empty() {
                            state.write_objects(&self.queue, &objs);
                            for (_, stride) in &moving {
                                state.ensure_object_pipeline(&self.device, *stride);
                            }
                            if let Some(v) = state.velocity_view() {
                                let mut rp =
                                    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                        label: Some("velocity-objects"),
                                        color_attachments: &[Some(
                                            wgpu::RenderPassColorAttachment {
                                                view: v,
                                                depth_slice: None,
                                                resolve_target: None,
                                                ops: wgpu::Operations {
                                                    load: wgpu::LoadOp::Load,
                                                    store: wgpu::StoreOp::Store,
                                                },
                                            },
                                        )],
                                        depth_stencil_attachment: Some(
                                            wgpu::RenderPassDepthStencilAttachment {
                                                view: &depth.1,
                                                depth_ops: None,
                                                stencil_ops: None,
                                            },
                                        ),
                                        timestamp_writes: None,
                                        occlusion_query_set: None,
                                        multiview_mask: None,
                                    });
                                for (k, (d, stride)) in moving.iter().enumerate() {
                                    let (Some(pipe), Some(vb)) = (
                                        state.object_pipeline(*stride),
                                        self.buffers.get(&d.mesh.vertex_buffer),
                                    ) else {
                                        continue;
                                    };
                                    rp.set_pipeline(pipe);
                                    rp.set_bind_group(
                                        0,
                                        state.obj_group(),
                                        &[k as u32 * crate::taa::OBJ_STRIDE as u32],
                                    );
                                    rp.set_vertex_buffer(0, vb.slice(..));
                                    match d.mesh.index {
                                        Some(ix) => {
                                            let Some(ib) = self.buffers.get(&ix.buffer) else {
                                                continue;
                                            };
                                            rp.set_index_buffer(
                                                ib.slice(..),
                                                wgpu::IndexFormat::Uint32,
                                            );
                                            {
                                                crate::frame_counters::draw(ix.count, 1);
                                                rp.draw_indexed(
                                                    ix.first..ix.first + ix.count,
                                                    0,
                                                    0..1,
                                                )
                                            };
                                        }
                                        None => {
                                            crate::frame_counters::draw(d.mesh.vertex_count, 1);
                                            rp.draw(0..d.mesh.vertex_count, 0..1)
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(t) = &pass_ts {
                            t.stamp_end(&mut encoder);
                        }
                    }
                }
                frame_graph::TAA => {
                    if let (Some(finish), Some(src), Some(t)) =
                        (self.finish.as_mut(), finish_view.as_ref(), taa_cfg)
                    {
                        let pass_ts = stamps.pass(frame_graph::TAA);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        let out = taa_target.as_ref().unwrap_or(color_view);
                        let size = self.size;
                        finish.taa_state(&self.device).record_resolve(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            src,
                            out,
                            taa_valid,
                            &t,
                            (internal, size),
                            self.post.as_ref().map_or([0.0; 2], |p| {
                                engine_render::jitter_pixels(p.frame_index, t.phases())
                            }),
                            ts,
                        );
                    }
                }
                frame_graph::OIT_ACCUM => {
                    if let (Some(state), Some(depth)) = (self.oit.as_ref(), self.depth.as_ref())
                        && let Some((accum, reveal)) = state.views()
                    {
                        let pass_ts = stamps.pass(frame_graph::OIT_ACCUM);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        let target = |view, v: f64| {
                            Some(wgpu::RenderPassColorAttachment {
                                view,
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color {
                                        r: v,
                                        g: v,
                                        b: v,
                                        a: v,
                                    }),
                                    store: wgpu::StoreOp::Store,
                                },
                            })
                        };
                        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("oit-accum"),
                            color_attachments: &[target(accum, 0.0), target(reveal, 1.0)],
                            depth_stencil_attachment: Some(
                                wgpu::RenderPassDepthStencilAttachment {
                                    view: &depth.1,
                                    depth_ops: None,
                                    stencil_ops: None,
                                },
                            ),
                            timestamp_writes: ts,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        rp.set_bind_group(0, &self.frame_bind_group, &[]);
                        for (k, d) in transparent.iter().enumerate() {
                            let (Some(pipeline), Some(vb)) = (
                                state.pipeline_of(d.pipeline),
                                self.buffers.get(&d.mesh.vertex_buffer),
                            ) else {
                                continue;
                            };
                            let Ok(offset) = u32::try_from(draw_uniform_offset(scene_total + k))
                            else {
                                continue;
                            };
                            rp.set_pipeline(pipeline);
                            rp.set_bind_group(1, &self.draw_bind_group, &[offset]);
                            let tex = match d.texture {
                                Some(t) => self.textures.get(&t).unwrap_or(&self.default_texture),
                                None => &self.default_texture,
                            };
                            rp.set_bind_group(2, &tex.bind_group, &[]);
                            rp.set_vertex_buffer(0, vb.slice(..));
                            match d.mesh.index {
                                Some(ix) => {
                                    let Some(ib) = self.buffers.get(&ix.buffer) else {
                                        continue;
                                    };
                                    rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                                    {
                                        crate::frame_counters::draw(ix.count, 1);
                                        rp.draw_indexed(ix.first..ix.first + ix.count, 0, 0..1)
                                    };
                                }
                                None => {
                                    crate::frame_counters::draw(d.mesh.vertex_count, 1);
                                    rp.draw(0..d.mesh.vertex_count, 0..1)
                                }
                            }
                        }
                    }
                }
                frame_graph::OIT_RESOLVE => {
                    if let (Some(state), Some(chain)) =
                        (self.oit.as_ref(), self.post_chain.as_ref())
                    {
                        let pass_ts = stamps.pass(frame_graph::OIT_RESOLVE);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        state.record_resolve(
                            &self.device,
                            &mut encoder,
                            chain.composite_view(),
                            ts,
                        );
                    }
                }
                frame_graph::SHAFTS => {
                    if let (Some(shafts), Some((cfg, sun)), Some(chain), Some(depth)) = (
                        self.shafts.as_mut(),
                        shafts_cfg.as_ref(),
                        self.post_chain.as_ref(),
                        self.depth.as_ref(),
                    ) {
                        let pass_ts = stamps.pass(frame_graph::SHAFTS);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        shafts.record(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            cfg,
                            *sun,
                            &depth.1,
                            chain.size(),
                            chain.composite_texture(),
                            chain.composite_view(),
                            ts,
                        );
                    }
                }
                frame_graph::SSR => {
                    if let (Some(ssr), Some(cfg), Some(post), Some(chain), Some(depth)) = (
                        self.ssr.as_mut(),
                        ssr_cfg.as_ref(),
                        self.post.as_ref(),
                        self.post_chain.as_ref(),
                        self.depth.as_ref(),
                    ) {
                        let pass_ts = stamps.pass(frame_graph::SSR);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        ssr.record(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            cfg,
                            &crate::ssr::SsrInputs {
                                frame: engine_render::SsrFrame {
                                    view_proj: post.view_proj,
                                    inv_view_proj: post.inv_view_proj,
                                    z_near: post.z_near,
                                },
                                ibl_intensity: self.ibl_intensity,
                                depth: &depth.1,
                                gbuf: chain.gbuf_view(),
                                ibl: &self.lighting_buffers.ibl,
                                size: chain.size(),
                            },
                            chain.composite_texture(),
                            chain.composite_view(),
                            ts,
                        );
                    }
                }
                frame_graph::WATER => {
                    if let (Some(water), Some(cfg), Some(post), Some(chain), Some(depth)) = (
                        self.water.as_mut(),
                        water_cfg.as_ref(),
                        self.post.as_ref(),
                        self.post_chain.as_ref(),
                        self.depth.as_ref(),
                    ) {
                        let pass_ts = stamps.pass(frame_graph::WATER);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        water.record(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            cfg,
                            post,
                            chain.composite_texture(),
                            chain.composite_view(),
                            &depth.1,
                            chain.size(),
                            ts,
                        );
                    }
                }
                frame_graph::FOG_INJECT => {
                    if let (Some(fog), Some(cfg), Some(post)) =
                        (self.fog.as_mut(), fog_cfg.as_ref(), self.post.as_ref())
                    {
                        fog.prepare(&self.queue, cfg, post, fog_size);
                        let t = stamps.pass(frame_graph::FOG_INJECT);
                        fog.record_inject(
                            &mut encoder,
                            t.as_ref().map(|t| (&t.set, t.begin, t.end)),
                        );
                    }
                }
                frame_graph::FOG_LIGHT => {
                    if let Some(fog) = self.fog.as_ref() {
                        let map = self.shadow.as_ref().and_then(|s| s.map.as_ref());
                        let t = stamps.pass(frame_graph::FOG_LIGHT);
                        fog.record_light(
                            &self.device,
                            &mut encoder,
                            &crate::fog::LightInputs {
                                frame: &self.frame_buffer,
                                lights: &self.lights_buffer,
                                shadow: &self.shadow_buffer,
                                shadow_view: map.map_or(&self.shadow_dummy.1, |m| &m.array_view),
                                cmp: &self.shadow_sampler,
                                pool: &self.lighting_buffers.pool,
                                cluster: &self.lighting_buffers.cluster,
                                ext: &self.lighting_buffers.ext,
                            },
                            t.as_ref().map(|t| (&t.set, t.begin, t.end)),
                        );
                    }
                }
                frame_graph::FOG_INTEGRATE => {
                    if let Some(fog) = self.fog.as_mut() {
                        let t = stamps.pass(frame_graph::FOG_INTEGRATE);
                        fog.record_integrate(
                            &mut encoder,
                            t.as_ref().map(|t| (&t.set, t.begin, t.end)),
                        );
                        fog.finish_frame();
                    }
                }
                frame_graph::FOG_APPLY => {
                    if let (Some(fog), Some(chain), Some(depth)) = (
                        self.fog.as_ref(),
                        self.post_chain.as_ref(),
                        self.depth.as_ref(),
                    ) {
                        let pass_ts = stamps.pass(frame_graph::FOG_APPLY);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        fog.record_apply(
                            &self.device,
                            &mut encoder,
                            chain.composite_view(),
                            &depth.1,
                            ts,
                        );
                    }
                }
                frame_graph::LUTS => post_pass!(luts),
                frame_graph::CLOUDS => post_pass!(clouds),
                frame_graph::RT_TRACE => post_pass!(rt_trace),
                frame_graph::DENOISE => post_pass!(denoise),
                frame_graph::SKY => post_pass!(sky),
                frame_graph::EXPOSURE_HIST => post_pass!(exposure_histogram),
                frame_graph::EXPOSURE => post_pass!(exposure),
                frame_graph::GLARE => post_pass!(glare),
                frame_graph::BLOOM => post_pass!(bloom),
                frame_graph::COMPOSITE => post_pass!(composite),
                frame_graph::DOF => {
                    if let (Some(finish), Some(src), Some(post), Some(depth)) = (
                        self.finish.as_mut(),
                        finish_view.as_ref(),
                        self.post.as_ref(),
                        self.depth.as_ref(),
                    ) && let Some(dof) = post.dof
                    {
                        let src = taa_target.as_ref().unwrap_or(src);
                        let size = self.size;
                        let out = if flags.finish.grade {
                            finish.ldr_c_view(&self.device, size)
                        } else {
                            color_view.clone()
                        };
                        let pass_ts = stamps.pass(frame_graph::DOF);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        finish.record_dof(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            src,
                            &depth.1,
                            &out,
                            &dof,
                            post.z_near,
                            ts,
                        );
                    }
                }
                frame_graph::GRADE => {
                    if let (Some(finish), Some(src), Some(post)) = (
                        self.finish.as_mut(),
                        finish_view.as_ref(),
                        self.post.as_ref(),
                    ) {
                        let src = taa_target.as_ref().unwrap_or(src);
                        let dof_view = flags
                            .finish
                            .dof
                            .then(|| finish.ldr_c_view(&self.device, self.size));
                        let src = dof_view.as_ref().unwrap_or(src);
                        let pass_ts = stamps.pass(frame_graph::GRADE);
                        let ts = pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                            |(set, b, e)| wgpu::RenderPassTimestampWrites {
                                query_set: set,
                                beginning_of_pass_write_index: b,
                                end_of_pass_write_index: e,
                            },
                        );
                        finish.record_grade(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            src,
                            color_view,
                            &post.grade,
                            ts,
                        );
                    }
                }
                frame_graph::TEXT => {
                    self.text.record(
                        &self.device,
                        &self.queue,
                        &mut encoder,
                        color_view,
                        self.color_format,
                        self.size,
                    );
                }
                frame_graph::OVERLAY => {
                    #[cfg(feature = "egui-overlay")]
                    {
                        // egui owns its render pass, so the stamps bracket it with empty passes.
                        let ov_ts: Option<PassTs> = self
                            .overlay
                            .has_pending()
                            .then(|| stamps.pass("overlay"))
                            .flatten();
                        if let Some(t) = &ov_ts {
                            t.stamp_begin(&mut encoder);
                        }
                        extra_buffers = self.overlay.record(
                            &self.device,
                            &self.queue,
                            &mut encoder,
                            color_view,
                            self.color_format,
                            self.size,
                        );
                        if let Some(t) = &ov_ts {
                            t.stamp_end(&mut encoder);
                        }
                    }
                }
                other => {
                    return Err(RenderError::Backend(format!("unknown frame pass {other}")));
                }
            }
            // CPU encode time of the pass: the timer when the device has no timestamp queries.
            timings.cpu_passes.push(pass_name, ms_since(t_pass));
        }
        timings.post_encode_ms = ms_since(t_post);
        let stamped = match (self.frame_ts.as_mut(), frame_slot) {
            (Some(t), Some(i)) => t.finish(i, stamps.into_names(), &mut encoder),
            _ => false,
        };
        let t_submit = std::time::Instant::now();
        let submitted = self
            .queue
            .submit(extra_buffers.into_iter().chain(Some(encoder.finish())));
        timings.queue_submit_ms = ms_since(t_submit);
        // An offscreen target has no present to pace the CPU: without this bound a fast CPU
        // queues frames far ahead of a slow adapter and every GPU readback (visible counts,
        // timestamps) arrives only after the whole backlog.
        self.in_flight.push_back(submitted);
        if self.in_flight.len() > MAX_FRAMES_IN_FLIGHT
            && let Some(oldest) = self.in_flight.pop_front()
        {
            let t_wait = std::time::Instant::now();
            let _ = self.device.poll(wgpu::PollType::Wait {
                submission_index: Some(oldest),
                timeout: None,
            });
            timings.pace_wait_ms = ms_since(t_wait);
        }
        if let (Some(t), Some(i), true) = (self.frame_ts.as_mut(), frame_slot, stamped) {
            t.after_submit(i);
        }
        if let (Some(rb), Some(slot)) = (self.cull_rb.as_ref(), self.cull_rb_slot.take()) {
            rb.start(slot);
        }
        self.inst.start_readback();
        let acquire_present_ms = self.cpu_timings.acquire_present_ms;
        (
            timings.draw_calls,
            timings.triangles,
            timings.uploads,
            timings.upload_bytes,
            timings.bind_groups,
        ) = crate::frame_counters::take();
        self.cpu_timings = timings;
        self.cpu_timings.acquire_present_ms = acquire_present_ms;
        Ok(())
    }
}

#[cfg(feature = "egui-overlay")]
impl WgpuBackend {
    /// Stage the overlay painted over the next submitted frame (read-only egui output).
    pub fn set_overlay(&mut self, data: crate::overlay::OverlayData) {
        self.overlay.stage(data);
    }

    /// True once after the painter was rebuilt for a new surface format; the overlay producer
    /// should then resend its font atlas (IN-02).
    pub fn take_overlay_renderer_rebuilt(&mut self) -> bool {
        self.overlay.take_rebuilt()
    }
}

impl RenderBackend for WgpuBackend {
    fn create_buffer(&mut self, desc: &BufferDesc, data: &[u8]) -> Result<BufferId, RenderError> {
        let usage = match desc.usage {
            // STORAGE and COPY_DST let the streaming stage scatter GPU results into the vertices
            // of a mesh (Phase 32); only when the device runs compute.
            BufferUsage::Vertex if self.caps.compute && self.programs_on => {
                wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC
            }
            BufferUsage::Vertex => wgpu::BufferUsages::VERTEX,
            BufferUsage::Index => wgpu::BufferUsages::INDEX,
            #[allow(unreachable_patterns)]
            _ => return Err(RenderError::Backend("unsupported buffer usage".into())),
        };
        let usage = if self.rt.is_some() {
            // STORAGE on vertex buffers lets the morph kernel read them (`morph_blas`).
            let storage = if desc.usage == BufferUsage::Vertex {
                wgpu::BufferUsages::STORAGE
            } else {
                wgpu::BufferUsages::empty()
            };
            usage | wgpu::BufferUsages::BLAS_INPUT | storage
        } else {
            usage
        };
        let id = self.table.alloc_buffer(desc, data)?;
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(desc.label),
                contents: data,
                usage,
            });
        self.buffers.insert(id, buffer);
        Ok(id)
    }

    fn destroy_buffer(&mut self, id: BufferId) -> Result<(), RenderError> {
        self.table.remove_buffer(id)?;
        self.mesh_bounds.remove(&id);
        if let Some(rt) = &mut self.rt {
            rt.scene.forget_buffer(id);
        }
        if let Some(buffer) = self.buffers.remove(&id) {
            buffer.destroy();
        }
        Ok(())
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc) -> Result<PipelineId, RenderError> {
        // Build the GPU pipeline first so a failure leaves no table entry.
        let pipeline = create_render_pipeline(
            &self.device,
            desc,
            self.color_format,
            &self.layouts,
            &self.render_src,
        )?;
        let id = self.table.alloc_pipeline(desc)?;
        self.pipelines.insert(
            id,
            PipelineEntry {
                desc: desc.clone(),
                textured: uses_texture(desc.shader),
                ldr: pipeline,
                hdr: None,
            },
        );
        Ok(id)
    }

    fn create_texture(
        &mut self,
        desc: &TextureDesc,
        rgba8: &[u8],
    ) -> Result<TextureId, RenderError> {
        let max = self.device.limits().max_texture_dimension_2d;
        if desc.width > max || desc.height > max {
            return Err(RenderError::InvalidTexture("texture exceeds device limit"));
        }
        let id = self.table.alloc_texture(desc, rgba8)?;
        let tex = upload_texture(
            &self.device,
            &self.queue,
            &self.layouts.texture,
            &self.tex_binds,
            &self.sampler,
            desc.label,
            desc.width,
            desc.height,
            rgba8,
        );
        self.textures.insert(id, tex);
        Ok(id)
    }

    fn create_pbr_material(
        &mut self,
        desc: &engine_render::PbrMaterialDesc<'_>,
    ) -> Result<TextureId, RenderError> {
        use crate::pbr_tex::{MapKind, mip_chain, upload_mipped};
        desc.validate()?;
        let max = self.device.limits().max_texture_dimension_2d;
        for m in [Some(desc.base), desc.normal, desc.orm]
            .into_iter()
            .flatten()
        {
            if m.width > max || m.height > max {
                return Err(RenderError::InvalidTexture("texture exceeds device limit"));
            }
        }
        let id = self.table.alloc_texture(
            &TextureDesc {
                label: desc.label,
                width: desc.base.width,
                height: desc.base.height,
            },
            desc.base.rgba8,
        )?;
        let (d, q) = (&self.device, &self.queue);
        let flat = engine_render::PbrMap {
            width: 1,
            height: 1,
            rgba8: &[128, 128, 255, 255],
        };
        let open = engine_render::PbrMap {
            width: 1,
            height: 1,
            rgba8: &[255, 255, 0, 255],
        };
        let (normal_map, orm_map) = (desc.normal.unwrap_or(flat), desc.orm.unwrap_or(open));
        // The averaging of the three maps is the CPU cost of a material: one thread each.
        let (base_rest, (normal_rest, orm_rest)) = std::thread::scope(|sc| {
            let n = sc.spawn(|| mip_chain(&normal_map, MapKind::Normal));
            let o = sc.spawn(|| mip_chain(&orm_map, MapKind::Linear));
            let b = mip_chain(&desc.base, MapKind::Srgb);
            (
                b,
                (n.join().expect("mip thread"), o.join().expect("mip thread")),
            )
        });
        let base = upload_mipped(d, q, desc.label, &desc.base, &base_rest, MapKind::Srgb);
        let normal = upload_mipped(d, q, desc.label, &normal_map, &normal_rest, MapKind::Normal);
        let orm = upload_mipped(d, q, desc.label, &orm_map, &orm_rest, MapKind::Linear);
        let uniform = {
            use wgpu::util::DeviceExt;
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(desc.label),
                contents: &crate::pbr_tex::uniform_bytes(desc),
                usage: wgpu::BufferUsages::UNIFORM,
            })
        };
        let view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let (bv, nv, ov) = (view(&base), view(&normal), view(&orm));
        let bind_group = self.tex_binds.group(
            d,
            &self.layouts.texture,
            desc.label,
            &bv,
            &self.tex_binds.pbr_sampler,
            Some((&nv, &ov, &uniform)),
        );
        self.textures.insert(
            id,
            GpuTexture {
                texture: base,
                bind_group,
                extras: vec![normal, orm],
                alpha_cutoff: desc.alpha_cutoff,
                casts_shadow: desc.casts_shadow,
            },
        );
        Ok(id)
    }

    fn destroy_texture(&mut self, id: TextureId) -> Result<(), RenderError> {
        self.table.remove_texture(id)?;
        if let Some(t) = self.textures.remove(&id) {
            t.texture.destroy();
            for e in &t.extras {
                e.destroy();
            }
        }
        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
        if width == 0 || height == 0 {
            return;
        }
        if let Err(e) = self.reconfigure() {
            tracing::warn!(error = %e, "wgpu resize failed");
        }
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn set_surface_cracks(&mut self, cracks: Option<&engine_render::SurfaceCracks>) {
        self.surface_cracks = cracks.copied();
    }

    fn set_post(&mut self, post: Option<&PostSettings>) {
        self.post = post.cloned();
    }

    fn set_text(&mut self, text: &engine_render::TextBatch) {
        self.text.stage(text);
    }

    fn shader_notes(&self) -> Vec<String> {
        self.shader_reload
            .as_ref()
            .map_or_else(Vec::new, crate::shader_reload::ShaderReload::notes)
    }

    fn submit(&mut self, packet: &FramePacket) -> Result<(), RenderError> {
        self.take_gpu_error()?;
        self.poll_shader_reload();
        self.cpu_timings = BackendTimings::default();
        let result = self.submit_inner(packet);
        self.take_gpu_error()?;
        result
    }

    fn capabilities(&self) -> GpuCapabilities {
        self.caps.clone()
    }

    fn set_mesh_bounds(&mut self, vertex_buffer: BufferId, center: [f32; 3], radius: f32) {
        self.mesh_bounds.insert(vertex_buffer, (center, radius));
    }

    fn set_instances(&mut self, batches: &[ExtractedBatch], settings: &InstanceSettings) {
        self.inst_frame = None;
        self.shadow_cull_items = settings.shadow_cull;
        self.draw_cull_vp = settings.draw_cull.then_some(settings.view_proj);
        if batches.is_empty() {
            return;
        }
        match self.inst.upload(
            &self.device,
            &self.queue,
            &self.layouts,
            &self.caps,
            batches,
            settings,
            self.render_size(),
            self.jitter_matrix().as_ref(),
        ) {
            Ok(f) => self.inst_frame = f,
            Err(e) => tracing::warn!(error = %e, "instances dropped"),
        }
    }

    fn set_lights(&mut self, lights: &[ExtractedLight]) {
        self.lights.clear();
        self.lights.extend_from_slice(lights);
    }

    fn set_motion(&mut self, motion: &[engine_render::DrawMotion]) {
        self.motion_in = motion.to_vec();
    }

    fn set_transparent(&mut self, draws: &[DrawCommand], settings: &engine_render::OitSettings) {
        self.transparent_in =
            (settings.enabled && !draws.is_empty()).then(|| (draws.to_vec(), *settings));
    }

    fn set_lighting(&mut self, lighting: &LightingFrame) {
        self.lighting_in = lighting.clone();
    }

    fn set_shadows(&mut self, shadows: Option<&ShadowFrame>) {
        self.shadow_in = shadows.cloned();
    }

    fn set_cull(&mut self, frame: Option<&CullFrame>, bounds: &[CullBound]) {
        match frame {
            Some(f) if self.culler.is_some() => {
                self.cull_frame = Some(*f);
                self.cull_bounds.clear();
                self.cull_bounds.extend_from_slice(bounds);
            }
            _ => {
                self.cull_frame = None;
                self.cull_bounds.clear();
            }
        }
    }

    fn compute_host(&mut self) -> Option<&mut dyn engine_render::ComputeHost> {
        (self.programs_on && self.caps.compute)
            .then_some(self as &mut dyn engine_render::ComputeHost)
    }

    fn timings(&mut self) -> BackendTimings {
        // Collect finished timestamp readbacks without waiting.
        let t_poll = std::time::Instant::now();
        let _ = self.device.poll(wgpu::PollType::Poll);
        let poll_ms = ms_since(t_poll);
        let mut out = self.cpu_timings;
        out.poll_ms = poll_ms;
        if let Some(bytes) = self.cull_rb.as_mut().and_then(AsyncReadback::take) {
            let words: Vec<u32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect();
            let total = words.len() / 5;
            let visible = words
                .chunks(5)
                .filter(|c| c.get(1).is_some_and(|&v| v != 0))
                .count();
            self.cull_stats = (
                u32::try_from(total).unwrap_or(u32::MAX),
                u32::try_from(visible).unwrap_or(u32::MAX),
            );
        }
        self.inst.poll();
        if self.inst_gpu && out.instances_total > 0 {
            out.instances_visible = self.inst.drawn;
        }
        out.cull_total = self.cull_stats.0;
        // Per-kernel dispatch times of the streaming stage and the decode kernel (Phase 32).
        if self.programs_on {
            for (name, t) in self.programs.poll_all(&self.device, &self.queue) {
                out.kernels.push(name, t.ms);
                out.kernel_notice = out.kernel_notice.or(t.notice);
            }
            if let Some(t) = self.tile_decode_timing() {
                out.kernels.push(t.name, t.ms);
                out.kernel_notice = out.kernel_notice.or(t.notice);
            }
            out.kernel_resident_bytes = self.programs.stats().bytes;
        }
        out.blocking_waits = crate::program::blocking_waits();
        out.cull_visible = self.cull_stats.1;
        out.gpu = self.frame_ts.as_mut().and_then(|t| {
            let (r, period) = t.collect()?;
            let mut passes = engine_render::PassTimeList::default();
            for (name, ms) in r.pass_ms(period) {
                passes.push(name, ms);
            }
            Some(GpuPassTimings {
                scene_ms: passes.ms("scene"),
                sky_ms: passes.ms("sky"),
                bloom_ms: passes.ms("bloom"),
                composite_ms: passes.ms("composite"),
                clouds_ms: passes.ms("clouds"),
                cull_ms: passes.ms("cull"),
                glare_ms: passes.ms("glare"),
                rt_ms: passes.ms("rt-trace"),
                as_build_ms: passes.ms("as-build"),
                denoise_ms: passes.ms("denoise"),
                passes,
            })
        });
        out
    }
}

impl WgpuBackend {
    /// Issue runs of identical instance buckets with one multi-draw call when the device has
    /// indirect first instance and multi-draw indirect (default off: the measured gain did not
    /// justify it, ADR-0036). Without the capabilities the setting has no effect.
    pub fn set_multi_draw(&mut self, on: bool) {
        self.multi_draw = on;
    }

    /// Whether the per-draw uniforms are uploaded with one write (the default).
    pub fn set_batched_uniforms(&mut self, on: bool) {
        self.batch_uniforms = on;
    }

    /// Records the culling pass for this frame's draws when inputs were given and the packet has
    /// the supported shape (one pass, every draw indexed, one bound per draw). Returns whether the
    /// scene pass must read its draw arguments from the kernel.
    fn record_cull(
        &mut self,
        packet: &FramePacket,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) -> bool {
        let (Some(culler), Some(frame)) = (self.culler.as_mut(), self.cull_frame.as_ref()) else {
            return false;
        };
        let [pass] = packet.passes.as_slice() else {
            return false;
        };
        if pass.draws.is_empty()
            || pass.draws.len() != self.cull_bounds.len()
            || pass.draws.iter().any(|d| d.mesh.index.is_none())
        {
            return false;
        }
        self.cull_draws.clear();
        self.cull_draws.extend(
            pass.draws
                .iter()
                .filter_map(|d| d.mesh.index.map(|ix| (ix.first, ix.count))),
        );
        // The graph pass `cull` is bracketed by empty-pass stamps; the dispatch inside it has its
        // own pair (`dispatch:cull`), the per-dispatch time of the compute kernel.
        let cull_ts = stamps.pass("cull");
        let dispatch_ts = stamps.pass("dispatch:cull");
        if let Some(t) = &cull_ts {
            t.stamp_begin(encoder);
        }
        let ts = dispatch_ts.as_ref().map(|t| (&t.set, t.begin, t.end));
        culler.record(
            &self.device,
            &self.queue,
            encoder,
            &mut self.pool,
            frame,
            &self.cull_bounds,
            &self.cull_draws,
            ts,
        );
        if let Some(t) = &cull_ts {
            t.stamp_end(encoder);
        }
        if let Some(rb) = self.cull_rb.as_mut() {
            self.cull_rb_slot = rb.encode_copy(
                encoder,
                culler.args(),
                self.cull_bounds.len() as u64 * INDIRECT_ARGS_BYTES,
            );
        }
        true
    }

    /// Records one render pass drawing the instance buckets over what the scene pass wrote
    /// (colour and depth are loaded). `phase` 0 is the first (or only) draw, 1 the late phase of
    /// occlusion culling.
    #[allow(clippy::too_many_arguments)]
    fn record_instance_draw(
        &self,
        f: &InstFrame,
        phase: usize,
        name: &'static str,
        hdr: bool,
        color_view: &wgpu::TextureView,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) -> Result<(), RenderError> {
        let depth = self
            .depth
            .as_ref()
            .ok_or_else(|| RenderError::Backend("depth target missing".into()))?;
        let scene_view = match (&self.post_chain, hdr) {
            (Some(chain), true) => chain.scene_view(),
            _ => color_view,
        };
        let load = wgpu::Operations {
            load: wgpu::LoadOp::Load,
            store: wgpu::StoreOp::Store,
        };
        let attach = |view| wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: load,
        };
        let first = Some(attach(scene_view));
        let second = match (&self.post_chain, hdr) {
            (Some(chain), true) => Some(attach(chain.gbuf_view())),
            _ => None,
        };
        let attachments = [first, second];
        let pass_ts = stamps.pass(name);
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(name),
            color_attachments: if hdr {
                &attachments[..]
            } else {
                &attachments[..1]
            },
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth.1,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: pass_ts.as_ref().and_then(|t| t.writes(true, true)).map(
                |(set, b, e)| wgpu::RenderPassTimestampWrites {
                    query_set: set,
                    beginning_of_pass_write_index: b,
                    end_of_pass_write_index: e,
                },
            ),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_bind_group(0, &self.frame_bind_group, &[]);
        rp.set_bind_group(3, &self.inst.draw_group, &[]);
        let buckets = f.draws.len() as u64;
        let mut last_pipeline = None;
        // Multi-draw needs every bucket of a run to share state and to carry its own first
        // instance (the device feature), so the shader's slot base is 0 for all of them.
        let multi = self.multi_draw
            && f.gpu
            && self.caps.multi_draw_indirect
            && self.caps.indirect_first_instance;
        let mut k = 0usize;
        while k < f.draws.len() {
            let d = &f.draws[k];
            let run = if multi {
                f.draws[k..]
                    .iter()
                    .take_while(|o| {
                        o.pipeline == d.pipeline
                            && o.texture == d.texture
                            && o.base_color == d.base_color
                            && o.mesh.vertex_buffer == d.mesh.vertex_buffer
                            && o.mesh.index == d.mesh.index
                    })
                    .count()
            } else {
                1
            };
            let at = k;
            k += run;
            let k = at;
            let Some(ix) = d.mesh.index else { continue };
            if !f.gpu && d.visible == 0 {
                continue;
            }
            let entry = self
                .pipelines
                .get(&d.pipeline)
                .ok_or_else(|| RenderError::Backend("pipeline missing".into()))?;
            let pipeline = if hdr {
                entry
                    .hdr
                    .as_ref()
                    .ok_or_else(|| RenderError::Backend("hdr pipeline missing".into()))?
            } else {
                &entry.ldr
            };
            let vb = self
                .buffers
                .get(&d.mesh.vertex_buffer)
                .ok_or_else(|| RenderError::Backend("buffer missing".into()))?;
            let ib = self
                .buffers
                .get(&ix.buffer)
                .ok_or_else(|| RenderError::Backend("index buffer missing".into()))?;
            let texture = match d.texture {
                Some(t) => {
                    &self
                        .textures
                        .get(&t)
                        .ok_or_else(|| RenderError::Backend("texture missing".into()))?
                        .bind_group
                }
                None => &self.default_texture.bind_group,
            };
            if last_pipeline != Some(d.pipeline) {
                rp.set_pipeline(pipeline);
                last_pipeline = Some(d.pipeline);
            }
            rp.set_bind_group(
                1,
                &self.inst.batch_group,
                &[(k as u64 * DRAW_UNIFORM_STRIDE) as u32],
            );
            rp.set_bind_group(2, texture, &[]);
            rp.set_vertex_buffer(0, vb.slice(..));
            rp.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            if f.gpu {
                for o in &f.draws[k..k + run] {
                    if let Some(i) = o.mesh.index {
                        crate::frame_counters::draw(i.count, o.count);
                    }
                }
                let slot = phase as u64 * buckets + k as u64;
                if run > 1 {
                    rp.multi_draw_indexed_indirect(
                        &self.inst.args,
                        slot * INDIRECT_ARGS_BYTES,
                        run as u32,
                    );
                } else {
                    rp.draw_indexed_indirect(&self.inst.args, slot * INDIRECT_ARGS_BYTES);
                }
            } else {
                crate::frame_counters::draw(ix.count, d.visible);
                rp.draw_indexed(
                    ix.first..ix.first + ix.count,
                    0,
                    d.start..d.start + d.visible,
                );
            }
        }
        Ok(())
    }

    /// Visibility of every instance of one bucket with the GPU kernel when the device can run
    /// it, the CPU twin otherwise or when the run fails. Blocks for the readback (tests and
    /// benchmarks; the frame path never waits).
    pub fn cull_instances(
        &mut self,
        input: &engine_render::InstanceCullInput,
    ) -> (Vec<bool>, engine_render::ComputePath) {
        let caps = self.caps.clone();
        engine_render::run_with_fallback(&engine_render::InstanceCullWorkload, &caps, input, |i| {
            if !self.inst.gpu_available() {
                return Err(RenderError::Backend(
                    "instance cull kernel unavailable".into(),
                ));
            }
            self.inst
                .run_blocking(&self.device, &self.queue, &self.layouts, i)
        })
    }

    /// The visible lists the instance cull kernel writes for `buckets` consecutive buckets of
    /// `input`'s instances (each in slot order). Blocks for the readback; for determinism tests.
    ///
    /// # Errors
    /// Fails when the kernel is unavailable or the readback fails.
    pub fn cull_instance_lists(
        &mut self,
        input: &engine_render::InstanceCullInput,
        buckets: usize,
    ) -> Result<Vec<Vec<u32>>, RenderError> {
        if !self.inst.gpu_available() {
            return Err(RenderError::Backend(
                "instance cull kernel unavailable".into(),
            ));
        }
        self.inst
            .run_blocking_buckets(&self.device, &self.queue, &self.layouts, input, buckets)
    }

    /// Visibility of every bound: the GPU kernel when the device supports it, the CPU twin
    /// otherwise or when the kernel run fails (COMP-03). Blocks for the readback like
    /// [`WgpuBackend::run_cull_kernel`]; the frame path uses the non-blocking in-frame kernel.
    pub fn cull(
        &mut self,
        input: &engine_render::CullInput,
    ) -> (Vec<bool>, engine_render::ComputePath) {
        let caps = self.caps.clone();
        engine_render::run_with_fallback(&engine_render::CullWorkload, &caps, input, |i| {
            self.run_cull_kernel(&i.frame, &i.bounds).map(|r| r.visible)
        })
    }

    /// Whether tile payloads are decoded on the GPU: the adapter can run the kernel and neither
    /// `ARC_GPU_CAPS=none` nor `ARC_GPU_DECODE=0` asks for the CPU path.
    #[must_use]
    pub fn tile_decode_supported(&self) -> bool {
        self.tile_decode_on && crate::tile_decode::TileStore::supported(&self.caps)
    }

    /// Decodes quantised tile payloads (`engine_render::encode_tile_payload`): the GPU kernel
    /// when [`WgpuBackend::tile_decode_supported`], otherwise or after a failed run the CPU twin.
    /// Blocks for the readback (tests, tools and benchmarks; the streaming path uses the store).
    #[allow(clippy::ptr_arg)] // the workload input type is `Vec<Vec<u8>>`
    pub fn decode_tiles(
        &mut self,
        payloads: &Vec<Vec<u8>>,
    ) -> (
        Vec<Result<Vec<f32>, engine_render::TilePayloadError>>,
        engine_render::ComputePath,
    ) {
        let mut caps = self.caps.clone();
        caps.compute &= self.tile_decode_on;
        engine_render::run_with_fallback(&engine_render::TileDecodeWorkload, &caps, payloads, |i| {
            self.decode_tiles_gpu(i).map(|r| r.tiles)
        })
    }

    /// Runs only the GPU kernel on payloads of one size and reads the samples back with the
    /// dispatch time (tests and the benchmark).
    ///
    /// # Errors
    /// Fails when the adapter cannot run the kernel, a payload is invalid or sizes differ.
    pub fn decode_tiles_gpu(&mut self, payloads: &[Vec<u8>]) -> Result<TileDecodeRun, RenderError> {
        use crate::tile_decode::{TileStore, TileStoreConfig};
        let started = std::time::Instant::now();
        if !self.tile_decode_supported() {
            return Err(RenderError::Backend(
                "gpu tile decode is not supported here".into(),
            ));
        }
        let Some(first) = payloads.first() else {
            return Ok(TileDecodeRun::default());
        };
        let (h, _) = engine_render::parse_tile_payload(first)
            .map_err(|e| backend_err(format!("tile payload: {e}")))?;
        let cfg = TileStoreConfig {
            nodes: h.nodes,
            byte_budget: payloads.len() as u64 * u64::from(h.nodes) * u64::from(h.nodes) * 4,
            uploads_per_frame: payloads.len() as u32,
            max_array_slots: crate::tile_decode::DEFAULT_ARRAY_SLOTS,
        };
        let mut store = TileStore::new(&self.device, &mut self.kernels, cfg)?;
        let items: Vec<(u64, &[u8])> = payloads
            .iter()
            .enumerate()
            .map(|(i, p)| (i as u64, p.as_slice()))
            .collect();
        let timed = self.caps.timestamp_query;
        let report = store.upload(&self.device, &self.queue, &mut self.pool, &items, timed);
        if report.decoded as usize != payloads.len() {
            return Err(backend_err("tile decode: a payload was rejected or denied"));
        }
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(10)),
        });
        let timing = store.poll_timing(&self.device, &self.queue);
        let mut tiles = Vec::with_capacity(payloads.len());
        for i in 0..payloads.len() {
            let t = store
                .read(&self.device, &self.queue, i as u64)?
                .ok_or_else(|| backend_err("tile decode: slot missing"))?;
            tiles.push(Ok(t));
        }
        Ok(TileDecodeRun {
            tiles,
            timing,
            wall_ms: ms_since(started),
        })
    }

    /// Creates (or replaces) the resident tile store: decoded samples of up to
    /// `byte_budget / (nodes^2 * 4)` tiles in slots of several arrays.
    ///
    /// # Errors
    /// Fails without compute support or for an invalid size.
    pub fn tile_store_create(
        &mut self,
        cfg: crate::tile_decode::TileStoreConfig,
    ) -> Result<(), RenderError> {
        if !self.tile_decode_supported() {
            return Err(RenderError::Backend(
                "gpu tile decode is not supported here".into(),
            ));
        }
        let store = crate::tile_decode::TileStore::new(&self.device, &mut self.kernels, cfg)?;
        self.tile_store = Some((store, cfg));
        Ok(())
    }

    /// Starts a frame of the tile store (resets the upload cap, frees last frame's slots for reuse).
    pub fn tile_store_begin_frame(&mut self) {
        if let Some((s, _)) = self.tile_store.as_mut() {
            s.begin_frame();
        }
    }

    /// Decodes the payloads not yet resident into slots. Never waits for the GPU; a tile is
    /// usable once its submission ran (the caller promotes it a frame later). `None` without a store.
    pub fn tile_store_upload(
        &mut self,
        items: &[(u64, &[u8])],
    ) -> Option<crate::tile_decode::TileUploadReport> {
        let timed = self.caps.timestamp_query;
        let (s, _) = self.tile_store.as_mut()?;
        Some(s.upload(&self.device, &self.queue, &mut self.pool, items, timed))
    }

    /// Marks a resident tile referenced (not evicted) or releases that mark.
    pub fn tile_store_pin(&mut self, key: u64, pinned: bool) {
        if let Some((s, _)) = self.tile_store.as_mut() {
            if pinned {
                s.pin(key);
            } else {
                s.unpin(key);
            }
        }
    }

    /// Residency numbers of the store.
    #[must_use]
    pub fn tile_store_stats(&self) -> Option<crate::tile_decode::TileStoreStats> {
        self.tile_store
            .as_ref()
            .map(|(s, c)| s.stats(c.byte_budget))
    }

    /// Reads one resident tile back (blocks; tests and dumps only).
    ///
    /// # Errors
    /// Fails when the readback does.
    pub fn tile_store_read(&mut self, key: u64) -> Result<Option<Vec<f32>>, RenderError> {
        match self.tile_store.as_mut() {
            Some((s, _)) => s.read(&self.device, &self.queue, key),
            None => Ok(None),
        }
    }

    /// Blocking waits made by tool APIs since the process started (see
    /// `BackendTimings::blocking_waits`).
    #[must_use]
    pub fn timings_blocking_waits(&self) -> u64 {
        crate::program::blocking_waits()
    }

    /// A fence signalled when everything submitted so far has finished on the GPU (for work
    /// submitted through APIs without a fence of their own, such as the tile store). Poll it
    /// with [`WgpuBackend::fence_state`]; nothing waits.
    pub fn queue_fence(&mut self) -> engine_render::FenceId {
        self.stage.fence(&self.queue)
    }

    /// Completion of a fence, polled without waiting.
    pub fn fence_state(&mut self, id: engine_render::FenceId) -> engine_render::FenceState {
        self.stage.state(&self.device, id)
    }

    /// Reads a vertex buffer back (blocks; tests and dumps only). Needs a device with compute.
    ///
    /// # Errors
    /// Fails for an unknown buffer, one created without compute, or when the readback does.
    pub fn vertex_buffer_read(
        &mut self,
        id: engine_render::BufferId,
    ) -> Result<Vec<u8>, RenderError> {
        let Some(buf) = self.buffers.get(&id) else {
            return Err(backend_err("unknown buffer"));
        };
        if !buf.usage().contains(wgpu::BufferUsages::COPY_SRC) {
            return Err(backend_err("buffer was created without compute"));
        }
        crate::program::copy_out(&self.device, &self.queue, buf)
    }

    /// The newest `dispatch:tile_decode` time, collected without blocking: GPU timestamps, or
    /// CPU encode time carrying the visible notice when timestamps are unsupported.
    pub fn tile_decode_timing(&mut self) -> Option<crate::tile_decode::KernelTiming> {
        let (s, _) = self.tile_store.as_mut()?;
        s.poll_timing(&self.device, &self.queue)
    }

    /// Whether extension-supplied compute programs with up to `storage_buffers` storage bindings
    /// can run: compute is available and `ARC_GPU_CAPS=none` did not switch compute off.
    #[must_use]
    pub fn program_supported(&self, storage_buffers: u32) -> bool {
        self.programs_on && crate::program::supported(&self.caps, storage_buffers)
    }

    /// Runs the passes of compute programs and returns the buffers listed in `read` (blocking:
    /// tests, tools, benchmarks and the parity gate; the resident path never waits).
    ///
    /// # Errors
    /// Fails when programs are unsupported here, a buffer or pass is invalid or the device errors.
    pub fn run_program(
        &mut self,
        bufs: &[engine_render::ProgramBuffer<'_>],
        passes: &[engine_render::ProgramPass],
        read: &[usize],
    ) -> Result<engine_render::ProgramRun, RenderError> {
        let need = passes
            .iter()
            .map(|p| p.buffers.len() as u32)
            .max()
            .unwrap_or(0);
        if !self.program_supported(need) {
            return Err(RenderError::Backend(
                "compute programs are not supported here".into(),
            ));
        }
        let timed = self.caps.timestamp_query;
        crate::program::run(
            &self.device,
            &self.queue,
            &mut self.pool,
            &mut self.kernels,
            timed,
            bufs,
            passes,
            read,
        )
    }

    /// Runs the passes without waiting and keeps the buffers listed in `keep` on the GPU under
    /// `key` (replacing an older set of that key), within the program residency budget. No
    /// readback happens; later GPU work may bind the buffers once this submission ran.
    ///
    /// # Errors
    /// Fails when programs are unsupported here, over the budget or invalid.
    pub fn submit_program_resident(
        &mut self,
        key: u64,
        bufs: &[engine_render::ProgramBuffer<'_>],
        passes: &[engine_render::ProgramPass],
        keep: &[usize],
    ) -> Result<(), RenderError> {
        let need = passes
            .iter()
            .map(|p| p.buffers.len() as u32)
            .max()
            .unwrap_or(0);
        if !self.program_supported(need) {
            return Err(RenderError::Backend(
                "compute programs are not supported here".into(),
            ));
        }
        let timed = self.caps.timestamp_query;
        self.programs.run_resident(
            &self.device,
            &self.queue,
            &mut self.pool,
            &mut self.kernels,
            timed,
            "program",
            key,
            bufs,
            passes,
            keep,
        )
    }

    /// Frees the kept outputs of `key`; true when there were any.
    pub fn program_resident_release(&mut self, key: u64) -> bool {
        self.programs.release(key)
    }

    /// Sets the byte budget of kept program outputs.
    pub fn set_program_resident_budget(&mut self, bytes: u64) {
        self.programs.set_budget(bytes);
    }

    /// Residency numbers of kept program outputs.
    #[must_use]
    pub fn program_resident_stats(&self) -> engine_render::ResidentStats {
        self.programs.stats()
    }

    /// Reads a kept buffer back (blocks; tests, dumps and benchmarks only).
    ///
    /// # Errors
    /// Fails when the readback does.
    pub fn program_resident_read(
        &mut self,
        key: u64,
        index: usize,
    ) -> Result<Option<Vec<u8>>, RenderError> {
        self.programs.read(&self.device, &self.queue, key, index)
    }

    /// Creates (or replaces) a tile array of `RGBA8` tiles under `key` (Phase 31, ADR-0046).
    ///
    /// # Errors
    /// Fails for an invalid shape or one over the device texture limits.
    pub fn tile_array_create(
        &mut self,
        key: u64,
        desc: engine_render::TileArrayDesc,
    ) -> Result<(), RenderError> {
        self.tile_arrays
            .create(&self.device, self.caps.storage_rgba8, key, desc)
    }

    /// Frees a tile array; true when it existed.
    pub fn tile_array_release(&mut self, key: u64) -> bool {
        self.tile_arrays.release(key)
    }

    /// The shape of a tile array.
    #[must_use]
    pub fn tile_array_desc(&self, key: u64) -> Option<engine_render::TileArrayDesc> {
        self.tile_arrays.desc(key)
    }

    /// Uploads one tile of RGBA8 bytes (the CPU fallback and the generic upload path).
    ///
    /// # Errors
    /// Fails for a missing array, a bad layer or a wrong byte count.
    pub fn tile_array_upload(
        &mut self,
        key: u64,
        layer: u32,
        rgba8: &[u8],
    ) -> Result<(), RenderError> {
        self.tile_arrays.upload(&self.queue, key, layer, rgba8)
    }

    /// Blocking readback of one tile (tests, dumps and tools).
    ///
    /// # Errors
    /// Fails for a missing array or layer or when the readback does.
    pub fn tile_array_read(&mut self, key: u64, layer: u32) -> Result<Vec<u8>, RenderError> {
        self.tile_arrays.read(&self.device, &self.queue, key, layer)
    }

    /// Copies `count` tiles of packed RGBA8 words from output buffer `index` of the resident
    /// program set `resident_key` into layers `first..first + count`, on the GPU: the buffer
    /// output path of a synthesising kernel.
    ///
    /// # Errors
    /// Fails when the array or the kept buffer is missing or the range is out of bounds.
    pub fn tile_array_copy_from_resident(
        &mut self,
        key: u64,
        first: u32,
        count: u32,
        resident_key: u64,
        index: usize,
    ) -> Result<(), RenderError> {
        let Some(src) = self.programs.buffer(resident_key, index) else {
            return Err(RenderError::Backend(
                "no kept program buffer under this key".into(),
            ));
        };
        self.tile_arrays
            .copy_from_buffer(&self.device, &self.queue, key, first, count, src)
    }

    /// Runs `program` with read-only `inputs` and writes the array as a storage texture (the
    /// `TileOutput::StorageTexture` path); see `engine_render::choose_tile_output`.
    ///
    /// # Errors
    /// Fails when storage texture output is not supported here (`capabilities().storage_rgba8`
    /// and compute) or the program does not match the inputs.
    pub fn tile_array_run_texture_program(
        &mut self,
        key: u64,
        program: &'static engine_render::ComputeProgram,
        inputs: &[&[u8]],
        groups: [u32; 3],
    ) -> Result<(), RenderError> {
        if !self.programs_on || !self.caps.compute || !self.caps.storage_rgba8 {
            return Err(RenderError::Backend(
                "storage texture output is not supported here".into(),
            ));
        }
        self.tile_arrays
            .dispatch_into(&self.device, &self.queue, key, program, inputs, groups)
    }

    /// Bilinear samples `(layer, u, v)` of a tile array through the generic WGSL sampling kernel
    /// (blocking), channels in `0..=255` units. Matches `engine_render::TileArray::sample`.
    ///
    /// # Errors
    /// Fails when compute is unsupported here or the array is missing.
    pub fn tile_array_sample(
        &mut self,
        key: u64,
        queries: &[[f32; 3]],
    ) -> Result<Vec<[f32; 4]>, RenderError> {
        if !self.programs_on || !self.caps.compute {
            return Err(RenderError::Backend(
                "compute programs are not supported here".into(),
            ));
        }
        self.tile_arrays
            .sample(&self.device, &self.queue, key, queries)
    }

    /// Makes one tile a draw texture (`TextureDesc::label` `label`) without a readback: the tile
    /// bytes are reinterpreted as sRGB like every engine texture. Destroy it with
    /// `destroy_texture`.
    ///
    /// # Errors
    /// Fails for a missing array or layer.
    pub fn tile_array_texture(
        &mut self,
        key: u64,
        layer: u32,
        label: &'static str,
    ) -> Result<TextureId, RenderError> {
        let desc = self
            .tile_arrays
            .desc(key)
            .ok_or_else(|| RenderError::Backend("no tile array under this key".into()))?;
        let tex =
            self.tile_arrays
                .copy_layer_to_texture(&self.device, &self.queue, key, layer, label)?;
        let td = TextureDesc {
            label,
            width: desc.size,
            height: desc.size,
        };
        let id = self
            .table
            .alloc_texture(&td, &vec![0u8; desc.layer_bytes()])?;
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.tex_binds.group(
            &self.device,
            &self.layouts.texture,
            label,
            &view,
            &self.sampler,
            None,
        );
        self.textures.insert(
            id,
            GpuTexture {
                texture: tex,
                bind_group,
                extras: Vec::new(),
                alpha_cutoff: 0.0,
                casts_shadow: true,
            },
        );
        Ok(id)
    }

    /// The newest program time of the resident path, collected without waiting: GPU timestamps,
    /// or CPU encode time carrying the visible notice when timestamps are unsupported.
    pub fn program_timing(&mut self) -> Option<engine_render::ProgramTiming> {
        self.programs.poll_timing(&self.device, &self.queue)
    }

    /// Pretend the adapter cannot run compute shaders: clustered lighting then falls back to the
    /// loop over the light pool (tests of the fallback path).
    /// Make the histogram exposure behave as on an adapter without compute (tests of the
    /// fallback to the grid meter).
    pub fn disable_atmosphere_compute(&mut self) {
        self.cs_off = true;
    }

    /// Make kernel timings behave as on an adapter without timestamp queries: CPU timers with
    /// their visible notice (tests).
    pub fn disable_kernel_timestamps(&mut self) {
        self.caps.timestamp_query = false;
    }

    /// Make the histogram exposure behave as on an adapter without compute (tests of the
    /// fallback to the grid meter).
    pub fn disable_histogram_compute(&mut self) {
        self.hist_off = true;
    }

    /// Make the clustered light culling behave as on an adapter without compute.
    pub fn disable_cluster_compute(&mut self) {
        self.cluster_culler = None;
    }

    /// Runs the `ao` and `ao-denoise` passes alone on a synthetic distance image (row 0 on top) and
    /// reads back the raw and the denoised visibility (tests only; blocks).
    ///
    /// # Errors
    /// Fails when the readback fails or `view_z` does not match `size`.
    pub fn run_ao(
        &mut self,
        view_z: &[f32],
        size: (u32, u32),
        frame: &engine_render::AoFrame,
    ) -> Result<(Vec<f32>, Vec<f32>), RenderError> {
        if view_z.len() != (size.0 * size.1) as usize {
            return Err(RenderError::Backend("view_z length mismatch".into()));
        }
        let depth = self
            .depth
            .as_ref()
            .ok_or_else(|| RenderError::Backend("depth target missing".into()))?;
        let state = self
            .ao
            .get_or_insert_with(|| crate::ao::AoState::new(&self.device));
        state.ensure(&self.device, size);
        state.write(&self.queue, frame);
        state.upload_lin(&self.queue, view_z);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ao-run"),
            });
        state.record_stage(
            &self.device,
            &mut encoder,
            crate::ao::Stage::Ao,
            &depth.1,
            None,
        );
        state.record_stage(
            &self.device,
            &mut encoder,
            crate::ao::Stage::Denoise,
            &depth.1,
            None,
        );
        self.queue.submit(Some(encoder.finish()));
        let raw = state
            .read_map(&self.device, &self.queue, 1)
            .map_err(backend_err)?;
        let den = state
            .read_map(&self.device, &self.queue, 2)
            .map_err(backend_err)?;
        Ok((raw, den))
    }

    /// Runs the `exposure-histogram` and reduction kernels alone on a synthetic linear image
    /// (row 0 on top; values are stored as half floats) and reads back the 64 bins and the
    /// metered luminance (`None` when too little was lit). Tests only; blocks.
    ///
    /// # Errors
    /// Fails when the adapter cannot run compute, the image does not match `size` or the readback
    /// fails.
    pub fn run_histogram(
        &mut self,
        rgb: &[[f32; 3]],
        size: (u32, u32),
    ) -> Result<([u32; engine_render::HIST_BINS], Option<f32>), RenderError> {
        use engine_render::HIST_BINS;
        if !self.caps.compute {
            return Err(RenderError::Backend("compute is not supported here".into()));
        }
        if rgb.len() != (size.0 * size.1) as usize || size.0 == 0 || size.1 == 0 {
            return Err(RenderError::Backend("image length mismatch".into()));
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hist-run-src"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let halves: Vec<u16> = rgb
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 1.0].map(f32_to_f16))
            .collect();
        self.queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&halves),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 8),
                rows_per_image: Some(size.1),
            },
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let state = crate::exposure_hist::HistState::new(&self.device, HDR_FORMAT);
        let read = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("hist-run-read"),
            size: (HIST_BINS * 4 + 16) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("hist-run"),
            });
        state.record_compute(&self.device, &self.queue, &mut encoder, &view, size, None);
        encoder.copy_buffer_to_buffer(state.bins(), 0, &read, 0, (HIST_BINS * 4) as u64);
        encoder.copy_buffer_to_buffer(state.result(), 0, &read, (HIST_BINS * 4) as u64, 16);
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(backend_err)?;
        rx.recv().map_err(backend_err)?.map_err(backend_err)?;
        let bytes = read
            .slice(..)
            .get_mapped_range()
            .map_err(backend_err)?
            .to_vec();
        let mut bins = [0u32; HIST_BINS];
        for (i, b) in bins.iter_mut().enumerate() {
            *b = u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("4 bytes"));
        }
        let r = HIST_BINS * 4;
        let f = |k: usize| {
            f32::from_le_bytes(bytes[r + k * 4..r + k * 4 + 4].try_into().expect("4 bytes"))
        };
        Ok((bins, (f(1) > 0.5).then(|| f(0))))
    }

    /// Runs the cluster-cull kernel alone on `lights` (point and spot lights only; indices are
    /// positions in `lights` when it has no directional light) and reads the lists back, blocking
    /// until the GPU is done (tests and benchmarks only; the frame path never waits).
    ///
    /// # Errors
    /// Fails when the adapter cannot run the kernel or the readback fails.
    pub fn run_cluster_kernel(
        &mut self,
        frame: &engine_render::ClusterFrame,
        lights: &[ExtractedLight],
    ) -> Result<engine_render::ClusterLists, RenderError> {
        use engine_render::MAX_PER_CLUSTER;
        let culler = self
            .cluster_culler
            .as_ref()
            .ok_or_else(|| RenderError::Backend("cluster culling is not supported here".into()))?;
        let (ordered, n_dir, _) = pool_order(lights);
        let gpu: Vec<crate::pipeline::LightGpu> = ordered.iter().map(light_gpu).collect();
        let mut ext = ExtUniform::empty();
        ext.mode = [MODE_POOL, gpu.len() as u32, n_dir as u32, 0];
        ext.set_cluster(frame);
        self.queue
            .write_buffer_counted(&self.lighting_buffers.ext, 0, bytemuck::bytes_of(&ext));
        if !gpu.is_empty() {
            self.queue.write_buffer_counted(
                &self.lighting_buffers.pool,
                0,
                bytemuck::cast_slice(&gpu),
            );
        }
        let cells = frame.settings.cell_count();
        let bytes = (cells * (MAX_PER_CLUSTER + 1) * 4) as u64;
        let read = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cluster-run-read"),
            size: bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cluster-run"),
            });
        culler.record(&mut encoder, cells as u32, None);
        encoder.copy_buffer_to_buffer(&self.lighting_buffers.cluster, 0, &read, 0, bytes);
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(backend_err)?;
        rx.recv().map_err(backend_err)?.map_err(backend_err)?;
        let words: Vec<u32> = {
            let view = read.slice(..).get_mapped_range().map_err(backend_err)?;
            view.as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect()
        };
        let mut out = engine_render::ClusterLists {
            counts: vec![0; cells],
            indices: vec![0; cells * MAX_PER_CLUSTER],
            overflow: 0,
        };
        for c in 0..cells {
            let base = c * (MAX_PER_CLUSTER + 1);
            let n = words[base].min(MAX_PER_CLUSTER as u32);
            out.overflow += words[base] - n;
            out.counts[c] = n;
            out.indices[c * MAX_PER_CLUSTER..c * MAX_PER_CLUSTER + n as usize]
                .copy_from_slice(&words[base + 1..base + 1 + n as usize]);
        }
        Ok(out)
    }

    /// Runs the culling kernel alone on `bounds` and reads the result back, blocking until the
    /// GPU is done (tests and benchmarks only; the frame path never waits).
    ///
    /// # Errors
    /// Fails when the adapter cannot run the kernel or the readback fails.
    pub fn run_cull_kernel(
        &mut self,
        frame: &CullFrame,
        bounds: &[CullBound],
    ) -> Result<CullRun, RenderError> {
        let started = std::time::Instant::now();
        let culler = self
            .culler
            .as_mut()
            .ok_or_else(|| RenderError::Backend("gpu culling is not supported here".into()))?;
        let n = bounds.len();
        let draws = vec![(0u32, 3u32); n];
        let timed = self
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY);
        let set = timed.then(|| {
            self.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("cull-run"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            })
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cull-run"),
            });
        culler.record(
            &self.device,
            &self.queue,
            &mut encoder,
            &mut self.pool,
            frame,
            bounds,
            &draws,
            set.as_ref().map(|s| (s, 0, 1)),
        );
        let bytes = (n as u64 * INDIRECT_ARGS_BYTES).max(4);
        let read = self.pool.acquire(
            &self.device,
            "cull-run-read",
            bytes,
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        );
        if n > 0 {
            encoder.copy_buffer_to_buffer(culler.args(), 0, &read, 0, bytes);
        }
        let ts_buffers = set.as_ref().map(|s| {
            let resolve = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cull-run-resolve"),
                size: 16,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let out = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cull-run-ts"),
                size: 16,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.resolve_query_set(s, 0..2, &resolve, 0);
            encoder.copy_buffer_to_buffer(&resolve, 0, &out, 0, 16);
            out
        });
        self.queue.submit(Some(encoder.finish()));
        let map = |b: &wgpu::Buffer| {
            let (tx, rx) = std::sync::mpsc::channel();
            b.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            rx
        };
        let rx = map(&read);
        let rx_ts = ts_buffers.as_ref().map(map);
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(backend_err)?;
        rx.recv().map_err(backend_err)?.map_err(backend_err)?;
        let args: Vec<[u32; 5]> = {
            let view = read.slice(..).get_mapped_range().map_err(backend_err)?;
            view.as_chunks::<4>()
                .0
                .as_chunks::<5>()
                .0
                .iter()
                .take(n)
                .map(|c| std::array::from_fn(|k| u32::from_le_bytes(c[k])))
                .collect()
        };
        let visible: Vec<bool> = args.iter().map(|a| a[1] != 0).collect();
        read.unmap();
        self.pool.release(read);
        let gpu_ms = match (rx_ts, ts_buffers.as_ref()) {
            (Some(rx), Some(buf)) => rx.recv().ok().and_then(Result::ok).map(|()| {
                let ticks: Vec<u64> = buf
                    .slice(..)
                    .get_mapped_range()
                    .map(|v| {
                        v.as_chunks::<8>()
                            .0
                            .iter()
                            .map(|c| u64::from_le_bytes(*c))
                            .collect()
                    })
                    .unwrap_or_default();
                buf.unmap();
                ticks_ms(&ticks, 0, 1, self.queue.get_timestamp_period())
            }),
            _ => None,
        };
        Ok(CullRun {
            visible,
            args,
            gpu_ms,
            wall_ms: ms_since(started),
        })
    }

    fn submit_inner(&mut self, packet: &FramePacket) -> Result<(), RenderError> {
        self.table.validate_packet(packet)?;
        if self.size.0 == 0 || self.size.1 == 0 {
            return Ok(());
        }
        if self.surface.is_none() {
            let view = match &self.offscreen {
                Some((_, view)) => view.clone(),
                None => return Ok(()),
            };
            return self.render(packet, &view);
        }
        let t_acquire = std::time::Instant::now();
        let acquired = match &self.surface {
            Some(surface) => surface.get_current_texture(),
            None => return Ok(()),
        };
        self.cpu_timings.acquire_present_ms = ms_since(t_acquire);
        match acquired {
            wgpu::CurrentSurfaceTexture::Success(frame) => {
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                self.render(packet, &view)?;
                let t = std::time::Instant::now();
                self.queue.present(frame);
                self.cpu_timings.acquire_present_ms += ms_since(t);
                Ok(())
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                self.render(packet, &view)?;
                self.queue.present(frame);
                self.reconfigure()
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => Ok(()),
            wgpu::CurrentSurfaceTexture::Outdated => self.reconfigure(),
            wgpu::CurrentSurfaceTexture::Lost => self.recreate_surface(),
            wgpu::CurrentSurfaceTexture::Validation => {
                Err(RenderError::Backend("surface validation error".into()))
            }
        }
    }
}

impl engine_render::ComputeHost for WgpuBackend {
    fn supports(&self, storage_buffers: u32) -> bool {
        self.program_supported(storage_buffers)
    }

    fn submit(
        &mut self,
        key: u64,
        name: &'static str,
        bufs: &[engine_render::ProgramBuffer<'_>],
        passes: &[engine_render::ProgramPass],
        keep: &[usize],
    ) -> Result<engine_render::FenceId, RenderError> {
        let need = passes
            .iter()
            .map(|p| p.buffers.len() as u32)
            .max()
            .unwrap_or(0);
        if !self.program_supported(need) {
            return Err(RenderError::Backend(
                "compute programs are not supported here".into(),
            ));
        }
        let timed = self.caps.timestamp_query;
        self.programs.run_resident(
            &self.device,
            &self.queue,
            &mut self.pool,
            &mut self.kernels,
            timed,
            name,
            key,
            bufs,
            passes,
            keep,
        )?;
        Ok(self.stage.fence(&self.queue))
    }

    fn fence(&mut self, id: engine_render::FenceId) -> engine_render::FenceState {
        self.stage.state(&self.device, id)
    }

    fn prepare(&mut self, programs: &[&'static engine_render::ComputeProgram]) {
        if !self.programs_on || !self.caps.compute {
            return;
        }
        crate::stage::prewarm(&self.device, &mut self.kernels, programs);
    }

    fn scatter(
        &mut self,
        key: u64,
        index: usize,
        dst: engine_render::BufferId,
        spec: engine_render::ScatterSpec,
    ) -> Result<(), RenderError> {
        let Some(src) = self.programs.buffer(key, index) else {
            return Err(RenderError::Backend(
                "no kept program buffer under this key".into(),
            ));
        };
        let Some(dst) = self.buffers.get(&dst) else {
            return Err(RenderError::Backend(
                "scatter: unknown vertex buffer".into(),
            ));
        };
        if !dst.usage().contains(wgpu::BufferUsages::STORAGE) {
            return Err(RenderError::Backend(
                "scatter: vertex buffer was created without compute".into(),
            ));
        }
        crate::stage::scatter(
            &self.device,
            &self.queue,
            &mut self.pool,
            &mut self.kernels,
            src,
            dst,
            spec,
        )
    }

    fn scatter_pack(
        &mut self,
        key: u64,
        index: usize,
        dst: engine_render::BufferId,
        spec: engine_render::PackScatterSpec,
    ) -> Result<(), RenderError> {
        let Some(src) = self.programs.buffer(key, index) else {
            return Err(RenderError::Backend(
                "no kept program buffer under this key".into(),
            ));
        };
        let Some(dst) = self.buffers.get(&dst) else {
            return Err(RenderError::Backend(
                "pack scatter: unknown vertex buffer".into(),
            ));
        };
        if !dst.usage().contains(wgpu::BufferUsages::STORAGE) {
            return Err(RenderError::Backend(
                "pack scatter: vertex buffer was created without compute".into(),
            ));
        }
        crate::stage::scatter_pack(
            &self.device,
            &self.queue,
            &mut self.pool,
            &mut self.kernels,
            src,
            dst,
            spec,
        )
    }

    fn release(&mut self, key: u64) -> bool {
        self.programs.release(key)
    }

    fn set_budget(&mut self, bytes: u64) {
        self.programs.set_budget(bytes);
    }

    fn resident(&self) -> engine_render::ResidentStats {
        self.programs.stats()
    }

    fn blocking_waits(&self) -> u64 {
        crate::program::blocking_waits()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_float_conversion_round_trips_representable_values() {
        for v in [
            0.0_f32,
            1.0,
            -2.5,
            0.000_061_035_156,
            1024.0,
            65_504.0,
            0.333_251_95,
        ] {
            assert_eq!(f16_to_f32(f32_to_f16(v)), v, "{v}");
        }
        assert_eq!(f32_to_f16(1.0e9), 0x7c00, "overflow to infinity");
        assert!((f16_to_f32(f32_to_f16(0.1)) - 0.1).abs() < 5e-5);
    }

    /// The software constructor must return Ok or a clean Err on any machine, never panic.
    #[test]
    fn software_offscreen_is_ok_or_clean_error() {
        match WgpuBackend::new_offscreen_software(8, 8) {
            Ok(b) => {
                let s = b.adapter_summary();
                println!("software adapter: {s}");
                assert!(!s.is_empty());
            }
            Err(e) => println!("no software adapter: {e}"),
        }
        assert!(WgpuBackend::new_offscreen_software(0, 8).is_err());
    }
}
