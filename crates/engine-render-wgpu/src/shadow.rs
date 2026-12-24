//! Cascaded shadow map resources (Phase 25): the depth array, the per-cascade uniform and the
//! depth-only pipelines. Recording lives in `backend.rs` (it needs the draw tables).

use std::collections::HashMap;

use engine_render::{MAX_CASCADES, RenderError, VertexLayout};

use crate::pipeline::{BindGroupLayouts, DEPTH_FORMAT, vertex_attributes};

pub(crate) const SHADER_SHADOW: &str = include_str!("shaders/shadow.wgsl");
const SHADER_SHADOW_MASK: &str = include_str!("shaders/shadow_mask.wgsl");
/// Byte stride between cascade matrices (dynamic uniform offset alignment).
pub(crate) const CASCADE_STRIDE: u64 = 256;

/// Which depth-only pipeline a caster needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CasterKind {
    Plain,
    Morph,
    MorphColor,
    Instanced,
    /// Plain caster of an alpha-masked material: the fragment stage discards below the cutoff.
    Masked,
    /// Instanced caster of an alpha-masked material.
    MaskedInstanced,
}

impl CasterKind {
    /// Kind for a lit vertex layout; `None` for layouts that do not cast (unlit).
    pub(crate) fn of(layout: VertexLayout, instanced: bool) -> Option<Self> {
        match (layout, instanced) {
            (VertexLayout::PosNormalUv, true) => Some(Self::Instanced),
            (_, true) => None,
            (VertexLayout::PosNormalUv, false) => Some(Self::Plain),
            (VertexLayout::PosNormalUvMorph, false) => Some(Self::Morph),
            (VertexLayout::PosNormalUvMorphColor, false) => Some(Self::MorphColor),
            _ => None,
        }
    }

    /// The variant that samples the base-colour alpha (glTF `MASK`); morph casters have none.
    pub(crate) fn masked(self) -> Self {
        match self {
            Self::Plain => Self::Masked,
            Self::Instanced => Self::MaskedInstanced,
            other => other,
        }
    }

    fn layout(self) -> VertexLayout {
        match self {
            Self::Plain | Self::Instanced | Self::Masked | Self::MaskedInstanced => {
                VertexLayout::PosNormalUv
            }
            Self::Morph => VertexLayout::PosNormalUvMorph,
            Self::MorphColor => VertexLayout::PosNormalUvMorphColor,
        }
    }

    fn entry(self) -> &'static str {
        match self {
            Self::Plain => "vs_shadow",
            Self::Morph | Self::MorphColor => "vs_shadow_morph",
            Self::Instanced => "vs_shadow_instanced",
            Self::Masked => "vs_shadow_masked",
            Self::MaskedInstanced => "vs_shadow_masked_instanced",
        }
    }
}

/// The depth array and what renders into it.
pub(crate) struct ShadowMap {
    pub(crate) resolution: u32,
    pub(crate) layers: u32,
    _texture: wgpu::Texture,
    pub(crate) array_view: wgpu::TextureView,
    pub(crate) layer_views: Vec<wgpu::TextureView>,
    pub(crate) cascade_buffer: wgpu::Buffer,
    pub(crate) cascade_group: wgpu::BindGroup,
}

/// Pipelines and the current map (built on the first frame with shadows).
pub(crate) struct ShadowState {
    cascade_layout: wgpu::BindGroupLayout,
    module: wgpu::ShaderModule,
    plain_layout: wgpu::PipelineLayout,
    instanced_layout: wgpu::PipelineLayout,
    mask_module: wgpu::ShaderModule,
    masked_layout: wgpu::PipelineLayout,
    masked_instanced_layout: wgpu::PipelineLayout,
    pipelines: HashMap<CasterKind, wgpu::RenderPipeline>,
    pub(crate) map: Option<ShadowMap>,
    /// Which cascade layers hold a drawn map (cleared when the map is reallocated); a cached
    /// cascade is skipped only once its layer has been drawn.
    pub(crate) drawn: [bool; MAX_CASCADES],
    /// The same for the layers of the local atlas.
    pub(crate) local_drawn: Vec<bool>,
    /// The local light atlas: one layer per tile (Phase 26).
    pub(crate) local: Option<ShadowMap>,
}

