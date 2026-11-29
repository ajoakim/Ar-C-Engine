//! Dataset height source of a planet (ADR-0021, plan 14-02).
//!
//! `PlanetTerrain` is either procedural (unchanged) or dataset-backed: heights come from a
//! [`HeightProvider`] (a cube-face int16 tile pyramid, implemented by `planetary-dataset`). This
//! module holds the trait, the configuration of the optional invented detail, the level mapping
//! and the index-derived residual of the dataset arm. Everything here is exact-op arithmetic
//! (`+ - * /`, `sqrt`, `floor`, integer maths): there is no trigonometry (ADR-0008).
//!
//! Level rule: a mesh vertex of a cell at level `L` reads the pyramid at sample level
//! `k = L + e`, where `e` depends only on the topology (`e = log2` of the cells per face edge for
//! the cube topology), never on which tiles happen to be resident. Levels beyond the finest
//! sample level read the finest level (bilinear), levels below the coarsest read the coarsest.

use core::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use engine_sdk::DVec3;
use engine_sdk::procedural::layer_seed;

use crate::patch_id::PatchId;
use crate::terrain::{TerrainSample, fast_noise_3d};

/// Height source of a dataset-backed planet. Implemented by `planetary-dataset`.
///
/// Heights are metres above the reference sphere (negative below sea level). The provider must
/// be deterministic: the same direction and level always give the same bits.
pub trait HeightProvider: Send + Sync {
    /// Deepest sample level (`finest tile level + log2(tile intervals)`).
    fn max_sample_level(&self) -> u8;

    /// Coarsest sample level (`log2(tile intervals)`, the lattice of the level-0 tiles).
    fn min_sample_level(&self) -> u8;

    /// Height in metres at unit direction `d`, sampled from the pyramid at lattice level
    /// `sample_level` (clamped to the available range). A missing tile falls back to the nearest
    /// coarser level that has one; `None` only if no level has it.
    fn height_at_dir(&self, d: DVec3, sample_level: u8) -> Option<f64>;

    /// Exact stored minimum and maximum node height of tile `id`.
    fn tile_height_range(&self, id: PatchId) -> Option<(i16, i16)>;

    /// Largest `mip_error` of any tile of `tile_level` (metres): the largest difference between
    /// a node of that level and the midpoint upsample of its parent level.
    fn mip_residual(&self, tile_level: u8) -> f64;

    /// Local bounds of the tile that contains `d` at the tile level of `sample_level` (clamped to
    /// the available levels); `None` when the tile is absent.
    fn local_bound(&self, d: DVec3, sample_level: u8) -> Option<LocalBound>;

    /// Smallest and largest node height of the whole pyramid (metres).
    fn height_extent(&self) -> (f64, f64);

    /// Radius of the reference sphere the heights refer to (metres).
    fn radius_m(&self) -> f64;
}

/// Bounds of one pyramid tile, from the index only (no node is read).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalBound {
    /// Bound (metres) on how far the surface of any finer pyramid level can differ from the
    /// surface of this tile's own level, anywhere inside the tile: the sum over the levels below
    /// the tile of the largest mip error in the subtree, with the difference between the baked
    /// midpoint weights and the reader's tangent-space weights added.
    pub err_sub: f64,
    /// Bound (metres) on the difference of two adjacent nodes of this tile.
    pub grad: f64,
    /// Smallest and largest stored node of the tile and of every finer tile below it (metres):
    /// the surface of any pyramid level inside the tile lies between them.
    pub lo: f64,
    pub hi: f64,
}

/// Shared handle to a [`HeightProvider`] with the equality and `Debug` that configuration types
/// need (two handles are equal when they point at the same provider).
#[derive(Clone)]
pub struct DatasetHeights(pub Arc<dyn HeightProvider>);

impl DatasetHeights {
    #[must_use]
    pub fn new(provider: Arc<dyn HeightProvider>) -> Self {
        Self(provider)
    }
}

impl PartialEq for DatasetHeights {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl core::fmt::Debug for DatasetHeights {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "DatasetHeights(levels {}..={})",
            self.0.min_sample_level(),
            self.0.max_sample_level()
        )
    }
}

