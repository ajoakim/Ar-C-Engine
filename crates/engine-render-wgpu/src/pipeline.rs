//! Pipeline construction helpers and fixed layout constants.

use engine_render::{
    DirectionalLight, DistanceFog, DrawCommand, MAX_DRAWS_PER_FRAME, PipelineDesc, RenderError,
    ShaderId, VertexLayout,
};

pub(crate) const SHADER_LIT_TEXTURED: &str = include_str!("shaders/lit_textured.wgsl");
pub(crate) const SHADER_UNLIT_VERTEX_COLOR: &str = include_str!("shaders/unlit_vertex_color.wgsl");

/// Byte stride between per-draw uniform slots (at least wgpu's default dynamic offset alignment).
pub const DRAW_UNIFORM_STRIDE: u64 = 256;

/// Depth format used for all depth targets.
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Size of the per-frame uniform (light, ambient, fog).
pub(crate) const FRAME_UNIFORM_BYTES: u64 = 112;
/// Size of the lights uniform (count vector plus 16 lights of 64 bytes).
pub(crate) const LIGHTS_UNIFORM_BYTES: u64 = 16 + 16 * 64;
/// Size of the shadow uniform (four cascade matrices and six vectors).
pub(crate) const SHADOW_UNIFORM_BYTES: u64 = 4 * 64 + 6 * 16;
/// Size of the per-draw uniform (mvp, model, normal columns, base color, params).
pub(crate) const DRAW_UNIFORM_BYTES: u64 = 208;

/// Per-frame light uniform (group 0).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct FrameUniform {
    pub light_dir: [f32; 4],
    pub light_color: [f32; 4],
    pub ambient: [f32; 4],
    /// Fog colour in rgb, density in w (0 disables).
    pub fog: [f32; 4],
    /// `SurfaceCracks`: anchor in xyz, strength in w (0 disables).
    pub cracks: [f32; 4],
    /// `SurfaceCracks::tint` in rgb.
    pub crack_tint: [f32; 4],
    /// `SurfaceCracks::groove` in rgb, `lip` in w.
    pub crack_groove: [f32; 4],
}

impl FrameUniform {
    /// `deferred` marks that the HDR composite lights surfaces from the atmosphere (the lit
    /// shader then writes unlit albedo and a normal instead of a lit colour).
    pub(crate) fn from_frame(l: &DirectionalLight, fog: &DistanceFog, deferred: bool) -> Self {
        let d = l.direction.normalize_or_zero();
        Self {
            light_dir: [d.x, d.y, d.z, if deferred { 1.0 } else { 0.0 }],
            light_color: [
                l.color[0] * l.intensity,
                l.color[1] * l.intensity,
                l.color[2] * l.intensity,
                0.0,
            ],
            ambient: [l.ambient[0], l.ambient[1], l.ambient[2], l.specular],
            fog: [fog.color[0], fog.color[1], fog.color[2], fog.density],
            cracks: [0.0; 4],
            crack_tint: [1.0; 4],
            crack_groove: [1.0, 1.0, 1.0, 0.0],
        }
    }
}

/// One extra light as the lit shader reads it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LightGpu {
    /// Camera-relative position, kind (0 directional, 1 point, 2 spot) in w.
    pub pos_kind: [f32; 4],
    /// Unit travel direction, range in w.
    pub dir_range: [f32; 4],
    /// Colour times intensity.
    pub color: [f32; 4],
    /// x = cos(inner), y = cos(outer).
    pub cone: [f32; 4],
}

/// Extra lights (group 0, binding 1).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct LightsUniform {
    pub count: [u32; 4],
    pub items: [LightGpu; 16],
}

impl LightsUniform {
    pub(crate) fn from_lights(lights: &[engine_render::ExtractedLight]) -> Self {
        let mut u = <Self as bytemuck::Zeroable>::zeroed();
        for (slot, l) in u.items.iter_mut().zip(lights) {
            *slot = LightGpu {
                pos_kind: [l.position.x, l.position.y, l.position.z, l.kind.id() as f32],
                dir_range: [l.direction.x, l.direction.y, l.direction.z, l.range],
                color: [l.color[0], l.color[1], l.color[2], 0.0],
                cone: [l.cos_inner, l.cos_outer, 0.0, 0.0],
            };
        }
        u.count[0] = lights.len().min(16) as u32;
        u
    }
}

