//! The ray-traced visibility compute pass (ADR-0029): shadows, sky visibility and mirror-ray hits
//! from the depth and g-buffer, written to two textures the sky/lighting pass reads.

use crate::post::PostUniform;

const SHADER_ATMOSPHERE: &str = include_str!("../shaders/atmosphere.wgsl");
const SHADER_RT: &str = include_str!("../shaders/rt.wgsl");

/// Visibility texture format: r sun, g moon, b sky visibility.
pub(crate) const VIS_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Reflection hit texture format: x hit distance in metres, y hit flag.
pub(crate) const REFL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// Half-resolution shadow texture format: x sun, y moon visibility, z source view distance in
/// metres (f32: a half float saturates at 65504 m and the depth weights then fail).
const HALF_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

pub(crate) struct RtTrace {
    pipeline: wgpu::ComputePipeline,
    half_pipeline: wgpu::ComputePipeline,
    layout0: wgpu::BindGroupLayout,
    layout2: wgpu::BindGroupLayout,
    half_layout2: wgpu::BindGroupLayout,
    vis: (wgpu::Texture, wgpu::TextureView),
    refl: (wgpu::Texture, wgpu::TextureView),
    /// Half-resolution shadows (`shadow_half`), created on the first frame that asks for them;
    /// the trace is rebuilt on resize, so this follows the size.
    half: std::cell::OnceCell<(wgpu::Texture, wgpu::TextureView)>,
    /// Bound in place of `half` while the flag is off.
    half_dummy: (wgpu::Texture, wgpu::TextureView),
    size: (u32, u32),
}

fn storage_target(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0.max(1),
            height: size.1.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

impl RtTrace {
    pub(crate) fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let compute = wgpu::ShaderStages::COMPUTE;
        let layout0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt-trace-layout0"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: compute,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<PostUniform>() as u64
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let storage = |binding, format| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: compute,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format,
                view_dimension: wgpu::TextureViewDimension::D2,
            },
            count: None,
        };
        let layout2 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt-trace-layout2"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: compute,
                    ty: wgpu::BindingType::AccelerationStructure {
                        vertex_return: false,
                    },
                    count: None,
                },
                storage(1, VIS_FORMAT),
                storage(2, REFL_FORMAT),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let half_layout2 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt-shadow-half-layout2"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: compute,
                    ty: wgpu::BindingType::AccelerationStructure {
                        vertex_return: false,
                    },
                    count: None,
                },
                storage(4, HALF_FORMAT),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rt-trace"),
            source: wgpu::ShaderSource::Wgsl(
                format!("enable wgpu_ray_query;\n{SHADER_ATMOSPHERE}{SHADER_RT}").into(),
            ),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rt-trace-pipeline-layout"),
            bind_group_layouts: &[Some(&layout0), None, Some(&layout2)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rt-trace"),
            layout: Some(&pl),
            module: &module,
            entry_point: Some("cs_trace"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let half_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rt-shadow-half-pipeline-layout"),
            bind_group_layouts: &[Some(&layout0), None, Some(&half_layout2)],
            immediate_size: 0,
        });
        let half_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rt-shadow-half"),
            layout: Some(&half_pl),
            module: &module,
            entry_point: Some("cs_shadow_half"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self {
            pipeline,
            half_pipeline,
            layout0,
            layout2,
            half_layout2,
            half: std::cell::OnceCell::new(),
            half_dummy: storage_target(device, "rt-shadow-half-dummy", (1, 1), HALF_FORMAT),
            vis: storage_target(device, "rt-visibility", size, VIS_FORMAT),
            refl: storage_target(device, "rt-reflection-hit", size, REFL_FORMAT),
            size,
        }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    pub(crate) fn views(&self) -> (&wgpu::TextureView, &wgpu::TextureView) {
        (&self.vis.1, &self.refl.1)
    }

    /// Record the trace dispatch against `tlas`. `ts` is an optional `(set, begin, end)`. With
    /// `half` (the `shadow_half` setting) a half-resolution shadow dispatch runs first and the
    /// timestamps bracket both.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        uniform: &wgpu::Buffer,
        depth: &wgpu::TextureView,
        gbuf: &wgpu::TextureView,
        blue_noise: &wgpu::TextureView,
        tlas: &wgpu::Tlas,
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
        half: bool,
    ) {
        let half_tex = half.then(|| {
            self.half.get_or_init(|| {
                storage_target(
                    device,
                    "rt-shadow-half",
                    (self.size.0.div_ceil(2), self.size.1.div_ceil(2)),
                    HALF_FORMAT,
                )
            })
        });
        let g0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt-trace-group0"),
            layout: &self.layout0,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(gbuf),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(blue_noise),
                },
            ],
        });
        let g2 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt-trace-group2"),
            layout: &self.layout2,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: tlas.as_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.vis.1),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.refl.1),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(
                        &half_tex.unwrap_or(&self.half_dummy).1,
                    ),
                },
            ],
        });
        if let Some(h) = half_tex {
            let gh = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rt-shadow-half-group2"),
                layout: &self.half_layout2,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: tlas.as_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&h.1),
                    },
                ],
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt-shadow-half"),
                timestamp_writes: ts.map(|(set, b, _)| wgpu::ComputePassTimestampWrites {
                    query_set: set,
                    beginning_of_pass_write_index: Some(b),
                    end_of_pass_write_index: None,
                }),
            });
            pass.set_pipeline(&self.half_pipeline);
            pass.set_bind_group(0, &g0, &[]);
            pass.set_bind_group(2, &gh, &[]);
            let hs = (self.size.0.div_ceil(2), self.size.1.div_ceil(2));
            pass.dispatch_workgroups(hs.0.div_ceil(8), hs.1.div_ceil(8), 1);
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("rt-trace"),
            timestamp_writes: ts.map(|(set, b, e)| wgpu::ComputePassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: (!half).then_some(b),
                end_of_pass_write_index: Some(e),
            }),
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &g0, &[]);
        pass.set_bind_group(2, &g2, &[]);
        pass.dispatch_workgroups(self.size.0.div_ceil(8), self.size.1.div_ceil(8), 1);
    }
}