impl ShadowState {
    pub(crate) fn new(device: &wgpu::Device, layouts: &BindGroupLayouts) -> Self {
        let cascade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow-cascade-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(64),
                },
                count: None,
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SHADOW.into()),
        });
        let plain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow-plain"),
            bind_group_layouts: &[Some(&cascade_layout), Some(&layouts.draw)],
            immediate_size: 0,
        });
        let instanced_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow-instanced"),
            bind_group_layouts: &[Some(&cascade_layout), None, Some(&layouts.instances)],
            immediate_size: 0,
        });
        let mask_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shadow-mask"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SHADOW_MASK.into()),
        });
        let masked_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow-masked"),
            bind_group_layouts: &[
                Some(&cascade_layout),
                Some(&layouts.draw),
                Some(&layouts.texture),
            ],
            immediate_size: 0,
        });
        let masked_instanced_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow-masked-instanced"),
                bind_group_layouts: &[
                    Some(&cascade_layout),
                    Some(&layouts.draw),
                    Some(&layouts.texture),
                    Some(&layouts.instances),
                ],
                immediate_size: 0,
            });
        Self {
            cascade_layout,
            module,
            plain_layout,
            instanced_layout,
            mask_module,
            masked_layout,
            masked_instanced_layout,
            pipelines: HashMap::new(),
            map: None,
            drawn: [false; MAX_CASCADES],
            local_drawn: Vec::new(),
            local: None,
        }
    }

    /// (Re)allocate the depth array when the size or cascade count changed.
    pub(crate) fn ensure_map(
        &mut self,
        device: &wgpu::Device,
        resolution: u32,
        cascades: u32,
    ) -> bool {
        let layers = cascades.clamp(1, MAX_CASCADES as u32);
        if self
            .map
            .as_ref()
            .is_some_and(|m| m.resolution == resolution && m.layers == layers)
        {
            return false;
        }
        self.map = Some(self.build_map(device, "shadow-map", resolution, layers));
        self.drawn = [false; MAX_CASCADES];
        true
    }

    /// (Re)allocate the local light atlas (`tiles` layers) when the size or tile count changed.
    pub(crate) fn ensure_local(
        &mut self,
        device: &wgpu::Device,
        resolution: u32,
        tiles: u32,
    ) -> bool {
        let layers = tiles.clamp(1, engine_render::MAX_LOCAL_TILES as u32);
        if self
            .local
            .as_ref()
            .is_some_and(|m| m.resolution == resolution && m.layers == layers)
        {
            return false;
        }
        self.local = Some(self.build_map(device, "local-shadow-atlas", resolution, layers));
        self.local_drawn.clear();
        true
    }

    fn build_map(
        &self,
        device: &wgpu::Device,
        label: &'static str,
        resolution: u32,
        layers: u32,
    ) -> ShadowMap {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: resolution,
                height: resolution,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let array_view = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let layer_views = (0..layers)
            .map(|i| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: i,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let cascade_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: CASCADE_STRIDE * u64::from(layers.max(MAX_CASCADES as u32)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cascade_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.cascade_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &cascade_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(64),
                }),
            }],
        });
        ShadowMap {
            resolution,
            layers,
            _texture: texture,
            array_view,
            layer_views,
            cascade_buffer,
            cascade_group,
        }
    }

    /// Build the pipeline of `kind` if missing.
    pub(crate) fn ensure_pipeline(
        &mut self,
        device: &wgpu::Device,
        kind: CasterKind,
    ) -> Result<(), RenderError> {
        if self.pipelines.contains_key(&kind) {
            return Ok(());
        }
        let (stride, attributes) = vertex_attributes(kind.layout())?;
        let masked = matches!(kind, CasterKind::Masked | CasterKind::MaskedInstanced);
        let (module, layout) = match kind {
            CasterKind::Instanced => (&self.module, &self.instanced_layout),
            CasterKind::Masked => (&self.mask_module, &self.masked_layout),
            CasterKind::MaskedInstanced => (&self.mask_module, &self.masked_instanced_layout),
            _ => (&self.module, &self.plain_layout),
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow-caster"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some(kind.entry()),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: stride,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                })],
            },
            fragment: masked.then_some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_shadow_masked"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 1,
                    slope_scale: 1.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        self.pipelines.insert(kind, pipeline);
        Ok(())
    }

    pub(crate) fn pipeline(&self, kind: CasterKind) -> Option<&wgpu::RenderPipeline> {
        self.pipelines.get(&kind)
    }
}

