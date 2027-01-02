//! Planetary extension core (cube-sphere topology, terrain LOD). Nothing in the engine depends on it.
//!
//! Extension crate (tier 6). Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.
//! Engine crates under crates/ must never depend on this crate.

pub mod face;
pub mod patch_id;

pub use face::{Edge, Face, FaceBasis};
pub use patch_id::{MAX_LEVEL, PatchId, PatchIdError};
pub mod adjacency;
pub use adjacency::{Neighbor, neighbor, neighbor_children};
pub mod mapping;
pub use mapping::{
    equal_angle_t, face_of_dir, is_valid_cells_per_edge, lattice_dir, locate, patch_center_dir,
    patch_corner_dirs, vertex_dir,
};
pub mod basins;
pub mod boulders;
pub mod cell_payload;
pub mod craters;
pub mod gpu_cell;
pub mod gpu_colour;
pub mod gpu_detail;
pub mod gpu_parity;
pub mod hex;
pub mod lineae;
pub mod lod;
pub mod mesh;
pub mod morph;
pub use cell_payload::{
    CELL_HEADER_LEN, CELL_PAYLOAD_MAGIC, CELL_PAYLOAD_VERSION, CELL_PAYLOAD_VERSION_V5,
    CELL_PAYLOAD_VERSION_V6, CELL_PAYLOAD_VERSION_V7, CELL_PAYLOAD_VERSION_V8,
    CELL_PAYLOAD_VERSION_V9, CELL_VERTEX_BYTES, CELL_VERTEX_BYTES_V5, CELL_VERTEX_BYTES_V6,
    CELL_VERTEX_BYTES_V7, CELL_VERTEX_BYTES_V8, CELL_VERTEX_BYTES_V9, PayloadError,
    decode_cell_payload, encode_cell_payload, encode_cell_payload_v3, encode_cell_payload_v8,
};
pub use mesh::{
    PatchMesh, ROCK_SLOPE_HI, ROCK_SLOPE_HI_V3, ROCK_SLOPE_LO, ROCK_SLOPE_LO_V3, SKIRT_MARGIN,
    border_normal_at, border_positions_f64, build_patch, build_patch_cancellable, climate_column,
    climate_moisture, grid_indices, index_count, ramp_row, ramp_value, ramp_value_v3, skirt_depth,
    vertex_count, vertex_position_f64,
};
pub mod topology;
pub use hex::HexSphere;
pub use topology::{CellMesh, IndexVariant, Piece, Topology, cube::CubeSphere};
pub mod heights;
pub use heights::{
    CUBIC_DEVIATION, DETAIL_DEFAULT_CAP_M, DatasetHeights, DatasetSource, DatasetStats,
    DetailConfig, HeightProvider, IMAGE_DEEP_FILL, LocalBound, SHORE_FIELD_MAX, SHORE_FIELD_WATER,
    SurfaceClass, SurfaceSample, VertexColour, WaterBound, depth_tint, level_offset, ocean_ramp,
    shore_field, water_colour,
};
pub mod profile;
pub use profile::{Archetype, AtmosphereLevel, PlanetProfile};
pub mod terrain;
pub use terrain::{
    BASE_LAYER, BaseLayer, DETAIL_LAYER, DetailLayer, LAYER_VERSION, LayerSeeds, MASK_LAYER,
    MaskLayer, PlanetTerrain, RIDGE_LAYER, RIDGE_LAYER_VERSION, RidgeLayer, Surface, TerrainError,
    TerrainParams, TerrainSample, base_at, compose, compose_v2, detail_at, mask_at, ridge_at,
};
pub mod system;
pub use system::{Body, BodyKind, Elements, Orbit, StarSystem, SystemClock};
