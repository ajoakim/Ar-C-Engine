//! Motion vectors, the TAA resolve and the temporal upscaler on the GPU (Phase 27, ADR-0040).
//! The maths is `engine_render::taa_resolve` and the reprojection described in
//! `shaders/velocity.wgsl`. Built lazily on the first frame with `PostSettings::taa`.

use crate::frame_counters::QueueCounted as _;
use std::collections::HashMap;

use engine_render::{HistoryTracker, Mat4, TaaSettings};

use crate::pipeline::DEPTH_FORMAT;

const SHADER_VELOCITY: &str = include_str!("shaders/velocity.wgsl");
const SHADER_VELOCITY_OBJ: &str = include_str!("shaders/velocity_obj.wgsl");
const SHADER_TAA: &str = include_str!("shaders/taa.wgsl");
pub(crate) const VELOCITY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
pub(crate) const HISTORY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Moving draws that get their own motion vectors per frame.
pub(crate) const MAX_MOVING: usize = 256;
/// Byte stride of one moving draw's uniform (three matrices, rounded to the dynamic offset step).
pub(crate) const OBJ_STRIDE: u64 = 256;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct VelocityUniform {
    inv_vp: [[f32; 4]; 4],
    prev_vp: [[f32; 4]; 4],
    motion: [f32; 4],
    screen: [f32; 4],
    jitter: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TaaUniform {
    fb: [f32; 4],
    isize: [f32; 4],
    dsize: [f32; 4],
    jit: [f32; 4],
}

/// Per-draw uniform of the moving-geometry velocity pass.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ObjUniform {
    pub mvp_jittered: [[f32; 4]; 4],
    pub mvp: [[f32; 4]; 4],
    pub prev_mvp: [[f32; 4]; 4],
}

/// Inputs of the static velocity pass.
pub(crate) struct VelocityInputs {
    pub inv_view_proj: Mat4,
    pub prev_view_proj: Mat4,
    pub motion: [f32; 3],
    pub size: (u32, u32),
    /// Clip-space (NDC) offset of this frame's jitter.
    pub jitter_ndc: [f32; 2],
}

fn target(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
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
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn entry(
    binding: u32,
    ty: wgpu::BindingType,
    vis: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty,
        count: None,
    }
}

fn uniform_ty(dynamic: bool) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: dynamic,
        min_binding_size: None,
    }
}

fn tex_ty(sample: wgpu::TextureSampleType) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: sample,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    }
}

pub(crate) struct TaaState {
    pub(crate) tracker: HistoryTracker,
    velocity: Option<((u32, u32), wgpu::TextureView)>,
    history: Option<((u32, u32), [wgpu::TextureView; 2])>,
    /// Index of the history texture the last resolve wrote.
    cur: usize,
    static_pipeline: wgpu::RenderPipeline,
    static_layout: wgpu::BindGroupLayout,
    static_uniform: wgpu::Buffer,
    obj_layout: wgpu::BindGroupLayout,
    obj_buffer: wgpu::Buffer,
    obj_group: wgpu::BindGroup,
    obj_pipelines: HashMap<u64, wgpu::RenderPipeline>,
    resolve: wgpu::RenderPipeline,
    resolve_layout: wgpu::BindGroupLayout,
    resolve_uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
}

