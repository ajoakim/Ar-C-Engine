//! Headless backend that validates and records frames.

use std::collections::VecDeque;

use crate::backend::{BufferDesc, FramePacket, PipelineDesc, RenderBackend};
use crate::error::RenderError;
use crate::handles::{BufferId, PipelineId, TextureId};
use crate::material::TextureDesc;
use crate::resources::ResourceTable;

/// Headless backend for tests; keeps a bounded history of submitted frames.
#[derive(Debug)]
pub struct NullBackend {
    table: ResourceTable,
    frames: VecDeque<FramePacket>,
    submitted: u64,
    instances: (usize, usize),
    lights: Vec<crate::light::ExtractedLight>,
    shadows: Option<crate::shadow::ShadowFrame>,
    lighting: crate::lighting::LightingFrame,
    transparent: Vec<crate::backend::DrawCommand>,
    motion: Vec<crate::taa::DrawMotion>,
    size: (u32, u32),
    host: HostSlot,
}

/// The optional fake compute host (no `Debug` on the trait object).
#[derive(Default)]
struct HostSlot(Option<Box<dyn crate::promotion::ComputeHost>>);

impl std::fmt::Debug for HostSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "HostSlot(host)"
        } else {
            "HostSlot(none)"
        })
    }
}

impl NullBackend {
    /// Maximum retained frames.
    pub const MAX_RECORDED_FRAMES: usize = 256;

    /// New backend with a 1280x720 surface.
    pub fn new() -> Self {
        Self::with_size(1280, 720)
    }

    /// New backend with the given surface size.
    pub fn with_size(w: u32, h: u32) -> Self {
        Self {
            table: ResourceTable::new(),
            frames: VecDeque::new(),
            submitted: 0,
            instances: (0, 0),
            lights: Vec::new(),
            shadows: None,
            lighting: crate::lighting::LightingFrame::default(),
            transparent: Vec::new(),
            motion: Vec::new(),
            size: (w, h),
            host: HostSlot(None),
        }
    }

    /// Installs a compute host (a fake in tests of streaming stages); without one the null
    /// backend has no compute, like `ARC_GPU_CAPS=none`.
    pub fn set_compute_host(&mut self, host: Box<dyn crate::promotion::ComputeHost>) {
        self.host = HostSlot(Some(host));
    }

    /// Retained frames, oldest first.
    pub fn frames(&self) -> Vec<&FramePacket> {
        self.frames.iter().collect()
    }

    /// Most recent frame.
    pub fn last_frame(&self) -> Option<&FramePacket> {
        self.frames.back()
    }

    /// Total accepted submits.
    pub fn submitted_count(&self) -> u64 {
        self.submitted
    }

    /// Buckets and instances of the last `set_instances` call.
    pub fn instance_counts(&self) -> (usize, usize) {
        self.instances
    }

    /// Lights of the last `set_lights` call.
    pub fn lights(&self) -> &[crate::light::ExtractedLight] {
        &self.lights
    }

    /// Moving draws of the last `set_motion` call.
    pub fn motion(&self) -> &[crate::taa::DrawMotion] {
        &self.motion
    }

    /// Transparent draws of the last `set_transparent` call.
    pub fn transparent(&self) -> &[crate::backend::DrawCommand] {
        &self.transparent
    }

    /// Lighting frame of the last `set_lighting` call.
    pub fn lighting(&self) -> &crate::lighting::LightingFrame {
        &self.lighting
    }

    /// Shadow frame of the last `set_shadows` call.
    pub fn shadows(&self) -> Option<&crate::shadow::ShadowFrame> {
        self.shadows.as_ref()
    }

    /// Live buffers.
    pub fn buffer_count(&self) -> usize {
        self.table.buffer_count()
    }

    /// Live sampled textures.
    pub fn texture_count(&self) -> usize {
        self.table.texture_count()
    }

    /// Live pipelines.
    pub fn pipeline_count(&self) -> usize {
        self.table.pipeline_count()
    }
}

impl Default for NullBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderBackend for NullBackend {
    fn compute_host(&mut self) -> Option<&mut dyn crate::promotion::ComputeHost> {
        match self.host.0.as_mut() {
            Some(h) => Some(&mut **h),
            None => None,
        }
    }

    fn create_buffer(&mut self, desc: &BufferDesc, data: &[u8]) -> Result<BufferId, RenderError> {
        self.table.alloc_buffer(desc, data)
    }

    fn destroy_buffer(&mut self, id: BufferId) -> Result<(), RenderError> {
        self.table.remove_buffer(id).map(|_| ())
    }

    fn create_texture(
        &mut self,
        desc: &TextureDesc,
        rgba8: &[u8],
    ) -> Result<TextureId, RenderError> {
        self.table.alloc_texture(desc, rgba8)
    }

    fn create_pbr_material(
        &mut self,
        desc: &crate::PbrMaterialDesc<'_>,
    ) -> Result<TextureId, RenderError> {
        desc.validate()?;
        self.table.alloc_texture(
            &TextureDesc {
                label: desc.label,
                width: desc.base.width,
                height: desc.base.height,
            },
            desc.base.rgba8,
        )
    }

    fn destroy_texture(&mut self, id: TextureId) -> Result<(), RenderError> {
        self.table.remove_texture(id).map(|_| ())
    }

    fn create_pipeline(&mut self, desc: &PipelineDesc) -> Result<PipelineId, RenderError> {
        self.table.alloc_pipeline(desc)
    }

    fn set_instances(
        &mut self,
        batches: &[crate::ExtractedBatch],
        _settings: &crate::InstanceSettings,
    ) {
        self.instances = (batches.len(), batches.iter().map(|b| b.models.len()).sum());
    }

    fn set_shadows(&mut self, shadows: Option<&crate::shadow::ShadowFrame>) {
        self.shadows = shadows.cloned();
    }

    fn set_lights(&mut self, lights: &[crate::light::ExtractedLight]) {
        self.lights = lights.to_vec();
    }

    fn set_motion(&mut self, motion: &[crate::taa::DrawMotion]) {
        self.motion = motion.to_vec();
    }

    fn set_transparent(
        &mut self,
        draws: &[crate::backend::DrawCommand],
        _settings: &crate::oit::OitSettings,
    ) {
        self.transparent = draws.to_vec();
    }

    fn set_lighting(&mut self, lighting: &crate::lighting::LightingFrame) {
        self.lighting = lighting.clone();
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.size = (width, height);
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn submit(&mut self, packet: &FramePacket) -> Result<(), RenderError> {
        self.table.validate_packet(packet)?;
        tracing::trace!(
            frame = packet.frame_index,
            passes = packet.passes.len(),
            "null submit"
        );
        if self.frames.len() >= Self::MAX_RECORDED_FRAMES {
            self.frames.pop_front();
        }
        self.frames.push_back(packet.clone());
        self.submitted += 1;
        Ok(())
    }
}