/// Invented fine detail below the native resolution of the dataset (ADR-0021 item 6).
///
/// Zero-mean value-noise octaves whose wavelengths are shorter than the native lattice spacing,
/// so they only appear on mesh levels finer than the finest sample level. The sum never exceeds
/// `cap_m` in magnitude, it is damped to zero over water and flat ground, and it is off by
/// default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailConfig {
    pub enabled: bool,
    /// Hard cap of the detail magnitude in metres (not scaled by the relief setting).
    pub cap_m: f64,
}

impl Default for DetailConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            cap_m: 40.0,
        }
    }
}

/// Largest accepted [`DetailConfig::cap_m`].
pub const DETAIL_CAP_MAX_M: f64 = 500.0;
/// Number of detail octaves (wavelengths native / 1 down to native / 2^(N-1)).
pub const DETAIL_OCTAVES: u32 = 6;
/// Local roughness (m, difference of two neighbouring pyramid levels) at which the detail is
/// fully on; flatter ground gets proportionally less.
pub const DETAIL_ROUGH_REF_M: f64 = 25.0;
/// Layer name and version of the detail noise seed.
pub const DETAIL_NOISE_LAYER: &str = "planet.dataset.detail";
pub const DETAIL_NOISE_VERSION: u32 = 1;
/// Ocean depth (m) at which the depth tint saturates.
pub const OCEAN_DEPTH_FULL_M: f64 = 6000.0;

/// Dataset configuration of a planet: the provider and the detail setting.
#[derive(Clone, Debug, PartialEq)]
pub struct DatasetSource {
    pub heights: DatasetHeights,
    pub detail: DetailConfig,
}

impl DatasetSource {
    /// Highest possible surface height (metres) with the given relief scale: the highest node
    /// times the scale plus the detail cap when the detail is on.
    #[must_use]
    pub fn max_height_m(&self, relief_scale: f64) -> f64 {
        let (_, hi) = self.heights.0.height_extent();
        let land = if hi > 0.0 { hi } else { 0.0 };
        land * relief_scale
            + if self.detail.enabled {
                self.detail.cap_m
            } else {
                0.0
            }
    }
}

/// Cube lattice level offset `e` for a topology whose level-0 sample spacing is `sample_angle0`
/// (radians), and whether the topology's sample lattice coincides with the cube lattice (true
/// for the cube topology: its vertices are exactly the nodes of sample level `L + e`).
#[must_use]
pub fn level_offset(sample_angle0: f64) -> (u8, bool) {
    let mut spacing = FRAC_PI_2;
    let mut e = 0u8;
    while e < 30 && spacing >= sample_angle0 * core::f64::consts::SQRT_2 {
        spacing *= 0.5;
        e += 1;
    }
    (e, spacing == sample_angle0)
}

/// Depth tint in `[0, 1]` for a water depth in metres (square root keeps the shelf resolved).
#[must_use]
pub fn depth_tint(depth_m: f64) -> f64 {
    let t = depth_m / OCEAN_DEPTH_FULL_M;
    let t = t.clamp(0.0, 1.0);
    t.sqrt()
}

/// The dataset arm of a `PlanetTerrain`.
pub(crate) struct DatasetArm {
    provider: Arc<dyn HeightProvider>,
    relief: f64,
    detail: DetailConfig,
    octave_seeds: [u64; DETAIL_OCTAVES as usize],
    kmin: u8,
    kmax: u8,
    /// Positive height of the highest node (metres, before relief).
    max_land_m: f64,
}