/// Cascaded shadow parameters (group 0, binding 2). `params.x` is 0 when shadows are off.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ShadowUniform {
    pub vp: [[[f32; 4]; 4]; 4],
    /// Far end of each cascade along the view axis.
    pub splits: [f32; 4],
    pub texel: [f32; 4],
    pub depth_range: [f32; 4],
    /// x on, y cascade count, z blend fraction, w strength.
    pub params: [f32; 4],
    /// x normal bias, y depth bias (texels), z debug tint, w 1 / resolution.
    pub bias: [f32; 4],
    /// Unit view axis, near split in w.
    pub cam_fwd: [f32; 4],
}

impl ShadowUniform {
    pub(crate) fn from_frame(f: &engine_render::ShadowFrame) -> Self {
        let mut u = <Self as bytemuck::Zeroable>::zeroed();
        for (i, c) in f.cascades.iter().take(4).enumerate() {
            u.vp[i] = c.view_proj.to_cols_array_2d();
            u.splits[i] = f.splits[i + 1];
            u.texel[i] = c.world_texel;
            u.depth_range[i] = c.depth_range;
        }
        let s = &f.settings;
        u.params = [
            f32::from(u8::from(s.enabled)),
            f.cascades.len().min(4) as f32,
            s.blend_fraction,
            s.strength,
        ];
        u.bias = [
            s.normal_bias,
            s.depth_bias,
            f32::from(u8::from(s.debug_tint)),
            1.0 / s.resolution as f32,
        ];
        u.cam_fwd = [
            f.camera_forward.x,
            f.camera_forward.y,
            f.camera_forward.z,
            f.splits[0],
        ];
        u
    }
}

/// Per-draw uniform (group 1, dynamic offset).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct DrawUniform {
    pub mvp: [[f32; 4]; 4],
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 3],
    pub base_color: [f32; 4],
    /// x = morph blend factor; the rest is reserved.
    pub params: [f32; 4],
}

impl DrawUniform {
    #[cfg(test)]
    pub(crate) fn from_draw(d: &DrawCommand) -> Self {
        Self::from_draw_jittered(d, None)
    }

    /// The uniform with the TAA jitter (a clip-space translation) applied to the mvp.
    pub(crate) fn from_draw_jittered(
        d: &DrawCommand,
        jitter: Option<&engine_render::Mat4>,
    ) -> Self {
        let n = d.normal;
        let mvp = jitter.map_or(d.mvp, |j| *j * d.mvp);
        Self {
            mvp: mvp.to_cols_array_2d(),
            model: d.model.to_cols_array_2d(),
            normal: [
                [n.x_axis.x, n.x_axis.y, n.x_axis.z, 0.0],
                [n.y_axis.x, n.y_axis.y, n.y_axis.z, 0.0],
                [n.z_axis.x, n.z_axis.y, n.z_axis.z, 0.0],
            ],
            base_color: d.base_color,
            params: [d.morph, 0.0, 0.0, 0.0],
        }
    }
}

impl DrawUniform {
    /// Uniform of an instance bucket: `mvp` is the camera-relative view-projection and `base`
    /// the bucket's first slot in the visible list (0 when the draw carries a first instance).
    pub(crate) fn batch(view_proj: &engine_render::Mat4, base_color: [f32; 4], base: u32) -> Self {
        Self {
            mvp: view_proj.to_cols_array_2d(),
            model: engine_render::Mat4::IDENTITY.to_cols_array_2d(),
            normal: [[0.0; 4]; 3],
            base_color,
            params: [0.0, base as f32, 0.0, 0.0],
        }
    }
}

pub(crate) fn draw_uniform_offset(index: usize) -> u64 {
    index as u64 * DRAW_UNIFORM_STRIDE
}

/// Slots for the packet's draws (at most `MAX_DRAWS_PER_FRAME`, validated) and, after them, the
/// transparent draws (at most `MAX_DRAWS_PER_FRAME` as well).
pub(crate) fn uniform_buffer_size() -> u64 {
    2 * MAX_DRAWS_PER_FRAME as u64 * DRAW_UNIFORM_STRIDE
}

pub(crate) struct BindGroupLayouts {
    pub frame: wgpu::BindGroupLayout,
    pub draw: wgpu::BindGroupLayout,
    pub texture: wgpu::BindGroupLayout,
    /// Instance models and the visible list (vertex stage, read-only storage).
    pub instances: wgpu::BindGroupLayout,
}

