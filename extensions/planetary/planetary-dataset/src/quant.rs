//! The dataset arm of the quantised tile payload (ADR-0044): writes the GPU-decodable payload
//! (`engine_sdk::encode_tile_payload`) from baked tiles, next to the LZ4 codec in `codec.rs`.
//! Nothing here touches the pack, the index or their goldens: the new payload is produced on
//! demand from the decoded tile, and a pack that carries it is future work (ADR-0044).
//!
//! Heights are whole metres in an `i16`, so base = tile minimum and scale = 1 is exact: the
//! quantised payload round-trips every dataset tile losslessly (range at most 65535 steps).

use engine_sdk::{Quant, decode_tile_payload, encode_tile_payload};
use planetary_core::PatchId;

use crate::codec::FLAG_ABSENT;
use crate::error::DatasetError;
use crate::reader::Dataset;
use crate::tile::Tile;

fn bad(e: impl std::fmt::Display) -> DatasetError {
    DatasetError::BadTile(format!("quantised payload: {e}"))
}

/// Encodes `tile` as a quantised payload; `prefer_delta` uses the row-delta layout when every
/// step fits a signed byte (falls back to absolute otherwise).
///
/// # Errors
/// Fails only on an invalid tile size.
pub fn encode_quant_tile(tile: &Tile, prefer_delta: bool) -> Result<Vec<u8>, DatasetError> {
    let (lo, _) = tile.min_max();
    let samples: Vec<f32> = tile.data().iter().map(|&v| f32::from(v)).collect();
    let quant = Quant::Fixed {
        base: f32::from(lo),
        scale: 1.0,
    };
    encode_tile_payload(&samples, tile.nodes() as u32, quant, prefer_delta).map_err(bad)
}

/// CPU decode of a quantised payload back to a tile (the exact inverse of [`encode_quant_tile`]).
///
/// # Errors
/// Fails on a malformed payload or a size that is not a valid tile.
pub fn decode_quant_tile(bytes: &[u8]) -> Result<Tile, DatasetError> {
    let samples = decode_tile_payload(bytes).map_err(bad)?;
    let n = (samples.len() as f64).sqrt() as u32;
    Tile::new(n - 1, samples.iter().map(|&v| v as i16).collect())
}

/// Quantised payloads of every present tile of `dataset`, keyed by the raw patch id: the
/// "write the new payload from existing baked tiles" operation. The dataset is only read.
pub fn quant_payloads(dataset: &Dataset, prefer_delta: bool) -> Vec<(u64, Vec<u8>)> {
    dataset
        .index()
        .entries()
        .iter()
        .filter(|e| e.flags & FLAG_ABSENT == 0)
        .filter_map(|e| {
            let id = PatchId::from_raw(e.raw).ok()?;
            let tile = dataset.tile(id)?;
            Some((e.raw, encode_quant_tile(&tile, prefer_delta).ok()?))
        })
        .collect()
}
