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
    .union(wgpu::Features::SUBGROUP)
    .union(wgpu::Features::TEXTURE_COMPRESSION_BC)
    .union(wgpu::Features::TEXTURE_COMPRESSION_ASTC);

/// Optional features to request at device creation (the ray tracing set is added separately by
/// the opt-in rt path).
pub(crate) fn requested_features(adapter: &wgpu::Adapter, policy: CapPolicy) -> wgpu::Features {
    match policy {
        CapPolicy::Negotiate => {
            (adapter.features() & OPTIONAL)
                | (adapter.features() & wgpu::Features::FLOAT32_BLENDABLE)
        }
        CapPolicy::None => wgpu::Features::empty(),
    }
}

/// Everything `request_device` is given.
pub(crate) struct DeviceRequest {
    pub(crate) features: wgpu::Features,
    pub(crate) limits: wgpu::Limits,
    pub(crate) experimental: wgpu::ExperimentalFeatures,
    /// Whether the experimental ray tracing device is requested.
    pub(crate) rt_active: Option<wgpu::ExperimentalFeatures>,
}

/// Optional features and limits for one device, ray tracing included. `CapPolicy::None` never
/// opens the ray tracing device, so `ARC_GPU_CAPS=none` is all-off even with `ARC_RT=1`.
pub(crate) fn device_request(
    adapter: &wgpu::Adapter,
    policy: CapPolicy,
    want_rt: bool,
) -> DeviceRequest {
    let want_rt = want_rt && policy == CapPolicy::Negotiate;
    let rt_token = crate::rt::experimental_token()
        .filter(|_| want_rt && adapter.features().contains(crate::rt::rt_features()));
    let mut features = requested_features(adapter, policy);
    let mut limits = wgpu::Limits::default();
    let mut experimental = wgpu::ExperimentalFeatures::disabled();
    if let Some(token) = rt_token {
        features |= crate::rt::rt_features();
        let l = adapter.limits();
        limits.max_blas_primitive_count = l.max_blas_primitive_count;
        limits.max_blas_geometry_count = l.max_blas_geometry_count;
        limits.max_tlas_instance_count = l.max_tlas_instance_count;
        limits.max_acceleration_structures_per_shader_stage =
            l.max_acceleration_structures_per_shader_stage.min(1);
        experimental = token;
    } else if want_rt {
        tracing::warn!(
            "ray tracing requested but unavailable (feature `raytracing` off or adapter lacks ray query): raster path"
        );
    }
    DeviceRequest {
        features,
        limits,
        experimental,
        rt_active: rt_token,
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
        // WARP can report a non-Cpu device type, so also match the known software names.
        software: info.device_type == wgpu::DeviceType::Cpu || {
            let n = info.name.to_lowercase();
            ["basic render", "warp", "llvmpipe", "swiftshader"]
                .iter()
                .any(|s| n.contains(s))
        },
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
        texture_bc: features.contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
        texture_astc: features.contains(wgpu::Features::TEXTURE_COMPRESSION_ASTC),
        storage_rgba8: adapter
            .get_texture_format_features(wgpu::TextureFormat::Rgba8Unorm)
            .allowed_usages
            .contains(wgpu::TextureUsages::STORAGE_BINDING),
        max_workgroup_size_x: limits.max_compute_workgroup_size_x,
        max_invocations_per_workgroup: limits.max_compute_invocations_per_workgroup,
        max_storage_buffer_binding: limits.max_storage_buffer_binding_size,
        max_storage_buffers_per_stage: limits.max_storage_buffers_per_shader_stage,
    }
}