pub(crate) fn create_bind_group_layouts(device: &wgpu::Device) -> BindGroupLayouts {
    let uniform = |vis: wgpu::ShaderStages, dynamic: bool, size: u64| wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: wgpu::BufferSize::new(size),
        },
        count: None,
    };
    let frag_uniform = |binding: u32, size: u64| wgpu::BindGroupLayoutEntry {
        binding,
        ..uniform(wgpu::ShaderStages::FRAGMENT, false, size)
    };
    let frag_storage = |binding: u32| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let frame = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("frame-uniform-layout"),
        entries: &[
            // The vertex stage reads the wind time (v1.30).
            uniform(
                wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                false,
                FRAME_UNIFORM_BYTES,
            ),
            frag_uniform(1, LIGHTS_UNIFORM_BYTES),
            frag_uniform(2, SHADOW_UNIFORM_BYTES),
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
            // Phase 26: light pool, cluster lists, extension uniform, local shadow matrices,
            // probe volume and the local shadow atlas.
            frag_storage(5),
            frag_storage(6),
            frag_uniform(7, crate::lighting::EXT_BYTES),
            frag_storage(8),
            frag_storage(9),
            wgpu::BindGroupLayoutEntry {
                binding: 10,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
                count: None,
            },
            // Phase 85 (ADR-0101): the image-based lighting environment.
            frag_storage(11),
            // v1.29 (ADR-0142): the ground cloud shadow mask's window and the mask itself.
            frag_uniform(12, crate::post::CLOUD_SHADOW_PARAM_BYTES),
            wgpu::BindGroupLayoutEntry {
                binding: 13,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let draw = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("draw-uniform-layout"),
        entries: &[uniform(
            wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            true,
            DRAW_UNIFORM_BYTES,
        )],
    });
    let texture = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("texture-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            // Phase 64 (ADR-0080): normal map, occlusion-roughness-metallic map, factors and the
            // anisotropic sampler of PBR materials (defaults for every other texture).
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            // The vertex stage reads the sway (v1.30).
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                ..uniform(
                    wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    false,
                    crate::pbr_tex::PBR_UNIFORM_BYTES,
                )
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let instances = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("instances-layout"),
        entries: &[storage(0), storage(1)],
    });
    BindGroupLayouts {
        frame,
        draw,
        texture,
        instances,
    }
}

pub(crate) fn cull_mode_for(shader: ShaderId, double_sided: bool) -> Option<wgpu::Face> {
    match shader {
        ShaderId::LitTextured | ShaderId::LitInstanced if !double_sided => Some(wgpu::Face::Back),
        _ => None,
    }
}

pub(crate) fn uses_texture(shader: ShaderId) -> bool {
    matches!(shader, ShaderId::LitTextured | ShaderId::LitInstanced)
}

pub(crate) fn vertex_attributes(
    layout: VertexLayout,
) -> Result<(u64, Vec<wgpu::VertexAttribute>), RenderError> {
    let attr = |format, offset, shader_location| wgpu::VertexAttribute {
        format,
        offset,
        shader_location,
    };
    match layout {
        VertexLayout::PosColor => {
            let o = layout.attribute_offsets();
            Ok((
                layout.stride(),
                vec![
                    attr(wgpu::VertexFormat::Float32x3, o[0], 0),
                    attr(wgpu::VertexFormat::Float32x3, o[1], 1),
                ],
            ))
        }
        VertexLayout::PosNormalUv => {
            let o = layout.attribute_offsets();
            Ok((
                layout.stride(),
                vec![
                    attr(wgpu::VertexFormat::Float32x3, o[0], 0),
                    attr(wgpu::VertexFormat::Float32x3, o[1], 1),
                    attr(wgpu::VertexFormat::Float32x2, o[2], 2),
                ],
            ))
        }
        VertexLayout::PosNormalUvMorph => {
            let o = layout.attribute_offsets();
            Ok((
                layout.stride(),
                vec![
                    attr(wgpu::VertexFormat::Float32x3, o[0], 0),
                    attr(wgpu::VertexFormat::Float32x3, o[1], 1),
                    attr(wgpu::VertexFormat::Float32x2, o[2], 2),
                    attr(wgpu::VertexFormat::Float32x3, o[3], 3),
                    attr(wgpu::VertexFormat::Float32x2, o[4], 4),
                    attr(wgpu::VertexFormat::Snorm16x4, o[5], 5),
                ],
            ))
        }
        VertexLayout::PosNormalUvMorphColor => {
            let o = layout.attribute_offsets();
            Ok((
                layout.stride(),
                vec![
                    attr(wgpu::VertexFormat::Float32x3, o[0], 0),
                    attr(wgpu::VertexFormat::Float32x3, o[1], 1),
                    attr(wgpu::VertexFormat::Float32x2, o[2], 2),
                    attr(wgpu::VertexFormat::Float32x3, o[3], 3),
                    attr(wgpu::VertexFormat::Float32x2, o[4], 4),
                    attr(wgpu::VertexFormat::Unorm8x4, o[5], 5),
                    attr(wgpu::VertexFormat::Unorm8x4, o[6], 6),
                    attr(wgpu::VertexFormat::Float32x3, o[7], 7),
                    attr(wgpu::VertexFormat::Unorm8x4, o[8], 8),
                    attr(wgpu::VertexFormat::Unorm8x4, o[9], 9),
                    attr(wgpu::VertexFormat::Unorm8x4, o[10], 10),
                    attr(wgpu::VertexFormat::Snorm16x4, o[11], 11),
                    attr(wgpu::VertexFormat::Unorm8x4, o[12], 12),
                ],
            ))
        }
        #[allow(unreachable_patterns)]
        _ => Err(RenderError::Backend("unsupported vertex layout".into())),
    }
}

