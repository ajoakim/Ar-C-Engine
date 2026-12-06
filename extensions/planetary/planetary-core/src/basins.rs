//! Seeded dry-basin layer for desert worlds (Phase 20, ARCH-02).
//!
//! Basins are wide, shallow depressions on a jittered 3D lattice (same scheme as `craters`): a flat
//! floor out to 60 per cent of the basin radius, then a smoothstep rise to the surrounding terrain,
//! so there are no cliffs. Only `+ - * /` and `sqrt` are used, so results are bit-identical on
//! every platform. Heights scale with the planet radius; the layer only ever lowers the terrain.

use engine_sdk::DVec3;
use engine_sdk::procedural::{splitmix64, unit_f64};

/// Lattice cell edge (unit-sphere chord units).
const CELL: f64 = 0.5;
/// Probability that a cell holds a basin.
const PRESENCE: f64 = 0.6;
/// Basin radius range (unit-sphere chord, roughly radians); max < `CELL` so one neighbour ring is enough.
const RADIUS: (f64, f64) = (0.15, 0.30);
/// Fraction of the radius with a flat floor.
const FLOOR_FRAC: f64 = 0.6;
/// Deepest basin on an Earth-sized planet (metres); scales with the radius.
const DEPTH_MAX_EARTH_M: f64 = 1500.0;

/// Largest basin depth in metres on a planet of `radius_m` (`-basin_height` never exceeds it).
#[must_use]
pub fn basin_depth_max_m(radius_m: f64) -> f64 {
    DEPTH_MAX_EARTH_M * radius_m / 6_371_000.0
}

/// Deepest a desert crater bowl goes (metres below the surrounding ground): larger craters get a
/// flat floor at this depth, like eroded, sediment-filled Martian craters. It also keeps the
/// height range, and so the atmosphere's lowest ground, within a few kilometres.
#[must_use]
pub fn crater_floor_cap_m(radius_m: f64) -> f64 {
    3000.0 * radius_m / 6_371_000.0
}

fn cell_hash(seed: u64, c: [f64; 3]) -> u64 {
    let mut h = splitmix64(seed);
    for v in c {
        h = splitmix64(h.wrapping_add(v as i64 as u64));
    }
    h
}

/// Basin height offset (metres, `<= 0`) at unit direction `d` on a planet of `radius_m`.
#[must_use]
pub fn basin_height(seed: u64, radius_m: f64, d: DVec3) -> f64 {
    let max = basin_depth_max_m(radius_m);
    let base = [
        (d.x / CELL).floor(),
        (d.y / CELL).floor(),
        (d.z / CELL).floor(),
    ];
    let mut sum = 0.0;
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let cell = [
                    base[0] + f64::from(dx),
                    base[1] + f64::from(dy),
                    base[2] + f64::from(dz),
                ];
                let h = cell_hash(seed, cell);
                if unit_f64(splitmix64(h ^ 1)) >= PRESENCE {
                    continue;
                }
                let cx = (cell[0] + unit_f64(splitmix64(h ^ 2))) * CELL;
                let cy = (cell[1] + unit_f64(splitmix64(h ^ 3))) * CELL;
                let cz = (cell[2] + unit_f64(splitmix64(h ^ 4))) * CELL;
                let r = RADIUS.0 + (RADIUS.1 - RADIUS.0) * unit_f64(splitmix64(h ^ 5));
                let depth = max * (0.4 + 0.6 * unit_f64(splitmix64(h ^ 6)));
                let (ex, ey, ez) = (d.x - cx, d.y - cy, d.z - cz);
                let t = (ex * ex + ey * ey + ez * ez).sqrt() / r;
                if t >= 1.0 {
                    continue;
                }
                // 1 on the floor, smoothly 0 at the rim.
                let u = ((1.0 - t) / (1.0 - FLOOR_FRAC)).clamp(0.0, 1.0);
                sum -= depth * u * u * (3.0 - 2.0 * u);
            }
        }
    }
    sum.max(-max)
}

/// Bound (metres) of the height change the basin layer can cause across a sample spacing of
/// `angle` radians (LOD residual): the smoothstep slope is at most 1.5 per unit of
/// `(1 - t) / (1 - FLOOR_FRAC)`, up to three overlapping basins, never more than the full depth.
#[must_use]
pub fn basin_residual_bound_m(radius_m: f64, angle: f64) -> f64 {
    let slope = 3.0 * 1.5 / ((1.0 - FLOOR_FRAC) * RADIUS.0);
    (slope * basin_depth_max_m(radius_m) * angle).min(basin_depth_max_m(radius_m))
}
