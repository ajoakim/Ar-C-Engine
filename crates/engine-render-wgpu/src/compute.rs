//! Compute facility of the wgpu backend (ADR-0028): capability negotiation, a non-blocking
//! readback ring and the culling kernel, the first user of both.
//!
//! The only code that knows about compute in this crate. Everything is optional: when the adapter
//! cannot run compute the backend reports it through [`engine_render::GpuCapabilities`] and the
//! callers keep their CPU path (the CPU twin of every kernel lives in `engine-render`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use engine_render::{CULL_WORKGROUP, CullBound, CullFrame};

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

    /// Takes the contents of the newest finished slot (the caller has polled the device) and
    /// frees any older finished one, so the result never depends on how many readbacks have
    /// landed: a stale slot is never returned after a newer one.
    pub(crate) fn take(&mut self) -> Option<Vec<u8>> {
        let n = self.slots.len();
        let mut newest = None;
        // `next` is the slot after the newest copy; walk backwards from the newest.
        for k in 0..n {
            let (buf, state, len) = &self.slots[(self.next + n - 1 - k) % n];
            if state.load(Ordering::Acquire) == READY {
                if newest.is_none() {
                    newest = buf
                        .slice(..*len)
                        .get_mapped_range()
                        .ok()
                        .map(|v| v.to_vec());
                }
                buf.unmap();
                state.store(IDLE, Ordering::Release);
            }
        }
        newest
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
    /// The raw indirect draw arguments of each bound: index count, instance count, first index,
    /// base vertex, first instance (the kernel is run with index range `(0, 3)` per item).
    pub args: Vec<[u32; 5]>,
    /// GPU time of the compute pass in milliseconds, when timestamps are supported.
    pub gpu_ms: Option<f64>,
    /// Wall time of record, submit and wait in milliseconds.
    pub wall_ms: f64,
}

/// How a kernel binding is used (all bindings are compute-stage, group 0, in order).
#[derive(Clone, Copy)]
pub(crate) enum Binding {
    Uniform,
    StorageRead,
    StorageReadWrite,
    /// A sampled `texture_2d<f32>` (non-filterable, all mips of the bound view).
    Texture,
    /// A `texture_depth_2d`.
    DepthTexture,
    /// A write-only `r32float` storage texture.
    StorageTextureR32,
    /// A `texture_depth_2d_array` (the cascade shadow map).
    DepthArray,
    /// A comparison sampler (`sampler_comparison`).
    SamplerComparison,
}

/// One compute pipeline with its bind group layout: build once, bind buffers, dispatch directly
/// or indirectly. The only place that creates compute pipelines.
pub(crate) struct Kernel {
    /// Replaced by [`Kernel::reload`] (shader hot reload, ADR-0057); cloning a handle is cheap.
    pipeline: Mutex<wgpu::ComputePipeline>,
    pipeline_layout: wgpu::PipelineLayout,
    entry: String,
    /// The WGSL the current pipeline was built from.
    source: Mutex<String>,
    layout: wgpu::BindGroupLayout,
    name: &'static str,
}

fn buffer_ty(ty: wgpu::BufferBindingType) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty,
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

