//! The render backend boundary: trait, descriptors and frame packets.

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::error::RenderError;
use crate::handles::{BufferId, MeshHandle, PipelineId, TextureId};
use crate::material::{DirectionalLight, DistanceFog, TextureDesc};
use crate::post::PostSettings;

/// Anything that exposes raw-window-handle 0.6 window and display handles.
pub trait RenderTarget: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static {}
impl<T: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static> RenderTarget for T {}

/// Buffer usage.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BufferUsage {
    /// Vertex data.
    Vertex,
    /// Index data (u32).
    Index,
}

/// Buffer description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferDesc {
    /// Debug label.
    pub label: &'static str,
    /// Usage.
    pub usage: BufferUsage,
}

/// Built-in shaders.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShaderId {
    /// Unlit vertex-color shader.
    UnlitVertexColor,
    /// Lit, textured shader (directional light, base color texture).
    LitTextured,
    /// The lit textured shader reading each instance's model matrix from a storage buffer
    /// (Phase 24); pipelines with it use the `PosNormalUv` layout and draw instance buckets.
    LitInstanced,
}

/// Vertex layouts.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VertexLayout {
    /// Position (3xf32) followed by color (3xf32).
    PosColor,
    /// Position (3xf32), normal (3xf32), uv (2xf32).
    PosNormalUv,
    /// Position, normal, uv (as `PosNormalUv`) followed by a second position (3xf32) and a
    /// second uv (2xf32) that a per-draw blend factor interpolates toward, then the normal at
    /// blend 1 (4 x snorm16, w unused; all zero means no target).
    PosNormalUvMorph,
    /// `PosNormalUvMorph` followed by two RGBA8 colours (unorm, sRGB-encoded rgb): colour A and
    /// colour B. The fragment shows A's rgb when A's alpha is below one half and B's rgb
    /// otherwise (a per-vertex selector, interpolated), so two surfaces that meet at a vertex
    /// keep their own colour instead of blending through intermediate texture entries.
    ///
    /// Plan 14-05 appends, for the same pipeline: an `anchor` (3xf32, a stable noise coordinate
    /// base: the draw's origin modulo a large power of two, so fragment detail is world-fixed
    /// with centimetre precision), the colours A and B at blend 1 (the geomorph target of the
    /// colour: the vertex shader mixes the colours by the draw's morph factor like the positions)
    /// and one RGBA8 `surface` word (relief character, slope, detail strength, unused). The uv
    /// fields are not read by the colour shader. The layout ends with the normal at blend 1
    /// (4 x snorm16) and a surface word at blend 1 (RGBA8; alpha 255 marks it present).
    PosNormalUvMorphColor,
}

impl VertexLayout {
    /// Bytes per vertex.
    pub fn stride(self) -> u64 {
        match self {
            VertexLayout::PosColor => 24,
            VertexLayout::PosNormalUv => 32,
            VertexLayout::PosNormalUvMorph => 60,
            VertexLayout::PosNormalUvMorphColor => 96,
        }
    }

    /// Byte offsets of each attribute.
    pub fn attribute_offsets(self) -> &'static [u64] {
        match self {
            VertexLayout::PosColor => &[0, 12],
            VertexLayout::PosNormalUv => &[0, 12, 24],
            VertexLayout::PosNormalUvMorph => &[0, 12, 24, 32, 44, 52],
            VertexLayout::PosNormalUvMorphColor => {
                &[0, 12, 24, 32, 44, 52, 56, 60, 72, 76, 80, 84, 92]
            }
        }
    }
}

/// Pipeline description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineDesc {
    /// Debug label.
    pub label: &'static str,
    /// Shader.
    pub shader: ShaderId,
    /// Vertex layout.
    pub vertex_layout: VertexLayout,
    /// Draw both faces (no back-face culling) with the normal of a back face flipped; only the
    /// lit shaders cull at all.
    pub double_sided: bool,
}

