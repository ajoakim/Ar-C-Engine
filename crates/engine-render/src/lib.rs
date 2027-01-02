//! Backend-agnostic render scene, extraction, render graph and backend trait. Contains no GPU API types.
//!
//! Tier 3 crate. Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.

mod anti_tile;
mod ao;
mod atmosphere;
mod atmosphere_ref;
mod backend;
mod bounce;
mod camera;
mod cluster;
mod compute;
mod detail;
mod dfg;
mod dof;
mod error;
mod fog;
mod grade;
mod graph;
mod handles;
mod histogram;
mod ibl;
mod instancing;
mod light;
mod lighting;
mod local_shadow;
mod material;
mod null;
mod oit;
mod pbr;
mod post;
mod probe;
mod program;
mod promotion;
mod residency;
mod resources;
mod scene;
mod shadow;
mod shafts;
mod ssr;
mod taa;
mod text;
mod tile_array;
mod tile_payload;
mod water;
mod wind;

pub use anti_tile::{HexTile, hex_offset, hex_tile, macro_gain, macro_mask};
pub use ao::{
    AO_MAX_DENOISE, AO_SLICES, AO_STEPS, AoFrame, AoSettings, DepthImage, ao_factor,
    bilateral_pixel, gtao_pixel, linear_depth,
};
pub use atmosphere::{
    AtmosphereSettings, CLOUD_SHADOW_AMBIENT_DIM, CLOUD_SHADOW_FLOOR, CLOUD_SHADOW_RES, CloudMap,
    CloudQuality, CloudSettings, MULTISCATTER_SIZE, MoonSettings, TRANSMITTANCE_SIZE, alto_density,
    cloud_shadow_ambient, cloud_shadow_basis, cloud_shadow_edge, cloud_shadow_transmit,
    cloud_shadow_uv, cumulus_density, cumulus_shear, distance_to_top, medium, transmittance_params,
    transmittance_to_top, transmittance_uv,
};
pub use atmosphere_ref::{
    AtmosphereTables, IRR_STEPS, MS_DIRS, MS_STEPS, SKYVIEW_SIZE, SKYVIEW_STEPS, SunLight,
    TRANS_STEPS, distance_to_ground, ms_lookup, multiscatter_table, sky_irradiance, skyview_mu,
    skyview_table, sun_visibility, transmittance_lookup, transmittance_table,
};
pub use backend::{
    BackendTimings, BufferDesc, BufferUsage, DrawCommand, FramePacket, GpuPassTimings,
    MAX_BUFFER_BYTES, MAX_DRAWS_PER_FRAME, PassPacket, PassTimeList, PipelineDesc,
    REVERSE_Z_CLEAR_DEPTH, RenderBackend, RenderTarget, ShaderId, VertexLayout, VertexPosColor,
    VertexPosNormalUv, VertexPosNormalUvMorph, VertexPosNormalUvMorphColor, encode_indices,
    encode_lit_morph_color_vertices, encode_lit_morph_vertices, encode_lit_vertices,
    encode_vertices, pack_snorm16_normal, validate_indices,
};
pub use bounce::{BounceBox, BounceLight, BounceScene, bake_bounce_volume};
pub use camera::Camera;
pub use cluster::{
    ClusterFrame, ClusterLists, ClusterSettings, MAX_CLUSTERS, MAX_PER_CLUSTER, assign_lights,
    cluster_bounds, cluster_cell_of, cluster_slice, sphere_touches,
};
pub use compute::{
    BOUND_PAD_M, CORE_KERNEL_PARITY, CULL_PARITY, CULL_WORKGROUP, ComputePath, ComputeWorkload,
    CullBound, CullFrame, CullInput, CullWorkload, GpuCapabilities, HORIZON_SLACK, KernelParityRow,
    ParityReport, Tolerance, compare_field, cull_all_cpu, cull_visible, run_with_fallback,
};
pub use detail::{
    DETAIL_RELIEF_M, DETAIL_STEP, detail_fade, detail_gain, detail_height, detail_slope,
};
pub use dfg::dfg;
pub use dof::{DOF_DISC, DOF_MAX_RADIUS_PX, DOF_TAPS, DepthOfField};
pub use error::RenderError;
pub use fog::{
    FogLayer, FogSample, FogSettings, MAX_FOG_LAYERS, fog_integrate_ray, fog_scatter,
    henyey_greenstein,
};
pub use glam::{Mat3, Mat4, Quat};
pub use grade::{
    ColorLut, GradeSettings, MAX_LUT_SIZE, MIN_LUT_SIZE, filmic_channel, grain_hash, grain_noise,
    linear_to_srgb, neutral_rgb, srgb_to_linear, vignette_factor,
};
pub use graph::{
    BACKBUFFER, CompiledGraph, DEPTH, GraphError, Lifetime, MAIN_PASS, PassDesc, PipelineSet,
    RenderGraph, ResourceDesc, ResourceFormat, SizeClass, TransientSlot,
};
pub use handles::{BufferId, IndexBufferHandle, MeshHandle, MeshIndices, PipelineId, TextureId};
pub use histogram::{
    HIST_BINS, HIST_BLACK, HIST_GRID_MAX, HIST_HIGH_PERCENTILE, HIST_LOW_PERCENTILE, HIST_MAX_EV,
    HIST_MIN_EV, HIST_MIN_LIT, build_histogram, histogram_bin, histogram_mean_luminance, luminance,
    sample_grid, sample_pixel,
};
pub use ibl::{
    Environment, IBL_BYTES, IBL_LEVEL_OFFSET, IBL_LEVEL_RES, IBL_LEVELS, IBL_TEXELS, IBL_WORDS,
    IblFrame, IblSettings, SkyGradient, oct_decode, oct_encode,
};
pub use instancing::{
    ExtractedBatch, INSTANCE_CULL_WORKGROUP, InstanceBatch, InstanceCullFrame, InstanceCullInput,
    InstanceCullWorkload, InstanceModelCache, InstanceSettings, InstanceTransform,
    MAX_INSTANCE_BATCHES, MAX_SHADOW_LODS, ModelOffset, ShadowLod, bounding_sphere, cull_instances,
    extract_instances, instance_visible, rebase_model,
};
pub use light::{
    ExtractedLight, Light, LightKind, MAX_LIGHTS, MAX_POOL_LIGHTS, attenuation, extract_lights,
    light_irradiance, spot_factor,
};
pub use lighting::LightingFrame;
pub use local_shadow::{
    LOCAL_SHADOW_NEAR, LocalShadowCache, LocalShadowFrame, LocalShadowSettings, LocalShadowSlot,
    MAX_LOCAL_SHADOWED, MAX_LOCAL_TILES, build_local_shadow_frame, build_local_shadow_frame_cached,
    importance, point_face, select_shadowed_lights, tile_matrix,
};
pub use material::SurfaceCracks;
pub use material::{
    DirectionalLight, DistanceFog, MAX_MATERIALS, MAX_TEXTURE_DIMENSION, Material, MaterialId,
    MaterialTable, TextureDesc, fog_factor,
};
pub use null::NullBackend;
pub use oit::{
    OIT_DEPTH_SCALE, OitFragment, OitSettings, oit_accumulate, oit_composite, oit_resolve,
    oit_weight, over_sorted,
};
pub use pbr::{
    ENV_GROUND, ENV_SKY, MIN_ROUGHNESS, POM_MIN_COS, POM_STEPS, PbrLight, PbrMap, PbrMaterialDesc,
    PbrSurface, alpha_test_passes, coat_transmission, environment, parallax_uv, pbr_light,
    pbr_shade, pbr_shade_ibl, two_sided_normal,
};
pub use post::{
    AutoExposure, GlarePsf, PostSettings, RayTracingSettings, Tonemap, aces_channel, grade_rgb,
    metered_luminance, reinhard_channel, tonemap_rgb,
};
pub use probe::{
    MAX_PROBES, Occluder, ProbeFrame, ProbeSettings, ProbeSh, ProbeVolume, bake_probe_volume,
};
pub use program::{
    ComputeProgram, ProgramBinding, ProgramBuffer, ProgramPass, ProgramRun, ProgramTiming,
    ResidentStats,
};
pub use promotion::{
    ComputeHost, DEFAULT_BATCH, DEFAULT_SUBMIT_BYTES, FenceId, FenceState, PackScatterSpec, Polled,
    PromotionQueue, PromotionStats, ScatterSpec, StageBudget, Take, pack_scatter_cpu,
};
pub use residency::{Granted, SlotConfig, SlotDenied, SlotId, SlotTable};
pub use resources::{BufferInfo, ResourceTable, TextureInfo, validate_texture_data};
pub use scene::{DrawItem, RenderItem, RenderScene, extract};
pub use shadow::{
    CameraFrustum, Cascade, CascadeAnchor, ContactShadowSettings, MAX_CASCADES, ShadowCache,
    ShadowFrame, ShadowSettings, anchor_cascade, build_shadow_frame, build_shadow_frame_cached,
    cascade_at, cascade_splits, fit_cascade, light_basis, shadow_lod_choice,
};
pub use shafts::{LightShafts, SHAFT_SAMPLES, ShaftFrame};
pub use ssr::{
    SSR_MAX_STEPS, SSR_REFINE, SSR_STRIDE_PX, ScreenSpaceReflections, SsrFrame, pack_surface,
    unpack_surface,
};
pub use taa::{
    DrawMotion, HistoryKey, HistoryTracker, MAX_JITTER_PHASES, MIN_RENDER_SCALE, TaaSettings,
    halton, jitter_clip, jitter_pixels, taa_resolve,
};
pub use text::{
    ADVANCE, ATLAS_CELL, ATLAS_COLS, ATLAS_ROWS, GLYPH_H, GLYPH_W, GlyphQuad, Label, LabelAlign,
    LabelAnchor, LabelSize, MAX_SCALE, TextBatch, TextRun, atlas_bytes, atlas_code, glyph,
    layout_labels, project_to_pixels, rasterize_rgba8, text_width,
};
pub use tile_array::{
    TILE_SIZE_NOTE, TileArray, TileArrayDesc, TileOutput, choose_tile_output, edge_aligned_uv,
};
pub use tile_payload::{
    Quant, TILE_DECODE_WORKGROUP, TILE_HEADER_BYTES, TILE_MAGIC, TILE_MAX_NODES, TILE_MIN_NODES,
    TILE_PAYLOAD_VERSION, TileDecodeWorkload, TileHeader, TileMode, TilePayloadError, data_bytes,
    decode_tile_payload, encode_tile_payload, parse_tile_payload, tile_decode_tolerance,
};
pub use water::{
    WaterSettings, WaterTap, refraction_offset_px, water_footprint, water_hit, water_normal,
    water_normal_at, water_shade,
};
pub use wind::{WIND_DIR, WIND_PERIOD_S, WindSettings, wind_offset, wind_weight, wind_weight_low};