impl DatasetArm {
    pub(crate) fn new(
        world_seed: u64,
        source: &DatasetSource,
        relief: f64,
    ) -> Result<Self, &'static str> {
        let p = &source.heights.0;
        let (kmin, kmax) = (p.min_sample_level(), p.max_sample_level());
        if kmax < kmin || kmax > 28 {
            return Err("dataset sample levels out of range");
        }
        let d = source.detail;
        if !(d.cap_m.is_finite() && (0.0..=DETAIL_CAP_MAX_M).contains(&d.cap_m)) {
            return Err("detail cap must be in 0..=500 m");
        }
        let (_, hi) = p.height_extent();
        Ok(Self {
            provider: Arc::clone(p),
            relief,
            detail: d,
            octave_seeds: core::array::from_fn(|o| {
                layer_seed(
                    world_seed,
                    DETAIL_NOISE_LAYER,
                    DETAIL_NOISE_VERSION + o as u32,
                )
            }),
            kmin,
            kmax,
            max_land_m: if hi > 0.0 { hi } else { 0.0 },
        })
    }

    pub(crate) fn radius_m(&self) -> f64 {
        self.provider.radius_m()
    }

    /// Highest possible surface height above the sphere (relief applied, detail cap included).
    pub(crate) fn max_height_m(&self) -> f64 {
        self.max_land_m * self.relief + self.detail_cap()
    }

    fn detail_cap(&self) -> f64 {
        if self.detail.enabled {
            self.detail.cap_m
        } else {
            0.0
        }
    }

    /// Sample level of the CPU truth (collision, camera altitude): the finest data level, plus
    /// every detail octave when the detail is enabled.
    pub(crate) fn finest_level(&self) -> u8 {
        if self.detail.enabled {
            self.kmax + DETAIL_OCTAVES as u8
        } else {
            self.kmax
        }
    }

    /// Height and tint at `d`, read at sample level `k`.
    pub(crate) fn sample(&self, d: DVec3, k: u8) -> TerrainSample {
        let raw = self.provider.height_at_dir(d, k).unwrap_or(0.0);
        if raw <= 0.0 {
            // Water: flat at sea level; the bathymetry only feeds the colour tint.
            return TerrainSample {
                height: 0.0,
                mask: depth_tint(-raw),
            };
        }
        let h = raw * self.relief;
        let height = if self.detail.enabled && k > self.kmax {
            h + self.detail_at(d, k, h)
        } else {
            h
        };
        TerrainSample { height, mask: 0.0 }
    }

    /// Invented detail at `d` for sample level `k > kmax` over land of height `h` (m): zero-mean,
    /// `|detail| <= cap_m * min(1, h / cap_m)`, so the surface never drops below sea level.
    fn detail_at(&self, d: DVec3, k: u8, h: f64) -> f64 {
        let cap = self.detail.cap_m;
        if cap <= 0.0 {
            return 0.0;
        }
        let alt = (h / cap).min(1.0);
        // Roughness proxy: how much the two finest pyramid levels disagree here.
        let hk = self.provider.height_at_dir(d, self.kmax).unwrap_or(0.0);
        let hc = self
            .provider
            .height_at_dir(d, self.kmax.saturating_sub(1).max(self.kmin))
            .unwrap_or(0.0);
        let rough = ((hk - hc).abs() / DETAIL_ROUGH_REF_M).min(1.0);
        let damp = alt * rough;
        if damp <= 0.0 {
            return 0.0;
        }
        let mut sum = 0.0;
        let mut amp = 0.5;
        let mut freq = (1u64 << self.kmax) as f64 / FRAC_PI_2;
        for o in 0..DETAIL_OCTAVES {
            // Octave `o` has wavelength `native / 2^o`; keep it only when the mesh spacing at
            // level `k` resolves it (at least two samples per wavelength).
            if u32::from(k) > u32::from(self.kmax) + o {
                let n = fast_noise_3d(
                    self.octave_seeds[o as usize],
                    d.x * freq,
                    d.y * freq,
                    d.z * freq,
                );
                sum += amp * (2.0 * n - 1.0);
            }
            amp *= 0.5;
            freq *= 2.0;
        }
        cap * damp * sum
    }

    /// Height range of a mesh cell of `level` and of all its descendants, given the min/max of
    /// the cell's own sample heights: widened by the index-derived error bound of the tiles the
    /// cell touches and cut by their stored extremes (ADR-0021 item 5). `inner` are directions of interior grid vertices (a
    /// subset is enough), `border` those of the cell's border vertices, which are also probed
    /// just outside the cell so a tile that only overlaps the cell's rim is counted.
    pub(crate) fn cell_range(
        &self,
        inner: &[DVec3],
        border: &[DVec3],
        level: u8,
        sample_angle0: f64,
        own: (f64, f64),
    ) -> (f64, f64) {
        let (e, aligned) = level_offset(sample_angle0);
        let k_raw = u32::from(level) + u32::from(e);
        let kc = k_raw.clamp(u32::from(self.kmin), u32::from(self.kmax)) as u8;
        let mut err = 0.0f64;
        let mut grad = 0.0f64;
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut seen = false;
        let mut visit = |d: DVec3| {
            if let Some(b) = self.provider.local_bound(d, kc) {
                err = err.max(b.err_sub);
                grad = grad.max(b.grad);
                lo = lo.min(b.lo);
                hi = hi.max(b.hi);
                seen = true;
            }
        };
        for &d in inner {
            visit(d);
        }
        let s = 2.0 * FRAC_PI_2 / (1u64 << kc) as f64;
        for &d in border {
            visit(d);
            let (t1, t2) = tangents(d);
            for (t, sign) in [(t1, 1.0), (t1, -1.0), (t2, 1.0), (t2, -1.0)] {
                let q = DVec3::new(
                    d.x + sign * s * t.x,
                    d.y + sign * s * t.y,
                    d.z + sign * s * t.z,
                );
                let l = (q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
                visit(DVec3::new(q.x / l, q.y / l, q.z / l));
            }
        }
        if !seen {
            // No tile information (cannot happen for a complete pyramid): the global range.
            return (0.0, self.max_height_m());
        }
        // A topology whose samples are not nodes of level `kc` (or a level the pyramid cannot
        // resolve) measures its range between nodes: add the variation over a few lattice steps.
        let exact = aligned && k_raw == u32::from(kc);
        let slack = if exact { 0.0 } else { 4.0 * grad };
        let widen = (err + slack) * self.relief + 2.0 * self.detail_cap();
        // The widened own range, cut by the stored extremes of the touched tiles (so a deep ocean
        // cell with a steep seabed stays at sea level).
        let cap = self.detail_cap();
        let tile_hi = if hi > 0.0 {
            hi * self.relief + cap
        } else {
            0.0
        };
        let tile_lo = if lo > 0.0 {
            (lo * self.relief - cap).max(0.0)
        } else {
            0.0
        };
        let max = (own.1 + widen).min(tile_hi).max(own.1);
        let min = (own.0 - widen).max(tile_lo).min(own.0).max(0.0);
        (min, max)
    }
}

