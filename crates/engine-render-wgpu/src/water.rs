//! Water plane on the GPU (Phase 87, ADR-0103): copies the composited scene colour, then one
//! fullscreen pass writes the shaded water where the plane lies in front of the scene
//! (`water.wgsl`, twin: `engine_render::water_shade`). Built on the first frame that asks for it.

use crate::frame_counters::QueueCounted as _;
use engine_render::{PostSettings, WaterSettings};

const SHADER: &str = include_str!("shaders/water.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct WaterU {
    inv_vp: [[f32; 4]; 4],
    cam: [f32; 4],
    body: [f32; 4],
    absorb: [f32; 4],
    foam: [f32; 4],
    horizon: [f32; 4],
    zenith: [f32; 4],
    sun_dir: [f32; 4],
    sun_col: [f32; 4],
    screen: [f32; 4],
}

pub(crate) struct WaterState {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    copy: Option<((u32, u32), wgpu::Texture, wgpu::TextureView)>,
    format: wgpu::TextureFormat,
}

fn v4(c: [f32; 3], w: f32) -> [f32; 4] {
    [c[0], c[1], c[2], w]
}

impl WaterState {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water"),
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
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("water"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_water"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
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
            label: Some("water-uniform"),
            size: std::mem::size_of::<WaterU>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            uniform,
            copy: None,
            format,
        }
    }

    /// Copy `target_tex` (the composited colour), then draw the water onto `target`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        s: &WaterSettings,
        post: &PostSettings,
        target_tex: &wgpu::Texture,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: (u32, u32),
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        if self.copy.as_ref().is_none_or(|c| c.0 != size) {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("water-scene-copy"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            self.copy = Some((size, t, v));
        }
        let Some((_, tex, view)) = self.copy.as_ref() else {
            return;
        };
        encoder.copy_texture_to_texture(
            target_tex.as_image_copy(),
            tex.as_image_copy(),
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
        let u = WaterU {
            inv_vp: post.inv_view_proj.to_cols_array_2d(),
            cam: [s.camera_above_m, s.camera_xz[0], s.camera_xz[1], s.time_s],
            body: v4(s.body, s.wave_amplitude_m),
            absorb: v4(s.absorption, s.wave_length_m),
            foam: [s.foam_width_m, s.foam, s.refract_px, s.sun_sharpness],
            horizon: v4(s.sky_horizon, 0.0),
            zenith: v4(s.sky_zenith, 0.0),
            sun_dir: v4(s.sun_dir, 0.0),
            sun_col: v4(s.sun_color, 0.0),
            screen: [size.0 as f32, size.1 as f32, s.band_limit, 0.0],
        };
        queue.write_buffer_counted(&self.uniform, 0, bytemuck::bytes_of(&u));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("water"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
}