/// Vertex with position and color.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VertexPosColor {
    /// Position.
    pub position: [f32; 3],
    /// Linear RGB color.
    pub color: [f32; 3],
}

/// Encode vertices as 24 bytes each (position then color, little-endian f32).
///
/// GPU backends assume little-endian hosts.
pub fn encode_vertices(vertices: &[VertexPosColor]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * 24);
    for v in vertices {
        for f in v.position.iter().chain(v.color.iter()) {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

/// Vertex with position, normal and texture coordinates.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VertexPosNormalUv {
    /// Position.
    pub position: [f32; 3],
    /// Unit normal.
    pub normal: [f32; 3],
    /// Texture coordinates.
    pub uv: [f32; 2],
}

/// Encode lit vertices as 32 bytes each (position, normal, uv; little-endian f32).
pub fn encode_lit_vertices(vertices: &[VertexPosNormalUv]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * 32);
    for v in vertices {
        for f in v.position.iter().chain(v.normal.iter()).chain(v.uv.iter()) {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

/// Vertex with a second position and uv to blend toward.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VertexPosNormalUvMorph {
    /// Position at blend 0.
    pub position: [f32; 3],
    /// Unit normal (used at every blend value).
    pub normal: [f32; 3],
    /// Texture coordinates at blend 0.
    pub uv: [f32; 2],
    /// Position at blend 1.
    pub morph_position: [f32; 3],
    /// Texture coordinates at blend 1.
    pub morph_uv: [f32; 2],
    /// Normal at blend 1 (snorm16 xyz, w unused); all zero means no target, the normal is not
    /// blended.
    pub morph_normal: [i16; 4],
}

/// Morph vertex with two RGBA8 colours (see [`VertexLayout::PosNormalUvMorphColor`]).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct VertexPosNormalUvMorphColor {
    /// Position at blend 0.
    pub position: [f32; 3],
    /// Unit normal.
    pub normal: [f32; 3],
    /// Texture coordinates at blend 0 (unused by the colour fragment shader).
    pub uv: [f32; 2],
    /// Position at blend 1.
    pub morph_position: [f32; 3],
    /// Texture coordinates at blend 1 (unused by the colour fragment shader).
    pub morph_uv: [f32; 2],
    /// Colour A: sRGB rgb and the selector in alpha (below 128 selects A).
    pub color_a: [u8; 4],
    /// Colour B: sRGB rgb (alpha unused).
    pub color_b: [u8; 4],
    /// Noise coordinate base (see [`VertexLayout::PosNormalUvMorphColor`]): world position of the
    /// draw origin modulo a large power of two; the shader adds the interpolated local position.
    pub anchor: [f32; 3],
    /// Colour A at blend 1 (geomorph target); alpha is the selector at blend 1.
    pub morph_color_a: [u8; 4],
    /// Colour B at blend 1.
    pub morph_color_b: [u8; 4],
    /// Surface word: relief character, slope, detail strength (0 disables the fragment detail),
    /// unused.
    pub surface: [u8; 4],
    /// Normal at blend 1 (snorm16 xyz, w unused); all zero means no target, the normal is not
    /// blended.
    pub morph_normal: [i16; 4],
    /// Surface word at blend 1 (first two channels are blended by the morph factor; alpha 255
    /// marks the word as present, 0 means no target).
    pub morph_surface: [u8; 4],
}

/// Pack a unit normal as snorm16 xyz (components clamped to [-1, 1], w = 0).
pub fn pack_snorm16_normal(n: [f32; 3]) -> [i16; 4] {
    let q = |x: f32| (x.clamp(-1.0, 1.0) * 32767.0).round() as i16;
    [q(n[0]), q(n[1]), q(n[2]), 0]
}

/// Encode colour morph vertices as 96 bytes each (the first 52 bytes as in [`encode_lit_morph_vertices`],
/// colour A and colour B as RGBA8, the anchor as 3 x f32, the two geomorph colours and the surface
/// word as RGBA8, the morph normal as 4 x i16 and the morph surface word as RGBA8).
pub fn encode_lit_morph_color_vertices(vertices: &[VertexPosNormalUvMorphColor]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * 96);
    for v in vertices {
        for f in v
            .position
            .iter()
            .chain(v.normal.iter())
            .chain(v.uv.iter())
            .chain(v.morph_position.iter())
            .chain(v.morph_uv.iter())
        {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&v.color_a);
        out.extend_from_slice(&v.color_b);
        for f in &v.anchor {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&v.morph_color_a);
        out.extend_from_slice(&v.morph_color_b);
        out.extend_from_slice(&v.surface);
        for c in &v.morph_normal {
            out.extend_from_slice(&c.to_le_bytes());
        }
        out.extend_from_slice(&v.morph_surface);
    }
    out
}

