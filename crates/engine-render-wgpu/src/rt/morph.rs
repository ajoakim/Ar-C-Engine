//! Geomorph positions for the BLAS (ADR-0029, 16-04e): a compute kernel writes
//! `mix(position, morph_position, t)` of a morph-layout vertex buffer into a tightly packed
//! Float32x3 buffer (usage STORAGE | BLAS_INPUT) that the BLAS build reads. Tracing only: the CPU
//! height function stays the truth for collision, nothing here is read back.

use engine_render::VertexLayout;
use wgpu::util::DeviceExt;

/// Byte offset of `morph_position` in both morph layouts.
#[cfg(test)]
const MORPH_POS_OFFSET: usize = 32;

pub(crate) fn is_morph_layout(layout: VertexLayout) -> bool {
    matches!(
        layout,
        VertexLayout::PosNormalUvMorph | VertexLayout::PosNormalUvMorphColor
    )
}

/// CPU twin of the kernel: positions at blend `t` of `bytes` (vertex data of a morph layout).
#[cfg(test)]
pub(crate) fn morph_positions(bytes: &[u8], layout: VertexLayout, t: f32) -> Vec<[f32; 3]> {
    let f = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().expect("4 bytes"));
    (0..bytes.len() / layout.stride() as usize)
        .map(|i| {
            let b = i * layout.stride() as usize;
            std::array::from_fn(|k| {
                let (p, m) = (f(b + 4 * k), f(b + MORPH_POS_OFFSET + 4 * k));
                p + (m - p) * t
            })
        })
        .collect()
}

pub(crate) struct MorphKernel {
    pipeline: wgpu::ComputePipeline,
}

impl MorphKernel {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rt-morph"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/rt_morph.wgsl").into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("rt-morph"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Self { pipeline }
    }

    /// Record the kernel into `pass`. Returns false (nothing recorded) when `src` is smaller than
    /// `vertex_count` vertices of `layout` or `dst` smaller than 12 bytes per vertex.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dispatch(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::ComputePass<'_>,
        src: &wgpu::Buffer,
        dst: &wgpu::Buffer,
        layout: VertexLayout,
        vertex_count: u32,
        t: f32,
    ) -> bool {
        let stride = layout.stride();
        if !is_morph_layout(layout)
            || src.size() < stride * u64::from(vertex_count)
            || dst.size() < 12 * u64::from(vertex_count)
        {
            return false;
        }
        let params = [vertex_count, (stride / 4) as u32, t.to_bits(), 0];
        let ubo = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("rt-morph-params"),
            contents: bytemuck::cast_slice(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt-morph"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ubo.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: src.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: dst.as_entire_binding(),
                },
            ],
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(vertex_count.div_ceil(64), 1, 1);
        true
    }
}
