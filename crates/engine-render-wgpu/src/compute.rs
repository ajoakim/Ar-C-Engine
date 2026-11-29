//! Compute facility of the wgpu backend (ADR-0028): capability negotiation, a non-blocking
//! readback ring and the culling kernel, the first user of both.
//!
//! The only code that knows about compute in this crate. Everything is optional: when the adapter
//! cannot run compute the backend reports it through [`engine_render::GpuCapabilities`] and the
//! callers keep their CPU path (the CPU twin of every kernel lives in `engine-render`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use engine_render::{CULL_WORKGROUP, CullBound, CullFrame, GpuCapabilities};

/// Reads what the adapter and device can do. Features that are not requested at device creation
/// (`INDIRECT_FIRST_INSTANCE`, `MULTI_DRAW_INDIRECT_COUNT`) are reported as available on the
/// adapter, so a later feature can switch to them without another probe.
pub(crate) fn negotiate(adapter: &wgpu::Adapter, device: &wgpu::Device) -> GpuCapabilities {
    let down = adapter.get_downlevel_capabilities();
    let limits = device.limits();
    let features = adapter.features();
    GpuCapabilities {
        backend: format!("{:?}", adapter.get_info().backend),
        software: adapter.get_info().device_type == wgpu::DeviceType::Cpu,
        compute: down.flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
            && limits.max_compute_workgroup_size_x > 0
            && limits.max_storage_buffers_per_shader_stage > 0,
        indirect: down
            .flags
            .contains(wgpu::DownlevelFlags::INDIRECT_EXECUTION),
        timestamp_query: device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
        indirect_first_instance: features.contains(wgpu::Features::INDIRECT_FIRST_INSTANCE),
        multi_draw_indirect: features.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT),
        max_workgroup_size_x: limits.max_compute_workgroup_size_x,
        max_invocations_per_workgroup: limits.max_compute_invocations_per_workgroup,
        max_storage_buffer_binding: limits.max_storage_buffer_binding_size,
        max_storage_buffers_per_stage: limits.max_storage_buffers_per_shader_stage,
    }
}

const IDLE: u8 = 0;
const PENDING: u8 = 1;
const READY: u8 = 2;

/// Fixed-size GPU to CPU readback with asynchronous mapping: copy in the frame's encoder, map
/// after the submit, collect with a non-blocking poll in a later frame. Never waits.
pub(crate) struct AsyncReadback {
    slots: Vec<(wgpu::Buffer, Arc<AtomicU8>, u64)>,
    size: u64,
    next: usize,
}

impl AsyncReadback {
    pub(crate) fn new(device: &wgpu::Device, label: &str, size: u64, slots: usize) -> Self {
        let slots = (0..slots)
            .map(|i| {
                (
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some(&format!("{label}-readback-{i}")),
                        size,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    }),
                    Arc::new(AtomicU8::new(IDLE)),
                    0,
                )
            })
            .collect();
        Self {
            slots,
            size,
            next: 0,
        }
    }

    /// Records the copy of `src[..len]` (`len` at most the readback size) into a free slot; `None`
    /// when every slot is busy.
    pub(crate) fn encode_copy(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        src: &wgpu::Buffer,
        len: u64,
    ) -> Option<usize> {
        let len = len.min(self.size);
        let n = self.slots.len();
        let i = (0..n)
            .map(|k| (self.next + k) % n)
            .find(|&i| self.slots[i].1.load(Ordering::Acquire) == IDLE)?;
        self.next = (i + 1) % n;
        encoder.copy_buffer_to_buffer(src, 0, &self.slots[i].0, 0, len);
        self.slots[i].2 = len;
        self.slots[i].1.store(PENDING, Ordering::Release);
        Some(i)
    }

    /// Starts the mapping once the copy's encoder was submitted.
    pub(crate) fn start(&self, slot: usize) {
        let (buf, state, len) = &self.slots[slot];
        let state = state.clone();
        buf.slice(..*len).map_async(wgpu::MapMode::Read, move |r| {
            state.store(if r.is_ok() { READY } else { IDLE }, Ordering::Release);
        });
    }

    /// Takes the contents of one finished slot (the caller has polled the device).
    pub(crate) fn take(&mut self) -> Option<Vec<u8>> {
        for (buf, state, len) in &self.slots {
            if state.load(Ordering::Acquire) == READY {
                let data = buf
                    .slice(..*len)
                    .get_mapped_range()
                    .ok()
                    .map(|v| v.to_vec());
                buf.unmap();
                state.store(IDLE, Ordering::Release);
                return data;
            }
        }
        None
    }
}

