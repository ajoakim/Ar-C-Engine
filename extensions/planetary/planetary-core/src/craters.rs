//! Seeded impact-crater layer for rocky airless worlds (Phase 19, ARCH-01).
//!
//! Craters sit on a jittered 3D lattice per size bin: the cell holding the sample direction and its
//! 26 neighbours are checked, so a crater crossing a cell border stays continuous. The profile is a
//! squared-parabola bowl plus a polynomial rim and only uses `+ - * /` and `sqrt` (correctly rounded), so
//! results are bit-identical on every platform. Heights scale with the planet radius.

use engine_sdk::DVec3;
use engine_sdk::procedural::{splitmix64, unit_f64};

/// One crater size class. Lengths are fractions of the planet radius.
#[derive(Clone, Copy, Debug)]
pub struct CraterBin {
    /// Lattice cell edge.
    pub cell: f64,
    /// Crater radius range as a fraction of `cell` (max 0.6 so 1.5 radii stay inside one cell).
    pub radius_frac: (f64, f64),
    /// Depth over radius at full depth (each crater uses 0.5..1.0 of it).
    pub depth_ratio: f64,
    /// Probability that a cell holds a crater.
    pub presence: f64,
}

/// Large, medium, small and tiny craters; smaller ones are more numerous. The tiny bin keeps
/// craters of a few kilometres visible from low altitude on a planet thousands of kilometres wide.
pub const CRATER_BINS: [CraterBin; 4] = [
    CraterBin {
        cell: 0.30,
        radius_frac: (0.25, 0.60),
        depth_ratio: 0.08,
        presence: 0.35,
    },
    CraterBin {
        cell: 0.06,
        radius_frac: (0.25, 0.60),
        depth_ratio: 0.13,
        presence: 0.50,
    },
    CraterBin {
        cell: 0.012,
        radius_frac: (0.25, 0.60),
        depth_ratio: 0.20,
        presence: 0.60,
    },
    CraterBin {
        cell: 0.0025,
        radius_frac: (0.25, 0.60),
        depth_ratio: 0.20,
        presence: 0.70,
    },
];

/// Rim height over crater radius.
pub const RIM_RATIO: f64 = 0.04;
/// Largest bowl depth as a fraction of the planet radius (output is clamped to it).
pub const CRATER_DEPTH_MAX_FRAC: f64 = 0.0144;
/// Largest rim height as a fraction of the planet radius (output is clamped to it).
pub const CRATER_RIM_MAX_FRAC: f64 = 0.0072;

/// Largest bowl depth in metres on a planet of `radius_m`.
#[must_use]
pub fn crater_depth_max_m(radius_m: f64) -> f64 {
    CRATER_DEPTH_MAX_FRAC * radius_m
}

/// Largest rim height in metres on a planet of `radius_m`.
#[must_use]
pub fn crater_rim_max_m(radius_m: f64) -> f64 {
    CRATER_RIM_MAX_FRAC * radius_m
}

