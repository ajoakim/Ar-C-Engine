//! Public SDK facade for applications and extensions.
//!
//! Tier 5 crate. Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.
//!
//! Apps implement [`App`] and never name GPU or windowing crates.

// SdkError wraps the large EngineError; errors are cold-path (consistent with engine-core).
#![allow(clippy::result_large_err)]

mod actions;
mod app;
mod compute_runner;
mod console;
mod error;
mod load;
#[cfg(feature = "egui-overlay")]
mod overlay;
mod profile;
mod report;
mod run;
mod runtime;

pub use actions::{
    ActionDef, ActionError, ActionMap, AxisSource, Binding, Chord, Context, PadAxis, PadButton,
    PadEvent,
};
pub use app::{App, AppControl, FrameTimings, Resources, SceneState, StartupInfo};
pub use compute_runner::ComputeRunner;
pub use console::Console;
pub use engine_assets::{
    AssetClass, AssetError, AssetGraph, AssetId, AssetRegistry, ClassBudget, Handle, Lifetime,
    ManagedAssets, ResidencyManager, ResidencyState,
};
pub use engine_core::{
    Engine, EngineConfig, EngineError, EnginePhase, FrameTime, Module, ModuleConfig, ModuleError,
    ScriptedClock, TimeSource, Timeline, TimelineConfig,
};
pub use engine_core::{EventCursor, EventQueue, Events, UpdateStage};
pub use engine_core::{VarDef, VarError, VarValue, Vars};
pub use engine_diagnostics::{
    Budget, DiagnosticsSnapshot, FrameStats, Histogram, PassClock, SettingItem, SettingValue,
    tracing,
};
pub use engine_diagnostics::{
    CrashConfig, SpanLine, SpanProfiler, install_crash_hook, memory, spans,
};
pub use engine_jobs::{
    CancelToken, JobCounter, JobError, JobHandle, JobStats, JobStatus, JobSystem, Priority,
};
pub use engine_math::{DQuat, DVec3, FrameId, FrameRegistry, MathError, Vec3, WorldPos};
pub use engine_platform::{EventStats, enable_event_stats, take_event_stats};
pub use engine_platform::{InputEvent, KeyCode, MouseButton, WindowConfig};
/// Deterministic procedural generation (re-export of `engine-procedural`).
pub use engine_procedural as procedural;
pub use engine_render::{
    ADVANCE, GLYPH_H, GLYPH_W, GlyphQuad, Label, LabelAlign, LabelAnchor, LabelSize, TextBatch,
    TextRun, glyph, layout_labels, rasterize_rgba8, text_width,
};
pub use engine_render::{
    AoSettings, BounceBox, BounceLight, BounceScene, ColorLut, DepthOfField, DrawMotion,
    GradeSettings, LightShafts, MAX_PROBES, Occluder, OitSettings, ProbeSettings, ProbeVolume,
    ScreenSpaceReflections, TaaSettings, WindSettings, bake_bounce_volume, bake_probe_volume,
};
pub use engine_render::{
    AtmosphereSettings, AtmosphereTables, AutoExposure, Camera, CloudMap, CloudQuality,
    CloudSettings, DirectionalLight, DistanceFog, FogLayer, FogSettings, IndexBufferHandle,
    MAX_DRAWS_PER_FRAME, MAX_TEXTURE_DIMENSION, Mat3, Mat4, Material, MaterialId, MaterialTable,
    MeshHandle, MoonSettings, NullBackend, PostSettings, Quat, RayTracingSettings, RenderBackend,
    RenderError, RenderItem, SurfaceCracks, TextureId, Tonemap, VertexLayout, VertexPosColor,
    VertexPosNormalUv, VertexPosNormalUvMorph, VertexPosNormalUvMorphColor, fog_factor,
    pack_snorm16_normal,
};
pub use engine_render::{
    BOUND_PAD_M, BackendTimings, CullBound, CullFrame, GpuCapabilities, GpuPassTimings,
    PassTimeList, cull_visible,
};
pub use engine_render::{
    BufferId, CORE_KERNEL_PARITY, ComputeHost, DEFAULT_BATCH, DEFAULT_SUBMIT_BYTES, FenceId,
    FenceState, KernelParityRow, PackScatterSpec, PromotionQueue, PromotionStats, ScatterSpec,
    StageBudget, pack_scatter_cpu,
};
pub use engine_render::{
    ClusterFrame, ClusterSettings, ContactShadowSettings, ExtractedLight, InstanceBatch,
    InstanceSettings, InstanceTransform, Light, LightKind, LocalShadowSettings, MAX_CASCADES,
    MAX_INSTANCE_BATCHES, MAX_LIGHTS, MAX_POOL_LIGHTS, MAX_SHADOW_LODS, ShadowFrame, ShadowLod,
    ShadowSettings, assign_lights, bounding_sphere, light_irradiance,
};
pub use engine_render::{
    ComputePath, ComputeWorkload, ParityReport, Tolerance, compare_field, run_with_fallback,
};
pub use engine_render::{
    ComputeProgram, ProgramBinding, ProgramBuffer, ProgramPass, ProgramRun, ProgramTiming,
    ResidentStats,
};
pub use engine_render::{
    ENV_GROUND, ENV_SKY, MIN_ROUGHNESS, PbrLight, PbrMap, PbrMaterialDesc, PbrSurface,
    coat_transmission, environment, pbr_light, pbr_shade,
};
pub use engine_render::{Environment, IblFrame, IblSettings, SkyGradient, pbr_shade_ibl};
pub use engine_render::{HexTile, dfg, hex_offset, hex_tile};
pub use engine_render::{
    Quant, SlotConfig, SlotDenied, SlotId, SlotTable, TILE_PAYLOAD_VERSION, TileHeader, TileMode,
    TilePayloadError, decode_tile_payload, encode_tile_payload, parse_tile_payload,
};
pub use engine_render::{
    TILE_SIZE_NOTE, TileArray, TileArrayDesc, TileOutput, choose_tile_output, edge_aligned_uv,
};
pub use engine_render::{WaterSettings, WaterTap, water_shade};
/// Generic asynchronous streaming (re-export of `engine-streaming`).
pub use engine_streaming as streaming;
pub use engine_world::{
    EntityId, EntityMeta, SceneError, Transform, World, WorldError, WorldTransform, load_scene,
    load_scene_checked, save_scene,
};
pub use error::SdkError;
pub use load::{LoadJob, LoadProgress, Loaded, loading_labels, show_loading};
#[cfg(feature = "egui-overlay")]
pub use overlay::OverlayHost;
pub use profile::{FrameProfiler, Stat};
pub use report::gpu_report;
pub use run::{
    AppConfig, FrameLatency, PresentConfig, PresentInfo, PresentModeSetting,
    ray_tracing_device_expected, run_app,
};
pub use runtime::Runtime;
pub use uuid::Uuid;

/// Convenient glob import for apps.
pub mod prelude {
    pub use crate::{
        App, AppConfig, AppControl, Camera, DQuat, DVec3, DirectionalLight, InputEvent, KeyCode,
        Material, MaterialId, Quat, RenderItem, Resources, SceneState, SdkError, Transform, Vec3,
        VertexPosColor, VertexPosNormalUv, WorldPos, run_app,
    };
}

/// Current UTC time as Unix seconds (0 for a clock before 1970). The one wall-clock read an app
/// needs for a real-time sky; kept here so the planetary crates themselves stay clock-free.
pub fn unix_time_seconds() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}
