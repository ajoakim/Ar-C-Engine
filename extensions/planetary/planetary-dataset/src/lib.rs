//! Dataset pyramid for dataset-backed planets (ADR-0021, plan 14-01).
//!
//! A pyramid is a quadtree of square int16 height tiles on the six cube faces, addressed by the
//! planetary-core `PatchId`. Tile `(face, t, x, y)` holds `(T + 1) x (T + 1)` vertex-registered
//! nodes (`T` intervals, a power of two, 256 by default); node `(i, j)` sits on the global lattice
//! point `(x * T + i, y * T + j)` of lattice size `T << t`, i.e. exactly at
//! `planetary_core::vertex_dir(id, T, i, j)`. Edge nodes are therefore shared bit for bit between
//! neighbouring tiles and across face edges.
//!
//! Everything in this crate is on the deterministic path of ADR-0008: only `+ - * /`, `floor`,
//! `sqrt` and integer arithmetic. There is no latitude/longitude here; the bake tool reprojects
//! geographic rasters into this layout offline (`planetary-bake`).
//!
//! Layout on disk: `index.bin` (see [`Index`]) and `tiles.pack` (concatenated tile payloads, see
//! [`codec`]). Plan 14-03 adds an optional colour sidecar beside them (`colour.idx`, `colour.pack`,
//! `colour_water.idx`, `colour_water.pack`, see [`colour`]): RGB8 tiles on the same lattice, written
//! by `planetary-bake bake-colour` without touching the height files.

pub mod build;
pub mod cache;
pub mod codec;
pub mod colour;
pub mod error;
pub mod index;
pub mod interp;
pub mod quant;
pub mod reader;
pub mod sparse;
pub mod tile;
pub mod water;

pub use build::{BuildConfig, TileSource, build_pyramid, tile_from_fn, write_pyramid_dir};
pub use codec::{decode_tile, encode_tile};
pub use colour::{
    COLOUR_INDEX_FILE, COLOUR_PACK_FILE, COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE,
    ColourBuildConfig, ColourIndex, ColourLayer, ColourTile, ColourTileSource, LayeredColourSource,
    write_colour_dir, write_colour_files, write_colour_layers,
};
pub use error::DatasetError;
pub use index::{Index, IndexEntry, IndexHeader};
pub use quant::{decode_quant_tile, encode_quant_tile, quant_payloads};
pub use reader::{ByteSource, Dataset, DatasetStats, HeightProvider};
pub use tile::{DEFAULT_TILE_INTERVALS, Tile};
pub use water::{WATER_INDEX_FILE, WATER_PACK_FILE, WaterLayer};

/// Index file name inside a dataset directory.
pub const INDEX_FILE: &str = "index.bin";
/// Pack file name inside a dataset directory.
pub const PACK_FILE: &str = "tiles.pack";