impl TaaState {
    pub(crate) fn new(device: &wgpu::Device, out_format: wgpu::TextureFormat) -> Self {
        let frag = wgpu::ShaderStages::FRAGMENT;
        let module = |label, src: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            })
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let pipeline_layout = |label, l: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(l)],
                immediate_size: 0,
            })
        };
        let fullscreen = |label,
                          m: &wgpu::ShaderModule,
                          fs: &str,
                          l: &wgpu::PipelineLayout,
                          targets: &[Option<wgpu::ColorTargetState>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(l),
                vertex: wgpu::VertexState {
                    module: m,
                    entry_point: Some("vs_full"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: m,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets,
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let color = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        // Static velocity.
        let static_layout = layout(
            "velocity",
            &[
                entry(0, uniform_ty(false), frag),
                entry(1, tex_ty(wgpu::TextureSampleType::Depth), frag),
            ],
        );
        let m = module("velocity", SHADER_VELOCITY);
        let static_pipeline = fullscreen(
            "velocity",
            &m,
            "fs_static",
            &pipeline_layout("velocity", &static_layout),
            &[color(VELOCITY_FORMAT)],
        );
        let buf = |label, size: u64, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let static_uniform = buf(
            "velocity",
            std::mem::size_of::<VelocityUniform>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        // Moving-object velocity.
        let obj_layout = layout(
            "velocity-obj",
            &[entry(0, uniform_ty(true), wgpu::ShaderStages::VERTEX)],
        );
        let obj_buffer = buf(
            "velocity-obj",
            MAX_MOVING as u64 * OBJ_STRIDE,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let obj_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("velocity-obj"),
            layout: &obj_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &obj_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<ObjUniform>() as u64),
                }),
            }],
        });
        // Resolve.
        let resolve_layout = layout(
            "taa",
            &[
                entry(0, uniform_ty(false), frag),
                entry(
                    1,
                    tex_ty(wgpu::TextureSampleType::Float { filterable: true }),
                    frag,
                ),
                entry(
                    2,
                    tex_ty(wgpu::TextureSampleType::Float { filterable: true }),
                    frag,
                ),
                entry(
                    3,
                    tex_ty(wgpu::TextureSampleType::Float { filterable: true }),
                    frag,
                ),
                entry(
                    4,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    frag,
                ),
            ],
        );
        let m = module("taa", SHADER_TAA);
        let resolve = fullscreen(
            "taa",
            &m,
            "fs_taa",
            &pipeline_layout("taa", &resolve_layout),
            &[color(out_format), color(HISTORY_FORMAT)],
        );
        let resolve_uniform = buf(
            "taa",
            std::mem::size_of::<TaaUniform>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("taa"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            tracker: HistoryTracker::default(),
            velocity: None,
            history: None,
            cur: 0,
            static_pipeline,
            static_layout,
            static_uniform,
            obj_layout,
            obj_buffer,
            obj_group,
            obj_pipelines: HashMap::new(),
            resolve,
            resolve_layout,
            resolve_uniform,
            sampler,
        }
    }

    /// Velocity (internal size) and history (display size) targets.
    pub(crate) fn ensure(
        &mut self,
        device: &wgpu::Device,
        internal: (u32, u32),
        display: (u32, u32),
    ) {
        if self.velocity.as_ref().map(|v| v.0) != Some(internal) {
            self.velocity = Some((
                internal,
                target(device, "velocity", internal, VELOCITY_FORMAT),
            ));
        }
        if self.history.as_ref().map(|h| h.0) != Some(display) {
            self.history = Some((
                display,
                [
                    target(device, "taa-history-0", display, HISTORY_FORMAT),
                    target(device, "taa-history-1", display, HISTORY_FORMAT),
                ],
            ));
        }
    }

    pub(crate) fn velocity_view(&self) -> Option<&wgpu::TextureView> {
        self.velocity.as_ref().map(|v| &v.1)
    }

    /// Pass `velocity`, static part: every pixel reprojected from the depth buffer.
    pub(crate) fn record_static(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
        inp: &VelocityInputs,
    ) {
        let Some(velocity) = self.velocity_view() else {
            return;
        };
        let (w, h) = (inp.size.0.max(1) as f32, inp.size.1.max(1) as f32);
        queue.write_buffer_counted(
            &self.static_uniform,
            0,
            bytemuck::bytes_of(&VelocityUniform {
                inv_vp: inp.inv_view_proj.to_cols_array_2d(),
                prev_vp: inp.prev_view_proj.to_cols_array_2d(),
                motion: [inp.motion[0], inp.motion[1], inp.motion[2], 0.0],
                screen: [w, h, 1.0 / w, 1.0 / h],
                jitter: [inp.jitter_ndc[0], inp.jitter_ndc[1], 0.0, 0.0],
            }),
        );
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("velocity"),
            layout: &self.static_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.static_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("velocity"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: velocity,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.static_pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Upload the uniforms of the moving draws (one per `OBJ_STRIDE`).
    pub(crate) fn write_objects(&self, queue: &wgpu::Queue, objs: &[ObjUniform]) {
        for (i, o) in objs.iter().take(MAX_MOVING).enumerate() {
            queue.write_buffer_counted(
                &self.obj_buffer,
                i as u64 * OBJ_STRIDE,
                bytemuck::bytes_of(o),
            );
        }
    }

    /// Pipeline of the moving-draw velocity pass for vertices of `stride` bytes whose position
    /// is the first three floats.
    pub(crate) fn ensure_object_pipeline(&mut self, device: &wgpu::Device, stride: u64) {
        let layout = &self.obj_layout;
        self.obj_pipelines.entry(stride).or_insert_with(|| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("velocity-obj"),
                source: wgpu::ShaderSource::Wgsl(SHADER_VELOCITY_OBJ.into()),
            });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("velocity-obj"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("velocity-obj"),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_obj"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: stride,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        }],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_obj"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: VELOCITY_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        });
    }

    pub(crate) fn object_pipeline(&self, stride: u64) -> Option<&wgpu::RenderPipeline> {
        self.obj_pipelines.get(&stride)
    }

    pub(crate) fn obj_group(&self) -> &wgpu::BindGroup {
        &self.obj_group
    }

    /// Pass `taa`: resolve `current` (internal size) with the history into `out` and the new
    /// history. `valid` is whether last frame's output may be read.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_resolve(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        current: &wgpu::TextureView,
        out: &wgpu::TextureView,
        valid: bool,
        s: &TaaSettings,
        sizes: ((u32, u32), (u32, u32)),
        jitter_px: [f32; 2],
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let (Some((_, hist)), Some((_, velocity))) =
            (self.history.as_ref(), self.velocity.as_ref())
        else {
            return;
        };
        let (internal, display) = sizes;
        let f = |v: u32| v.max(1) as f32;
        queue.write_buffer_counted(
            &self.resolve_uniform,
            0,
            bytemuck::bytes_of(&TaaUniform {
                fb: [
                    s.feedback_min,
                    s.feedback_max,
                    f32::from(u8::from(valid)),
                    0.0,
                ],
                isize: [
                    f(internal.0),
                    f(internal.1),
                    1.0 / f(internal.0),
                    1.0 / f(internal.1),
                ],
                dsize: [
                    f(display.0),
                    f(display.1),
                    1.0 / f(display.0),
                    1.0 / f(display.1),
                ],
                jit: [jitter_px[0], jitter_px[1], 0.0, 0.0],
            }),
        );
        let (read, write) = (1 - self.cur, self.cur);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("taa"),
            layout: &self.resolve_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.resolve_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(current),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&hist[read]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(velocity),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let attach = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("taa"),
            color_attachments: &[attach(out), attach(&hist[write])],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.resolve);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
        drop(rp);
        self.cur = read;
    }
}