/// Encode morph vertices as 60 bytes each (position, normal, uv, second position, second uv, morph normal;
/// little-endian f32).
pub fn encode_lit_morph_vertices(vertices: &[VertexPosNormalUvMorph]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * 60);
    for v in vertices {
        for f in v
            .position
            .iter()
            .chain(v.normal.iter())
            .chain(v.uv.iter())
            .chain(v.morph_position.iter())
            .chain(v.morph_uv.iter())
        {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for c in &v.morph_normal {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    out
}

/// Encode u32 indices as 4 little-endian bytes each.
pub fn encode_indices(indices: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(indices.len() * 4);
    for i in indices {
        out.extend_from_slice(&i.to_le_bytes());
    }
    out
}

/// Validate an index list against a vertex count.
pub fn validate_indices(indices: &[u32], vertex_count: u32) -> Result<(), RenderError> {
    if indices.is_empty() {
        return Err(RenderError::InvalidIndices("index list is empty"));
    }
    if !indices.len().is_multiple_of(3) {
        return Err(RenderError::InvalidIndices(
            "index count is not a multiple of 3",
        ));
    }
    if u32::try_from(indices.len()).is_err() {
        return Err(RenderError::InvalidIndices("too many indices"));
    }
    if indices.iter().any(|&i| i >= vertex_count) {
        return Err(RenderError::InvalidIndices("index out of range"));
    }
    Ok(())
}

/// Depth clear value under reverse-Z (ADR-0001).
pub const REVERSE_Z_CLEAR_DEPTH: f32 = 0.0;
/// Maximum draws per frame.
pub const MAX_DRAWS_PER_FRAME: usize = 1024;
/// Maximum bytes in one buffer.
pub const MAX_BUFFER_BYTES: usize = 256 * 1024 * 1024;

/// One draw.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawCommand {
    /// Pipeline.
    pub pipeline: PipelineId,
    /// Mesh.
    pub mesh: MeshHandle,
    /// Model-view-projection matrix.
    pub mvp: glam::Mat4,
    /// Camera-relative model matrix.
    pub model: glam::Mat4,
    /// Normal matrix (inverse-transpose of the model's 3x3).
    pub normal: glam::Mat3,
    /// Linear RGBA base color factor.
    pub base_color: [f32; 4],
    /// Optional sampled base color texture (None = backend default white).
    pub texture: Option<TextureId>,
    /// Blend factor in [0, 1] toward the second position and uv of a morph layout (0 = none).
    pub morph: f32,
    /// Route to the transparent (OIT) pass although `base_color[3]` is 1 (alpha in the texture).
    pub blend: bool,
}

/// One render pass.
#[derive(Debug, Clone, PartialEq)]
pub struct PassPacket {
    /// Pass name.
    pub name: String,
    /// Color target.
    pub color_target: TextureId,
    /// Optional depth target.
    pub depth_target: Option<TextureId>,
    /// Clear color.
    pub clear_color: [f32; 4],
    /// Clear depth (must be 0.0, reverse-Z).
    pub clear_depth: f32,
    /// Draws.
    pub draws: Vec<DrawCommand>,
}

/// One frame of work.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FramePacket {
    /// Frame index.
    pub frame_index: u64,
    /// Directional light in world axes.
    pub light: DirectionalLight,
    /// Distance fog (density 0 disables).
    pub fog: DistanceFog,
    /// Passes in order.
    pub passes: Vec<PassPacket>,
    /// Draws for the ray-tracing acceleration structure only; never rasterised, ignored with RT
    /// off.
    pub rt_only_draws: Vec<DrawCommand>,
}

