//! GPU instancing (Phase 24): instance buffers, the CPU and GPU cull into per-bucket visible
//! lists, indirect draw arguments and the depth pyramid for occlusion culling.
//!
//! One bucket per [`ExtractedBatch`]: its instances sit in one shared model buffer, the bucket's
//! visible list in the same range of the visible buffer, and its draw takes one indexed draw
//! (direct on the CPU path, indirect on the GPU path). The vertex shader reads
//! `models[visible[slot]]`, so the draw call count is the bucket count whatever the instance count.

use crate::frame_counters::QueueCounted as _;
use std::collections::HashMap;
use std::sync::Arc;

use engine_render::{
    ExtractedBatch, GpuCapabilities, INSTANCE_CULL_WORKGROUP, InstanceCullFrame, InstanceCullInput,
    InstanceSettings, MAX_INSTANCE_BATCHES, MAX_SHADOW_LODS, MeshHandle, ModelOffset, PipelineId,
    RenderError, TextureId, cull_instances, rebase_model,
};

use crate::compute::{AsyncReadback, Binding, INDIRECT_ARGS_BYTES, Kernel, KernelCache};
use crate::pipeline::{BindGroupLayouts, DRAW_UNIFORM_BYTES, DRAW_UNIFORM_STRIDE, DrawUniform};

const MODEL_BYTES: u64 = 64;
const INITIAL_CAPACITY: u32 = 1024;
const MAX_BATCHES: u64 = MAX_INSTANCE_BATCHES as u64;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CullFrameData {
    planes: [[f32; 4]; 6],
    view_proj: [[f32; 4]; 4],
    params: [f32; 4],
    counts: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BatchData {
    sphere: [f32; 4],
    range: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct RebaseData {
    offset_hi: [f32; 4],
    offset_lo: [f32; 4],
    count: [u32; 4],
}

/// A bucket's identity between frames: what it draws, the nth time that appears in the frame.
#[derive(Clone, PartialEq, Eq, Hash)]
struct SlotKey {
    mesh: MeshHandle,
    texture: Option<TextureId>,
    color: [u32; 4],
    nth: u32,
}

/// A region of the instance buffers: `cap` slots from `start`, of which the bucket uses its count.
#[derive(Clone, Copy)]
struct Slot {
    start: u32,
    cap: u32,
}

/// What the persistent model buffer holds for one bucket: the models it was written from (kept
/// alive so the pointer identifies them), where, and the bucket's bound (anchor-relative).
#[derive(Clone)]
struct Held {
    models: Arc<[engine_render::Mat4]>,
    start: u32,
    local: ([f32; 3], f32),
    bound: ([f32; 3], f32),
    max_scale: f32,
}

/// One bucket of the frame.
pub(crate) struct BatchDraw {
    pub(crate) mesh: MeshHandle,
    pub(crate) pipeline: PipelineId,
    pub(crate) texture: Option<TextureId>,
    pub(crate) base_color: [f32; 4],
    /// First instance of the bucket in the shared buffers.
    pub(crate) start: u32,
    /// Instances the CPU twin kept (CPU path only).
    pub(crate) visible: u32,
    /// Every instance of the bucket (the shadow pass draws them all).
    pub(crate) count: u32,
    /// Camera-relative bounding sphere of every instance of the bucket: a shadow layer that
    /// misses it skips the bucket's draw.
    pub(crate) bound: ([f32; 3], f32),
    /// Shadow proxies as (slot, mesh, world-space error: the proxy's error times the bucket's
    /// largest instance scale), at most `MAX_SHADOW_LODS`; slot `j` of bucket `k` is entry
    /// `k * MAX_SHADOW_LODS + j` of the proxy argument table.
    pub(crate) lods: Vec<(usize, MeshHandle, f32)>,
}

/// Sphere around every instance of `b` (box of the instance centres, grown by the largest
/// instance radius) and the largest instance scale.
fn bucket_bound(b: &ExtractedBatch) -> (([f32; 3], f32), f32) {
    let (mut lo, mut hi, mut grow, mut max_scale) = ([f32::MAX; 3], [f32::MIN; 3], 0.0f32, 0.0f32);
    for m in b.models.iter() {
        let c = m.transform_point3(b.bound_center).to_array();
        let s = m
            .x_axis
            .truncate()
            .length()
            .max(m.y_axis.truncate().length())
            .max(m.z_axis.truncate().length());
        grow = grow.max(b.bound_radius * s);
        max_scale = max_scale.max(s);
        for k in 0..3 {
            lo[k] = lo[k].min(c[k]);
            hi[k] = hi[k].max(c[k]);
        }
    }
    if b.models.is_empty() {
        return (([0.0; 3], 0.0), 0.0);
    }
    let mid = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
    let half = [0, 1, 2].map(|k| 0.5 * (hi[k] - lo[k]));
    let r = (half[0] * half[0] + half[1] * half[1] + half[2] * half[2]).sqrt();
    ((mid, r + grow), max_scale)
}

/// What `upload` prepared for one frame.
pub(crate) struct InstFrame {
    pub(crate) draws: Vec<BatchDraw>,
    /// Slots the kernels cover: the end of the last bucket's region (gaps included).
    pub(crate) total: u32,
    /// Instances of the frame (`total` less the gaps between regions).
    pub(crate) live: u32,
    /// Cull on the GPU (indirect draws).
    pub(crate) gpu: bool,
    /// Two-phase occlusion culling is in effect (implies `gpu`).
    pub(crate) occlusion: bool,
    /// Shadow layers cull their casters themselves (`InstanceSettings::shadow_cull`).
    pub(crate) shadow_cull: bool,
}

/// Cull results of the shadow layers: per layer a visible list, indirect arguments and a draw
/// group (models plus that layer's list). Layers of the local and the cascade pass reuse them in
/// turn; the command stream orders the writes and reads.
struct ShadowCull {
    capacity: u32,
    layers: u32,
    visible: wgpu::Buffer,
    args: wgpu::Buffer,
    frames: wgpu::Buffer,
    groups: Vec<wgpu::BindGroup>,
    /// Cull bind groups by (cull frame slot, layer): the buffers only change with `stale`.
    cull_groups: HashMap<(u32, u32), wgpu::BindGroup>,
}

/// One cull frame per layer in the shared uniform buffer (uniform offset alignment).
const FRAME_STRIDE: u64 = 256;
/// Cull frames a frame can record: the cascades and the local tiles each own a run of them, since
/// every `write_buffer` lands before any of the frame's GPU work.
const FRAME_SLOTS: u64 = 64;
/// Bytes of arguments reserved per layer: the most buckets (a multiple of 256).
pub(crate) const ARGS_STRIDE: u64 = MAX_BATCHES * INDIRECT_ARGS_BYTES;

/// The depth pyramid: `levels` mips of R32Float, level 0 is half the frame (rounded up).
struct Hzb {
    size: (u32, u32),
    levels: u32,
    full: wgpu::TextureView,
    mips: Vec<wgpu::TextureView>,
}

fn hzb_levels(w: u32, h: u32) -> u32 {
    w.max(h).max(1).ilog2() + 1
}

pub(crate) struct Instancer {
    cull: Option<Arc<Kernel>>,
    cull_scan: Option<Arc<Kernel>>,
    cull_scatter: Option<Arc<Kernel>>,
    hzb_init: Option<Arc<Kernel>>,
    hzb_down: Option<Arc<Kernel>>,
    capacity: u32,
    /// Models of the frame relative to the camera: written by the rebase kernel from `anchored`
    /// (or directly when there is no compute).
    pub(crate) models: wgpu::Buffer,
    rebase: Option<Arc<Kernel>>,
    /// Models relative to the anchor: written when a bucket changes, not every frame.
    anchored: wgpu::Buffer,
    rebase_frame: wgpu::Buffer,
    rebase_group: Option<wgpu::BindGroup>,
    held: Vec<Held>,
    /// The region of the instance buffers each bucket keeps from frame to frame, so a bucket that
    /// grows or shrinks a little does not move the ones after it (and they are not written again).
    slots: HashMap<SlotKey, Slot>,
    arena_end: u32,
    /// The last bytes written to `batch_tab` and `proxy_args`: a write that would change nothing
    /// is skipped.
    last_table: Vec<u8>,
    last_proxy: Vec<u8>,
    last_rebase: Vec<u8>,
    /// Cull bind groups of phase 0 and 1, rebuilt when a buffer or the pyramid is replaced.
    cull_groups: [Option<wgpu::BindGroup>; 2],
    visible: wgpu::Buffer,
    state: wgpu::Buffer,
    /// One visibility flag per instance and the prefix sums over its workgroups (ADR-0121).
    flags: wgpu::Buffer,
    sums: wgpu::Buffer,
    pub(crate) draw_group: wgpu::BindGroup,
    batch_tab: wgpu::Buffer,
    pub(crate) args: wgpu::Buffer,
    /// The index count and first index of every shadow proxy (`MAX_SHADOW_LODS` slots a bucket,
    /// arguments layout), copied over a layer's arguments where the layer draws the proxy.
    proxy_args: wgpu::Buffer,
    frames: [wgpu::Buffer; 2],
    batch_uniform: wgpu::Buffer,
    pub(crate) batch_group: wgpu::BindGroup,
    dummy_hzb: wgpu::TextureView,
    hzb: Option<Hzb>,
    rb: AsyncReadback,
    pub(crate) rb_slot: Option<usize>,
    /// Buckets of the frame being recorded (readback length).
    buckets: u32,
    /// Instances drawn by the newest finished readback.
    pub(crate) drawn: u32,
    visible_staging: Vec<u32>,
    /// `0, 1, 2, ...`: the visible list of a shadow draw that does not cull.
    identity: wgpu::Buffer,
    pub(crate) identity_group: wgpu::BindGroup,
    sh: Option<ShadowCull>,
    /// Next free cull frame of the shadow buffer this frame.
    sh_frame_cursor: u32,
}

fn identity_buffer(device: &wgpu::Device, capacity: u32) -> wgpu::Buffer {
    use wgpu::util::DeviceExt as _;
    let ids: Vec<u32> = (0..capacity).collect();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("instance-identity"),
        contents: bytemuck::cast_slice(&ids),
        usage: wgpu::BufferUsages::STORAGE,
    })
}

