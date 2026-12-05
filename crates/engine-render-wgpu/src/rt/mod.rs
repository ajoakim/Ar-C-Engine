//! Experimental hardware ray tracing support (ADR-0029).
//!
//! Generic acceleration-structure and ray-query facilities only: nothing here knows about
//! planets. The code always compiles (so lints and the software CI path cover it), but a device
//! can only be opened with ray query enabled when the crate is built with the `raytracing`
//! cargo feature, which is the only place `unsafe` is allowed (wgpu's opt-in token). Without the
//! feature, [`ray_tracing_available`] is false and every ray tracing request falls back to the
//! raster path.

mod caps;
#[cfg(test)]
mod gpu_tests;
mod morph;
#[cfg(feature = "raytracing")]
mod optin;
mod scene;
mod trace;

pub use caps::{AdapterRtReport, probe_adapters, rt_features};
pub use scene::RtStats;
pub(crate) use scene::{RtScene, casts};
pub(crate) use trace::{REFL_FORMAT, RtTrace, VIS_FORMAT};

/// The wgpu opt-in token for experimental features, only when built with `raytracing`.
pub(crate) fn experimental_token() -> Option<wgpu::ExperimentalFeatures> {
    #[cfg(feature = "raytracing")]
    {
        Some(optin::experimental_token())
    }
    #[cfg(not(feature = "raytracing"))]
    {
        None
    }
}

/// True when this build can open a ray-query device at all.
pub fn ray_tracing_available() -> bool {
    experimental_token().is_some()
}

/// `ARC_RT=1`: the user asked for the experimental ray tracing device.
pub fn ray_tracing_requested() -> bool {
    std::env::var("ARC_RT").is_ok_and(|v| v == "1")
}

/// True when a ray-query device will be opened: requested via `ARC_RT=1`, built with
/// `raytracing`, and a non-software ray-query adapter exists. Ignores surface support, so a
/// windowed run can still fall back (the backend then warns).
pub fn ray_tracing_device_expected() -> bool {
    ray_tracing_requested() && ray_tracing_available() && {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        pick_adapter(&instance).is_some()
    }
}

/// Pick the best ray-query adapter: a non-software adapter that reports ray query, Vulkan first
/// (override with `ARC_RT_BACKEND=dx12|vulkan`).
pub(crate) fn pick_adapter(instance: &wgpu::Instance) -> Option<wgpu::Adapter> {
    let want = std::env::var("ARC_RT_BACKEND")
        .ok()
        .map(|v| v.to_ascii_lowercase());
    let mut best: Option<(u32, wgpu::Adapter)> = None;
    for a in pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all())) {
        let info = a.get_info();
        if !a.features().contains(rt_features()) || info.device_type == wgpu::DeviceType::Cpu {
            continue;
        }
        let name = format!("{:?}", info.backend).to_ascii_lowercase();
        let mut score = match info.device_type {
            wgpu::DeviceType::DiscreteGpu => 10,
            wgpu::DeviceType::IntegratedGpu => 5,
            _ => 1,
        };
        match want.as_deref() {
            Some(w) if name.starts_with(w) => score += 100,
            None if info.backend == wgpu::Backend::Vulkan => score += 3,
            _ => {}
        }
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, a));
        }
    }
    best.map(|(_, a)| a)
}