/// GPU time per render-graph pass name, in the order the passes ran. Fixed capacity so the
/// timings stay `Copy`; names are the graph pass names (static strings).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PassTimeList {
    len: u8,
    items: [(&'static str, f64); Self::CAPACITY],
}

impl Default for PassTimeList {
    fn default() -> Self {
        Self {
            len: 0,
            items: [("", 0.0); Self::CAPACITY],
        }
    }
}

impl PassTimeList {
    /// Most passes and dispatches one frame can report.
    pub const CAPACITY: usize = 48;

    /// Append a pass time; passes beyond the capacity are dropped.
    pub fn push(&mut self, name: &'static str, ms: f64) {
        if let Some(slot) = self.items.get_mut(usize::from(self.len)) {
            *slot = (name, ms);
            self.len += 1;
        }
    }

    /// The reported passes, in execution order.
    #[must_use]
    pub fn as_slice(&self) -> &[(&'static str, f64)] {
        self.items.get(..usize::from(self.len)).unwrap_or(&[])
    }

    /// GPU milliseconds of a pass by name; 0 when it did not run.
    #[must_use]
    pub fn ms(&self, name: &str) -> f64 {
        self.as_slice()
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(0.0, |(_, ms)| *ms)
    }
}

/// GPU time of the passes of one frame in milliseconds, measured with timestamp queries and read
/// back a few frames late (never blocking). A pass that did not run reads 0.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GpuPassTimings {
    /// The scene (geometry) pass.
    pub scene_ms: f64,
    /// Sky, space and atmosphere composite pass.
    pub sky_ms: f64,
    /// Bloom chain.
    pub bloom_ms: f64,
    /// Tone map and grade pass.
    pub composite_ms: f64,
    /// Half-resolution cloud pass.
    pub clouds_ms: f64,
    /// The culling compute pass (0 when culling did not run on the GPU).
    pub cull_ms: f64,
    /// Glare pass (0 when it did not run).
    pub glare_ms: f64,
    /// Ray-traced shadow and reflection pass (0 when ray tracing did not run).
    pub rt_ms: f64,
    /// One span around the BLAS and TLAS builds (0 when ray tracing did not run).
    pub as_build_ms: f64,
    /// Denoise pass (0 when it did not run).
    pub denoise_ms: f64,
    /// Every pass that ran, by render-graph pass name, in execution order. The fields above are
    /// derived from it.
    pub passes: PassTimeList,
}

impl GpuPassTimings {
    /// Sum of the six original passes (scene, sky, bloom, composite, clouds, cull); the ray
    /// tracing, glare and denoise fields are reported separately and not added, so the
    /// `gpu_total_ms` column keeps its meaning.
    #[must_use]
    pub fn total_ms(&self) -> f64 {
        self.scene_ms
            + self.sky_ms
            + self.bloom_ms
            + self.composite_ms
            + self.clouds_ms
            + self.cull_ms
    }
}

/// CPU time spent inside the last `submit` per stage (milliseconds) plus the newest GPU pass
/// timings. All zero for backends that do not measure.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BackendTimings {
    /// Compiling the HDR pipeline variants (first use of a pipeline with post on).
    pub hdr_compile_ms: f64,
    /// Per-draw uniform uploads (`queue.write_buffer`).
    pub uniforms_ms: f64,
    /// Recording the scene pass (set pipeline, bind groups, buffers, draws).
    pub scene_encode_ms: f64,
    /// Recording the post chain (bind groups, passes).
    pub post_encode_ms: f64,
    /// `queue.submit`.
    pub queue_submit_ms: f64,
    /// Acquiring the surface texture and presenting (where vsync or the compositor blocks).
    pub acquire_present_ms: f64,
    /// Draws sent to the culling kernel and how many it kept, read back asynchronously (a few
    /// frames old); 0 when the kernel did not run.
    pub cull_total: u32,
    /// See `cull_total`.
    pub cull_visible: u32,
    /// Newest GPU timings that finished reading back (a few frames old); `None` without
    /// timestamp query support or before the first readback.
    pub gpu: Option<GpuPassTimings>,
    /// Instances submitted this frame, how many the cull kept and how many draw calls the
    /// buckets took (the visible count is read back a few frames late); 0 without instancing.
    pub instances_total: u32,
    /// See `instances_total`.
    pub instances_visible: u32,
    /// See `instances_total`.
    pub instance_draws: u32,
    /// CPU time spent recording each render-graph pass of the last frame, in execution order. The
    /// profiler falls back to these when the device has no timestamp queries.
    pub cpu_passes: PassTimeList,
    /// Dispatch time of each compute kernel family (`dispatch:tile_decode` and the programs of the
    /// streaming stage by name), newest finished, collected without waiting (Phase 32).
    pub kernels: PassTimeList,
    /// Set when `kernels` holds CPU timers because timestamp queries are unsupported.
    pub kernel_notice: Option<&'static str>,
    /// Bytes of kept compute outputs now (the residency of the streaming stage).
    pub kernel_resident_bytes: u64,
    /// Blocking GPU waits the backend performed (tool APIs only; 0 on the render path).
    pub blocking_waits: u64,
    /// Draw calls recorded this frame in every pass (shadows, scene, instanced buckets, motion).
    pub draw_calls: u32,
    /// Triangles those calls submit, before any GPU culling (instances counted as submitted).
    pub triangles: u64,
    /// `queue.write_*` calls the frame made and the bytes they copied.
    pub uploads: u32,
    /// See `uploads`.
    pub upload_bytes: u64,
    /// Compute bind groups the frame created (a kernel's inputs bound again: cached ones are not
    /// counted).
    pub bind_groups: u32,
    /// Time `submit` waited for the submission `MAX_FRAMES_IN_FLIGHT` frames back (the frame pacer).
    pub pace_wait_ms: f64,
    /// `Device::poll` of the timings collection after the frame (timestamp and readback callbacks).
    pub poll_ms: f64,
}

