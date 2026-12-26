//! GPU side of the Phase 26 lighting features: the light pool, the cluster lists, the extension
//! uniform and the buffers the lit shader reads through the frame bind group (ADR-0038).

use std::sync::Arc;

use engine_render::{ExtractedLight, LightKind, MAX_PER_CLUSTER, MAX_POOL_LIGHTS};

use crate::compute::{Binding, Kernel, KernelCache};
use crate::pipeline::LightGpu;

pub(crate) const SHADER_CLUSTER: &str = include_str!("shaders/cluster_cull.wgsl");
/// u32 per cluster in the list buffer: the count and `MAX_PER_CLUSTER` indices.
pub(crate) const CLUSTER_STRIDE: u64 = MAX_PER_CLUSTER as u64 + 1;
/// Largest list buffer (the largest grid).
pub(crate) const CLUSTER_BYTES: u64 = engine_render::MAX_CLUSTERS as u64 * CLUSTER_STRIDE * 4;
pub(crate) const POOL_BYTES: u64 = MAX_POOL_LIGHTS as u64 * 64;
pub(crate) const EXT_BYTES: u64 = 272;
/// Most shadow atlas tiles (four point lights of six faces).
pub(crate) const MAX_LOCAL_TILES: u64 = 24;
/// Most probes of a volume.
pub(crate) const MAX_PROBES: u64 = 8192;

/// Shader mode: the old uniform loop (at most 16 lights).
pub(crate) const MODE_UNIFORM: u32 = 0;
/// Shader mode: loop over the storage pool (the clustering fallback).
pub(crate) const MODE_POOL: u32 = 1;
/// Shader mode: read the per-cluster lists.
pub(crate) const MODE_CLUSTER: u32 = 2;

/// Extension uniform of the lit shader and the cluster kernel (group 0, binding 7).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct ExtUniform {
    /// x mode, y pool light count, z directional lights at the pool front, w probes on.
    pub mode: [u32; 4],
    /// Grid x, y, z and the most lights per cluster.
    pub grid: [u32; 4],
    /// tan x, tan y, near, ln(far / near).
    pub view: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub fwd: [f32; 4],
    /// x shadowed slots on, y 1 / tile resolution, z depth bias in texels, w strength.
    pub local: [f32; 4],
    /// Pool index of the light of each shadow slot (`u32::MAX` none).
    pub slot_light: [u32; 4],
    /// First atlas tile of each slot.
    pub slot_tile: [u32; 4],
    /// Probe volume origin (camera-relative) and spacing.
    pub probe_origin: [f32; 4],
    pub probe_dims: [u32; 4],
    /// x probe strength, y image-based lighting intensity (0 = off), z probe fade distance (0 =
    /// the volume replaces the ambient).
    pub probe_params: [f32; 4],
    /// x normal bias in texels, y tile resolution.
    pub local2: [f32; 4],
    /// Per shadow slot: near, far, tan half angle, first tile.
    pub slot0: [f32; 4],
    pub slot1: [f32; 4],
    pub slot2: [f32; 4],
    pub slot3: [f32; 4],
}

impl ExtUniform {
    pub(crate) fn empty() -> Self {
        let mut u = <Self as bytemuck::Zeroable>::zeroed();
        u.slot_light = [u32::MAX; 4];
        u
    }

    /// Fill the cluster fields and switch to the clustered mode.
    pub(crate) fn set_cluster(&mut self, cf: &engine_render::ClusterFrame) {
        let g = cf.settings.grid;
        self.mode[0] = MODE_CLUSTER;
        self.grid = [g[0], g[1], g[2], MAX_PER_CLUSTER as u32];
        self.view = [cf.tan_x, cf.tan_y, cf.near, cf.log_range()];
        self.right = [cf.right.x, cf.right.y, cf.right.z, 0.0];
        self.up = [cf.up.x, cf.up.y, cf.up.z, 0.0];
        self.fwd = [cf.forward.x, cf.forward.y, cf.forward.z, 0.0];
    }
}

/// Pool order: directional lights first (always looped), then the local lights. Also returns the
/// pool index of every input light.
pub(crate) fn pool_order(lights: &[ExtractedLight]) -> (Vec<ExtractedLight>, usize, Vec<u32>) {
    let mut out: Vec<ExtractedLight> = Vec::with_capacity(lights.len());
    let mut to_pool = vec![0u32; lights.len()];
    for want_dir in [true, false] {
        for (i, l) in lights.iter().enumerate() {
            if (l.kind == LightKind::Directional) == want_dir {
                to_pool[i] = out.len() as u32;
                out.push(*l);
            }
        }
    }
    let n_dir = lights
        .iter()
        .filter(|l| l.kind == LightKind::Directional)
        .count();
    (out, n_dir, to_pool)
}

pub(crate) fn light_gpu(l: &ExtractedLight) -> LightGpu {
    LightGpu {
        pos_kind: [l.position.x, l.position.y, l.position.z, l.kind.id() as f32],
        dir_range: [l.direction.x, l.direction.y, l.direction.z, l.range],
        color: [l.color[0], l.color[1], l.color[2], 0.0],
        cone: [l.cos_inner, l.cos_outer, 0.0, 0.0],
    }
}

/// The fixed-size buffers behind frame bindings 5 to 9.
pub(crate) struct LightingBuffers {
    pub pool: wgpu::Buffer,
    pub cluster: wgpu::Buffer,
    pub ext: wgpu::Buffer,
    pub local_vp: wgpu::Buffer,
    pub probes: wgpu::Buffer,
    pub ibl: wgpu::Buffer,
}

impl LightingBuffers {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let storage = |label, size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        Self {
            pool: storage("light-pool", POOL_BYTES),
            cluster: storage("cluster-lists", CLUSTER_BYTES),
            ext: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lighting-ext"),
                size: EXT_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            local_vp: storage("local-shadow-vp", MAX_LOCAL_TILES * 64),
            probes: storage("probe-volume", MAX_PROBES * 64),
            ibl: storage("ibl-environment", engine_render::IBL_BYTES),
        }
    }
}

/// The cluster-cull compute pipeline and its bind group.
pub(crate) struct ClusterCuller {
    kernel: Arc<Kernel>,
    group: wgpu::BindGroup,
}

impl ClusterCuller {
    pub(crate) fn new(
        device: &wgpu::Device,
        cache: &mut KernelCache,
        buffers: &LightingBuffers,
    ) -> Self {
        let kernel = cache.get(
            device,
            "cluster-cull",
            SHADER_CLUSTER,
            &[
                Binding::Uniform,
                Binding::StorageRead,
                Binding::StorageReadWrite,
            ],
        );
        let group = kernel.bind(device, &[&buffers.ext, &buffers.pool, &buffers.cluster]);
        Self { kernel, group }
    }

    /// Records the dispatch for `cells` clusters (the uniform and the pool are already written).
    pub(crate) fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        cells: u32,
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) {
        self.kernel
            .dispatch(encoder, &self.group, [cells.div_ceil(64), 1, 1], ts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ext_uniform_matches_the_shader_size() {
        assert_eq!(std::mem::size_of::<ExtUniform>() as u64, EXT_BYTES);
        assert_eq!(std::mem::size_of::<LightGpu>(), 64);
    }
}
