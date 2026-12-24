//! GPU luminance-histogram metering for the auto exposure (Phase 27, GRADE-02, ADR-0041): two
//! compute kernels on the Phase 23 framework and the small pass that turns the reduced
//! luminance into the exposure state the composite already reads. The maths is
//! `engine_render::build_histogram` / `histogram_mean_luminance` (the CPU twin). Built lazily on
//! the first frame that asks for it.

use crate::frame_counters::QueueCounted as _;
use std::sync::Arc;

use engine_render::{
    AutoExposure, HIST_BINS, HIST_BLACK, HIST_HIGH_PERCENTILE, HIST_LOW_PERCENTILE, HIST_MAX_EV,
    HIST_MIN_EV, HIST_MIN_LIT, sample_grid,
};

use crate::compute::{Binding, Kernel, KernelCache};

const SHADER_HIST: &str = include_str!("shaders/exposure_hist.wgsl");
const SHADER_REDUCE: &str = include_str!("shaders/exposure_reduce.wgsl");
const SHADER_STATE: &str = include_str!("shaders/exposure_state.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    grid: [u32; 4],
    range: [f32; 4],
    pct: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct StateUniform {
    a: [f32; 4],
}

pub(crate) struct HistState {
    hist: Arc<Kernel>,
    reduce: Arc<Kernel>,
    params: wgpu::Buffer,
    bins: wgpu::Buffer,
    result: wgpu::Buffer,
    reduce_group: wgpu::BindGroup,
    state_pipeline: wgpu::RenderPipeline,
    state_layout: wgpu::BindGroupLayout,
    state_uniform: wgpu::Buffer,
}

fn buffer(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

impl HistState {
    pub(crate) fn new(device: &wgpu::Device, state_format: wgpu::TextureFormat) -> Self {
        let mut cache = KernelCache::default();
        let hist = cache.get(
            device,
            "exposure-histogram",
            SHADER_HIST,
            &[
                Binding::Uniform,
                Binding::Texture,
                Binding::StorageReadWrite,
            ],
        );
        let reduce = cache.get(
            device,
            "exposure-reduce",
            SHADER_REDUCE,
            &[
                Binding::Uniform,
                Binding::StorageRead,
                Binding::StorageReadWrite,
            ],
        );
        let params = buffer(
            device,
            "exposure-hist-params",
            std::mem::size_of::<Params>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let bins = buffer(
            device,
            "exposure-hist-bins",
            (HIST_BINS * 4) as u64,
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_DST
                | wgpu::BufferUsages::COPY_SRC,
        );
        let result = buffer(
            device,
            "exposure-hist-result",
            16,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let reduce_group = reduce.bind(device, &[&params, &bins, &result]);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("exposure-state"),
            source: wgpu::ShaderSource::Wgsl(SHADER_STATE.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let state_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("exposure-state"),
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
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("exposure-state"),
            bind_group_layouts: &[Some(&state_layout)],
            immediate_size: 0,
        });
        let state_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("exposure-state"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_state"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: state_format,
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
        let state_uniform = buffer(
            device,
            "exposure-state",
            std::mem::size_of::<StateUniform>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        Self {
            hist,
            reduce,
            params,
            bins,
            result,
            reduce_group,
            state_pipeline,
            state_layout,
            state_uniform,
        }
    }

    pub(crate) fn bins(&self) -> &wgpu::Buffer {
        &self.bins
    }

    pub(crate) fn result(&self) -> &wgpu::Buffer {
        &self.result
    }

    /// Clear the bins, count the sampling grid of `src` into them and reduce them. `ts` stamps
    /// the histogram dispatch (the reduction is one invocation).
    pub(crate) fn record_compute(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::TextureView,
        size: (u32, u32),
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) {
        let grid = sample_grid(size.0, size.1);
        let p = Params {
            grid: [grid.0, grid.1, size.0, size.1],
            range: [
                HIST_MIN_EV,
                HIST_MAX_EV,
                HIST_BLACK,
                (grid.0 * grid.1) as f32,
            ],
            pct: [HIST_LOW_PERCENTILE, HIST_HIGH_PERCENTILE, HIST_MIN_LIT, 0.0],
        };
        queue.write_buffer_counted(&self.params, 0, bytemuck::bytes_of(&p));
        encoder.clear_buffer(&self.bins, 0, None);
        let group = self.hist.bind_resources(
            device,
            &[
                self.params.as_entire_binding(),
                wgpu::BindingResource::TextureView(src),
                self.bins.as_entire_binding(),
            ],
        );
        self.hist.dispatch(
            encoder,
            &group,
            [grid.0.div_ceil(16), grid.1.div_ceil(16), 1],
            ts,
        );
        self.reduce
            .dispatch(encoder, &self.reduce_group, [1, 1, 1], None);
    }

    /// The exposure state texel from the reduced result and the previous state.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_state(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        prev: &wgpu::TextureView,
        target: &wgpu::TextureView,
        auto: &AutoExposure,
        ts: Option<(&wgpu::QuerySet, Option<u32>, Option<u32>)>,
    ) {
        queue.write_buffer_counted(
            &self.state_uniform,
            0,
            bytemuck::bytes_of(&StateUniform {
                a: [auto.min_ev, auto.max_ev, auto.key, auto.adapt],
            }),
        );
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("exposure-state"),
            layout: &self.state_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.state_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(prev),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.result.as_entire_binding(),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("exposure-state"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts.map(|(set, b, e)| wgpu::RenderPassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: b,
                end_of_pass_write_index: e,
            }),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.state_pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
}
