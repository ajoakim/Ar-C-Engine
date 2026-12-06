//! The one place that decides which optional wgpu features the device asks for and reports what
//! it got (CAP-01). Every optional feature has a fallback in `GpuCapabilities::fallbacks`; the
//! default path never requires one, so a device opened with [`CapPolicy::None`] runs everything.

use engine_render::GpuCapabilities;

/// Which optional features the device requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CapPolicy {
    /// Request every optional feature the adapter offers (default).
    #[default]
    Negotiate,
    /// Request none: the all-off set every fallback is tested with.
    None,
}

impl CapPolicy {
    /// `ARC_GPU_CAPS=none` forces the all-off set; anything else negotiates.
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var("ARC_GPU_CAPS") {
            Ok(v) if v.eq_ignore_ascii_case("none") => Self::None,
            _ => Self::Negotiate,
        }
    }
}

/// Optional features the engine can use; each is requested only when the adapter has it.
const OPTIONAL: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY
    .union(wgpu::Features::INDIRECT_FIRST_INSTANCE)
    .union(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT)
    .union(wgpu::Features::SUBGROUP);

/// Optional features to request at device creation (the ray tracing set is added separately by
/// the opt-in rt path).
pub(crate) fn requested_features(adapter: &wgpu::Adapter, policy: CapPolicy) -> wgpu::Features {
    match policy {
        CapPolicy::Negotiate => adapter.features() & OPTIONAL,
        CapPolicy::None => wgpu::Features::empty(),
    }
}

/// Reads what the opened device can do (the features it was created with, not what the adapter
/// could offer).
pub(crate) fn negotiate(adapter: &wgpu::Adapter, device: &wgpu::Device) -> GpuCapabilities {
    let down = adapter.get_downlevel_capabilities();
    let limits = device.limits();
    let features = device.features();
    let info = adapter.get_info();
    GpuCapabilities {
        backend: format!("{:?}", info.backend),
        adapter: info.name.clone(),
        software: info.device_type == wgpu::DeviceType::Cpu,
        compute: down.flags.contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
            && limits.max_compute_workgroup_size_x > 0
            && limits.max_storage_buffers_per_shader_stage > 0,
        indirect: down
            .flags
            .contains(wgpu::DownlevelFlags::INDIRECT_EXECUTION),
        timestamp_query: features.contains(wgpu::Features::TIMESTAMP_QUERY),
        indirect_first_instance: features.contains(wgpu::Features::INDIRECT_FIRST_INSTANCE),
        multi_draw_indirect: features.contains(wgpu::Features::MULTI_DRAW_INDIRECT_COUNT),
        subgroups: features.contains(wgpu::Features::SUBGROUP),
        ray_query: features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY),
        max_workgroup_size_x: limits.max_compute_workgroup_size_x,
        max_invocations_per_workgroup: limits.max_compute_invocations_per_workgroup,
        max_storage_buffer_binding: limits.max_storage_buffer_binding_size,
        max_storage_buffers_per_stage: limits.max_storage_buffers_per_shader_stage,
    }
}
