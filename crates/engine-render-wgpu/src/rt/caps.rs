//! Adapter capability probing for ray tracing.

/// Features a ray-query device asks for.
pub fn rt_features() -> wgpu::Features {
    wgpu::Features::EXPERIMENTAL_RAY_QUERY
}

/// What one adapter reports.
#[derive(Debug, Clone)]
pub struct AdapterRtReport {
    /// Adapter name.
    pub name: String,
    /// Backend (Vulkan, Dx12, ...).
    pub backend: String,
    /// Device type.
    pub device_type: String,
    /// Driver string.
    pub driver: String,
    /// `EXPERIMENTAL_RAY_QUERY` reported.
    pub ray_query: bool,
    /// `EXPERIMENTAL_RAY_TRACING_PIPELINES` reported.
    pub rt_pipelines: bool,
    /// `EXPERIMENTAL_RAY_HIT_VERTEX_RETURN` reported.
    pub hit_vertex_return: bool,
    /// Acceleration structure binding arrays.
    pub as_binding_array: bool,
    /// Extended BLAS vertex formats.
    pub extended_vertex_formats: bool,
    /// Timestamp queries.
    pub timestamps: bool,
    /// `max_blas_primitive_count`.
    pub max_blas_primitives: u32,
    /// `max_blas_geometry_count`.
    pub max_blas_geometries: u32,
    /// `max_tlas_instance_count`.
    pub max_tlas_instances: u32,
    /// `max_acceleration_structures_per_shader_stage`.
    pub max_as_per_stage: u32,
    /// Largest storage buffer binding.
    pub max_storage_buffer: u64,
}

/// Enumerate every adapter on every backend and report its ray-tracing capabilities.
pub fn probe_adapters() -> Vec<AdapterRtReport> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all()))
        .into_iter()
        .map(|a| {
            let i = a.get_info();
            let f = a.features();
            let l = a.limits();
            AdapterRtReport {
                name: i.name.clone(),
                backend: format!("{:?}", i.backend),
                device_type: format!("{:?}", i.device_type),
                driver: format!("{} {}", i.driver, i.driver_info),
                ray_query: f.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY),
                rt_pipelines: f.contains(wgpu::Features::EXPERIMENTAL_RAY_TRACING_PIPELINES),
                hit_vertex_return: f.contains(wgpu::Features::EXPERIMENTAL_RAY_HIT_VERTEX_RETURN),
                as_binding_array: f.contains(wgpu::Features::ACCELERATION_STRUCTURE_BINDING_ARRAY),
                extended_vertex_formats: f
                    .contains(wgpu::Features::EXTENDED_ACCELERATION_STRUCTURE_VERTEX_FORMATS),
                timestamps: f.contains(wgpu::Features::TIMESTAMP_QUERY),
                max_blas_primitives: l.max_blas_primitive_count,
                max_blas_geometries: l.max_blas_geometry_count,
                max_tlas_instances: l.max_tlas_instance_count,
                max_as_per_stage: l.max_acceleration_structures_per_shader_stage,
                max_storage_buffer: u64::from(l.max_storage_buffer_binding_size),
            }
        })
        .collect()
}