impl Kernel {
    fn new(
        device: &wgpu::Device,
        name: &'static str,
        wgsl: &str,
        entry: &str,
        bindings: &[Binding],
    ) -> Self {
        let entries: Vec<wgpu::BindGroupLayoutEntry> = bindings
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupLayoutEntry {
                binding: i as u32,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: match b {
                    Binding::Uniform => buffer_ty(wgpu::BufferBindingType::Uniform),
                    Binding::StorageRead => {
                        buffer_ty(wgpu::BufferBindingType::Storage { read_only: true })
                    }
                    Binding::StorageReadWrite => {
                        buffer_ty(wgpu::BufferBindingType::Storage { read_only: false })
                    }
                    Binding::Texture | Binding::DepthTexture => wgpu::BindingType::Texture {
                        sample_type: if matches!(b, Binding::Texture) {
                            wgpu::TextureSampleType::Float { filterable: false }
                        } else {
                            wgpu::TextureSampleType::Depth
                        },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    Binding::StorageTextureR32 => wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::R32Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    Binding::DepthArray => wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    Binding::SamplerComparison => {
                        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)
                    }
                },
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(name),
            entries: &entries,
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = Self::build(device, name, &pl, wgsl, entry);
        Self {
            pipeline: Mutex::new(pipeline),
            pipeline_layout: pl,
            entry: entry.to_owned(),
            source: Mutex::new(wgsl.to_owned()),
            layout,
            name,
        }
    }

    fn build(
        device: &wgpu::Device,
        name: &str,
        pl: &wgpu::PipelineLayout,
        wgsl: &str,
        entry: &str,
    ) -> wgpu::ComputePipeline {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(name),
            source: wgpu::ShaderSource::Wgsl(wgsl.into()),
        });
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(name),
            layout: Some(pl),
            module: &module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    }

    /// Validates `wgsl` and builds its pipeline without touching the live one. The old pipeline
    /// stays when naga rejects the source or wgpu reports a validation error (captured with an
    /// error scope, never a panic); the error text is returned (ADR-0057).
    ///
    /// # Errors
    /// The rendered naga or wgpu message.
    fn prepare(&self, device: &wgpu::Device, wgsl: &str) -> Result<wgpu::ComputePipeline, String> {
        crate::shader_reload::validate_wgsl(wgsl)?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = Self::build(device, self.name, &self.pipeline_layout, wgsl, &self.entry);
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(e.to_string());
        }
        Ok(pipeline)
    }

    fn commit(&self, pipeline: wgpu::ComputePipeline, wgsl: &str) {
        *self.pipeline.lock().unwrap_or_else(PoisonError::into_inner) = pipeline;
        *self.source.lock().unwrap_or_else(PoisonError::into_inner) = wgsl.to_owned();
    }

    /// Bind group over whole buffers, binding `i` to `buffers[i]`.
    pub(crate) fn bind(&self, device: &wgpu::Device, buffers: &[&wgpu::Buffer]) -> wgpu::BindGroup {
        let entries: Vec<wgpu::BindGroupEntry> = buffers
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        crate::frame_counters::bind_group();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(self.name),
            layout: &self.layout,
            entries: &entries,
        })
    }

    /// Bind group over arbitrary resources (buffers and texture views), binding `i` to
    /// `resources[i]`.
    pub(crate) fn bind_resources(
        &self,
        device: &wgpu::Device,
        resources: &[wgpu::BindingResource<'_>],
    ) -> wgpu::BindGroup {
        let entries: Vec<wgpu::BindGroupEntry> = resources
            .iter()
            .enumerate()
            .map(|(i, r)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: r.clone(),
            })
            .collect();
        crate::frame_counters::bind_group();
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(self.name),
            layout: &self.layout,
            entries: &entries,
        })
    }

    pub(crate) fn begin<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        group: &wgpu::BindGroup,
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) -> wgpu::ComputePass<'e> {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(self.name),
            timestamp_writes: ts.map(|(set, b, e)| wgpu::ComputePassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: Some(b),
                end_of_pass_write_index: Some(e),
            }),
        });
        let pipeline = self
            .pipeline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, group, &[]);
        pass
    }

    /// Dispatches this kernel inside an open pass (kernels that run back to back, each seeing the
    /// previous one's writes).
    pub(crate) fn dispatch_in(
        &self,
        pass: &mut wgpu::ComputePass<'_>,
        group: &wgpu::BindGroup,
        groups: [u32; 3],
    ) {
        let pipeline = self
            .pipeline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
    }

    /// Records one dispatch of `groups` workgroups. `ts` writes pass-boundary timestamps
    /// `(set, begin, end)`: the per-dispatch GPU time.
    pub(crate) fn dispatch(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        group: &wgpu::BindGroup,
        groups: [u32; 3],
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) {
        self.begin(encoder, group, ts)
            .dispatch_workgroups(groups[0], groups[1], groups[2]);
    }

    /// Records one dispatch whose workgroup counts the GPU reads from `args` at `offset`.
    #[allow(dead_code)] // no kernel dispatches indirectly yet; Phase 24 does
    pub(crate) fn dispatch_indirect(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        group: &wgpu::BindGroup,
        args: &wgpu::Buffer,
        offset: u64,
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) {
        self.begin(encoder, group, ts)
            .dispatch_workgroups_indirect(args, offset);
    }
}

/// Pipeline cache: each kernel is compiled once per name.
#[derive(Default)]
pub(crate) struct KernelCache {
    kernels: HashMap<&'static str, Arc<Kernel>>,
}

impl KernelCache {
    pub(crate) fn get(
        &mut self,
        device: &wgpu::Device,
        name: &'static str,
        wgsl: &str,
        bindings: &[Binding],
    ) -> Arc<Kernel> {
        self.get_entry(device, name, wgsl, "main", bindings)
    }

    /// Like [`KernelCache::get`] for a module whose entry point is not `main` (programs supplied
    /// by extensions, `program.rs`).
    pub(crate) fn get_entry(
        &mut self,
        device: &wgpu::Device,
        name: &'static str,
        wgsl: &str,
        entry: &str,
        bindings: &[Binding],
    ) -> Arc<Kernel> {
        self.kernels
            .entry(name)
            .or_insert_with(|| Arc::new(Kernel::new(device, name, wgsl, entry, bindings)))
            .clone()
    }

    /// Reloads every kernel whose source is, or contains as a whole (a kernel built from several
    /// concatenated files), the file text `old`, with `old` replaced by `new` (shader hot reload).
    /// All pipelines are built first and swapped only if every one succeeds, so kernels sharing a
    /// file never end up on mixed sources. Returns how many were swapped, or the first error.
    /// An empty `old` matches nothing.
    pub(crate) fn reload_matching(
        &self,
        device: &wgpu::Device,
        old: &str,
        new: &str,
    ) -> Result<usize, String> {
        let mut ready = Vec::new();
        for k in self.kernels.values() {
            let current = k
                .source
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if !old.is_empty() && current.contains(old) {
                let wgsl = current.replacen(old, new, 1);
                ready.push((k, k.prepare(device, &wgsl)?, wgsl));
            }
        }
        let n = ready.len();
        for (k, pipeline, wgsl) in ready {
            k.commit(pipeline, &wgsl);
        }
        Ok(n)
    }
}

