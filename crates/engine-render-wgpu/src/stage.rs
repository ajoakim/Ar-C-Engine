//! Fences and the vertex scatter kernel of the streaming stage (Phase 32, ADR-0047).
//!
//! A fence is `Queue::on_submitted_work_done` writing an atomic flag; `fence_state` calls
//! `Device::poll(Poll)` and reads the flag, so no call here waits for the GPU.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use engine_render::{FenceId, FenceState, PackScatterSpec, RenderError, ScatterSpec};

use crate::compute::{Binding, BufferPool, KernelCache};
use crate::program::err;

const SHADER: &str = include_str!("shaders/vertex_scatter.wgsl");
const PACK_SHADER: &str = include_str!("shaders/vertex_pack_scatter.wgsl");
/// Timing and kernel name of the pack-scatter dispatch.
pub(crate) const PACK_NAME: &str = "vertex_pack_scatter";
/// Timing and kernel name of the scatter dispatch.
pub(crate) const SCATTER_NAME: &str = "vertex_scatter";

const PENDING: u8 = 0;
const DONE: u8 = 1;

/// Fence table of the stage.
#[derive(Default)]
pub(crate) struct StageState {
    next: u64,
    fences: HashMap<u64, Arc<AtomicU8>>,
    lost: Arc<AtomicU8>,
}

impl StageState {
    /// A fence signalled when everything submitted so far finished on the GPU.
    pub(crate) fn fence(&mut self, queue: &wgpu::Queue) -> FenceId {
        self.next += 1;
        let flag = Arc::new(AtomicU8::new(PENDING));
        let f = flag.clone();
        queue.on_submitted_work_done(move || f.store(DONE, Ordering::Release));
        self.fences.insert(self.next, flag);
        FenceId(self.next)
    }

    /// Marks the device lost (set from the device-lost callback).
    pub(crate) fn lost_flag(&self) -> Arc<AtomicU8> {
        self.lost.clone()
    }

    /// Polls without waiting. A finished fence is forgotten.
    pub(crate) fn state(&mut self, device: &wgpu::Device, id: FenceId) -> FenceState {
        if self.lost.load(Ordering::Acquire) != 0 {
            return FenceState::Lost;
        }
        let _ = device.poll(wgpu::PollType::Poll);
        match self.fences.get(&id.0) {
            None => FenceState::Failed,
            Some(f) if f.load(Ordering::Acquire) == DONE => {
                self.fences.remove(&id.0);
                FenceState::Ready
            }
            Some(_) => FenceState::Pending,
        }
    }
}

/// Compiles the pipelines of `programs` and the scatter kernel without dispatching anything.
pub(crate) fn prewarm(
    device: &wgpu::Device,
    kernels: &mut KernelCache,
    programs: &[&'static engine_render::ComputeProgram],
) {
    for p in programs {
        let bindings: Vec<Binding> = p
            .bindings
            .iter()
            .map(|b| match b {
                engine_render::ProgramBinding::ReadOnly => Binding::StorageRead,
                engine_render::ProgramBinding::ReadWrite => Binding::StorageReadWrite,
            })
            .collect();
        kernels.get_entry(device, p.name, p.wgsl, p.entry, &bindings);
    }
    kernels.get(
        device,
        SCATTER_NAME,
        SHADER,
        &[
            Binding::StorageRead,
            Binding::StorageRead,
            Binding::StorageReadWrite,
        ],
    );
    kernels.get(device, PACK_NAME, PACK_SHADER, &SCATTER_BINDINGS);
}

const SCATTER_BINDINGS: [Binding; 3] = [
    Binding::StorageRead,
    Binding::StorageRead,
    Binding::StorageReadWrite,
];

/// Records and submits one pack-scatter dispatch from the packed tile `src` into `dst`. Never
/// waits.
pub(crate) fn scatter_pack(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &mut BufferPool,
    kernels: &mut KernelCache,
    src: &wgpu::Buffer,
    dst: &wgpu::Buffer,
    spec: PackScatterSpec,
) -> Result<(), RenderError> {
    if spec.cells == 0 || spec.tile < 2 {
        return Err(err(
            "pack scatter needs cells and a tile of at least 2 texels",
        ));
    }
    let n1 = u64::from(spec.cells) + 1;
    let dst_end = ((n1 * n1 - 1) * u64::from(spec.dst_stride) + u64::from(spec.dst_offset) + 1) * 4;
    let src_end = (u64::from(spec.src_offset) + u64::from(spec.tile) * u64::from(spec.tile)) * 4;
    if dst_end > dst.size() || src_end > src.size() {
        return Err(err("pack scatter range exceeds a buffer"));
    }
    let kernel = kernels.get(device, PACK_NAME, PACK_SHADER, &SCATTER_BINDINGS);
    let params = pool.acquire(
        device,
        "pack-scatter-params",
        20,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let p = [
        spec.cells,
        spec.tile,
        spec.src_offset,
        spec.dst_stride,
        spec.dst_offset,
    ];
    queue.write_buffer(&params, 0, bytemuck::cast_slice(&p));
    let group = kernel.bind(device, &[&params, src, dst]);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("pack-scatter"),
    });
    kernel.dispatch(&mut enc, &group, [spec.count().div_ceil(64), 1, 1], None);
    queue.submit(Some(enc.finish()));
    pool.release(params);
    Ok(())
}

/// Records and submits one scatter dispatch from `src` into `dst`. Never waits.
pub(crate) fn scatter(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pool: &mut BufferPool,
    kernels: &mut KernelCache,
    src: &wgpu::Buffer,
    dst: &wgpu::Buffer,
    spec: ScatterSpec,
) -> Result<(), RenderError> {
    let words = |stride: u32, offset: u32| {
        u64::from(spec.count.saturating_sub(1)) * u64::from(stride)
            + u64::from(offset)
            + u64::from(spec.comps)
    };
    if spec.count == 0 || spec.comps == 0 || spec.comps > 4 {
        return Err(err("vertex scatter needs 1 to 4 components and a count"));
    }
    if words(spec.dst_stride, spec.dst_offset) * 4 > dst.size()
        || words(spec.src_stride, spec.src_offset) * 4 > src.size()
    {
        return Err(err("vertex scatter range exceeds a buffer"));
    }
    let kernel = kernels.get(
        device,
        SCATTER_NAME,
        SHADER,
        &[
            Binding::StorageRead,
            Binding::StorageRead,
            Binding::StorageReadWrite,
        ],
    );
    let params = pool.acquire(
        device,
        "scatter-params",
        24,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let p = [
        spec.count,
        spec.comps,
        spec.dst_stride,
        spec.dst_offset,
        spec.src_stride,
        spec.src_offset,
    ];
    queue.write_buffer(&params, 0, bytemuck::cast_slice(&p));
    let group = kernel.bind(device, &[&params, src, dst]);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("scatter"),
    });
    kernel.dispatch(&mut enc, &group, [spec.count.div_ceil(64), 1, 1], None);
    queue.submit(Some(enc.finish()));
    pool.release(params);
    Ok(())
}
