//! wgpu render backend. The only crate allowed to depend on wgpu.
//!
//! Tier 4 crate. Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.
//! No other crate may depend on wgpu.

mod ao;
mod atmo_compute;
mod backend;
mod caps;
mod compute;
mod denoise;
mod exposure_hist;
mod finish;
mod fog;
mod frame_graph;
mod gpu_timing;
mod instancing;
mod lighting;
mod oit;
#[cfg(feature = "egui-overlay")]
mod overlay;
mod pipeline;
mod post;
mod present;
pub mod rt;
mod shadow;
mod taa;
mod target;

pub use backend::WgpuBackend;
pub use caps::CapPolicy;
pub use compute::CullRun;
#[cfg(feature = "egui-overlay")]
pub use overlay::OverlayData;
pub use pipeline::DRAW_UNIFORM_STRIDE;
pub use post::PostTimings;
pub use present::{
    FrameLatency, PresentConfig, PresentInfo, PresentModeSetting, PresentParseError, Resolved,
    resolve_present_mode,
};
