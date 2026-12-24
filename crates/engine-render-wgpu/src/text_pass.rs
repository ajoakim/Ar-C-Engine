//! The text pass (ADR-0096): glyph quads from `engine_render::TextBatch` drawn over the finished
//! target, after the colour grade and before the egui overlay.
//!
//! Pixels are the quad colour or untouched (coverage is 0 or 1, no blending), so the result equals
//! `engine_render::rasterize_rgba8` byte for byte on a non-sRGB target. On an sRGB target the
//! colours are decoded on the CPU first, so the hardware encode returns the same bytes.

use crate::frame_counters::QueueCounted as _;
use engine_render::{
    ATLAS_CELL, ATLAS_COLS, ATLAS_ROWS, GLYPH_H, GLYPH_W, GlyphQuad, TextBatch, atlas_bytes,
};

const SHADER: &str = include_str!("shaders/text.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 2],
    uv: [f32; 2],
    colour: [f32; 4],
}

/// Vertices of a quad's two triangles.
const PER_QUAD: usize = 6;
/// Quads the buffer holds at least (it grows by doubling).
const MIN_QUADS: usize = 256;

/// sRGB byte to linear, exact (CPU side only).
fn srgb_to_linear(b: u8) -> f32 {
    let c = f64::from(b) / 255.0;
    (if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }) as f32
}

fn channel(b: u8, srgb: bool) -> f32 {
    if srgb {
        srgb_to_linear(b)
    } else {
        f32::from(b) / 255.0
    }
}

/// The six vertices of `q` for a target whose format is (or is not) sRGB.
fn quad_vertices(q: &GlyphQuad, srgb: bool) -> [Vertex; PER_QUAD] {
    let s = q.scale as f32;
    let (x0, y0) = (q.x as f32, q.y as f32);
    let (x1, y1) = (x0 + GLYPH_W as f32 * s, y0 + GLYPH_H as f32 * s);
    let (cx, cy) = (
        (u32::from(q.code) % ATLAS_COLS * ATLAS_CELL) as f32,
        (u32::from(q.code) / ATLAS_COLS * ATLAS_CELL) as f32,
    );
    let (u1, v1) = (cx + GLYPH_W as f32, cy + GLYPH_H as f32);
    // Alpha is data, not a blend factor: it is written as given.
    let colour = [
        channel(q.colour[0], srgb),
        channel(q.colour[1], srgb),
        channel(q.colour[2], srgb),
        f32::from(q.colour[3]) / 255.0,
    ];
    let v = |x, y, u, v| Vertex {
        pos: [x, y],
        uv: [u, v],
        colour,
    };
    [
        v(x0, y0, cx, cy),
        v(x1, y0, u1, cy),
        v(x1, y1, u1, v1),
        v(x0, y0, cx, cy),
        v(x1, y1, u1, v1),
        v(x0, y1, cx, v1),
    ]
}

struct Pipeline {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    uniform: wgpu::Buffer,
    vertices: wgpu::Buffer,
    capacity: usize,
}

impl Pipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("text"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("text"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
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
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("text"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("text"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_text"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_text"),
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
        let (aw, ah) = (ATLAS_COLS * ATLAS_CELL, ATLAS_ROWS * ATLAS_CELL);
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("text-atlas"),
            size: wgpu::Extent3d {
                width: aw,
                height: ah,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            atlas.as_image_copy(),
            &atlas_bytes(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(aw),
                rows_per_image: Some(ah),
            },
            wgpu::Extent3d {
                width: aw,
                height: ah,
                depth_or_array_layers: 1,
            },
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("text-globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("text"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &atlas.create_view(&wgpu::TextureViewDescriptor::default()),
                    ),
                },
            ],
        });
        Self {
            format,
            pipeline,
            bind,
            uniform,
            vertices: Self::buffer(device, MIN_QUADS),
            capacity: MIN_QUADS,
        }
    }

    fn buffer(device: &wgpu::Device, quads: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("text-vertices"),
            size: (quads * PER_QUAD * std::mem::size_of::<Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
}

/// Text staged for the next frame and the pipeline that draws it.
#[derive(Default)]
pub(crate) struct TextState {
    pending: Option<Vec<GlyphQuad>>,
    pass: Option<Pipeline>,
}

impl TextState {
    /// Replace the staged text (an empty batch stages nothing).
    pub(crate) fn stage(&mut self, batch: &TextBatch) {
        let quads = batch.quads();
        self.pending = (!quads.is_empty()).then_some(quads);
    }

    pub(crate) fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Record the pass over `view` and clear what was staged.
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
    ) {
        let Some(quads) = self.pending.take() else {
            return;
        };
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        if self.pass.as_ref().map(|p| p.format) != Some(format) {
            self.pass = Some(Pipeline::new(device, queue, format));
        }
        let p = self.pass.as_mut().expect("just built");
        if quads.len() > p.capacity {
            p.capacity = quads.len().next_power_of_two();
            p.vertices = Pipeline::buffer(device, p.capacity);
        }
        let srgb = format.is_srgb();
        let verts: Vec<Vertex> = quads.iter().flat_map(|q| quad_vertices(q, srgb)).collect();
        queue.write_buffer_counted(&p.vertices, 0, bytemuck::cast_slice(&verts));
        queue.write_buffer_counted(
            &p.uniform,
            0,
            bytemuck::cast_slice(&[size.0 as f32, size.1 as f32, 0.0, 0.0]),
        );
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("text"),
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
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            })
            .forget_lifetime();
        pass.set_pipeline(&p.pipeline);
        pass.set_bind_group(0, &p.bind, &[]);
        pass.set_vertex_buffer(0, p.vertices.slice(..));
        pass.draw(0..verts.len() as u32, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_quad_covers_the_glyph_box_and_its_atlas_cell() {
        let q = GlyphQuad {
            x: 10,
            y: 20,
            scale: 3,
            code: b'A',
            colour: [255, 0, 0, 255],
        };
        let v = quad_vertices(&q, false);
        assert_eq!(v[0].pos, [10.0, 20.0]);
        assert_eq!(v[2].pos, [25.0, 41.0]);
        // 'A' is code 65: cell (1, 4) of the 16-column atlas, 8 texels a cell.
        assert_eq!(v[0].uv, [8.0, 32.0]);
        assert_eq!(v[2].uv, [13.0, 39.0]);
        assert_eq!(v[0].colour, [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn srgb_decoding_is_exact_at_the_ends_and_monotonic() {
        assert_eq!(srgb_to_linear(0), 0.0);
        assert_eq!(srgb_to_linear(255), 1.0);
        let mut last = -1.0;
        for b in 0..=255u8 {
            let l = srgb_to_linear(b);
            assert!(l > last);
            last = l;
        }
    }
}
