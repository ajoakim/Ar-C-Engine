//! The finishing chain that runs after `composite` (Phase 27): the colour grade here, the TAA
//! resolve and upscaler later. Built lazily on the first frame that needs it, so an app that
//! asks for none of it never creates a pipeline or a target and its frame is untouched.

use crate::frame_counters::QueueCounted as _;
use engine_render::{ColorLut, DepthOfField, GradeSettings};

const SHADER_GRADE: &str = include_str!("shaders/grade.wgsl");
const SHADER_DOF: &str = include_str!("shaders/dof.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GradeUniform {
    p: [f32; 4],
    q: [f32; 4],
}

impl GradeUniform {
    fn of(g: &GradeSettings) -> Self {
        let on = g.lut.as_ref().is_some_and(|_| g.lut_strength > 0.0);
        Self {
            p: [
                g.lut_strength,
                g.vignette,
                g.vignette_radius,
                f32::from(u8::from(on)),
            ],
            q: [
                g.lut.as_ref().filter(|_| on).map_or(1.0, |l| l.size as f32),
                g.grain,
                g.chromatic,
                g.grain_seed as f32,
            ],
        }
    }
}

/// The grade pipeline with its LUT texture (uploaded when the table changes).
struct GradePass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    lut: wgpu::TextureView,
    lut_key: Option<u64>,
}

fn lut_texture(device: &wgpu::Device, size: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("grade-lut"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: size,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

impl GradePass {
    fn new(device: &wgpu::Device, out_format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("grade"),
            source: wgpu::ShaderSource::Wgsl(SHADER_GRADE.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("grade"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                ),
                entry(
                    3,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("grade"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("grade"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_grade"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: out_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("grade"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("grade"),
            size: std::mem::size_of::<GradeUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lut = lut_texture(device, 1).create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            pipeline,
            layout,
            sampler,
            uniform,
            lut,
            lut_key: None,
        }
    }

    fn upload_lut(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, lut: &ColorLut) {
        let key = lut.key();
        if self.lut_key == Some(key) {
            return;
        }
        let n = lut.size;
        let tex = lut_texture(device, n);
        let bytes: Vec<u8> = lut
            .data
            .iter()
            .flat_map(|e| {
                let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                [q(e[0]), q(e[1]), q(e[2]), 255]
            })
            .collect();
        queue.write_texture(
            tex.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(n * 4),
                rows_per_image: Some(n),
            },
            wgpu::Extent3d {
                width: n,
                height: n,
                depth_or_array_layers: n,
            },
        );
        self.lut = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.lut_key = Some(key);
    }
}

/// The depth of field pipeline (v1.21).
struct DofPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
}

impl DofPass {
    fn new(device: &wgpu::Device, out_format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("dof"),
            source: wgpu::ShaderSource::Wgsl(SHADER_DOF.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let tex = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("dof"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, tex(wgpu::TextureSampleType::Float { filterable: true })),
                entry(2, tex(wgpu::TextureSampleType::Depth)),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("dof"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("dof"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_dof"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: out_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("dof"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            uniform,
        }
    }
}

/// Targets and passes of the finishing chain.
pub(crate) struct FinishChain {
    format: wgpu::TextureFormat,
    /// The composite output while the chain is on (display colour format, internal size).
    ldr: Option<((u32, u32), wgpu::TextureView)>,
    /// The TAA output while a grade follows it (display size).
    ldr_b: Option<((u32, u32), wgpu::TextureView)>,
    /// The depth of field output while a grade follows it (display size).
    ldr_c: Option<((u32, u32), wgpu::TextureView)>,
    grade: Option<GradePass>,
    dof: Option<DofPass>,
    pub(crate) taa: Option<crate::taa::TaaState>,
}

type Slot = Option<((u32, u32), wgpu::TextureView)>;

fn ensure_ldr(
    slot: &mut Slot,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    size: (u32, u32),
) -> wgpu::TextureView {
    if slot.as_ref().map(|l| l.0) != Some(size) {
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("finish-ldr"),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        *slot = Some((size, t.create_view(&wgpu::TextureViewDescriptor::default())));
    }
    slot.as_ref().map(|l| l.1.clone()).expect("just built")
}

impl FinishChain {
    pub(crate) fn new(format: wgpu::TextureFormat) -> Self {
        Self {
            format,
            ldr: None,
            ldr_b: None,
            ldr_c: None,
            grade: None,
            dof: None,
            taa: None,
        }
    }

    /// The LDR target `composite` writes instead of the display target, created or resized as
    /// needed.
    pub(crate) fn ldr_view(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
    ) -> wgpu::TextureView {
        ensure_ldr(&mut self.ldr, device, self.format, size)
    }

    /// The display-sized target the TAA writes when a grade follows it.
    pub(crate) fn ldr_b_view(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
    ) -> wgpu::TextureView {
        ensure_ldr(&mut self.ldr_b, device, self.format, size)
    }

    /// The display-sized target the depth of field writes when a grade follows it.
    pub(crate) fn ldr_c_view(
        &mut self,
        device: &wgpu::Device,
        size: (u32, u32),
    ) -> wgpu::TextureView {
        ensure_ldr(&mut self.ldr_c, device, self.format, size)
    }

    /// Pass `dof`: `src` blurred by each pixel's circle of confusion into `out`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_dof(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        out: &wgpu::TextureView,
        dof: &DepthOfField,
        z_near: f32,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let format = self.format;
        let pass = self.dof.get_or_insert_with(|| DofPass::new(device, format));
        queue.write_buffer_counted(
            &pass.uniform,
            0,
            bytemuck::bytes_of(&[dof.focus_m, dof.radius_px, z_near, 0.0_f32]),
        );
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dof"),
            layout: &pass.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: pass.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("dof"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&pass.pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }

    /// The TAA state, built on first use.
    pub(crate) fn taa_state(&mut self, device: &wgpu::Device) -> &mut crate::taa::TaaState {
        let format = self.format;
        self.taa
            .get_or_insert_with(|| crate::taa::TaaState::new(device, format))
    }

    /// Pass `grade`: `src` to `out` with the LUT and the vignette.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_grade(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::TextureView,
        out: &wgpu::TextureView,
        grade: &GradeSettings,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let format = self.format;
        let pass = self
            .grade
            .get_or_insert_with(|| GradePass::new(device, format));
        if let Some(lut) = grade.lut.as_ref().filter(|_| grade.lut_strength > 0.0) {
            pass.upload_lut(device, queue, lut);
        }
        queue.write_buffer_counted(
            &pass.uniform,
            0,
            bytemuck::bytes_of(&GradeUniform::of(grade)),
        );
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grade"),
            layout: &pass.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: pass.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&pass.lut),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&pass.sampler),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("grade"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: out,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&pass.pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
}