/// Backend-agnostic rendering interface over engine-owned handles.
pub trait RenderBackend {
    /// Create a buffer with initial data.
    fn create_buffer(&mut self, desc: &BufferDesc, data: &[u8]) -> Result<BufferId, RenderError>;
    /// Local bounding sphere of the positions in vertex buffer `vertex_buffer`, so a backend can
    /// skip draws that cannot reach a shadow layer (`InstanceSettings::shadow_cull`). Optional:
    /// a buffer without bounds is always drawn. Default: ignored.
    fn set_mesh_bounds(&mut self, _vertex_buffer: BufferId, _center: [f32; 3], _radius: f32) {}
    /// Destroy a buffer.
    fn destroy_buffer(&mut self, id: BufferId) -> Result<(), RenderError>;
    /// Create a sampled RGBA8 (sRGB) texture; `rgba8.len()` must equal width*height*4.
    fn create_texture(
        &mut self,
        desc: &TextureDesc,
        rgba8: &[u8],
    ) -> Result<TextureId, RenderError>;
    /// Create a PBR surface material (ADR-0080): the returned id is used as a draw's (and a
    /// `Material`'s) base-colour texture; the lit shader then shades it with the GGX model of
    /// `engine_render::pbr_shade`. Backends without PBR shading return an error.
    fn create_pbr_material(
        &mut self,
        _desc: &crate::PbrMaterialDesc<'_>,
    ) -> Result<TextureId, RenderError> {
        Err(RenderError::Backend(
            "pbr materials are not supported".into(),
        ))
    }
    /// Destroy a sampled texture (surface targets cannot be destroyed).
    fn destroy_texture(&mut self, id: TextureId) -> Result<(), RenderError>;
    /// Create a pipeline.
    fn create_pipeline(&mut self, desc: &PipelineDesc) -> Result<PipelineId, RenderError>;
    /// Resize the surface (0 allowed for minimized windows).
    fn resize(&mut self, width: u32, height: u32);
    /// Current surface size.
    fn size(&self) -> (u32, u32);
    /// Validate and execute a frame packet.
    fn submit(&mut self, packet: &FramePacket) -> Result<(), RenderError>;
    /// Set the post-processing configuration used by following submits (`None` renders straight
    /// to the target exactly as before). Backends without post support ignore it.
    fn set_post(&mut self, _post: Option<&PostSettings>) {}

