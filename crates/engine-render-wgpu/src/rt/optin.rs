//! The one place in the crate that is allowed to use `unsafe` (ADR-0029).
//!
//! wgpu 30 gates `Features::EXPERIMENTAL_*` behind `ExperimentalFeatures::enabled()`, an
//! `unsafe fn` whose contract is "you acknowledge that these APIs may contain bugs that cause UB
//! through otherwise safe code". There is no safe way to opt in. The token is only ever requested
//! when the caller asked for ray tracing AND the adapter reports the feature.
#![allow(unsafe_code)]

/// Token that lets the device descriptor request experimental features.
pub(crate) fn experimental_token() -> wgpu::ExperimentalFeatures {
    // SAFETY: wgpu's contract only asks the caller to accept that experimental features may hit
    // bugs inside wgpu and to report them. The spike accepts that; it is opt-in, native-only and
    // off by default, and no pointer or memory invariant of ours depends on it.
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}