/// Reverse-Z depth state: larger depth is nearer, so `Greater` passes.
pub(crate) fn depth_stencil_state() -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::Greater),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// Vertex entry point for a shader and layout; the morph layout needs the lit shader.
pub(crate) fn vertex_entry_point(
    shader: ShaderId,
    layout: VertexLayout,
) -> Result<&'static str, RenderError> {
    match (shader, layout) {
        (ShaderId::LitInstanced, VertexLayout::PosNormalUv) => Ok("vs_instanced"),
        (ShaderId::LitInstanced, _) => Err(RenderError::Backend(
            "the instanced shader requires the PosNormalUv layout".into(),
        )),
        (ShaderId::LitTextured, VertexLayout::PosNormalUvMorph) => Ok("vs_morph"),
        (ShaderId::LitTextured, VertexLayout::PosNormalUvMorphColor) => Ok("vs_morph_color"),
        (_, VertexLayout::PosNormalUvMorph | VertexLayout::PosNormalUvMorphColor) => Err(
            RenderError::Backend("the morph vertex layout requires the lit textured shader".into()),
        ),
        _ => Ok("vs_main"),
    }
}

/// Fragment entry point for a layout: the colour layout has its own, every other layout keeps
/// `fs_main` (so existing pipelines and renders are unchanged).
pub(crate) fn fragment_entry_point(layout: VertexLayout, hdr: bool) -> &'static str {
    match (layout, hdr) {
        (VertexLayout::PosNormalUvMorphColor, false) => "fs_color",
        (VertexLayout::PosNormalUvMorphColor, true) => "fs_color_hdr",
        (_, false) => "fs_main",
        (_, true) => "fs_main_hdr",
    }
}

/// Vertex stride of a layout whose position is the first three floats (the layouts the
/// moving-draw velocity pass can draw), else `None`.
pub(crate) fn position_first_stride(layout: VertexLayout) -> Option<u64> {
    match layout {
        VertexLayout::PosColor | VertexLayout::PosNormalUv => Some(layout.stride()),
        _ => None,
    }
}

/// Whether a pipeline can draw into the OIT targets: the plain and morph lit layouts (the
/// instanced and colour-morph variants have their own vertex outputs and are not supported).
pub(crate) fn oit_supported(desc: &PipelineDesc) -> bool {
    desc.shader == ShaderId::LitTextured
        && desc.vertex_layout != VertexLayout::PosNormalUvMorphColor
}