    /// Set the world-fixed surface detail of following submits (`None`, the default, draws none).
    /// Backends without a lit shader ignore it.
    fn set_surface_cracks(&mut self, _cracks: Option<&crate::SurfaceCracks>) {}

    /// Stage the text drawn over the next submitted frame (ADR-0096). Backends without a text pass
    /// ignore it.
    fn set_text(&mut self, _text: &crate::TextBatch) {}
    /// Stage timings of the last submitted frame and the newest GPU pass timings. Polls the GPU
    /// without blocking. Backends that do not measure return the zero default.
    fn timings(&mut self) -> BackendTimings {
        BackendTimings::default()
    }
    /// Overlay lines for shader files whose last hot-reload edit failed (ADR-0057); empty unless
    /// the backend watches shaders (`ARC_SHADER_RELOAD`).
    fn shader_notes(&self) -> Vec<String> {
        Vec::new()
    }
    /// The kept-output compute surface for streaming stages (Phase 32). `None` when the backend
    /// has no compute (the null backend, `ARC_GPU_CAPS=none`): callers stay on the CPU path.
    fn compute_host(&mut self) -> Option<&mut dyn crate::promotion::ComputeHost> {
        None
    }
    /// What the adapter and device can do. The default reports nothing (no compute).
    fn capabilities(&self) -> crate::compute::GpuCapabilities {
        crate::compute::GpuCapabilities::default()
    }
    /// Instance buckets to draw with the next [`RenderBackend::submit`] and how (see
    /// [`crate::InstanceSettings`]); an empty slice clears them. Backends without instancing
    /// ignore them.
    fn set_instances(
        &mut self,
        _batches: &[crate::instancing::ExtractedBatch],
        _settings: &crate::instancing::InstanceSettings,
    ) {
    }
    /// Extra lights (camera-relative) for the next [`RenderBackend::submit`], in addition to the
    /// packet's primary light. An empty slice, the default, is the exact single-light path.
    /// Backends without light support ignore them.
    fn set_lights(&mut self, _lights: &[crate::light::ExtractedLight]) {}
    /// Cascaded sun shadows (and contact shadows) for the next [`RenderBackend::submit`]: the
    /// cascades are cast from the packet's primary light. `None`, the default, renders no
    /// shadows. Backends without shadow support ignore them.
    fn set_shadows(&mut self, _shadows: Option<&crate::shadow::ShadowFrame>) {}
    /// Phase 26 lighting features for the next [`RenderBackend::submit`]: clustered light culling,
    /// shadowed local lights, ambient occlusion and the probe ambient. A frame with every part
    /// `None`, the default, is the frame without them; backends without support ignore it.
    fn set_lighting(&mut self, _lighting: &crate::lighting::LightingFrame) {}
    /// Transparent draws for the next [`RenderBackend::submit`], drawn with weighted blended
    /// order-independent transparency over the opaque scene (Phase 27). An empty slice, the
    /// default, is the frame without them. They need the HDR post chain; a backend without OIT
    /// support, or a frame without post settings, ignores them.
    fn set_transparent(&mut self, _draws: &[DrawCommand], _settings: &crate::oit::OitSettings) {}
    /// Draws that moved since the previous frame, for their own motion vectors under TAA
    /// (Phase 27). Indices refer to the first pass of the next packet. Empty, the default, means
    /// only the camera moved. Backends without TAA ignore it.
    fn set_motion(&mut self, _motion: &[crate::taa::DrawMotion]) {}
    /// Culling inputs for the next [`RenderBackend::submit`]: `bounds[i]` belongs to draw `i` of
    /// every pass. A backend that can run the culling kernel (see
    /// [`GpuCapabilities::gpu_cull`](crate::compute::GpuCapabilities::gpu_cull)) uses them to
    /// skip culled draws on the GPU; others ignore them (the caller then must not have culled
    /// on the CPU, which is why [`RenderBackend::capabilities`] exists). `None` clears them.
    fn set_cull(
        &mut self,
        _frame: Option<&crate::compute::CullFrame>,
        _bounds: &[crate::compute::CullBound],
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_vertices_is_24_bytes_per_vertex() {
        let v = [
            VertexPosColor {
                position: [1.0, 2.0, 3.0],
                color: [0.0, 0.5, 1.0],
            },
            VertexPosColor::default(),
        ];
        let bytes = encode_vertices(&v);
        assert_eq!(bytes.len(), 48);
        assert_eq!(&bytes[0..4], &1.0f32.to_le_bytes());
        assert_eq!(&bytes[12..16], &0.0f32.to_le_bytes());
        assert_eq!(&bytes[16..20], &0.5f32.to_le_bytes());
    }

    #[test]
    fn vertex_layout_pos_color_stride_24() {
        assert_eq!(VertexLayout::PosColor.stride(), 24);
        assert_eq!(VertexLayout::PosColor.attribute_offsets(), &[0, 12]);
    }

    #[test]
    fn vertex_layout_pos_normal_uv_stride_32() {
        assert_eq!(VertexLayout::PosNormalUv.stride(), 32);
        assert_eq!(VertexLayout::PosNormalUv.attribute_offsets(), &[0, 12, 24]);
    }

    #[test]
    fn vertex_layout_morph_stride_60() {
        assert_eq!(VertexLayout::PosNormalUvMorph.stride(), 60);
        assert_eq!(
            VertexLayout::PosNormalUvMorph.attribute_offsets(),
            &[0, 12, 24, 32, 44, 52]
        );
    }

    #[test]
    fn vertex_layout_morph_color_stride_96() {
        assert_eq!(VertexLayout::PosNormalUvMorphColor.stride(), 96);
        assert_eq!(
            VertexLayout::PosNormalUvMorphColor.attribute_offsets(),
            &[0, 12, 24, 32, 44, 52, 56, 60, 72, 76, 80, 84, 92]
        );
        let v = [VertexPosNormalUvMorphColor {
            color_a: [1, 2, 3, 255],
            color_b: [4, 5, 6, 7],
            anchor: [1.5, -2.0, 3.25],
            morph_color_a: [8, 9, 10, 0],
            morph_color_b: [11, 12, 13, 14],
            surface: [15, 16, 17, 18],
            morph_normal: [1, -2, 3, 0],
            morph_surface: [19, 20, 21, 255],
            ..Default::default()
        }];
        let b = encode_lit_morph_color_vertices(&v);
        assert_eq!(b.len(), 96);
        assert_eq!(&b[52..56], &[1, 2, 3, 255]);
        assert_eq!(&b[56..60], &[4, 5, 6, 7]);
        assert_eq!(&b[60..64], &1.5f32.to_le_bytes());
        assert_eq!(&b[64..68], &(-2.0f32).to_le_bytes());
        assert_eq!(&b[68..72], &3.25f32.to_le_bytes());
        assert_eq!(&b[72..76], &[8, 9, 10, 0]);
        assert_eq!(&b[76..80], &[11, 12, 13, 14]);
        assert_eq!(&b[80..84], &[15, 16, 17, 18]);
        assert_eq!(&b[84..86], &1i16.to_le_bytes());
        assert_eq!(&b[86..88], &(-2i16).to_le_bytes());
        assert_eq!(&b[88..90], &3i16.to_le_bytes());
        assert_eq!(&b[92..96], &[19, 20, 21, 255]);
    }

    #[test]
    fn encode_lit_morph_vertices_60_bytes_in_order() {
        let v = [
            VertexPosNormalUvMorph {
                position: [1.0, 2.0, 3.0],
                normal: [0.0, 1.0, 0.0],
                uv: [0.25, 0.75],
                morph_position: [4.0, 5.0, 6.0],
                morph_uv: [0.5, 0.125],
                morph_normal: [7, -8, 9, 0],
            },
            VertexPosNormalUvMorph::default(),
        ];
        let b = encode_lit_morph_vertices(&v);
        assert_eq!(b.len(), 120);
        assert_eq!(&b[0..4], &1.0f32.to_le_bytes());
        assert_eq!(&b[24..28], &0.25f32.to_le_bytes());
        assert_eq!(&b[32..36], &4.0f32.to_le_bytes());
        assert_eq!(&b[40..44], &6.0f32.to_le_bytes());
        assert_eq!(&b[44..48], &0.5f32.to_le_bytes());
        assert_eq!(&b[48..52], &0.125f32.to_le_bytes());
        assert_eq!(&b[52..54], &7i16.to_le_bytes());
        assert_eq!(&b[54..56], &(-8i16).to_le_bytes());
        assert_eq!(&b[56..60], &[9, 0, 0, 0]);
        assert!(b[60..].iter().all(|&x| x == 0));
    }

    #[test]
    fn pack_snorm16_normal_round_trips() {
        let p = pack_snorm16_normal([0.0, 0.6, 0.8]);
        for (q, x) in p.iter().zip([0.0f32, 0.6, 0.8]) {
            assert!((f32::from(*q) / 32767.0 - x).abs() <= 1.0 / 32767.0);
        }
        assert_eq!(pack_snorm16_normal([0.0; 3]), [0; 4]);
    }

    #[test]
    fn encode_lit_vertices_32_bytes_each_and_encode_indices_le() {
        let v = [
            VertexPosNormalUv {
                position: [1.0, 2.0, 3.0],
                normal: [0.0, 1.0, 0.0],
                uv: [0.25, 0.75],
            },
            VertexPosNormalUv::default(),
        ];
        let bytes = encode_lit_vertices(&v);
        assert_eq!(bytes.len(), 64);
        assert_eq!(&bytes[24..28], &0.25f32.to_le_bytes());
        assert_eq!(&bytes[28..32], &0.75f32.to_le_bytes());
        let ib = encode_indices(&[1, 2, 3]);
        assert_eq!(ib.len(), 12);
        assert_eq!(&ib[0..4], &1u32.to_le_bytes());
        assert_eq!(&ib[8..12], &3u32.to_le_bytes());
    }

    #[test]
    fn validate_indices_cases() {
        assert!(matches!(
            validate_indices(&[], 3),
            Err(RenderError::InvalidIndices(_))
        ));
        assert!(matches!(
            validate_indices(&[0, 1], 3),
            Err(RenderError::InvalidIndices(_))
        ));
        assert!(matches!(
            validate_indices(&[0, 1, 3], 3),
            Err(RenderError::InvalidIndices(_))
        ));
        assert!(validate_indices(&[0, 1, 2], 3).is_ok());
    }
}
