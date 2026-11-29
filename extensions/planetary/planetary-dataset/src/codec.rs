//! Tile payload codec: horizontal delta predictor, byte-plane shuffle, pure-Rust LZ4 block.
//!
//! Raw layout before LZ4: all high bytes of the wrapped deltas, then all low bytes. A delta is
//! `v[i,j] - v[i-1,j]`; the first node of a row is predicted by the first node of the row above
//! (zero for the first row). A tile whose nodes are all equal stores no payload (flag
//! [`FLAG_CONSTANT`], the value is the index `min`).

use crate::error::DatasetError;
use crate::index::IndexEntry;
use crate::tile::Tile;

/// Tile has a single value (`min == max`), no payload bytes.
pub const FLAG_CONSTANT: u8 = 1;
/// Tile has no payload in this pack (sparse pyramid, plan 14-05): the index keeps its minimum,
/// maximum and mip error so every bound stays sound, and a reader serves the position from the
/// nearest ancestor tile that is present.
pub const FLAG_ABSENT: u8 = 2;

fn raw_len(intervals: u32) -> usize {
    let n = intervals as usize + 1;
    n * n * 2
}

fn predictor(data: &[i16], n: usize, i: usize, j: usize) -> i16 {
    if i > 0 {
        data[j * n + i - 1]
    } else if j > 0 {
        data[(j - 1) * n]
    } else {
        0
    }
}

/// Encodes `tile`; returns `(flags, payload)`. The payload is empty for constant tiles.
pub fn encode_tile(tile: &Tile) -> (u8, Vec<u8>) {
    let (lo, hi) = tile.min_max();
    if lo == hi {
        return (FLAG_CONSTANT, Vec::new());
    }
    let n = tile.nodes();
    let count = n * n;
    let mut raw = vec![0u8; count * 2];
    let data = tile.data();
    for j in 0..n {
        for i in 0..n {
            let d = data[j * n + i].wrapping_sub(predictor(data, n, i, j)) as u16;
            raw[j * n + i] = (d >> 8) as u8;
            raw[count + j * n + i] = (d & 0xff) as u8;
        }
    }
    (0, lz4_flex::block::compress(&raw))
}

/// Decodes the payload of `entry` (see [`encode_tile`]).
pub fn decode_tile(
    intervals: u32,
    entry: &IndexEntry,
    payload: &[u8],
) -> Result<Tile, DatasetError> {
    if entry.flags & FLAG_CONSTANT != 0 {
        return Tile::constant(intervals, entry.min);
    }
    let want = raw_len(intervals);
    let raw = lz4_flex::block::decompress(payload, want)
        .map_err(|e| DatasetError::BadTile(format!("lz4: {e}")))?;
    if raw.len() != want {
        return Err(DatasetError::BadTile(format!(
            "decoded {} bytes, expected {want}",
            raw.len()
        )));
    }
    let n = intervals as usize + 1;
    let count = n * n;
    let mut data = vec![0i16; count];
    for j in 0..n {
        for i in 0..n {
            let d = (u16::from(raw[j * n + i]) << 8) | u16::from(raw[count + j * n + i]);
            let pred = predictor(&data, n, i, j);
            data[j * n + i] = pred.wrapping_add(d as i16);
        }
    }
    Tile::new(intervals, data)
}
