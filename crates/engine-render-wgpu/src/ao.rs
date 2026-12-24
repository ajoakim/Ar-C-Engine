//! GPU ambient occlusion (Phase 26, ADR-0038): linearise depth, ground-truth AO, depth-aware
//! denoise, multiply onto the lit colour. The maths is `engine_render::gtao_pixel` and
//! `bilateral_pixel` (`shaders/ao.wgsl`).

use crate::frame_counters::QueueCounted as _;
use engine_render::AoFrame;

const SHADER: &str = include_str!("shaders/ao.wgsl");
/// R32Float for all three targets: exact readback for the parity test, small enough at 1080p.
const MAP_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

/// The shader with the 7x7 denoise taps written out.
fn source() -> String {
    let n = engine_render::AO_MAX_DENOISE as i32;
    let taps: String = (-n..=n)
        .flat_map(|dy| {
            (-n..=n).map(move |dx| {
                format!(
                    "  acc = acc + tap(px, vec2<i32>({dx}, {dy}), zc, r);
"
                )
            })
        })
        .collect();
    SHADER.replace("  // TAPS", &format!("{taps}  // TAPS"))
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct AoUniform {
    screen: [f32; 4],
    view: [f32; 4],
    params: [f32; 4],
    denoise: [f32; 4],
}

impl AoUniform {
    fn of(f: &AoFrame, w: u32, h: u32) -> Self {
        let s = &f.settings;
        Self {
            screen: [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32],
            view: [f.tan_x, f.tan_y, f.near, s.radius],
            params: [
                s.intensity,
                -1.0 / (s.radius * 0.6),
                s.radius * 0.4 / (s.radius * 0.6) + 1.0,
                h as f32 * 0.5 / f.tan_y,
            ],
            denoise: [s.denoise_radius as f32, s.depth_sigma, 0.0, 0.0],
        }
    }
}

struct Map {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

pub(crate) struct AoState {
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    uniform: wgpu::Buffer,
    dummy: wgpu::TextureView,
    size: (u32, u32),
    maps: Option<[Map; 3]>,
    map_pipelines: [Option<wgpu::RenderPipeline>; 3],
    apply: std::collections::HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

/// Which fullscreen pass.
#[derive(Clone, Copy)]
pub(crate) enum Stage {
    Depth = 0,
    Ao = 1,
    Denoise = 2,
}

impl AoState {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ao-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<AoUniform>() as u64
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
                tex(2),
                tex(3),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ao"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ao"),
            source: wgpu::ShaderSource::Wgsl(source().into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ao-uniform"),
            size: std::mem::size_of::<AoUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let dummy = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("ao-dummy"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MAP_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            layout,
            pipeline_layout,
            module,
            uniform,
            dummy,
            size: (0, 0),
            maps: None,
            map_pipelines: [None, None, None],
            apply: std::collections::HashMap::new(),
        }
    }

    /// Allocate the three maps (linear depth, raw AO, denoised AO) for `size`.
    pub(crate) fn ensure(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.maps.is_some() && self.size == size {
            return;
        }
        let make = |label| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MAP_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            Map { texture, view }
        };
        self.maps = Some([make("ao-lin"), make("ao-raw"), make("ao-den")]);
        self.size = size;
    }

    pub(crate) fn write(&self, queue: &wgpu::Queue, frame: &AoFrame) {
        queue.write_buffer_counted(
            &self.uniform,
            0,
            bytemuck::bytes_of(&AoUniform::of(frame, self.size.0, self.size.1)),
        );
    }

    fn group(
        &self,
        device: &wgpu::Device,
        depth: &wgpu::TextureView,
        a: Option<usize>,
        b: Option<usize>,
    ) -> wgpu::BindGroup {
        let maps = self.maps.as_ref().expect("ao maps");
        let pick = |i: Option<usize>| i.map_or(&self.dummy, |i| &maps[i].view);
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ao-group"),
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
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(pick(a)),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(pick(b)),
                },
            ],
        })
    }

    fn pipeline(
        &mut self,
        device: &wgpu::Device,
        entry: &str,
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
    ) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
    }

    /// Record one of the three map passes (`depth` is only read by [`Stage::Depth`]).
    pub(crate) fn record_stage(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        stage: Stage,
        depth: &wgpu::TextureView,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let i = stage as usize;
        if self.map_pipelines[i].is_none() {
            let entry = ["fs_depth", "fs_ao", "fs_denoise"][i];
            self.map_pipelines[i] = Some(self.pipeline(device, entry, MAP_FORMAT, None));
        }
        let (a, b) = match stage {
            Stage::Depth => (None, None),
            Stage::Ao => (Some(0), None),
            Stage::Denoise => (Some(1), Some(0)),
        };
        let group = self.group(device, depth, a, b);
        let maps = self.maps.as_ref().expect("ao maps");
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(["ao-depth", "ao", "ao-denoise"][i]),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &maps[i].view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(self.map_pipelines[i].as_ref().expect("built above"));
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Record `ao-apply`: multiply the lit colour in `view` by the denoised visibility.
    pub(crate) fn record_apply(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        depth: &wgpu::TextureView,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        if !self.apply.contains_key(&format) {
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
            let p = self.pipeline(device, "fs_apply", format, Some(multiply));
            self.apply.insert(format, p);
        }
        let group = self.group(device, depth, Some(2), None);
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ao-apply"),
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
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.apply[&format]);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Upload a linear-depth image into the first map (the parity test's synthetic input).
    pub(crate) fn upload_lin(&self, queue: &wgpu::Queue, data: &[f32]) {
        let maps = self.maps.as_ref().expect("ao maps");
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &maps[0].texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(data),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.size.0 * 4),
                rows_per_image: Some(self.size.1),
            },
            wgpu::Extent3d {
                width: self.size.0,
                height: self.size.1,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Copy map `i` out (test hook). Blocks.
    pub(crate) fn read_map(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        i: usize,
    ) -> Result<Vec<f32>, String> {
        let (w, h) = self.size;
        let row = (w * 4).next_multiple_of(256);
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ao-readback"),
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.maps.as_ref().expect("ao maps")[i].texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let data = slice.get_mapped_range().map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let start = (y * row) as usize;
            out.extend_from_slice(bytemuck::cast_slice(&data[start..start + (w * 4) as usize]));
        }
        Ok(out)
    }
}
