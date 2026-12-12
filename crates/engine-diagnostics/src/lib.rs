//! Logging, tracing spans, metrics and frame timing.
//!
//! Tier 0 crate. Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.

pub mod crash;
mod error;
mod frame_stats;
mod init;
mod layer;
pub mod memory;
mod settings;
mod snapshot;
pub mod spans;

pub use crash::{CrashConfig, install_crash_hook};
pub use error::DiagnosticsError;
pub use frame_stats::{FrameClock, FrameStats};
pub use init::{DiagnosticsConfig, init};
pub use layer::{FrameTimingHandle, FrameTimingLayer, SpanTiming, frame_timing_subscriber};
pub use settings::{SettingItem, SettingValue};
pub use snapshot::{Budget, DiagnosticsSnapshot, Histogram, PassClock};
pub use spans::{SpanLine, SpanProfiler, SpanRecord};
pub use tracing;
