//! One height tile: `(T + 1)^2` int16 nodes, row-major (`j * (T + 1) + i`, `i` along the face x axis).

use crate::error::DatasetError;

/// Default tile intervals (257 x 257 nodes), ADR-0021 item 1.
pub const DEFAULT_TILE_INTERVALS: u32 = 256;

/// Smallest and largest supported tile intervals.
pub const MIN_TILE_INTERVALS: u32 = 4;
pub const MAX_TILE_INTERVALS: u32 = 256;

/// Checks that `intervals` is a power of two within the supported range.
pub fn validate_intervals(intervals: u32) -> Result<(), DatasetError> {
    if intervals.is_power_of_two() && (MIN_TILE_INTERVALS..=MAX_TILE_INTERVALS).contains(&intervals)
    {
        Ok(())
    } else {
        Err(DatasetError::Config(format!(
            "tile intervals {intervals} must be a power of two in {MIN_TILE_INTERVALS}..={MAX_TILE_INTERVALS}"
        )))
    }
}

/// Decoded height tile (metres, 1 m step).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    intervals: u32,
    data: Vec<i16>,
}

impl Tile {
    /// Builds a tile from `(intervals + 1)^2` nodes.
    pub fn new(intervals: u32, data: Vec<i16>) -> Result<Tile, DatasetError> {
        validate_intervals(intervals)?;
        let n = intervals as usize + 1;
        if data.len() != n * n {
            return Err(DatasetError::BadTile(format!(
                "expected {} nodes, got {}",
                n * n,
                data.len()
            )));
        }
        Ok(Tile { intervals, data })
    }

    /// A tile with every node equal to `value`.
    pub fn constant(intervals: u32, value: i16) -> Result<Tile, DatasetError> {
        validate_intervals(intervals)?;
        let n = intervals as usize + 1;
        Ok(Tile {
            intervals,
            data: vec![value; n * n],
        })
    }

    pub fn intervals(&self) -> u32 {
        self.intervals
    }

    /// Nodes per edge (`intervals + 1`).
    pub fn nodes(&self) -> usize {
        self.intervals as usize + 1
    }

    pub fn data(&self) -> &[i16] {
        &self.data
    }

    /// Node `(i, j)`, both in `0..=intervals`.
    pub fn get(&self, i: u32, j: u32) -> i16 {
        self.data[j as usize * self.nodes() + i as usize]
    }

    /// Minimum and maximum node value.
    pub fn min_max(&self) -> (i16, i16) {
        let mut lo = i16::MAX;
        let mut hi = i16::MIN;
        for &v in &self.data {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        (lo, hi)
    }

    /// Column `i` (all `j`), used by seam tests.
    pub fn column(&self, i: u32) -> Vec<i16> {
        (0..=self.intervals).map(|j| self.get(i, j)).collect()
    }

    /// Row `j` (all `i`).
    pub fn row(&self, j: u32) -> Vec<i16> {
        (0..=self.intervals).map(|i| self.get(i, j)).collect()
    }
}