/// Everything the frame bind group (group 0) points at.
pub(crate) struct FrameResources<'a> {
    pub frame: &'a wgpu::Buffer,
    pub lights: &'a wgpu::Buffer,
    pub shadow: &'a wgpu::Buffer,
    pub shadow_view: &'a wgpu::TextureView,
    pub cmp: &'a wgpu::Sampler,
    pub lighting: &'a crate::lighting::LightingBuffers,
    pub local_view: &'a wgpu::TextureView,
    /// The ground cloud shadow window uniform and mask (bindings 12 and 13).
    pub cloud_params: &'a wgpu::Buffer,
    pub cloud_mask: &'a wgpu::TextureView,
}

/// The frame bind group (group 0).
pub(crate) fn frame_group(
    device: &wgpu::Device,
    layouts: &BindGroupLayouts,
    r: &FrameResources<'_>,
) -> wgpu::BindGroup {
    let (buffers, shadow_view, cmp) = ([r.frame, r.lights, r.shadow], r.shadow_view, r.cmp);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("frame-uniform-group"),
        layout: &layouts.frame,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers[0].as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: buffers[1].as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: buffers[2].as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(shadow_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(cmp),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: r.lighting.pool.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: r.lighting.cluster.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: r.lighting.ext.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: r.lighting.local_vp.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: r.lighting.probes.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::TextureView(r.local_view),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: r.lighting.ibl.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 12,
                resource: r.cloud_params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 13,
                resource: wgpu::BindingResource::TextureView(r.cloud_mask),
            },
        ],
    })
}

/// A 1x1 depth array that stands in while no shadow map exists.
pub(crate) fn dummy_shadow_view(device: &wgpu::Device) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow-dummy"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (texture, view)
}

/// The comparison sampler of the shadow lookups (linear filtering gives 2x2 hardware PCF).
pub(crate) fn comparison_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shadow-sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    })
}

pub(crate) const SHADER_CONTACT: &str = include_str!("shaders/contact.wgsl");

/// Uniform of the contact shadow pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ContactUniform {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub light_dir: [f32; 4],
    /// ray length, steps, thickness, strength.
    pub params: [f32; 4],
    pub screen: [f32; 4],
}

/// Pipelines of the contact shadow pass (one per target format, built on first use).
pub(crate) struct ContactState {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    pub(crate) uniform: wgpu::Buffer,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

impl ContactState {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("contact-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<ContactUniform>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("contact"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("contact"),
            source: wgpu::ShaderSource::Wgsl(SHADER_CONTACT.into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("contact-uniform"),
            size: std::mem::size_of::<ContactUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            pipeline_layout,
            module,
            uniform,
            pipelines: HashMap::new(),
        }
    }

    pub(crate) fn bind_group(
        &self,
        device: &wgpu::Device,
        depth: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("contact-group"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        })
    }

    /// The multiply-blend pipeline for `format`.
    pub(crate) fn pipeline(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> &wgpu::RenderPipeline {
        self.pipelines.entry(format).or_insert_with(|| {
            let multiply = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::Src,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("contact-shadows"),
                layout: Some(&self.pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &self.module,
                    entry_point: Some("vs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.module,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(multiply),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        })
    }
}