fn cell_hash(seed: u64, bin: u64, c: [f64; 3]) -> u64 {
    // Cell coordinates are small integers held in f64; `as i64 as u64` keeps negatives distinct.
    let mut h = splitmix64(seed ^ bin.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    for v in c {
        h = splitmix64(h.wrapping_add(v as i64 as u64));
    }
    h
}

/// Crater height offset (metres, bowl negative, rim positive) at unit direction `d` on a planet
/// of `radius_m`. Pure in its inputs; finite for any seed.
#[must_use]
pub fn crater_height(seed: u64, radius_m: f64, d: DVec3) -> f64 {
    crater_height_bins(seed, radius_m, d, CRATER_BINS.len())
}

/// Like [`crater_height`] with only the `bins` largest size classes (few-crater worlds).
#[must_use]
pub fn crater_height_bins(seed: u64, radius_m: f64, d: DVec3, bins: usize) -> f64 {
    crater_eval(seed, radius_m, d, bins, Mode::Fresh).0
}

/// Rocky airless craters: sizes follow a power law (cumulative count ~ r^-1) that runs on from one
/// bin into the next, so no size repeats in pairs or rows; large craters are shallower (a
/// depth-to-radius ratio that falls with size, as on real basins) which keeps the limb smooth;
/// and the seed scales the crater density (0.7..1.3). Returns the height in metres.
#[must_use]
pub fn crater_airless(seed: u64, radius_m: f64, d: DVec3) -> f64 {
    crater_eval(seed, radius_m, d, CRATER_BINS.len(), Mode::Airless).0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Fresh,
    Weathered,
    Airless,
}

/// Weathered craters (desert): power-law sizes down to a quarter of the bin's smallest, per-crater
/// rim width and height, and a per-crater tone. Returns `(height in metres, tone in -1..=1)`.
/// The shape stays inside the slope bound of [`residual_bound_m`] (rims are only lower and wider).
#[must_use]
pub fn crater_weathered(seed: u64, radius_m: f64, d: DVec3, bins: usize) -> (f64, f64) {
    crater_eval(seed, radius_m, d, bins, Mode::Weathered)
}

fn crater_eval(seed: u64, radius_m: f64, d: DVec3, bins: usize, mode: Mode) -> (f64, f64) {
    let weathered = mode == Mode::Weathered;
    let density = if mode == Mode::Airless {
        0.7 + 0.6 * unit_f64(splitmix64(seed ^ 0xD3E5_17A9))
    } else {
        1.0
    };
    let mut sum = 0.0;
    let mut tone = 0.0;
    for (b, bin) in CRATER_BINS.iter().enumerate().take(bins) {
        let k = 1.0 / bin.cell;
        let base = [(d.x * k).floor(), (d.y * k).floor(), (d.z * k).floor()];
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let cell = [
                        base[0] + f64::from(dx),
                        base[1] + f64::from(dy),
                        base[2] + f64::from(dz),
                    ];
                    let h = cell_hash(seed, b as u64, cell);
                    if unit_f64(splitmix64(h ^ 1)) >= bin.presence * density {
                        continue;
                    }
                    let cx = (cell[0] + unit_f64(splitmix64(h ^ 2))) * bin.cell;
                    let cy = (cell[1] + unit_f64(splitmix64(h ^ 3))) * bin.cell;
                    let cz = (cell[2] + unit_f64(splitmix64(h ^ 4))) * bin.cell;
                    let (rl, rh) = bin.radius_frac;
                    let ur = unit_f64(splitmix64(h ^ 5));
                    // Weathered: u^3 piles sizes towards the small end (power law), reaching 0.25 rl.
                    let r = if mode == Mode::Airless {
                        // Pareto (alpha 1) from 0.15 to 0.6 of the cell by inverse CDF; reaching
                        // down to 0.15 covers the gap to the next bin's largest craters.
                        0.15 * bin.cell / (1.0 - ur * (1.0 - 0.15 / rh))
                    } else if weathered {
                        (0.25 * rl + (rh - 0.25 * rl) * ur * ur * ur) * bin.cell
                    } else {
                        (rl + (rh - rl) * ur) * bin.cell
                    };
                    // Airless: big craters are shallower (1 at r=0, 0.53 at r=0.18 radii).
                    let att = if mode == Mode::Airless {
                        1.0 / (1.0 + r / 0.2)
                    } else {
                        1.0
                    };
                    let depth = att
                        * bin.depth_ratio
                        * (0.5 + 0.5 * unit_f64(splitmix64(h ^ 6)))
                        * r
                        * radius_m;
                    let (ex, ey, ez) = (d.x - cx, d.y - cy, d.z - cz);
                    let t2 = (ex * ex + ey * ey + ez * ez) / (r * r);
                    if t2 >= 2.25 {
                        continue;
                    }
                    if t2 < 1.0 {
                        // Squared, so the wall meets the rim with zero slope: the plain parabola
                        // left a slope step at the bowl edge that lit as a hard tone line.
                        let q = 1.0 - t2;
                        sum -= depth * q * q;
                    }
                    // Rim: weathered craters get a lower rim (0.3..0.75 of its height) of width
                    // 0.3..0.4 (it must end by 1.5 radii), so the slope stays below the fresh
                    // rim's bound: 0.75 / 0.3 = 2.5 = 1 / 0.4.
                    let (rim_k, rim_w) = if weathered {
                        (
                            0.3 + 0.45 * unit_f64(splitmix64(h ^ 7)),
                            0.3 + 0.1 * unit_f64(splitmix64(h ^ 8)),
                        )
                    } else {
                        (1.0, 0.4)
                    };
                    let u = (t2.sqrt() - 1.1) / rim_w;
                    if u.abs() < 1.0 {
                        let w = 1.0 - u * u;
                        sum += att * rim_k * RIM_RATIO * r * radius_m * w * w;
                    }
                    if weathered {
                        // Dust mantle: each crater carries its own tint over bowl and rim.
                        let f = 1.0 - t2 / 2.25;
                        tone += (2.0 * unit_f64(splitmix64(h ^ 9)) - 1.0) * f * f;
                    }
                }
            }
        }
    }
    (
        sum.clamp(-crater_depth_max_m(radius_m), crater_rim_max_m(radius_m)),
        tone.clamp(-1.0, 1.0),
    )
}

/// Bound (metres) of the height change the crater layer can cause across a sample spacing of
/// `angle` radians (LOD residual): steepest bowl slope 2 x 0.2 plus the rim slope (about 0.154),
/// rounded up, times the arc length, never more than the full depth-to-rim range.
#[must_use]
pub fn residual_bound_m(radius_m: f64, angle: f64) -> f64 {
    (0.6 * angle * radius_m).min(crater_depth_max_m(radius_m) + crater_rim_max_m(radius_m))
}