/// The same vertex stage as `create_render_pipeline` with the `fs_oit` fragment: accumulation
/// (additive) and revealage (multiplied) targets, depth tested against the opaque scene and not
/// written.
pub(crate) fn create_oit_pipeline(
    device: &wgpu::Device,
    desc: &PipelineDesc,
    layouts: &BindGroupLayouts,
    formats: (wgpu::TextureFormat, wgpu::TextureFormat),
) -> Result<wgpu::RenderPipeline, RenderError> {
    if !oit_supported(desc) {
        return Err(RenderError::Backend(
            "pipeline cannot draw transparents".into(),
        ));
    }
    let (stride, attributes) = vertex_attributes(desc.vertex_layout)?;
    let vertex_entry = vertex_entry_point(desc.shader, desc.vertex_layout)?;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(desc.label),
        source: wgpu::ShaderSource::Wgsl(SHADER_LIT_TEXTURED.into()),
    });
    let group_layouts = [
        Some(&layouts.frame),
        Some(&layouts.draw),
        Some(&layouts.texture),
    ];
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("oit"),
        bind_group_layouts: &group_layouts,
        immediate_size: 0,
    });
    let additive = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    let multiply = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::OneMinusSrc,
        operation: wgpu::BlendOperation::Add,
    };
    Ok(
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("oit"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vertex_entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: stride,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_oit"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: formats.0,
                        blend: Some(wgpu::BlendState {
                            color: additive,
                            alpha: additive,
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: formats.1,
                        blend: Some(wgpu::BlendState {
                            color: multiply,
                            alpha: multiply,
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: cull_mode_for(desc.shader, desc.double_sided),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_write_enabled: Some(false),
                ..depth_stencil_state()
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        }),
    )
}

/// WGSL text of the table pipelines (`create_pipeline`): the embedded files, or the last good
/// edit when shader hot reload is on (ADR-0057, ADR-0065).
#[derive(Clone)]
pub(crate) struct RenderSources {
    pub(crate) lit: String,
    pub(crate) unlit: String,
}

impl Default for RenderSources {
    fn default() -> Self {
        Self {
            lit: SHADER_LIT_TEXTURED.to_owned(),
            unlit: SHADER_UNLIT_VERTEX_COLOR.to_owned(),
        }
    }
}

impl RenderSources {
    fn of(&self, shader: ShaderId) -> Option<&str> {
        match shader {
            ShaderId::UnlitVertexColor => Some(&self.unlit),
            ShaderId::LitTextured | ShaderId::LitInstanced => Some(&self.lit),
            #[allow(unreachable_patterns)]
            _ => None,
        }
    }

    /// Whether pipelines of `shader` are built from `text`.
    pub(crate) fn is(&self, shader: ShaderId, text: &str) -> bool {
        self.of(shader) == Some(text)
    }

    pub(crate) fn set(&mut self, shader: ShaderId, text: &str) {
        match shader {
            ShaderId::UnlitVertexColor => text.clone_into(&mut self.unlit),
            _ => text.clone_into(&mut self.lit),
        }
    }
}

pub(crate) fn create_render_pipeline(
    device: &wgpu::Device,
    desc: &PipelineDesc,
    color_format: wgpu::TextureFormat,
    layouts: &BindGroupLayouts,
    sources: &RenderSources,
) -> Result<wgpu::RenderPipeline, RenderError> {
    let source = sources
        .of(desc.shader)
        .ok_or_else(|| RenderError::Backend("unsupported shader".into()))?;
    let (stride, attributes) = vertex_attributes(desc.vertex_layout)?;
    let vertex_entry = vertex_entry_point(desc.shader, desc.vertex_layout)?;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(desc.label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let group_layouts: Vec<Option<&wgpu::BindGroupLayout>> =
        if desc.shader == ShaderId::LitInstanced {
            vec![
                Some(&layouts.frame),
                Some(&layouts.draw),
                Some(&layouts.texture),
                Some(&layouts.instances),
            ]
        } else if uses_texture(desc.shader) {
            vec![
                Some(&layouts.frame),
                Some(&layouts.draw),
                Some(&layouts.texture),
            ]
        } else {
            vec![Some(&layouts.frame), Some(&layouts.draw)]
        };
    // The HDR scene pass has a second target (shading normal and material id, plan 15-03).
    let hdr = color_format == crate::post::HDR_FORMAT;
    let target = Some(wgpu::ColorTargetState {
        format: color_format,
        blend: Some(wgpu::BlendState::REPLACE),
        write_mask: wgpu::ColorWrites::ALL,
    });
    let targets = [target.clone(), target];
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(desc.label),
        bind_group_layouts: &group_layouts,
        immediate_size: 0,
    });
    Ok(
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(desc.label),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vertex_entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: stride,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment_entry_point(desc.vertex_layout, hdr)),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: if hdr { &targets[..] } else { &targets[..1] },
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: cull_mode_for(desc.shader, desc.double_sided),
                ..Default::default()
            },
            depth_stencil: Some(depth_stencil_state()),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_pos_color_attributes() {
        let (stride, attrs) = vertex_attributes(VertexLayout::PosColor).unwrap();
        assert_eq!(stride, 24);
        assert_eq!(attrs.len(), 2);
        assert_eq!(attrs[0].shader_location, 0);
        assert_eq!(attrs[0].offset, 0);
        assert_eq!(attrs[0].format, wgpu::VertexFormat::Float32x3);
        assert_eq!(attrs[1].shader_location, 1);
        assert_eq!(attrs[1].offset, 12);
        assert_eq!(attrs[1].format, wgpu::VertexFormat::Float32x3);
    }

    #[test]
    fn pipeline_pos_normal_uv_attributes() {
        let (stride, attrs) = vertex_attributes(VertexLayout::PosNormalUv).unwrap();
        assert_eq!(stride, 32);
        assert_eq!(attrs.len(), 3);
        let want = [
            (0, wgpu::VertexFormat::Float32x3),
            (12, wgpu::VertexFormat::Float32x3),
            (24, wgpu::VertexFormat::Float32x2),
        ];
        for (i, (off, fmt)) in want.into_iter().enumerate() {
            assert_eq!(attrs[i].shader_location, i as u32);
            assert_eq!(attrs[i].offset, off);
            assert_eq!(attrs[i].format, fmt);
        }
    }

    #[test]
    fn pipeline_morph_attributes() {
        let (stride, attrs) = vertex_attributes(VertexLayout::PosNormalUvMorph).unwrap();
        assert_eq!(stride, 60);
        assert_eq!(attrs.len(), 6);
        let want = [
            (0, wgpu::VertexFormat::Float32x3),
            (12, wgpu::VertexFormat::Float32x3),
            (24, wgpu::VertexFormat::Float32x2),
            (32, wgpu::VertexFormat::Float32x3),
            (44, wgpu::VertexFormat::Float32x2),
            (52, wgpu::VertexFormat::Snorm16x4),
        ];
        for (i, (off, fmt)) in want.into_iter().enumerate() {
            assert_eq!(attrs[i].shader_location, i as u32);
            assert_eq!(attrs[i].offset, off);
            assert_eq!(attrs[i].format, fmt);
        }
    }

    #[test]
    fn morph_layout_entry_points() {
        assert_eq!(
            vertex_entry_point(ShaderId::LitTextured, VertexLayout::PosNormalUvMorph),
            Ok("vs_morph")
        );
        assert_eq!(
            vertex_entry_point(ShaderId::LitTextured, VertexLayout::PosNormalUv),
            Ok("vs_main")
        );
        assert!(
            vertex_entry_point(ShaderId::UnlitVertexColor, VertexLayout::PosNormalUvMorph).is_err()
        );
    }

    #[test]
    fn pipeline_draw_uniform_offsets() {
        assert_eq!(draw_uniform_offset(0), 0);
        assert_eq!(draw_uniform_offset(1), 256);
        assert_eq!(draw_uniform_offset(1023), 261_888);
        assert_eq!(uniform_buffer_size(), 2 * MAX_DRAWS_PER_FRAME as u64 * 256);
    }

    #[test]
    fn pipeline_depth_state_is_reverse_z() {
        let d = depth_stencil_state();
        assert_eq!(d.format, wgpu::TextureFormat::Depth32Float);
        assert_eq!(d.depth_compare, Some(wgpu::CompareFunction::Greater));
        assert_eq!(d.depth_write_enabled, Some(true));
    }

    #[test]
    fn pipeline_shader_source_has_entry_points() {
        assert!(SHADER_UNLIT_VERTEX_COLOR.contains("fn vs_main"));
        assert!(SHADER_UNLIT_VERTEX_COLOR.contains("fn fs_main"));
        assert!(SHADER_UNLIT_VERTEX_COLOR.contains("@group(1) @binding(0)"));
    }

    #[test]
    fn uniform_sizes_and_offsets() {
        use std::mem::{offset_of, size_of};
        // The structs grew (fog, params), so the byte counts changed from 48 and 192.
        assert_eq!(FRAME_UNIFORM_BYTES, 112);
        assert_eq!(DRAW_UNIFORM_BYTES, 208);
        assert_eq!(size_of::<FrameUniform>() as u64, FRAME_UNIFORM_BYTES);
        assert_eq!(size_of::<DrawUniform>() as u64, DRAW_UNIFORM_BYTES);
        assert_eq!(offset_of!(FrameUniform, fog), 48);
        assert_eq!(offset_of!(FrameUniform, cracks), 64);
        assert_eq!(offset_of!(DrawUniform, params), 192);
        assert_eq!(offset_of!(DrawUniform, model), 64);
        assert_eq!(offset_of!(DrawUniform, normal), 128);
        assert_eq!(offset_of!(DrawUniform, base_color), 176);
        const { assert!(DRAW_UNIFORM_BYTES <= DRAW_UNIFORM_STRIDE) };
    }

    #[test]
    fn draw_uniform_packs_normal_columns() {
        use engine_render::{
            BufferDesc, BufferUsage, Mat3, Mat4, MeshHandle, NullBackend, RenderBackend,
        };
        let mut be = NullBackend::new();
        let pipeline = be
            .create_pipeline(&PipelineDesc {
                double_sided: false,
                label: "p",
                shader: ShaderId::UnlitVertexColor,
                vertex_layout: VertexLayout::PosColor,
            })
            .unwrap();
        let vb = be
            .create_buffer(
                &BufferDesc {
                    label: "b",
                    usage: BufferUsage::Vertex,
                },
                &[0u8; 72],
            )
            .unwrap();
        let a = glam::Vec3::new(1.0, 2.0, 3.0);
        let b = glam::Vec3::new(4.0, 5.0, 6.0);
        let c = glam::Vec3::new(7.0, 8.0, 9.0);
        let d = DrawCommand {
            blend: false,
            pipeline,
            mesh: MeshHandle::new(VertexLayout::PosColor, vb, 3),
            mvp: Mat4::IDENTITY,
            model: Mat4::from_scale(glam::Vec3::splat(2.0)),
            normal: Mat3::from_cols(a, b, c),
            base_color: [0.1, 0.2, 0.3, 0.4],
            texture: None,
            morph: 0.75,
        };
        let u = DrawUniform::from_draw(&d);
        assert_eq!(u.normal[0], [1.0, 2.0, 3.0, 0.0]);
        assert_eq!(u.normal[1], [4.0, 5.0, 6.0, 0.0]);
        assert_eq!(u.normal[2], [7.0, 8.0, 9.0, 0.0]);
        assert_eq!(u.base_color, [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(u.params, [0.75, 0.0, 0.0, 0.0]);
        assert_eq!(u.mvp, Mat4::IDENTITY.to_cols_array_2d());
        assert_eq!(u.model, d.model.to_cols_array_2d());
    }

    #[test]
    fn frame_uniform_from_light() {
        let l = DirectionalLight {
            direction: glam::Vec3::new(0.0, -2.0, 0.0),
            color: [1.0, 0.5, 0.25],
            intensity: 2.0,
            ambient: [0.1, 0.2, 0.3],
            specular: 0.0,
        };
        let fog = DistanceFog {
            color: [0.3, 0.4, 0.5],
            density: 0.25,
        };
        let u = FrameUniform::from_frame(&l, &fog, false);
        assert_eq!(u.fog, [0.3, 0.4, 0.5, 0.25]);
        assert_eq!(u.light_dir, [0.0, -1.0, 0.0, 0.0]);
        assert_eq!(&u.light_color[..3], &[2.0, 1.0, 0.5]);
        assert_eq!(u.ambient, [0.1, 0.2, 0.3, 0.0]);
    }

    #[test]
    fn lit_shader_source_bindings() {
        for needle in [
            "fn vs_main",
            "fn fs_main",
            "fn vs_morph",
            "@group(0) @binding(0)",
            "@group(1) @binding(0)",
            "@group(2) @binding(0)",
            "@group(2) @binding(1)",
            "textureSample",
            "max(dot(",
        ] {
            assert!(SHADER_LIT_TEXTURED.contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn unlit_shader_uses_group_1() {
        assert!(SHADER_UNLIT_VERTEX_COLOR.contains("@group(1) @binding(0)"));
        assert!(!SHADER_UNLIT_VERTEX_COLOR.contains("@group(0)"));
    }

    #[test]
    fn cull_mode_per_shader() {
        let cull = |s, two| cull_mode_for(s, two);
        assert_eq!(cull(ShaderId::LitTextured, false), Some(wgpu::Face::Back));
        assert_eq!(cull(ShaderId::LitTextured, true), None);
        assert_eq!(cull(ShaderId::UnlitVertexColor, false), None);
    }
}