/// Item stride in the kernel's storage buffer: two `vec4<f32>` of bound plus one `vec4<u32>` of
/// draw range.
const ITEM_BYTES: u64 = 48;
/// Bytes of one indexed indirect draw: index count, instance count, first index, base vertex,
/// first instance.
pub(crate) const INDIRECT_ARGS_BYTES: u64 = 20;
/// Bytes of the frame uniform: six planes, eye, misc, count.
const FRAME_BYTES: u64 = 6 * 16 + 16 + 16 + 16;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameData {
    planes: [[f32; 4]; 6],
    eye: [f32; 4],
    misc: [f32; 4],
    count: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ItemData {
    b0: [f32; 4],
    b1: [f32; 4],
    draw: [u32; 4],
}

/// Outcome of a standalone kernel run (tests and benchmarks).
#[derive(Debug, Clone, PartialEq)]
pub struct CullRun {
    /// Visibility of each bound.
    pub visible: Vec<bool>,
    /// GPU time of the compute pass in milliseconds, when timestamps are supported.
    pub gpu_ms: Option<f64>,
    /// Wall time of record, submit and wait in milliseconds.
    pub wall_ms: f64,
}

/// The GPU culling kernel: view and horizon test per item writing indexed indirect draw
/// arguments (`instance_count` 0 or 1).
pub(crate) struct GpuCuller {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    frame: wgpu::Buffer,
    items: wgpu::Buffer,
    args: wgpu::Buffer,
    group: wgpu::BindGroup,
    capacity: u32,
    staging: Vec<ItemData>,
}

impl GpuCuller {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cull"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/cull.wgsl").into()),
        });
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cull-layout"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cull-pipeline-layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cull"),
            layout: Some(&pl),
            module: &module,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cull-frame"),
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let capacity = 1024;
        let (items, args, group) = Self::buffers(device, &layout, &frame, capacity);
        Self {
            pipeline,
            layout,
            frame,
            items,
            args,
            group,
            capacity,
            staging: Vec::new(),
        }
    }

    fn buffers(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        frame: &wgpu::Buffer,
        capacity: u32,
    ) -> (wgpu::Buffer, wgpu::Buffer, wgpu::BindGroup) {
        let items = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cull-items"),
            size: u64::from(capacity) * ITEM_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let args = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cull-args"),
            size: u64::from(capacity) * INDIRECT_ARGS_BYTES,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cull-group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: items.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: args.as_entire_binding(),
                },
            ],
        });
        (items, args, group)
    }

    /// The indirect argument buffer written by the last [`GpuCuller::record`].
    pub(crate) fn args(&self) -> &wgpu::Buffer {
        &self.args
    }

    /// Uploads the inputs and records the dispatch. `draws[i]` is the `(first_index,
    /// index_count)` of item `i`. `ts` writes pass-boundary timestamps `(set, begin, end)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &CullFrame,
        bounds: &[CullBound],
        draws: &[(u32, u32)],
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) {
        let n = bounds.len();
        if n == 0 {
            return;
        }
        let n32 = u32::try_from(n).unwrap_or(u32::MAX);
        if n32 > self.capacity {
            self.capacity = n32.next_power_of_two();
            let (items, args, group) =
                Self::buffers(device, &self.layout, &self.frame, self.capacity);
            self.items = items;
            self.args = args;
            self.group = group;
        }
        let planes = frame.planes.unwrap_or([[0.0; 4]; 6]);
        let data = FrameData {
            planes,
            eye: [frame.eye[0], frame.eye[1], frame.eye[2], frame.eye_radius],
            misc: [
                frame.occluder_radius,
                if frame.planes.is_some() { 1.0 } else { 0.0 },
                engine_render::HORIZON_SLACK,
                0.0,
            ],
            count: [n32, 0, 0, 0],
        };
        queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&data));
        self.staging.clear();
        self.staging.extend(
            bounds
                .iter()
                .zip(draws)
                .map(|(b, &(first, count))| ItemData {
                    b0: [b.dir[0], b.dir[1], b.dir[2], b.cos_delta],
                    b1: [b.sin_delta, b.mid_radius, b.max_radius, b.bound_radius],
                    draw: [first, count, 0, 0],
                }),
        );
        queue.write_buffer(&self.items, 0, bytemuck::cast_slice(&self.staging));
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cull"),
            timestamp_writes: ts.map(|(set, b, e)| wgpu::ComputePassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: Some(b),
                end_of_pass_write_index: Some(e),
            }),
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.dispatch_workgroups(n32.div_ceil(CULL_WORKGROUP), 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn struct_sizes_match_the_shader() {
        assert_eq!(std::mem::size_of::<ItemData>() as u64, ITEM_BYTES);
        assert_eq!(std::mem::size_of::<FrameData>() as u64, FRAME_BYTES);
    }
}