/// Two unit tangents at `d` (the stencil basis of the mesh border normals).
fn tangents(d: DVec3) -> (DVec3, DVec3) {
    let (ax, ay, az) = (d.x.abs(), d.y.abs(), d.z.abs());
    let e = if ax <= ay && ax <= az {
        DVec3::new(1.0, 0.0, 0.0)
    } else if ay <= az {
        DVec3::new(0.0, 1.0, 0.0)
    } else {
        DVec3::new(0.0, 0.0, 1.0)
    };
    let c = DVec3::new(
        d.y * e.z - d.z * e.y,
        d.z * e.x - d.x * e.z,
        d.x * e.y - d.y * e.x,
    );
    let l = (c.x * c.x + c.y * c.y + c.z * c.z).sqrt();
    let t1 = DVec3::new(c.x / l, c.y / l, c.z / l);
    let t2 = DVec3::new(
        d.y * t1.z - d.z * t1.y,
        d.z * t1.x - d.x * t1.z,
        d.x * t1.y - d.y * t1.x,
    );
    (t1, t2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_offset_of_cube_is_log2_n() {
        for (n, e) in [(8u32, 3u8), (16, 4), (32, 5), (64, 6)] {
            let (got, aligned) = level_offset(FRAC_PI_2 / f64::from(n));
            assert_eq!((got, aligned), (e, true), "n = {n}");
        }
    }

    #[test]
    fn level_offset_of_hex_is_not_aligned() {
        let hex = |n: f64| {
            (8.0 * core::f64::consts::PI / (10.0 * 3f64.sqrt())).sqrt() / (3f64.sqrt() * n)
        };
        let (e, aligned) = level_offset(hex(16.0));
        assert_eq!(e, 5);
        assert!(!aligned);
    }

    #[test]
    fn depth_tint_is_monotone_and_clamped() {
        let mut prev = -1.0;
        for d in [-5.0, 0.0, 10.0, 200.0, 1000.0, 6000.0, 11_000.0] {
            let t = depth_tint(d);
            assert!((0.0..=1.0).contains(&t));
            assert!(t >= prev);
            prev = t;
        }
        assert_eq!(depth_tint(20_000.0), 1.0);
    }
}