fn storage(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    extra: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | extra,
        mapped_at_creation: false,
    })
}

/// `write_buffer` unless `data` is what the buffer was last given through `last`.
fn write_changed(queue: &wgpu::Queue, buffer: &wgpu::Buffer, last: &mut Vec<u8>, data: &[u8]) {
    if last.as_slice() != data {
        queue.write_buffer_counted(buffer, 0, data);
        last.clear();
        last.extend_from_slice(data);
    }
}

impl Instancer {
    pub(crate) fn new(
        device: &wgpu::Device,
        cache: &mut KernelCache,
        layouts: &BindGroupLayouts,
        caps: &GpuCapabilities,
    ) -> Self {
        use Binding::*;
        let gpu = caps.instance_cull();
        let src = include_str!("shaders/instance_cull.wgsl");
        let binds = [
            Uniform,
            StorageRead,
            StorageRead,
            StorageReadWrite,
            StorageReadWrite,
            StorageReadWrite,
            Texture,
            StorageReadWrite,
            StorageReadWrite,
        ];
        let cull = gpu.then(|| cache.get_entry(device, "instance-cull", src, "cull_flags", &binds));
        let cull_scan =
            gpu.then(|| cache.get_entry(device, "instance-cull-scan", src, "scan_sums", &binds));
        let cull_scatter =
            gpu.then(|| cache.get_entry(device, "instance-cull-scatter", src, "scatter", &binds));
        let hzb_init = gpu.then(|| {
            cache.get(
                device,
                "hzb-init",
                include_str!("shaders/hzb_init.wgsl"),
                &[DepthTexture, StorageTextureR32],
            )
        });
        let hzb_down = gpu.then(|| {
            cache.get(
                device,
                "hzb-down",
                include_str!("shaders/hzb_down.wgsl"),
                &[Texture, StorageTextureR32],
            )
        });
        let rebase = caps.compute.then(|| {
            cache.get(
                device,
                "instance-rebase",
                include_str!("shaders/instance_rebase.wgsl"),
                &[Uniform, StorageRead, StorageReadWrite],
            )
        });
        let capacity = INITIAL_CAPACITY;
        let anchored = storage(
            device,
            "instance-anchored",
            u64::from(capacity) * MODEL_BYTES,
            wgpu::BufferUsages::empty(),
        );
        let rebase_frame = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instance-rebase-frame"),
            size: std::mem::size_of::<RebaseData>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let models = storage(
            device,
            "instance-models",
            u64::from(capacity) * MODEL_BYTES,
            wgpu::BufferUsages::empty(),
        );
        let visible = storage(
            device,
            "instance-visible",
            u64::from(capacity) * 4,
            wgpu::BufferUsages::COPY_SRC,
        );
        let state = storage(
            device,
            "instance-state",
            u64::from(capacity) * 4,
            wgpu::BufferUsages::empty(),
        );
        let (flags, sums) = Self::scan_buffers(device, capacity);
        let draw_group = Self::draw_group(device, layouts, &models, &visible);
        let identity = identity_buffer(device, capacity);
        let identity_group = Self::draw_group(device, layouts, &models, &identity);
        let frame = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<CullFrameData>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let batch_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instance-batch-uniforms"),
            size: MAX_BATCHES * DRAW_UNIFORM_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let batch_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("instance-batch-group"),
            layout: &layouts.draw,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &batch_uniform,
                    offset: 0,
                    size: wgpu::BufferSize::new(DRAW_UNIFORM_BYTES),
                }),
            }],
        });
        let dummy = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("hzb-dummy"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            cull,
            cull_scan,
            cull_scatter,
            hzb_init,
            hzb_down,
            capacity,
            models,
            rebase,
            anchored,
            rebase_frame,
            rebase_group: None,
            held: Vec::new(),
            slots: HashMap::new(),
            arena_end: 0,
            last_table: Vec::new(),
            last_proxy: Vec::new(),
            last_rebase: Vec::new(),
            cull_groups: [None, None],
            visible,
            state,
            flags,
            sums,
            draw_group,
            batch_tab: storage(
                device,
                "instance-batches",
                MAX_BATCHES * 32,
                wgpu::BufferUsages::empty(),
            ),
            args: storage(
                device,
                "instance-args",
                2 * MAX_BATCHES * INDIRECT_ARGS_BYTES,
                wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC,
            ),
            proxy_args: storage(
                device,
                "instance-proxy-args",
                MAX_BATCHES * MAX_SHADOW_LODS as u64 * INDIRECT_ARGS_BYTES,
                wgpu::BufferUsages::COPY_SRC,
            ),
            frames: [
                frame("instance-cull-frame-1"),
                frame("instance-cull-frame-2"),
            ],
            batch_uniform,
            batch_group,
            dummy_hzb: dummy,
            hzb: None,
            rb: AsyncReadback::new(
                device,
                "instances",
                2 * MAX_BATCHES * INDIRECT_ARGS_BYTES,
                3,
            ),
            rb_slot: None,
            buckets: 0,
            drawn: 0,
            visible_staging: Vec::new(),
            identity,
            identity_group,
            sh: None,
            sh_frame_cursor: 0,
        }
    }

    fn scan_buffers(device: &wgpu::Device, capacity: u32) -> (wgpu::Buffer, wgpu::Buffer) {
        (
            storage(
                device,
                "instance-flags",
                u64::from(capacity) * 4,
                wgpu::BufferUsages::empty(),
            ),
            // One word per workgroup of 64 and the total.
            storage(
                device,
                "instance-sums",
                (u64::from(capacity.div_ceil(64)) + 1) * 4,
                wgpu::BufferUsages::empty(),
            ),
        )
    }

    fn draw_group(
        device: &wgpu::Device,
        layouts: &BindGroupLayouts,
        models: &wgpu::Buffer,
        visible: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("instance-draw-group"),
            layout: &layouts.instances,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: models.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: visible.as_entire_binding(),
                },
            ],
        })
    }

    fn reserve(
        &mut self,
        device: &wgpu::Device,
        layouts: &BindGroupLayouts,
        total: u32,
    ) -> Result<(), RenderError> {
        if total <= self.capacity {
            return Ok(());
        }
        let capacity = total.next_power_of_two();
        if u64::from(capacity) * MODEL_BYTES > device.limits().max_storage_buffer_binding_size {
            return Err(RenderError::Backend(format!(
                "{total} instances exceed the storage buffer binding limit"
            )));
        }
        self.models = storage(
            device,
            "instance-models",
            u64::from(capacity) * MODEL_BYTES,
            wgpu::BufferUsages::empty(),
        );
        self.anchored = storage(
            device,
            "instance-anchored",
            u64::from(capacity) * MODEL_BYTES,
            wgpu::BufferUsages::empty(),
        );
        // The new buffers are empty: every bucket is written again, every group rebuilt.
        self.held.clear();
        self.slots.clear();
        self.arena_end = 0;
        self.rebase_group = None;
        self.cull_groups = [None, None];
        self.visible = storage(
            device,
            "instance-visible",
            u64::from(capacity) * 4,
            wgpu::BufferUsages::COPY_SRC,
        );
        self.state = storage(
            device,
            "instance-state",
            u64::from(capacity) * 4,
            wgpu::BufferUsages::empty(),
        );
        (self.flags, self.sums) = Self::scan_buffers(device, capacity);
        self.draw_group = Self::draw_group(device, layouts, &self.models, &self.visible);
        self.identity = identity_buffer(device, capacity);
        self.identity_group = Self::draw_group(device, layouts, &self.models, &self.identity);
        self.capacity = capacity;
        Ok(())
    }

    fn ensure_hzb(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        let half = (size.0.div_ceil(2).max(1), size.1.div_ceil(2).max(1));
        if self.hzb.as_ref().is_some_and(|h| h.size == half) {
            return;
        }
        self.cull_groups[1] = None;
        let levels = hzb_levels(half.0, half.1);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth-pyramid"),
            size: wgpu::Extent3d {
                width: half.0,
                height: half.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let mips = (0..levels)
            .map(|k| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: k,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let full = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.hzb = Some(Hzb {
            size: half,
            levels,
            full,
            mips,
        });
    }

    /// The first slot of each bucket and the end of the last bucket's slots. A bucket keeps its
    /// region while its instances fit (the region has a quarter and a few slots to spare);
    /// otherwise it takes a new one at the end. When the regions no longer fit the buffers, all
    /// are laid out again from the start (and the buffers grow if even that does not fit).
    fn layout(
        &mut self,
        device: &wgpu::Device,
        layouts: &BindGroupLayouts,
        batches: &[ExtractedBatch],
    ) -> Result<(Vec<u32>, u32), RenderError> {
        for fresh in [false, true, true] {
            if fresh {
                self.slots.clear();
                self.arena_end = 0;
            }
            let mut nth: HashMap<(MeshHandle, Option<TextureId>, [u32; 4]), u32> = HashMap::new();
            let mut end = self.arena_end;
            let mut plan = Vec::with_capacity(batches.len());
            for b in batches {
                let color = b.base_color.map(f32::to_bits);
                let n = nth.entry((b.mesh, b.texture, color)).or_insert(0);
                let key = SlotKey {
                    mesh: b.mesh,
                    texture: b.texture,
                    color,
                    nth: *n,
                };
                *n += 1;
                let count = b.models.len() as u32;
                let slot = match self.slots.get(&key) {
                    Some(s) if s.cap >= count => *s,
                    _ => {
                        let s = Slot {
                            start: end,
                            cap: count + count / 4 + 8,
                        };
                        end += s.cap;
                        s
                    }
                };
                plan.push((key, slot, count));
            }
            if end <= self.capacity {
                let used = plan.iter().map(|(_, s, c)| s.start + c).max().unwrap_or(0);
                let starts = plan.iter().map(|(_, s, _)| s.start).collect();
                self.slots.extend(plan.into_iter().map(|(k, s, _)| (k, s)));
                self.arena_end = end;
                return Ok((starts, used));
            }
            if fresh {
                self.reserve(device, layouts, end)?;
            }
        }
        Err(RenderError::Backend("instance layout did not fit".into()))
    }

    /// Brings the model buffer up to date and records what it holds in `held`. The anchored
    /// models of a bucket whose `Arc` and place are the ones already written are not written
    /// again; the rebase kernel then adds the
    /// camera offset. Without compute the camera-relative models are written every frame.
    fn write_models(
        &mut self,
        queue: &wgpu::Queue,
        batches: &[ExtractedBatch],
        starts: &[u32],
        total: u32,
        offset: ModelOffset,
    ) -> Result<(), RenderError> {
        let direct = self.rebase.is_none();
        // Buckets are matched to what their region held by the region's first slot, not by
        // position: a level bucket that appears or empties shifts every later index.
        let old: HashMap<u32, Held> = std::mem::take(&mut self.held)
            .into_iter()
            .map(|h| (h.start, h))
            .collect();
        let mut held = Vec::with_capacity(batches.len());
        // Per bucket: None when kept; Some(None) to write whole; Some(Some(base)) to write only
        // the slots that differ from `base`, what this region held (a level bucket that gained
        // or lost a few tufts, ADR-0174).
        let mut dirty: Vec<Option<Option<Arc<[engine_render::Mat4]>>>> =
            Vec::with_capacity(batches.len());
        for (b, &start) in batches.iter().zip(starts) {
            let local = (b.bound_center.to_array(), b.bound_radius);
            let prev = old.get(&start);
            let kept = prev
                .filter(|h| {
                    Arc::ptr_eq(&h.models, &b.models) && h.start == start && h.local == local
                })
                .cloned();
            dirty.push(
                kept.is_none()
                    .then(|| prev.filter(|h| h.start == start).map(|h| h.models.clone())),
            );
            held.push(kept.unwrap_or_else(|| {
                let (bound, max_scale) = bucket_bound(b);
                Held {
                    models: b.models.clone(),
                    start,
                    local,
                    bound,
                    max_scale,
                }
            }));
        }
        let staging = || RenderError::Backend("instance staging unavailable".into());
        let fill = |view: &mut wgpu::QueueWriteBufferView, at: usize, b: &ExtractedBatch| {
            for (k, m) in b.models.iter().enumerate() {
                let m = if direct { rebase_model(m, offset) } else { *m };
                let at = at + k * 64;
                view.slice(at..at + 64)
                    .copy_from_slice(bytemuck::bytes_of(&m.to_cols_array()));
            }
        };
        if direct {
            // Without compute the buffer the draws read is written whole, every frame.
            let bytes = u64::from(total) * MODEL_BYTES;
            if let Some(size) = wgpu::BufferSize::new(bytes) {
                let mut view = queue
                    .write_buffer_with(&self.models, 0, size)
                    .ok_or_else(staging)?;
                for (b, &start) in batches.iter().zip(starts) {
                    fill(&mut view, start as usize * 64, b);
                }
                drop(view);
                crate::frame_counters::upload(bytes);
            }
        } else {
            for ((b, &start), d) in batches.iter().zip(starts).zip(&dirty) {
                let Some(base) = d else { continue };
                // Runs of slots to write: all of them, or those that differ from the base
                // (runs closer than `GAP` slots join, one write each is dearer than the bytes).
                const GAP: usize = 16;
                let n = b.models.len();
                let mut runs: Vec<(usize, usize)> = Vec::new();
                match base {
                    None => runs.push((0, n)),
                    Some(base) => {
                        for k in (0..n).filter(|&k| base.get(k) != Some(&b.models[k])) {
                            match runs.last_mut() {
                                Some(r) if k < r.1 + GAP => r.1 = k + 1,
                                _ => runs.push((k, k + 1)),
                            }
                        }
                    }
                }
                for (a, e) in runs {
                    let bytes = (e - a) as u64 * MODEL_BYTES;
                    if let Some(size) = wgpu::BufferSize::new(bytes) {
                        let at = (u64::from(start) + a as u64) * MODEL_BYTES;
                        let mut view = queue
                            .write_buffer_with(&self.anchored, at, size)
                            .ok_or_else(staging)?;
                        for (j, m) in b.models[a..e].iter().enumerate() {
                            view.slice(j * 64..j * 64 + 64)
                                .copy_from_slice(bytemuck::bytes_of(&m.to_cols_array()));
                        }
                        drop(view);
                        crate::frame_counters::upload(bytes);
                    }
                }
            }
        }
        self.held = held;
        if !direct {
            let data = RebaseData {
                offset_hi: offset.hi.extend(1.0).to_array(),
                offset_lo: offset.lo.extend(0.0).to_array(),
                count: [total, 0, 0, 0],
            };
            write_changed(
                queue,
                &self.rebase_frame,
                &mut self.last_rebase,
                bytemuck::bytes_of(&data),
            );
        }
        Ok(())
    }

    /// Records the rebase pass: the models of the frame, relative to the camera, from the
    /// persistent ones. Before every pass that reads `models`; a no-op without compute.
    pub(crate) fn record_rebase(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        f: &InstFrame,
    ) {
        let Some(kernel) = &self.rebase else {
            return;
        };
        let group = self.rebase_group.get_or_insert_with(|| {
            kernel.bind(device, &[&self.rebase_frame, &self.anchored, &self.models])
        });
        kernel.dispatch(
            encoder,
            group,
            [f.total.div_ceil(INSTANCE_CULL_WORKGROUP), 1, 1],
            None,
        );
    }

    /// Uploads the frame's instances, buckets and arguments, and (CPU path) the visible lists.
    /// Returns `None` when there is nothing to draw.
    ///
    /// # Errors
    /// Fails when the instances do not fit the device's storage buffer limit.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layouts: &BindGroupLayouts,
        caps: &GpuCapabilities,
        batches: &[ExtractedBatch],
        settings: &InstanceSettings,
        size: (u32, u32),
        jitter: Option<&engine_render::Mat4>,
    ) -> Result<Option<InstFrame>, RenderError> {
        let live: usize = batches.iter().map(|b| b.models.len()).sum();
        if live == 0 || batches.len() > MAX_INSTANCE_BATCHES {
            return Ok(None);
        }
        let live =
            u32::try_from(live).map_err(|_| RenderError::Backend("too many instances".into()))?;
        let (starts, total) = self.layout(device, layouts, batches)?;
        let gpu = settings.gpu_cull && self.cull.is_some();
        let occlusion = gpu && settings.occlusion;
        let offset = settings.model_offset;
        self.write_models(queue, batches, &starts, total, offset)?;
        let cull_frame = InstanceCullFrame::new(&settings.view_proj, settings.max_distance);
        let k = u32::try_from(batches.len()).unwrap_or(u32::MAX);
        self.buckets = k;
        self.sh_frame_cursor = 0;
        let first_instance = caps.indirect_first_instance;
        let mut draws = Vec::with_capacity(batches.len());
        let mut table = Vec::with_capacity(batches.len());
        let mut args = vec![0u32; batches.len() * 5];
        let mut proxy_args = vec![0u32; batches.len() * MAX_SHADOW_LODS * 5];
        // One write for the draw uniforms of every bucket (a write per bucket cost 1.5 ms).
        let mut uniforms = vec![0u8; batches.len() * DRAW_UNIFORM_STRIDE as usize];
        for (i, b) in batches.iter().enumerate() {
            let start = starts[i];
            let count = b.models.len() as u32;
            let (first, index_count) = b.mesh.index.map_or((0, 0), |ix| (ix.first, ix.count));
            let mut visible = 0;
            if !gpu && index_count > 0 {
                // The twin sees camera-relative models: the kernel's rebase, on the CPU.
                let moved: Vec<engine_render::Mat4> =
                    b.models.iter().map(|m| rebase_model(m, offset)).collect();
                let keep = cull_instances(&cull_frame, b.bound_center, b.bound_radius, &moved);
                self.visible_staging.clear();
                self.visible_staging.extend(keep.iter().map(|j| start + j));
                visible = self.visible_staging.len() as u32;
                if visible > 0 {
                    queue.write_buffer_counted(
                        &self.visible,
                        u64::from(start) * 4,
                        bytemuck::cast_slice(&self.visible_staging),
                    );
                }
            }
            table.push(BatchData {
                sphere: [
                    b.bound_center.x,
                    b.bound_center.y,
                    b.bound_center.z,
                    b.bound_radius,
                ],
                range: [start, count, i as u32, 0],
            });
            args[i * 5] = index_count;
            args[i * 5 + 2] = first;
            args[i * 5 + 4] = if first_instance { start } else { 0 };
            // Direct draws and indirect draws with a first instance index the visible list by
            // `instance_index`; indirect draws without one add the bucket's first slot.
            let base = if gpu && !first_instance { start } else { 0 };
            // The draws are jittered for TAA; the culling above and below uses the exact matrix.
            let draw_vp = jitter.map_or(settings.view_proj, |j| *j * settings.view_proj);
            let uniform = DrawUniform::batch(&draw_vp, b.base_color, base);
            let at = i * DRAW_UNIFORM_STRIDE as usize;
            uniforms[at..at + std::mem::size_of::<DrawUniform>()]
                .copy_from_slice(bytemuck::bytes_of(&uniform));
            let held = &self.held[i];
            let bound = (
                [
                    held.bound.0[0] + offset.hi.x,
                    held.bound.0[1] + offset.hi.y,
                    held.bound.0[2] + offset.hi.z,
                ],
                held.bound.1,
            );
            let max_scale = held.max_scale;
            let mut lods = Vec::new();
            for (j, l) in b.shadow_lods.iter().take(MAX_SHADOW_LODS).enumerate() {
                let (first, count) = l.mesh.index.map_or((0, 0), |ix| (ix.first, ix.count));
                if count == 0 {
                    continue;
                }
                let at = (i * MAX_SHADOW_LODS + j) * 5;
                (proxy_args[at], proxy_args[at + 2]) = (count, first);
                lods.push((j, l.mesh, l.error * max_scale));
            }
            draws.push(BatchDraw {
                mesh: b.mesh,
                pipeline: b.pipeline,
                texture: b.texture,
                base_color: b.base_color,
                start,
                visible,
                count,
                bound,
                lods,
            });
        }
        queue.write_buffer_counted(&self.batch_uniform, 0, &uniforms);
        if gpu {
            // The kernel looks a bucket up by instance with a binary search: sorted by start.
            table.sort_by_key(|t: &BatchData| t.range[0]);
            write_changed(
                queue,
                &self.batch_tab,
                &mut self.last_table,
                bytemuck::cast_slice(&table),
            );
            // Phase 2 arguments follow phase 1's.
            let mut both = args.clone();
            both.extend_from_slice(&args);
            queue.write_buffer_counted(&self.args, 0, bytemuck::cast_slice(&both));
            if draws.iter().any(|d| !d.lods.is_empty()) {
                write_changed(
                    queue,
                    &self.proxy_args,
                    &mut self.last_proxy,
                    bytemuck::cast_slice(&proxy_args),
                );
            }
            if occlusion {
                self.ensure_hzb(device, size);
            }
            let (hw, hh, levels) = self.hzb.as_ref().map_or((1.0, 1.0, 1.0), |h| {
                (h.size.0 as f32, h.size.1 as f32, h.levels as f32)
            });
            let mode = |m: u32, base: u32| CullFrameData {
                planes: cull_frame.planes,
                view_proj: settings.view_proj.to_cols_array_2d(),
                params: [settings.max_distance, hw, hh, levels],
                counts: [total, k, m, base],
            };
            queue.write_buffer_counted(
                &self.frames[0],
                0,
                bytemuck::bytes_of(&mode(u32::from(occlusion), 0)),
            );
            queue.write_buffer_counted(&self.frames[1], 0, bytemuck::bytes_of(&mode(2, k * 5)));
        }
        Ok(Some(InstFrame {
            draws,
            total,
            live,
            gpu,
            occlusion,
            shadow_cull: gpu && first_instance && settings.shadow_cull && self.cull.is_some(),
        }))
    }

    /// Records the cull dispatch of `phase` (0, or 1 for the occlusion phase 2). `ts` writes the
    /// pass-boundary timestamps.
    pub(crate) fn record_cull(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        f: &InstFrame,
        phase: usize,
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) {
        let (Some(kernel), Some(scan), Some(scatter)) =
            (&self.cull, &self.cull_scan, &self.cull_scatter)
        else {
            return;
        };
        if self.cull_groups[phase].is_none() {
            let hzb = self
                .hzb
                .as_ref()
                .filter(|_| phase == 1)
                .map_or(&self.dummy_hzb, |h| &h.full);
            self.cull_groups[phase] = Some(kernel.bind_resources(
                device,
                &[
                    self.frames[phase].as_entire_binding(),
                    self.models.as_entire_binding(),
                    self.batch_tab.as_entire_binding(),
                    self.args.as_entire_binding(),
                    self.visible.as_entire_binding(),
                    self.state.as_entire_binding(),
                    wgpu::BindingResource::TextureView(hzb),
                    self.flags.as_entire_binding(),
                    self.sums.as_entire_binding(),
                ],
            ));
        }
        let Some(group) = self.cull_groups[phase].as_ref() else {
            return;
        };
        // One pass, three dispatches: flags, prefix sums, ordered scatter (ADR-0121).
        let groups = [f.total.div_ceil(INSTANCE_CULL_WORKGROUP), 1, 1];
        let mut pass = kernel.begin(encoder, group, ts);
        pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        scan.dispatch_in(&mut pass, group, [1, 1, 1]);
        scatter.dispatch_in(&mut pass, group, groups);
    }

    /// The draw group of shadow layer `layer` after [`Instancer::record_shadow_cull`].
    pub(crate) fn shadow_group(&self, layer: usize) -> Option<&wgpu::BindGroup> {
        self.sh.as_ref()?.groups.get(layer)
    }

    /// The indirect arguments of every shadow layer (layer `l`, bucket `k` at
    /// `l * ARGS_STRIDE + k * INDIRECT_ARGS_BYTES`).
    pub(crate) fn shadow_args(&self) -> Option<&wgpu::Buffer> {
        self.sh.as_ref().map(|s| &s.args)
    }

    /// Culls the instances against the frustum of each layer's `view_proj` (camera-relative, as
    /// the models are), one compute pass per layer with the same kernel as the camera cull: the
    /// layer's visible list and arguments land in its own slice of the shadow buffers. Returns
    /// `false` (draw everything) when the frame did not ask for it or the kernel is missing.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_shadow_cull(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layouts: &BindGroupLayouts,
        f: &InstFrame,
        vps: &[engine_render::Mat4],
        draw: &[bool],
        lods: &[Vec<Option<usize>>],
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        let (true, Some(kernel), Some(scan), Some(scatter)) = (
            f.shadow_cull,
            &self.cull,
            &self.cull_scan,
            &self.cull_scatter,
        ) else {
            return false;
        };
        let layers = vps.len() as u32;
        if layers == 0 {
            return false;
        }
        let stale = self
            .sh
            .as_ref()
            .is_none_or(|s| s.capacity != self.capacity || s.layers < layers);
        if stale {
            let layers = layers.max(self.sh.as_ref().map_or(0, |s| s.layers));
            let visible = storage(
                device,
                "shadow-visible",
                u64::from(layers) * u64::from(self.capacity) * 4,
                wgpu::BufferUsages::empty(),
            );
            let groups = (0..layers)
                .map(|l| {
                    let size = u64::from(self.capacity) * 4;
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("shadow-draw-group"),
                        layout: &layouts.instances,
                        entries: &[
                            wgpu::BindGroupEntry {
                                binding: 0,
                                resource: self.models.as_entire_binding(),
                            },
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &visible,
                                    offset: u64::from(l) * size,
                                    size: wgpu::BufferSize::new(size),
                                }),
                            },
                        ],
                    })
                })
                .collect();
            self.sh = Some(ShadowCull {
                capacity: self.capacity,
                layers,
                visible,
                args: storage(
                    device,
                    "shadow-args",
                    u64::from(layers) * ARGS_STRIDE,
                    wgpu::BufferUsages::INDIRECT,
                ),
                frames: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("shadow-cull-frames"),
                    size: FRAME_SLOTS * FRAME_STRIDE,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
                groups,
                cull_groups: HashMap::new(),
            });
        }
        let Some(sh) = self.sh.as_mut() else {
            return false;
        };
        let k = self.buckets;
        let slot0 = self.sh_frame_cursor;
        if u64::from(slot0 + layers) > FRAME_SLOTS {
            return false;
        }
        self.sh_frame_cursor += layers;
        let mut frames = vec![0u8; layers as usize * FRAME_STRIDE as usize];
        for (l, vp) in vps.iter().enumerate() {
            let data = CullFrameData {
                planes: InstanceCullFrame::new(vp, 0.0).planes,
                view_proj: [[0.0; 4]; 4],
                params: [0.0, 1.0, 1.0, 1.0],
                counts: [f.total, k, 0, 0],
            };
            let at = l * FRAME_STRIDE as usize;
            frames[at..at + std::mem::size_of::<CullFrameData>()]
                .copy_from_slice(bytemuck::bytes_of(&data));
        }
        queue.write_buffer_counted(&sh.frames, u64::from(slot0) * FRAME_STRIDE, &frames);
        let groups = [f.total.div_ceil(INSTANCE_CULL_WORKGROUP), 1, 1];
        for l in (0..u64::from(layers)).filter(|&l| draw.get(l as usize).copied().unwrap_or(true)) {
            // The bucket table with every instance count; the kernel overwrites the counts.
            encoder.copy_buffer_to_buffer(
                &self.args,
                0,
                &sh.args,
                l * ARGS_STRIDE,
                u64::from(k) * INDIRECT_ARGS_BYTES,
            );
            let key = (slot0 + l as u32, l as u32);
            if !sh.cull_groups.contains_key(&key) {
                let group =
                    kernel.bind_resources(
                        device,
                        &[
                            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &sh.frames,
                                offset: (u64::from(slot0) + l) * FRAME_STRIDE,
                                size: wgpu::BufferSize::new(
                                    std::mem::size_of::<CullFrameData>() as u64
                                ),
                            }),
                            self.models.as_entire_binding(),
                            self.batch_tab.as_entire_binding(),
                            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &sh.args,
                                offset: l * ARGS_STRIDE,
                                size: wgpu::BufferSize::new(ARGS_STRIDE),
                            }),
                            wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &sh.visible,
                                offset: l * u64::from(self.capacity) * 4,
                                size: wgpu::BufferSize::new(u64::from(self.capacity) * 4),
                            }),
                            self.state.as_entire_binding(),
                            wgpu::BindingResource::TextureView(&self.dummy_hzb),
                            self.flags.as_entire_binding(),
                            self.sums.as_entire_binding(),
                        ],
                    );
                sh.cull_groups.insert(key, group);
            }
            let Some(group) = sh.cull_groups.get(&key) else {
                continue;
            };
            {
                let mut pass = kernel.begin(encoder, group, None);
                pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
                scan.dispatch_in(&mut pass, group, [1, 1, 1]);
                scatter.dispatch_in(&mut pass, group, groups);
            }
            // Where the layer draws a proxy, the bucket's index range is the proxy's (the kernel
            // wrote only the instance count and the first instance).
            for (b, choice) in lods.get(l as usize).into_iter().flatten().enumerate() {
                let Some(slot) = choice.and_then(|c| f.draws[b].lods.get(c)).map(|d| d.0) else {
                    continue;
                };
                let from = (b * MAX_SHADOW_LODS + slot) as u64 * INDIRECT_ARGS_BYTES;
                let to = l * ARGS_STRIDE + b as u64 * INDIRECT_ARGS_BYTES;
                for field in [0, 8] {
                    encoder.copy_buffer_to_buffer(
                        &self.proxy_args,
                        from + field,
                        &sh.args,
                        to + field,
                        4,
                    );
                }
            }
        }
        true
    }

    /// Records the depth pyramid build from `depth`.
    pub(crate) fn record_pyramid(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
    ) {
        let (Some(h), Some(init), Some(down)) = (&self.hzb, &self.hzb_init, &self.hzb_down) else {
            return;
        };
        let groups = |w: u32, hh: u32| [w.div_ceil(8), hh.div_ceil(8), 1];
        let g0 = init.bind_resources(
            device,
            &[
                wgpu::BindingResource::TextureView(depth),
                wgpu::BindingResource::TextureView(&h.mips[0]),
            ],
        );
        init.dispatch(encoder, &g0, groups(h.size.0, h.size.1), None);
        for k in 1..h.levels {
            let g = down.bind_resources(
                device,
                &[
                    wgpu::BindingResource::TextureView(&h.mips[k as usize - 1]),
                    wgpu::BindingResource::TextureView(&h.mips[k as usize]),
                ],
            );
            let (w, hh) = ((h.size.0 >> k).max(1), (h.size.1 >> k).max(1));
            down.dispatch(encoder, &g, groups(w, hh), None);
        }
    }

    /// Copies the arguments of the frame's buckets for the asynchronous visible count.
    pub(crate) fn record_readback(&mut self, encoder: &mut wgpu::CommandEncoder, f: &InstFrame) {
        let len = u64::from(self.buckets) * INDIRECT_ARGS_BYTES * if f.occlusion { 2 } else { 1 };
        self.rb_slot = self.rb.encode_copy(encoder, &self.args, len);
    }

    pub(crate) fn start_readback(&mut self) {
        if let Some(slot) = self.rb_slot.take() {
            self.rb.start(slot);
        }
    }

    /// Collects a finished readback: instances drawn (sum of the instance counts).
    pub(crate) fn poll(&mut self) {
        if let Some(bytes) = self.rb.take() {
            let words = bytes.as_chunks::<4>().0;
            self.drawn = words
                .chunks(5)
                .filter_map(|c| c.get(1))
                .map(|w| u32::from_le_bytes(*w))
                .sum();
        }
    }

    /// Runs the cull kernel alone on one bucket and waits for the visible instances (tests and
    /// benchmarks; the frame path never waits).
    ///
    /// # Errors
    /// Fails when the kernel is unavailable or the readback fails.
    pub(crate) fn run_blocking(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layouts: &BindGroupLayouts,
        input: &InstanceCullInput,
    ) -> Result<Vec<bool>, RenderError> {
        let mut flags = vec![false; input.models.len()];
        for i in self
            .run_blocking_buckets(device, queue, layouts, input, 1)?
            .concat()
        {
            flags[i as usize] = true;
        }
        Ok(flags)
    }

    /// Like [`Instancer::run_blocking`] with the instances split into `buckets` consecutive
    /// buckets of unequal size (boundaries off the workgroup grid); returns each bucket's visible
    /// list as the kernel wrote it, instance indices in slot order.
    ///
    /// # Errors
    /// Fails when the kernel is unavailable or the readback fails.
    pub(crate) fn run_blocking_buckets(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layouts: &BindGroupLayouts,
        input: &InstanceCullInput,
        buckets: usize,
    ) -> Result<Vec<Vec<u32>>, RenderError> {
        let n = input.models.len();
        if n == 0 {
            return Ok(Vec::new());
        }
        let buckets = buckets.clamp(1, n);
        // Bucket b starts at b * n / buckets, nudged by 13 so the starts are not multiples of 64.
        let starts: Vec<usize> = (0..buckets)
            .map(|b| {
                if b == 0 {
                    0
                } else {
                    (b * n / buckets + 13).min(n - 1)
                }
            })
            .collect();
        let total =
            u32::try_from(n).map_err(|_| RenderError::Backend("too many instances".into()))?;
        self.reserve(device, layouts, total)?;
        let mats: Vec<[[f32; 4]; 4]> = input
            .models
            .iter()
            .map(engine_render::Mat4::to_cols_array_2d)
            .collect();
        queue.write_buffer_counted(&self.models, 0, bytemuck::cast_slice(&mats));
        let c = input.center;
        let end = |b: usize| starts.get(b + 1).copied().unwrap_or(n);
        let table: Vec<BatchData> = (0..buckets)
            .map(|b| BatchData {
                sphere: [c.x, c.y, c.z, input.radius],
                range: [starts[b] as u32, (end(b) - starts[b]) as u32, b as u32, 0],
            })
            .collect();
        queue.write_buffer_counted(&self.batch_tab, 0, bytemuck::cast_slice(&table));
        queue.write_buffer_counted(&self.args, 0, &vec![0u8; buckets * 20]);
        let frame = CullFrameData {
            planes: input.frame.planes,
            view_proj: engine_render::Mat4::IDENTITY.to_cols_array_2d(),
            params: [input.frame.max_distance, 1.0, 1.0, 1.0],
            counts: [total, buckets as u32, 0, 0],
        };
        queue.write_buffer_counted(&self.frames[0], 0, bytemuck::bytes_of(&frame));
        let f = InstFrame {
            draws: Vec::new(),
            total,
            live: total,
            gpu: true,
            occlusion: false,
            shadow_cull: false,
        };
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("instance-cull-blocking"),
        });
        self.record_cull(device, &mut encoder, &f, 0, None);
        let bytes = u64::from(total) * 4;
        let out = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instance-cull-readback"),
            size: bytes + buckets as u64 * 20,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_buffer_to_buffer(&self.visible, 0, &out, 0, bytes);
        encoder.copy_buffer_to_buffer(&self.args, 0, &out, bytes, buckets as u64 * 20);
        queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        out.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| RenderError::Backend(format!("poll: {e}")))?;
        rx.recv()
            .map_err(|e| RenderError::Backend(e.to_string()))?
            .map_err(|e| RenderError::Backend(e.to_string()))?;
        let data = out
            .slice(..)
            .get_mapped_range()
            .map_err(|e| RenderError::Backend(e.to_string()))?
            .to_vec();
        out.unmap();
        let words: Vec<u32> = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        Ok((0..buckets)
            .map(|b| {
                let count = (words[n + b * 5 + 1] as usize).min(end(b) - starts[b]);
                words[starts[b]..starts[b] + count].to_vec()
            })
            .collect())
    }

    /// Whether the kernel can run (compute capability and workgroup limits).
    pub(crate) fn gpu_available(&self) -> bool {
        self.cull.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rebase kernel returns, bit for bit, what `engine_render::rebase_model` returns, on
    /// translations and offsets of hundreds of metres whose low parts matter.
    #[test]
    fn the_rebase_kernel_matches_its_cpu_twin() {
        let mut seed = 0x9e37_79b9_u32;
        let mut unit = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0
        };
        let mut cases = Vec::new();
        for _ in 0..300 {
            let v3 = |s: f32, u: &mut dyn FnMut() -> f32| {
                glam::DVec3::new(f64::from(u() * s), f64::from(u() * s), f64::from(u() * s))
                    + glam::DVec3::new(0.1234567890123, 0.2345678901234, 0.3456789012345)
            };
            let rel = ModelOffset::new(v3(700.0, &mut unit));
            let off = ModelOffset::new(v3(900.0, &mut unit));
            let m = engine_render::Mat4::from_cols(
                glam::Vec4::new(unit(), unit(), unit(), rel.lo.x),
                glam::Vec4::new(unit(), unit(), unit(), rel.lo.y),
                glam::Vec4::new(unit(), unit(), unit(), rel.lo.z),
                rel.hi.extend(1.0),
            );
            cases.push((m, off));
        }
        let input: Vec<[f32; 4]> = cases
            .iter()
            .flat_map(|(m, o)| {
                [
                    o.hi.extend(1.0).to_array(),
                    o.lo.extend(0.0).to_array(),
                    m.x_axis.to_array(),
                    m.y_axis.to_array(),
                    m.z_axis.to_array(),
                    m.w_axis.to_array(),
                ]
            })
            .collect();
        let src = format!(
            "{}{}",
            include_str!("shaders/instance_rebase.wgsl")
                .split("// ---- kernel")
                .next()
                .unwrap_or_default(),
            "@group(0) @binding(0) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
  let b = id.x * 6u;
  if (b + 6u > arrayLength(&inp)) { return; }
  let r = rebase(mat4x4<f32>(inp[b + 2u], inp[b + 3u], inp[b + 4u], inp[b + 5u]), inp[b].xyz, inp[b + 1u].xyz, inp[b].w);
  out[b] = r[0]; out[b + 1u] = r[1]; out[b + 2u] = r[2]; out[b + 3u] = r[3];
}"
        );
        let mut ran = 0;
        for software in [false, true] {
            let Some((device, queue, name)) = crate::test_util::device(software) else {
                println!("SKIP instance_rebase ({software}): no adapter");
                continue;
            };
            let got = crate::cloud_shape::run_kernel(&device, &queue, &src, &input);
            let mut wrong = 0;
            for (k, (m, o)) in cases.iter().enumerate() {
                let want = rebase_model(m, *o);
                let g: Vec<[f32; 4]> = got[k * 6..k * 6 + 4].to_vec();
                let w = [want.x_axis, want.y_axis, want.z_axis, want.w_axis].map(|c| c.to_array());
                if g != w && wrong < 3 {
                    println!(
                        "case {k}: got {g:?}
 want {w:?}"
                    );
                }
                wrong += usize::from(g != w);
            }
            // And the twin is the f32 nearest the exact (f64) camera-relative translation.
            let off_by_one: usize = cases
                .iter()
                .map(|(m, o)| {
                    let lo = glam::DVec3::new(
                        f64::from(m.x_axis.w),
                        f64::from(m.y_axis.w),
                        f64::from(m.z_axis.w),
                    );
                    let exact =
                        m.w_axis.truncate().as_dvec3() + lo + o.hi.as_dvec3() + o.lo.as_dvec3();
                    let got = rebase_model(m, *o).w_axis.truncate();
                    (0..3).filter(|&k| got[k] != exact[k] as f32).count()
                })
                .sum();
            assert!(
                off_by_one <= 2,
                "{off_by_one} of 900 components not the nearest f32"
            );
            println!(
                "instance rebase on {name}: {wrong} of {} differ",
                cases.len()
            );
            assert_eq!(wrong, 0, "{name}");
            ran += 1;
        }
        println!("ran on {ran} adapters");
    }
}
