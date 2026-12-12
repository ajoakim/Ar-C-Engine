//! Blocking compute programs without a window, for tools and tests (Phase 47, ADR-0062).
//!
//! A [`ComputeRunner`] owns a headless device. Tools such as the material lab run an
//! [`engine_render::ComputeProgram`] on it and read the result back; apps with a window keep using
//! the non-blocking `ComputeHost`. Nothing here names a GPU type.

use engine_render::{ProgramBuffer, ProgramPass, ProgramRun, RenderError};
use engine_render_wgpu::WgpuBackend;

/// A headless device that runs compute programs and waits for the result.
pub struct ComputeRunner {
    backend: WgpuBackend,
}

impl ComputeRunner {
    /// Open the best adapter (hardware first).
    ///
    /// # Errors
    /// No adapter, or the device could not be created.
    pub fn new() -> Result<Self, RenderError> {
        Ok(Self {
            backend: WgpuBackend::new_offscreen(16, 16)?,
        })
    }

    /// Open the software adapter only (WARP, lavapipe): what the tests use, so results never come
    /// from a hardware GPU.
    ///
    /// # Errors
    /// No software adapter, or the device could not be created.
    pub fn new_software() -> Result<Self, RenderError> {
        Ok(Self {
            backend: WgpuBackend::new_offscreen_software(16, 16)?,
        })
    }

    /// Adapter name and graphics API, for logs.
    pub fn adapter(&self) -> String {
        self.backend.adapter_summary()
    }

    /// Watches the `*.wgsl` files of `dirs` for edits (as `ARC_SHADER_RELOAD` does), scanning every
    /// `every_frames` calls of [`Self::poll_shader_reload`].
    pub fn watch_shaders(&mut self, dirs: &[std::path::PathBuf], every_frames: u32) {
        self.backend.watch_shaders(dirs, every_frames);
    }

    /// Applies shader edits found by the `ARC_SHADER_RELOAD` watcher (ADR-0057, ADR-0065): the
    /// program kernels swap on a valid edit and keep the old pipeline on an error. Counts one
    /// frame, so call it once per frame of the host loop; returns how many edited files were
    /// processed (the caller should run its programs again when it is not 0).
    pub fn poll_shader_reload(&mut self) -> usize {
        self.backend.poll_shader_reload()
    }

    /// Error lines of the latest failed shader edits (empty when all edits applied).
    pub fn shader_notes(&self) -> Vec<String> {
        use engine_render::RenderBackend;
        self.backend.shader_notes()
    }

    /// Whether programs binding up to `storage_buffers` storage buffers can run here.
    pub fn supports(&self, storage_buffers: u32) -> bool {
        self.backend.program_supported(storage_buffers)
    }

    /// Run the passes and return the buffers listed in `read`.
    ///
    /// # Errors
    /// Unsupported programs, invalid buffers or passes, or a device error.
    pub fn run(
        &mut self,
        bufs: &[ProgramBuffer<'_>],
        passes: &[ProgramPass],
        read: &[usize],
    ) -> Result<ProgramRun, RenderError> {
        self.backend.run_program(bufs, passes, read)
    }
}
