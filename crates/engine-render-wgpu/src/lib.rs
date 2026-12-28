//! wgpu render backend. The only crate allowed to depend on wgpu.
//!
//! Tier 4 crate. Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.
//! No other crate may depend on wgpu.

#[cfg(test)]
mod anti_tile;
mod ao;
mod atmo_compute;
mod backend;
mod caps;
#[cfg(test)]
mod cloud_shadow;
#[cfg(test)]
mod cloud_shape;
mod compute;
mod denoise;
#[cfg(test)]
mod detail;
mod exposure_hist;
mod finish;
mod fog;
mod frame_counters;
mod frame_graph;
mod gpu_timing;
mod instancing;
mod lighting;
mod oit;
#[cfg(feature = "egui-overlay")]
mod overlay;
mod pbr_tex;
mod pipeline;
mod post;
mod present;
mod program;
pub mod rt;
mod shader_reload;
mod shadow;
mod shafts;
mod ssr;
mod stage;
mod taa;
mod target;
#[cfg(test)]
mod test_util;
mod text_pass;
mod tile_array;
mod tile_decode;
mod water;
#[cfg(test)]
mod wind;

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
pub use program::DEFAULT_RESIDENT_BUDGET;
pub use tile_decode::{
    CPU_TIMER_NOTICE, DEFAULT_ARRAY_SLOTS, KernelTiming, TILE_DECODE_DISPATCH, TileDecodeRun,
    TileStoreConfig, TileStoreStats, TileUploadReport,
};