/// Scratch allocator: buffers by power-of-two size class and usage, reused after `release`
/// instead of being created and dropped every time a kernel grows or a readback is made.
#[derive(Default)]
pub(crate) struct BufferPool {
    free: Vec<(u64, wgpu::BufferUsages, wgpu::Buffer)>,
}

impl BufferPool {
    /// A buffer of at least `size` bytes with exactly `usage`. Contents are unspecified.
    pub(crate) fn acquire(
        &mut self,
        device: &wgpu::Device,
        label: &str,
        size: u64,
        usage: wgpu::BufferUsages,
    ) -> wgpu::Buffer {
        let class = size.max(256).next_power_of_two();
        if let Some(i) = self.free.iter().position(|f| f.0 == class && f.1 == usage) {
            return self.free.swap_remove(i).2;
        }
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: class,
            usage,
            mapped_at_creation: false,
        })
    }

    /// Returns a buffer from `acquire` for reuse (it must be unmapped).
    pub(crate) fn release(&mut self, buffer: wgpu::Buffer) {
        let usage = buffer.usage();
        self.free.push((buffer.size(), usage, buffer));
    }
}

/// The GPU culling kernel: view and horizon test per item writing indexed indirect draw
/// arguments (`instance_count` 0 or 1). A user of [`Kernel`] and [`BufferPool`].
pub(crate) struct GpuCuller {
    kernel: Arc<Kernel>,
    frame: wgpu::Buffer,
    items: wgpu::Buffer,
    args: wgpu::Buffer,
    group: wgpu::BindGroup,
    capacity: u32,
    staging: Vec<ItemData>,
}

impl GpuCuller {
    pub(crate) fn new(
        device: &wgpu::Device,
        cache: &mut KernelCache,
        pool: &mut BufferPool,
    ) -> Self {
        let kernel = cache.get(
            device,
            "cull",
            include_str!("shaders/cull.wgsl"),
            &[
                Binding::Uniform,
                Binding::StorageRead,
                Binding::StorageReadWrite,
            ],
        );
        let frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cull-frame"),
            size: FRAME_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let capacity = 1024;
        let (items, args, group) = Self::buffers(device, &kernel, pool, &frame, capacity);
        Self {
            kernel,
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
        kernel: &Kernel,
        pool: &mut BufferPool,
        frame: &wgpu::Buffer,
        capacity: u32,
    ) -> (wgpu::Buffer, wgpu::Buffer, wgpu::BindGroup) {
        let items = pool.acquire(
            device,
            "cull-items",
            u64::from(capacity) * ITEM_BYTES,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let args = pool.acquire(
            device,
            "cull-args",
            u64::from(capacity) * INDIRECT_ARGS_BYTES,
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::INDIRECT
                | wgpu::BufferUsages::COPY_SRC,
        );
        let group = kernel.bind(device, &[frame, &items, &args]);
        (items, args, group)
    }

    /// The indirect argument buffer written by the last [`GpuCuller::record`].
    pub(crate) fn args(&self) -> &wgpu::Buffer {
        &self.args
    }

    /// Uploads the inputs and records the dispatch. `draws[i]` is the `(first_index,
    /// index_count)` of item `i`. `ts` writes the dispatch's timestamps `(set, begin, end)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        pool: &mut BufferPool,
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
                Self::buffers(device, &self.kernel, pool, &self.frame, self.capacity);
            pool.release(std::mem::replace(&mut self.items, items));
            pool.release(std::mem::replace(&mut self.args, args));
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
        self.kernel.dispatch(
            encoder,
            &self.group,
            [n32.div_ceil(CULL_WORKGROUP), 1, 1],
            ts,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pool_reuses_a_released_buffer_of_the_same_class_and_usage() {
        let instance = wgpu::Instance::new(crate::backend::instance_descriptor(false));
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        else {
            println!("SKIP pool test: no adapter");
            return;
        };
        let (device, _queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("device");
        let mut pool = BufferPool::default();
        let usage = wgpu::BufferUsages::STORAGE;
        let a = pool.acquire(&device, "a", 1000, usage);
        assert_eq!(a.size(), 1024);
        pool.release(a);
        // 700 and 1000 share the 1024 class: reused, not created.
        let b = pool.acquire(&device, "b", 700, usage);
        assert_eq!(b.size(), 1024);
        assert!(pool.free.is_empty());
        // Another usage never takes it.
        pool.release(b);
        let c = pool.acquire(&device, "c", 700, wgpu::BufferUsages::UNIFORM);
        assert_eq!(pool.free.len(), 1);
        drop(c);
    }

    #[test]
    fn struct_sizes_match_the_shader() {
        assert_eq!(std::mem::size_of::<ItemData>() as u64, ITEM_BYTES);
        assert_eq!(std::mem::size_of::<FrameData>() as u64, FRAME_BYTES);
    }
}
