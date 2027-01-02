//! Planet-space terrain: three independently seeded layers (base shape, detail, mask) built on
//! `engine_sdk::procedural`, composed by one pure `height_at_dir` of the unit direction.
//!
//! Heights depend only on the direction (never on a patch-local coordinate or on the LOD level),
//! so vertices shared by two patches agree bit-for-bit.

use std::fmt;

use engine_sdk::DVec3;
use engine_sdk::procedural::{
    Generator, LayerStack, Params, ProcError, StableId, fbm_3d, layer_seed, splitmix64, unit_f64,
};

use crate::heights::{DatasetArm, DatasetSource, VertexColour, level_offset};
use crate::mapping::{is_valid_cells_per_edge, vertex_dir};
use crate::patch_id::PatchId;

pub const BASE_LAYER: &str = "planet.base";
pub const DETAIL_LAYER: &str = "planet.detail";
pub const MASK_LAYER: &str = "planet.mask";
pub const LAYER_VERSION: u32 = 1;
/// Ridged mid-scale mountain-range layer (generator version 2 only).
pub const RIDGE_LAYER: &str = "planet.ridge";
pub const RIDGE_LAYER_VERSION: u32 = 2;
/// Small-scale rolling-hills layer (generator version 3 only).
pub const HILLS_LAYER: &str = "planet.hills";
/// Large-scale mountain layer gated by the mask (generator version 3 only).
pub const MOUNTAINS_LAYER: &str = "planet.mountains";
pub const V3_LAYER_VERSION: u32 = 3;
/// Smallest accepted [`TerrainParams::relief_scale`].
pub const RELIEF_SCALE_MIN: f64 = 0.1;
/// Largest accepted [`TerrainParams::relief_scale`].
pub const RELIEF_SCALE_MAX: f64 = 8.0;
/// Smallest accepted [`TerrainParams::bathymetry_scale`].
pub const BATHYMETRY_SCALE_MIN: f64 = 0.1;
/// Largest accepted [`TerrainParams::bathymetry_scale`].
pub const BATHYMETRY_SCALE_MAX: f64 = 10.0;

/// Surface family. `Airless` adds the seeded crater layer (Phase 19) on top of the generator;
/// `Desert` adds dry basins and eroded craters (Phase 20); `Ice` adds long double ridges and a few
/// shallow craters (Phase 21).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    #[default]
    Earthlike,
    Airless,
    Desert,
    Ice,
}

impl Surface {
    /// Whether the seeded crater layer applies.
    #[must_use]
    pub fn has_craters(self) -> bool {
        matches!(self, Surface::Airless | Surface::Desert | Surface::Ice)
    }
}

/// Crater size classes kept on ice worlds (few craters).
const ICE_CRATER_BINS: usize = 2;

/// Terrain configuration (meters). See [`TerrainParams::validate`] for the accepted ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainParams {
    pub radius: f64,
    pub sea_level: f64,
    pub base_amplitude: f64,
    pub base_frequency: f64,
    pub base_octaves: u32,
    pub detail_amplitude: f64,
    pub detail_frequency: f64,
    pub detail_octaves: u32,
    pub mask_frequency: f64,
    pub mask_octaves: u32,
    /// Generator version: 1 (base + detail + mask) or 2 (adds the ridge layer and surface v2).
    pub generator_version: u32,
    /// Ridge layer (generator version 2 only; ignored for version 1).
    pub ridge_amplitude: f64,
    pub ridge_frequency: f64,
    pub ridge_octaves: u32,
    /// Hills layer (generator version 3 only; ignored below 3). Starting estimates.
    pub hills_amplitude: f64,
    pub hills_frequency: f64,
    pub hills_octaves: u32,
    /// Mountains layer (generator version 3 only; ignored below 3). Starting estimates.
    pub mountains_amplitude: f64,
    pub mountains_frequency: f64,
    pub mountains_octaves: u32,
    /// Range gate: `smoothstep(range_gate_lo, range_gate_hi, mask)` (generator version 3 only).
    pub range_gate_lo: f64,
    pub range_gate_hi: f64,
    /// Relief exaggeration (generator version 3 only; ignored below 3): multiplies the ridge,
    /// hills and mountains amplitudes and nothing else. 1.0 is the calibrated Earth-like relief
    /// and is bit-identical to the output before this field existed. Accepted range
    /// [`RELIEF_SCALE_MIN`]..=[`RELIEF_SCALE_MAX`] (user decision 2026-11-27, ADR-0020).
    pub relief_scale: f64,
    /// Dataset planets only: multiplies the depth at which the ocean tint reaches full strength
    /// (6000 m at 1.0, bit-identical). Colour only, water stays flat. Accepted range
    /// [`BATHYMETRY_SCALE_MIN`]..=[`BATHYMETRY_SCALE_MAX`].
    pub bathymetry_scale: f64,
    /// Surface family; `Airless` adds craters to the sampled height.
    pub surface: Surface,
    /// Crater height multiplier (Airless only), 0..=4.
    pub crater_scale: f64,
}

impl Default for TerrainParams {
    fn default() -> Self {
        Self {
            radius: 6_371_000.0,
            sea_level: -200.0,
            base_amplitude: 3000.0,
            base_frequency: 1.5,
            base_octaves: 5,
            detail_amplitude: 800.0,
            detail_frequency: 24.0,
            detail_octaves: 14,
            mask_frequency: 3.0,
            mask_octaves: 3,
            generator_version: 1,
            ridge_amplitude: 2500.0,
            ridge_frequency: 12.0,
            ridge_octaves: 5,
            hills_amplitude: 550.0,
            hills_frequency: 200.0,
            hills_octaves: 3,
            mountains_amplitude: 5600.0,
            mountains_frequency: 470.0,
            mountains_octaves: 9,
            range_gate_lo: 0.30,
            range_gate_hi: 0.60,
            relief_scale: 1.0,
            bathymetry_scale: 1.0,
            surface: Surface::Earthlike,
            crater_scale: 1.0,
        }
    }
}

impl TerrainParams {
    /// Generator version 2: the default parameters plus the ridge mountain-range layer
    /// (amplitude 2500 m, frequency 12, 5 octaves: features of about 530 km down to 33 km).
    #[must_use]
    pub fn demo_v2() -> Self {
        Self {
            generator_version: 2,
            ..Self::default()
        }
    }

    /// Generator version 3: `demo_v2` plus hills and mountains layers. All v3 constants
    /// (ridge 1000 m / 2 octaves, hills 550 m f200 x3, mountains 5600 m f470 x9 times the belt envelope and
    /// the range-height multiplier, gate 0.30..0.60; the v3 ridge and mountains shapes use the
    /// rounded crease, 11-06C)
    /// are calibrated by `tests/relief_v3.rs` at `relief_scale` 1.0 (the optional exaggeration).
    #[must_use]
    pub fn demo_v3() -> Self {
        Self {
            generator_version: 3,
            ridge_amplitude: 1000.0,
            ridge_octaves: 2,
            detail_octaves: 8,
            hills_amplitude: 800.0,
            hills_frequency: 100.0,
            hills_octaves: 4,
            mountains_amplitude: 9000.0,
            mountains_frequency: 200.0,
            range_gate_lo: 0.15,
            range_gate_hi: 0.45,
            ..Self::demo_v2()
        }
    }

    /// Rocky airless world (Moon/Mercury-like): `demo_v3` with relief scaled to `radius_m`, no sea
    /// (the sea floor clamp never triggers) and the crater layer on.
    #[must_use]
    pub fn rocky_airless(radius_m: f64) -> Self {
        let k = radius_m / 6_371_000.0 * 0.5;
        let v3 = Self::demo_v3();
        // The "sea level" is the floor of the height range (the colour column and the LOD height
        // range are measured from it), set just below the lowest possible height so it never clamps.
        let floor = -((v3.base_amplitude + v3.detail_amplitude) * k)
            - crate::craters::crater_depth_max_m(radius_m);
        Self {
            radius: radius_m,
            sea_level: floor,
            base_amplitude: v3.base_amplitude * k,
            detail_amplitude: v3.detail_amplitude * k,
            ridge_amplitude: v3.ridge_amplitude * k,
            hills_amplitude: v3.hills_amplitude * k,
            mountains_amplitude: v3.mountains_amplitude * k,
            surface: Surface::Airless,
            ..v3
        }
    }

    /// Desert world (Mars-like): gentle plains, dry basins (depressions only, so `max_relief` is
    /// unchanged by them; the floor is carried by `sea_level`) and fewer, lower-rimmed craters.
    #[must_use]
    pub fn desert(radius_m: f64) -> Self {
        let k = radius_m / 6_371_000.0 * 0.35;
        let v3 = Self::demo_v3();
        let crater_scale = 0.35;
        let floor = -((v3.base_amplitude + v3.detail_amplitude) * k)
            - V3_CONTINENT_SHIFT
            - crate::basins::basin_depth_max_m(radius_m)
            - crate::basins::crater_floor_cap_m(radius_m);
        Self {
            radius: radius_m,
            sea_level: floor,
            base_amplitude: v3.base_amplitude * k,
            detail_amplitude: v3.detail_amplitude * k,
            ridge_amplitude: v3.ridge_amplitude * k,
            hills_amplitude: v3.hills_amplitude * k,
            mountains_amplitude: v3.mountains_amplitude * k,
            surface: Surface::Desert,
            crater_scale,
            ..v3
        }
    }

    /// Ice world (Europa-like): almost flat plains, long double ridges and a few shallow,
    /// flat-floored craters. `sea_level` is the floor of the height range, below the deepest
    /// trough and crater.
    #[must_use]
    pub fn ice(radius_m: f64) -> Self {
        let k = radius_m / 6_371_000.0 * 0.12;
        let v3 = Self::demo_v3();
        let floor = -((v3.base_amplitude + v3.detail_amplitude) * k)
            - V3_CONTINENT_SHIFT
            - crate::lineae::trough_max_m(radius_m)
            - crate::lineae::crater_floor_cap_m(radius_m);
        Self {
            radius: radius_m,
            sea_level: floor,
            base_amplitude: v3.base_amplitude * k,
            detail_amplitude: v3.detail_amplitude * k,
            ridge_amplitude: v3.ridge_amplitude * k,
            hills_amplitude: v3.hills_amplitude * k,
            mountains_amplitude: v3.mountains_amplitude * k,
            surface: Surface::Ice,
            crater_scale: 0.12,
            ..v3
        }
    }

    /// Upper bound of any height above the reference radius.
    #[must_use]
    pub fn max_relief(&self) -> f64 {
        let rim = if self.surface.has_craters() {
            crate::craters::crater_rim_max_m(self.radius) * self.crater_scale
        } else {
            0.0
        };
        let lineae = if self.surface == Surface::Ice {
            crate::lineae::crest_max_m(self.radius)
        } else {
            0.0
        };
        rim + lineae + self.max_relief_procedural()
    }

    fn max_relief_procedural(&self) -> f64 {
        if self.generator_version >= 3 {
            let s = self.relief_scale;
            return self.base_amplitude
                + self.detail_amplitude
                + self.ridge_amplitude * s
                + self.hills_amplitude * s
                + self.mountains_amplitude * s;
        }
        if self.generator_version >= 2 {
            self.base_amplitude + self.detail_amplitude + self.ridge_amplitude
        } else {
            self.base_amplitude + self.detail_amplitude
        }
    }

    /// Rejects non-finite values, non-positive radius/frequencies/amplitudes, octave counts
    /// outside `1..=24` and `frequency * 2^octaves >= 2^40` (keeps noise coordinates far below
    /// the `2^52` precondition of the value noise).
    pub fn validate(&self) -> Result<(), TerrainError> {
        let finite = [
            self.radius,
            self.sea_level,
            self.base_amplitude,
            self.base_frequency,
            self.detail_amplitude,
            self.detail_frequency,
            self.mask_frequency,
        ];
        if finite.iter().any(|v| !v.is_finite()) {
            return Err(TerrainError::InvalidParams("non-finite parameter"));
        }
        if self.radius <= 0.0 {
            return Err(TerrainError::InvalidParams("radius must be positive"));
        }
        if !(self.crater_scale.is_finite() && (0.0..=4.0).contains(&self.crater_scale)) {
            return Err(TerrainError::InvalidParams("crater_scale must be in 0..=4"));
        }
        if self.base_amplitude < 0.0 || self.detail_amplitude < 0.0 {
            return Err(TerrainError::InvalidParams("amplitude must be >= 0"));
        }
        if !(1..=3).contains(&self.generator_version) {
            return Err(TerrainError::InvalidParams(
                "generator_version must be 1, 2 or 3",
            ));
        }
        let mut layers = vec![
            (self.base_frequency, self.base_octaves),
            (self.detail_frequency, self.detail_octaves),
            (self.mask_frequency, self.mask_octaves),
        ];
        if self.generator_version >= 2 {
            if !self.ridge_amplitude.is_finite() || !self.ridge_frequency.is_finite() {
                return Err(TerrainError::InvalidParams("non-finite parameter"));
            }
            if self.ridge_amplitude <= 0.0 {
                return Err(TerrainError::InvalidParams(
                    "ridge amplitude must be positive",
                ));
            }
            layers.push((self.ridge_frequency, self.ridge_octaves));
        }
        if self.generator_version >= 3 {
            let v3 = [
                self.hills_amplitude,
                self.hills_frequency,
                self.mountains_amplitude,
                self.mountains_frequency,
                self.range_gate_lo,
                self.range_gate_hi,
                self.relief_scale,
            ];
            if v3.iter().any(|v| !v.is_finite()) {
                return Err(TerrainError::InvalidParams("non-finite parameter"));
            }
            if self.hills_amplitude < 0.0 || self.mountains_amplitude < 0.0 {
                return Err(TerrainError::InvalidParams("amplitude must be >= 0"));
            }
            if !(RELIEF_SCALE_MIN..=RELIEF_SCALE_MAX).contains(&self.relief_scale) {
                return Err(TerrainError::InvalidParams(
                    "relief_scale must be in 0.1..=8.0",
                ));
            }
            if !(0.0 <= self.range_gate_lo
                && self.range_gate_lo < self.range_gate_hi
                && self.range_gate_hi <= 1.0)
            {
                return Err(TerrainError::InvalidParams(
                    "range gate must satisfy 0 <= lo < hi <= 1",
                ));
            }
            layers.push((self.hills_frequency, self.hills_octaves));
            layers.push((self.mountains_frequency, self.mountains_octaves));
        }
        for (freq, octaves) in layers {
            if freq <= 0.0 {
                return Err(TerrainError::InvalidParams("frequency must be positive"));
            }
            if !(1..=24).contains(&octaves) {
                return Err(TerrainError::InvalidParams("octaves must be in 1..=24"));
            }
            if freq * ((1u64 << octaves) as f64) >= 1_099_511_627_776.0 {
                return Err(TerrainError::InvalidParams(
                    "frequency * 2^octaves must be < 2^40",
                ));
            }
        }
        Ok(())
    }
}

/// Per-layer seeds derived from the world seed (`layer_seed(world, name, version)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerSeeds {
    pub base: u64,
    pub detail: u64,
    pub mask: u64,
    /// Ridge layer seed (0 for generator version 1).
    pub ridge: u64,
    /// Hills layer seed (0 below generator version 3).
    pub hills: u64,
    /// Mountains layer seed (0 below generator version 3).
    pub mountains: u64,
    /// Crater layer seed (0 unless the surface has craters).
    pub craters: u64,
    /// Basin layer seed (0 unless the surface is desert).
    pub basins: u64,
    /// Ridge-line layer seed (0 unless the surface is ice).
    pub lineae: u64,
}

/// See [`PlanetTerrain::v3_parts`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct V3Parts {
    pub c0: f64,
    pub w_detail: f64,
    pub w_hills: f64,
    pub off: f64,
}

/// Height (meters above the reference radius) and mask at one direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainSample {
    pub height: f64,
    pub mask: f64,
    /// Height before the floor at sea level (generator v3; equal to `height` elsewhere). The
    /// mesh colour column uses it so the shoreline sits where the true height crosses sea level
    /// instead of mid-way along each triangle edge.
    pub raw: f64,
}

#[derive(Debug)]
pub enum TerrainError {
    InvalidParams(&'static str),
    CellsPerEdge(u32),
    Proc(ProcError),
}

impl fmt::Display for TerrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TerrainError::InvalidParams(why) => write!(f, "invalid terrain parameters: {why}"),
            TerrainError::CellsPerEdge(n) => {
                write!(
                    f,
                    "cells per edge must be a power of two in 2..=64, got {n}"
                )
            }
            TerrainError::Proc(e) => write!(f, "procedural stack error: {e}"),
        }
    }
}

impl std::error::Error for TerrainError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TerrainError::Proc(e) => Some(e),
            _ => None,
        }
    }
}

impl From<ProcError> for TerrainError {
    fn from(e: ProcError) -> Self {
        TerrainError::Proc(e)
    }
}

// BORDER-CRITICAL BEGIN
/// `base_amplitude * (2 * fbm - 1)`.
#[must_use]
pub fn base_at(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    let f = p.base_frequency;
    let v = fbm_3d(seed, d.x * f, d.y * f, d.z * f, p.base_octaves);
    p.base_amplitude * (2.0 * v - 1.0)
}

/// `detail_amplitude * (2 * fbm - 1)`.
#[must_use]
pub fn detail_at(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    let f = p.detail_frequency;
    let v = fbm_3d(seed, d.x * f, d.y * f, d.z * f, p.detail_octaves);
    p.detail_amplitude * (2.0 * v - 1.0)
}

/// Mask in `[0, 1)`.
#[must_use]
pub fn mask_at(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    let f = p.mask_frequency;
    fbm_3d(seed, d.x * f, d.y * f, d.z * f, p.mask_octaves)
}

/// Ridge term before the amplitude: `r * r` with `r = 1 - |2 * fbm - 1|`, in `[0, 1]`.
#[must_use]
pub fn ridge_shape(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    let f = p.ridge_frequency;
    let v = fbm_3d(seed, d.x * f, d.y * f, d.z * f, p.ridge_octaves);
    let r = 1.0 - (2.0 * v - 1.0).abs();
    r * r
}

/// `ridge_amplitude * r * r`; the mask weighting is applied in [`compose_v2`].
#[must_use]
pub fn ridge_at(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    p.ridge_amplitude * ridge_shape(seed, p, d)
}

/// Generator v2 composition: `(base + detail * w + ridge * w)` with `w = 0.25 + 0.75 * mask`,
/// floored at sea level. `ridge` is the value returned by [`ridge_at`].
#[must_use]
pub fn compose_v2(p: &TerrainParams, base: f64, detail: f64, mask: f64, ridge: f64) -> f64 {
    let w = 0.25 + 0.75 * mask;
    (base + detail * w + ridge * w).max(p.sea_level)
}

/// `hills_amplitude * (2 * fbm - 1)`.
#[must_use]
pub fn hills_at(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    let f = p.hills_frequency;
    let v = fbm_3d(seed, d.x * f, d.y * f, d.z * f, p.hills_octaves);
    p.hills_amplitude * (2.0 * v - 1.0)
}

/// Frequencies of the two independent range-height fields (one octave each): about 130 km and
/// 32 km features, so heights vary between ranges, within a range and between
/// neighbouring crests.
pub const RANGE_HEIGHT_FREQS: [f64; 2] = [50.0, 200.0];
/// Lower bound of the range-height multiplier; the upper bound is 1.
pub const RANGE_HEIGHT_LO: f64 = 0.35;
/// Slope of the range-height transform before the clamp
/// (`RANGE_HEIGHT_CENTER + gain * (avg - 0.5)`).
pub const RANGE_HEIGHT_GAIN: f64 = 1.5;
/// Where the mean of the three fields (0.5) lands before the clamp. Above 0.5 puts more of the
/// mountain region near full height, so the steepest slopes (slope p99) stay inside the band
/// without raising the amplitude.
pub const RANGE_HEIGHT_CENTER: f64 = 0.75;

/// Range-height multiplier in `[RANGE_HEIGHT_LO, 1]`: the mean of three independent one-octave
/// value-noise fields (a sum of independent fields, so approximately normal by the central limit
/// theorem), stretched about 0.5 by `RANGE_HEIGHT_GAIN`, shifted to `RANGE_HEIGHT_CENTER` and clamped to `[0, 1]`, then mapped
/// linearly. A pure function of the direction (the three fields use seeds derived from `seed`).
/// It is `(1 - LO) * GAIN`-Lipschitz in the mean of the three field values.
#[must_use]
pub fn range_height_at(seed: u64, d: DVec3) -> f64 {
    let mut sum = 0.0;
    for (i, f) in RANGE_HEIGHT_FREQS.iter().enumerate() {
        let sd = splitmix64(seed ^ (0x5241_4E47_0000_0000 + i as u64));
        sum += fast_noise_3d(sd, d.x * f, d.y * f, d.z * f);
    }
    let a = sum / RANGE_HEIGHT_FREQS.len() as f64;
    let t = (RANGE_HEIGHT_CENTER + RANGE_HEIGHT_GAIN * (a - 0.5)).clamp(0.0, 1.0);
    RANGE_HEIGHT_LO + (1.0 - RANGE_HEIGHT_LO) * t
}

/// Frequency of the domain-warp noise (about 265 km features) and the largest displacement it
/// applies, in unit-sphere direction units (about 29 km), generator >= 3 mountains only.
pub const WARP_FREQ: f64 = 24.0;
pub const WARP_DISP: f64 = 0.0045;
/// Belt field (11-06G): plate-scale structure from two jittered cellular partitions of different
/// scale (about 2400 and 1200 km cells) seen through a strong multi-scale domain warp, with a
/// plate-scale density field, per-border strength, an along-belt gap field and an age field, so
/// that belts cluster, leave large empty regions, end with a taper before cell vertices and vary in
/// length, width and height. A belt runs along a cell border (the bisector arc of the two nearest
/// points). Three families: major orogens (coarse partition), minor side ridges (fine partition,
/// only inside the halo of an active major belt) and hot-spot chains (a thin level set of a smooth
/// field cut into separate blobs).
/// Coarse warp of the belt coordinates: frequency and displacement (about 1100 km).
pub const BELT_WARP_FREQ: f64 = 2.0;
pub const BELT_WARP_DISP: f64 = 0.18;
/// Cell points per unit direction of the coarse (major) and fine (minor) partitions.
pub const BELT_FREQ_A: f64 = 1.9;
pub const BELT_FREQ_B: f64 = 4.2;
/// Cell points are jittered inside `[BELT_JITTER_LO, BELT_JITTER_LO + BELT_JITTER_SPAN)` of their
/// cell, so every cell point at distance below `1 + BELT_JITTER_LO` (1.28) from a query lies in the
/// 3 x 3 x 3 block, and the two nearest points are always in it (their distance is at most 1.25).
/// The third distance is clamped at 1.28 (exact below it).
pub const BELT_JITTER_LO: f64 = 0.28;
pub const BELT_JITTER_SPAN: f64 = 0.44;
/// Cross-belt profile widths in cell units (`x = (F2 - F1) / 2` is the distance to the border):
/// steep front, gentle back, flat crest zone half-width (the crest is 1 for `0 <= x <= CREST`).
pub const BELT_FRONT: f64 = 0.035;
pub const BELT_BACK: f64 = 0.2;
pub const BELT_CREST: f64 = 0.02;
/// Per-border belt width scale range.
pub const BELT_WIDTH_LO: f64 = 0.6;
pub const BELT_WIDTH_SPAN: f64 = 0.9;
/// Belts fade out where the third nearest point is within `BELT_TAPER` of the second (cell
/// vertices), which also keeps the envelope continuous where the second and third points swap.
pub const BELT_TAPER: f64 = 0.24;
/// Border strength `smoothstep(lo, hi, u)` of a uniform per-border hash `u` (major, minor).
pub const BELT_PS_A: (f64, f64) = (0.0, 0.3);
pub const BELT_PS_B: (f64, f64) = (0.4, 0.8);
/// Plate-scale density field (clustering, large empty regions): `(frequency, weight)` pairs and the
/// smoothstep window of the major belts; minor belts use `BELT_DENS_MINOR`.
pub const BELT_DENS: [(f64, f64); 2] = [(1.3, 0.6), (2.9, 0.4)];
pub const BELT_DENS_WIN: (f64, f64) = (0.40, 0.54);
pub const BELT_DENS_MINOR: (f64, f64) = (0.36, 0.50);
/// Gap field along a belt (fragmented spurs, tapering ends, heights varying along the course):
/// `FRAG_LO + (1 - FRAG_LO) smoothstep(window, n(q f))`, two scales multiplied.
pub const BELT_FRAG: [f64; 2] = [6.0, 17.0];
pub const BELT_FRAG_WIN: (f64, f64) = (0.06, 0.30);
pub const BELT_FRAG_LO: f64 = 0.15;
/// Old-versus-young factor `AGE_LO + (1 - AGE_LO) smoothstep(0.3, 0.7, n(q AGE_FREQ))`: old
/// eroded ranges are lower.
pub const BELT_AGE_FREQ: f64 = 1.4;
pub const BELT_AGE_LO: f64 = 0.4;
/// Minor family: amplitude and the reach (in cell units of the coarse partition) of the halo of
/// an active major belt inside which it exists.
pub const BELT_MIN_AMP: f64 = 0.6;
pub const BELT_MIN_HALO: (f64, f64) = (0.10, 0.36);
/// Hot-spot chain family: thin level set of a field of frequency `BELT_CHAIN_FREQ`, cut into
/// blobs by a noise of frequency `BELT_CHAIN_BLOB_FREQ`, present only where a rare region field
/// is high.
pub const BELT_CHAIN_FREQ: f64 = 3.1;
pub const BELT_CHAIN_W: (f64, f64) = (0.010, 0.035);
pub const BELT_CHAIN_BLOB_FREQ: f64 = 26.0;
pub const BELT_CHAIN_BLOB_WIN: (f64, f64) = (0.56, 0.68);
pub const BELT_CHAIN_REGION_FREQ: f64 = 1.7;
pub const BELT_CHAIN_REGION_WIN: (f64, f64) = (0.55, 0.66);
pub const BELT_CHAIN_AMP: f64 = 0.85;
/// Continental preference: the belt density noise is shifted by `BELT_CONT_BIAS (pref - 0.5)` where
/// `pref = smoothstep(CONT_PREF_WIN, base - V3_CONTINENT_SHIFT - sea_level)` is 0 on the ocean floor
/// and 1 on land, so orogens sit on continents and their margins.
pub const BELT_CONT_BIAS: f64 = 0.2;
pub const CONT_PREF_WIN: (f64, f64) = (-700.0, 100.0);
/// Valley (drainage) incision of the mountains: two ridged-noise scales (frequencies in direction
/// units, about 90 and 40 km), the second only near the first (tributaries), depth fraction.
/// Plateaus and highlands (Tibet, Altiplano, East Africa): a smooth uplift
/// `PLATEAU_REL smoothstep(PLATEAU_WIN, mix of two noises of PLATEAU_FREQS)` of the warped belt
/// coordinates (a fraction of the mountains amplitude), combined with the belts by a maximum.
pub const PLATEAU_FREQS: [(f64, f64); 2] = [(2.2, 0.6), (5.0, 0.4)];
pub const PLATEAU_WIN: (f64, f64) = (0.56, 0.74);
pub const PLATEAU_REL: f64 = 0.34;
/// Share of the plateau height that is smooth uplift; the rest is modulated by the ridged texture.
pub const PLATEAU_SMOOTH: f64 = 0.55;
pub const VALLEY_FREQS: [f64; 2] = [50.0, 140.0];
pub const VALLEY_DEPTH: f64 = 0.5;
/// Share of a belt's height that follows the smooth belt profile (a continuous main crest line and
/// side slopes); the rest is the ridged texture.
pub const BELT_BACKBONE: f64 = 0.2;
/// Soft gain of the ridged multifractal (more of the belt reaches full height without saturating).
pub const RIDGED_GAIN: f64 = 1.4;
/// Ridged multifractal weight floor: octave `k > 0` is weighted `W0 + (1 - W0) u_{k-1}`.
pub const RIDGED_W0: f64 = 0.4;
/// Per-octave amplitude ratio of the ridged multifractal (`a_k = RIDGED_PERSISTENCE^k`).
pub const RIDGED_PERSISTENCE: f64 = 0.62;
/// Operator-norm bound of the Jacobian of `d -> d + warp(d)`: `1 + 2 WARP_DISP WARP_FREQ sqrt(3) G`
/// with `G = 1.5 sqrt(3)` the value-noise gradient bound (so `sqrt(3) G = 4.5`).
#[must_use]
pub fn warp_jacobian_bound() -> f64 {
    1.0 + 2.0 * WARP_DISP * WARP_FREQ * 4.5
}

/// Domain-warp displacement of direction `d` (three value-noise components from one lattice hash), each component
/// in `[-WARP_DISP, WARP_DISP)`.
#[must_use]
pub fn mountain_warp(seed: u64, d: DVec3) -> DVec3 {
    let c = vec_noise_warp(
        splitmix64(seed ^ 0x5741_5250_0000_0000),
        d,
        WARP_FREQ,
        WARP_DISP,
    );
    DVec3::new(c[0], c[1], c[2])
}

/// Operator-norm bound of the Jacobian of the belt coordinate map `d -> d + warp(d)`.
#[must_use]
pub fn belt_jacobian_bound() -> f64 {
    1.0 + 2.0 * BELT_WARP_DISP * BELT_WARP_FREQ * 4.5
}

fn noise_g() -> f64 {
    1.5 * 3.0f64.sqrt()
}

fn weighted_freq(pairs: &[(f64, f64)]) -> f64 {
    pairs.iter().map(|(f, w)| f * w).sum()
}

/// Lipschitz constant (per unit of direction distance) of the belt envelope; see
/// `LodModel::from_terrain`. Every family is a product of factors in `[0, 1]`, so its constant is
/// the sum of the factor constants; the envelope is the maximum of the families.
#[must_use]
pub fn belt_lipschitz() -> f64 {
    let g = noise_g();
    let slope = |win: (f64, f64)| 1.5 / (win.1 - win.0);
    let jq = belt_jacobian_bound();
    let dens = |win: (f64, f64)| slope(win) * g * weighted_freq(&BELT_DENS);
    let frag = (1.0 - BELT_FRAG_LO) * slope(BELT_FRAG_WIN) * g * (BELT_FRAG[0] + BELT_FRAG[1]);
    let age = (1.0 - BELT_AGE_LO) * 1.5 / 0.4 * g * BELT_AGE_FREQ;
    // Cell families: constants per unit of the scaled coordinate `f q`; `x` is 1-Lipschitz, `F3 - F2`
    // 2-Lipschitz in it.
    let cell = |f: f64| {
        let lx = 1.5 / BELT_FRONT.min(BELT_BACK - BELT_CREST) / BELT_WIDTH_LO;
        let lw = 2.0 * 1.5 / BELT_TAPER;
        (lx + lw) * f
    };
    let maj = (cell(BELT_FREQ_A) + dens(BELT_DENS_WIN) + frag + age) * jq;
    let halo = slope(BELT_MIN_HALO) * 0.5 * (2.0 * 1.5 / BELT_TAPER + 1.0) * BELT_FREQ_A * jq;
    let minor = BELT_MIN_AMP
        * (cell(BELT_FREQ_B) * jq + halo + dens(BELT_DENS_MINOR) * jq + frag * jq + age * jq);
    let chain = BELT_CHAIN_AMP
        * (slope(BELT_CHAIN_W) * g * BELT_CHAIN_FREQ
            + slope(BELT_CHAIN_BLOB_WIN) * g * BELT_CHAIN_BLOB_FREQ
            + slope(BELT_CHAIN_REGION_WIN) * g * BELT_CHAIN_REGION_FREQ)
        * jq;
    maj.max(minor).max(chain)
}

fn nz(sd: u64, q: DVec3, f: f64) -> f64 {
    fast_noise_3d(sd, q.x * f, q.y * f, q.z * f)
}

fn nz_mix(sd: u64, q: DVec3, pairs: &[(f64, f64)], salt: u64) -> f64 {
    let mut s = 0.0;
    for (i, (f, w)) in pairs.iter().enumerate() {
        s += w * nz(splitmix64(sd ^ salt ^ (i as u64 + 1)), q, *f);
    }
    s
}

/// Cell structure at a query: signed border distance, taper, border strength and side.
struct CellBelt {
    /// Profile in `[0, 1]` (front/back asymmetric, 1 on the crest).
    profile: f64,
    /// Taper factor `smoothstep(0, TAPER, F3 - F2)` in `[0, 1]`.
    omega: f64,
    /// Border strength in `[0, 1]`.
    ps: f64,
    /// Distance to the nearest border in cell units, `(F2 - F1) / 2`.
    xr: f64,
}

/// Nearest-three search on the jittered lattice of `q * freq`, returning the belt factors
/// (see the `BELT_*` constants); `None` when `omega` or `ps` is exactly 0.
fn cell_belt(sd: u64, q: DVec3, freq: f64, ps_win: (f64, f64)) -> Option<CellBelt> {
    let (qx, qy, qz) = (q.x * freq, q.y * freq, q.z * freq);
    let (ix, iy, iz) = (qx.floor() as i64, qy.floor() as i64, qz.floor() as i64);
    // Two nearest points as (squared distance, hash), ascending; the third slot starts at the cap
    // `1 + BELT_JITTER_LO`: F1 and F2 are exact (always below 1.26, every point closer than 1.28
    // is in the block) and F3 is `min(F3, 1.28)`, which is exact and continuous (a point entering
    // the block at a face crossing is at least 1.28 away).
    let f3_cap = 1.0 + BELT_JITTER_LO;
    let mut best = [
        (f64::INFINITY, 0u64),
        (f64::INFINITY, 0u64),
        (f3_cap * f3_cap, 0u64),
    ];
    // Per axis: (cell offset, gap to that cell's jitter box), centre first.
    let axis = |i: i64, q: f64| -> [(i64, f64); 3] {
        [0i64, -1, 1].map(|o| (o, box_gap((i + o) as f64 + BELT_JITTER_LO - q)))
    };
    for (dx, gx) in axis(ix, qx) {
        if gx * gx >= best[2].0 {
            continue;
        }
        for (dy, gy) in axis(iy, qy) {
            let gxy = gx * gx + gy * gy;
            if gxy >= best[2].0 {
                continue;
            }
            for (dz, gz) in axis(iz, qz) {
                if gxy + gz * gz >= best[2].0 {
                    continue;
                }
                let (cx, cy, cz) = (ix + dx, iy + dy, iz + dz);
                let h = lattice_hash(sd, cx, cy, cz);
                let ux = (h & 0x1F_FFFF) as f64 / 2_097_152.0;
                let uy = ((h >> 21) & 0x1F_FFFF) as f64 / 2_097_152.0;
                let uz = ((h >> 42) & 0x1F_FFFF) as f64 / 2_097_152.0;
                let px = cx as f64 + BELT_JITTER_LO + BELT_JITTER_SPAN * ux - qx;
                let py = cy as f64 + BELT_JITTER_LO + BELT_JITTER_SPAN * uy - qy;
                let pz = cz as f64 + BELT_JITTER_LO + BELT_JITTER_SPAN * uz - qz;
                let d2 = px * px + py * py + pz * pz;
                if d2 < best[2].0 {
                    if d2 < best[1].0 {
                        best[2] = best[1];
                        if d2 < best[0].0 {
                            best[1] = best[0];
                            best[0] = (d2, h);
                        } else {
                            best[1] = (d2, h);
                        }
                    } else {
                        best[2] = (d2, h);
                    }
                }
            }
        }
    }
    let (f1, f2, f3) = (best[0].0.sqrt(), best[1].0.sqrt(), best[2].0.sqrt());
    let omega = smoothstep(0.0, BELT_TAPER, f3 - f2);
    if omega <= 0.0 {
        return None;
    }
    let (h1, h2) = (best[0].1, best[1].1);
    let ps = smoothstep(ps_win.0, ps_win.1, unit_f64(splitmix64(h1 ^ h2 ^ sd)));
    if ps <= 0.0 {
        return None;
    }
    // Per-border width scale in `[BELT_WIDTH_LO, BELT_WIDTH_LO + BELT_WIDTH_SPAN)`: narrow and wide
    // belts (symmetric in the pair, constant while the pair is fixed).
    let ws = BELT_WIDTH_LO + BELT_WIDTH_SPAN * unit_f64(splitmix64(h1 ^ h2 ^ sd ^ 0x5753));
    let xr = 0.5 * (f2 - f1);
    let xs = xr / ws;
    // Back side (the nearest point has the larger hash): crest zone then a gentle fall; front side:
    // a steep fall from the crest line. 1 on the line `xr = 0` from both sides.
    let profile = if h1 > h2 {
        1.0 - smoothstep(BELT_CREST, BELT_BACK, xs)
    } else {
        1.0 - smoothstep(0.0, BELT_FRONT, xs)
    };
    Some(CellBelt {
        profile,
        omega,
        ps,
        xr,
    })
}

/// Range envelope in `[0, 1]` (11-06G): the maximum of the major, minor and hot-spot-chain belt
/// families (see the `BELT_*` constants).
#[must_use]
pub fn spine_envelope(seed: u64, d: DVec3) -> f64 {
    spine_envelope_c(seed, d, 1.0)
}

/// Continental preference of the base layer value, see [`BELT_CONT_BIAS`].
#[must_use]
pub fn continent_pref(p: &TerrainParams, base: f64) -> f64 {
    smoothstep(
        CONT_PREF_WIN.0,
        CONT_PREF_WIN.1,
        base - V3_CONTINENT_SHIFT - p.sea_level,
    )
}

/// [`spine_envelope`] with the continental preference `pref` in `[0, 1]` of the point.
#[must_use]
pub fn spine_envelope_c(seed: u64, d: DVec3, pref: f64) -> f64 {
    let sd = splitmix64(seed ^ 0x4245_4C54_0000_0000);
    let w = vec_noise_warp(splitmix64(sd ^ 0x57), d, BELT_WARP_FREQ, BELT_WARP_DISP);
    let q = DVec3::new(d.x + w[0], d.y + w[1], d.z + w[2]);
    let mut e = 0.0f64;
    let nd = nz_mix(sd, q, &BELT_DENS, 0x4445_4E53) + BELT_CONT_BIAS * (pref - 0.5);
    if nd > BELT_DENS_MINOR.0 {
        let age_n = nz(splitmix64(sd ^ 0x0041_4745), q, BELT_AGE_FREQ);
        let age = BELT_AGE_LO + (1.0 - BELT_AGE_LO) * smoothstep(0.3, 0.7, age_n);
        let frag_at = |salt: u64| {
            let mut f = 1.0;
            for (i, fr) in BELT_FRAG.iter().enumerate() {
                let n = nz(splitmix64(sd ^ salt ^ (i as u64 + 1)), q, *fr);
                f *= smoothstep(BELT_FRAG_WIN.0, BELT_FRAG_WIN.1, n);
            }
            BELT_FRAG_LO + (1.0 - BELT_FRAG_LO) * f
        };
        let dens_maj = smoothstep(BELT_DENS_WIN.0, BELT_DENS_WIN.1, nd);
        let a = cell_belt(splitmix64(sd ^ 0x4341), q, BELT_FREQ_A, BELT_PS_A);
        if let Some(a) = &a
            && dens_maj > 0.0
        {
            e = a.ps * a.omega * a.profile * dens_maj * frag_at(0x4652_4147) * age;
        }
        // Minor side ridges: only inside the halo of an active major belt.
        if let Some(a) = &a {
            let halo = a.ps * a.omega * (1.0 - smoothstep(BELT_MIN_HALO.0, BELT_MIN_HALO.1, a.xr));
            let dens_min = smoothstep(BELT_DENS_MINOR.0, BELT_DENS_MINOR.1, nd);
            if halo > 0.0
                && dens_min > 0.0
                && let Some(b) = cell_belt(splitmix64(sd ^ 0x4342), q, BELT_FREQ_B, BELT_PS_B)
            {
                let m = BELT_MIN_AMP
                    * b.ps
                    * b.omega
                    * b.profile
                    * halo
                    * dens_min
                    * frag_at(0x4D46_5247)
                    * age;
                if m > e {
                    e = m;
                }
            }
        }
    }
    // Hot-spot chains: rare regions, thin level set, cut into blobs.
    let reg = nz(splitmix64(sd ^ 0x4348_5247), q, BELT_CHAIN_REGION_FREQ);
    if reg > BELT_CHAIN_REGION_WIN.0 {
        let xc = nz(splitmix64(sd ^ 0x4348_4C56), q, BELT_CHAIN_FREQ) - 0.5;
        if xc.abs() < BELT_CHAIN_W.1 {
            let blob_n = nz(splitmix64(sd ^ 0x4348_424C), q, BELT_CHAIN_BLOB_FREQ);
            let blob = smoothstep(BELT_CHAIN_BLOB_WIN.0, BELT_CHAIN_BLOB_WIN.1, blob_n);
            let prof = 1.0 - smoothstep(BELT_CHAIN_W.0, BELT_CHAIN_W.1, xc.abs());
            let region = smoothstep(BELT_CHAIN_REGION_WIN.0, BELT_CHAIN_REGION_WIN.1, reg);
            let c = BELT_CHAIN_AMP * prof * blob * region;
            if c > e {
                e = c;
            }
        }
    }
    e
}

/// Plateau uplift shape in `[0, PLATEAU_REL]` at direction `d` (shares the belt warp).
#[must_use]
pub fn plateau_shape(seed: u64, d: DVec3) -> f64 {
    let sd = splitmix64(seed ^ 0x4245_4C54_0000_0000);
    let w = vec_noise_warp(splitmix64(sd ^ 0x57), d, BELT_WARP_FREQ, BELT_WARP_DISP);
    let q = DVec3::new(d.x + w[0], d.y + w[1], d.z + w[2]);
    let n = nz_mix(sd, q, &PLATEAU_FREQS, 0x504C_4154);
    PLATEAU_REL * smoothstep(PLATEAU_WIN.0, PLATEAU_WIN.1, n)
}

/// Lipschitz constant of [`plateau_shape`] per unit of direction distance.
#[must_use]
pub fn plateau_lipschitz() -> f64 {
    PLATEAU_REL * 1.5 / (PLATEAU_WIN.1 - PLATEAU_WIN.0)
        * noise_g()
        * weighted_freq(&PLATEAU_FREQS)
        * belt_jacobian_bound()
}

/// Distance from 0 to the interval `[lo, lo + BELT_JITTER_SPAN]` (0 inside it).
fn box_gap(lo: f64) -> f64 {
    if lo > 0.0 {
        lo
    } else if lo + BELT_JITTER_SPAN < 0.0 {
        -(lo + BELT_JITTER_SPAN)
    } else {
        0.0
    }
}
/// Drainage-valley field in `[0, 1]` (1 on a valley line): two ridged-noise scales of the warped
/// coordinates, the finer one weighted by the coarser (tributaries join main valleys).
/// `V = (r1^3 + 0.5 r2^3 (0.35 + 0.65 r1)) / 1.5` with `r_k = 1 - round_abs_eps(2 n_k - 1)`.
#[must_use]
pub fn valley_at(seed: u64, d: DVec3, warp: DVec3) -> f64 {
    let sd = splitmix64(seed ^ 0x5641_4C4C_0000_0000);
    let q = DVec3::new(d.x + warp.x, d.y + warp.y, d.z + warp.z);
    let r = |tag: u64, freq: f64| {
        let n = nz(splitmix64(sd ^ tag), q, freq);
        1.0 - round_abs_eps(2.0 * n - 1.0, MTN_CREASE_EPS)
    };
    let r1 = r(1, VALLEY_FREQS[0]);
    let r2 = r(2, VALLEY_FREQS[1]);
    (r1 * r1 * r1 + 0.5 * r2 * r2 * r2 * (0.35 + 0.65 * r1)) / 1.5
}

/// Cheap lattice hash for the belt cells and the vector warp: one splitmix64 finaliser over the
/// seed xor three multiplicative mixes of the (wrapped) coordinates; exact integer operations.
/// (The shared `hash3` nests four finalisers; the belt field hashes up to 35 lattice points per
/// sample, so the single-round version is used where the cost matters.)
#[inline]
fn lattice_hash(sd: u64, ix: i64, iy: i64, iz: i64) -> u64 {
    splitmix64(
        sd ^ (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (iy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (iz as u64).wrapping_mul(0x1656_67B1_9E37_79F9),
    )
}

/// 3D value noise in `[0, 1)` on the [`lattice_hash`] lattice (same trilinear blend and fade as
/// `value_noise_3d`, so the gradient bound `1.5 sqrt(3)` per unit coordinate is unchanged); used by
/// the v3 mountains path only, where the shared (four-finaliser) lattice hash dominated the cost.
#[must_use]
pub(crate) fn fast_noise_3d(seed: u64, x: f64, y: f64, z: f64) -> f64 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
    let fade = |t: f64| t * t * (3.0 - 2.0 * t);
    let (tx, ty, tz) = (fade(x - fx), fade(y - fy), fade(z - fz));
    let c = |ox: i64, oy: i64, oz: i64| unit_f64(lattice_hash(seed, ix + ox, iy + oy, iz + oz));
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), tx);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), tx);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), tx);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), tx);
    lerp(lerp(x00, x10, ty), lerp(x01, x11, ty), tz)
}

/// Three-component value noise at `BELT_WARP_FREQ` scaled by `BELT_WARP_DISP`: one hash per
/// lattice corner supplies all three components (21 bits each), each in `[-DISP, DISP)`. Same
/// gradient bound per component as the plain value noise (fade slope 1.5, corner values in [0, 1)).
fn vec_noise_warp(sd: u64, d: DVec3, freq: f64, disp: f64) -> [f64; 3] {
    let (x, y, z) = (d.x * freq, d.y * freq, d.z * freq);
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
    let fade = |t: f64| t * t * (3.0 - 2.0 * t);
    let (tx, ty, tz) = (fade(x - fx), fade(y - fy), fade(z - fz));
    let mut acc = [0.0f64; 3];
    for c in 0..8i64 {
        let (ox, oy, oz) = (c & 1, (c >> 1) & 1, (c >> 2) & 1);
        let h = lattice_hash(sd, ix + ox, iy + oy, iz + oz);
        let wgt = (if ox == 1 { tx } else { 1.0 - tx })
            * (if oy == 1 { ty } else { 1.0 - ty })
            * (if oz == 1 { tz } else { 1.0 - tz });
        acc[0] += wgt * ((h & 0x1F_FFFF) as f64 / 2_097_152.0);
        acc[1] += wgt * (((h >> 21) & 0x1F_FFFF) as f64 / 2_097_152.0);
        acc[2] += wgt * (((h >> 42) & 0x1F_FFFF) as f64 / 2_097_152.0);
    }
    [
        disp * (2.0 * acc[0] - 1.0),
        disp * (2.0 * acc[1] - 1.0),
        disp * (2.0 * acc[2] - 1.0),
    ]
}

/// Ridged multifractal of the warped coordinates in `[0, 1]`: octave `k` contributes
/// `a_k u_k w_k` with `u_k = (1 - round_abs(2 n_k - 1))^2`, `w_0 = 1`,
/// `w_k = RIDGED_W0 + (1 - RIDGED_W0) u_{k-1}` (fine detail only where the coarser octave is on
/// a ridge) and `a_k = RIDGED_PERSISTENCE^k`, normalised by `sum a_k`.
#[must_use]
pub fn ridged_detail(seed: u64, p: &TerrainParams, d: DVec3, warp: DVec3) -> f64 {
    ridged_detail_eps(seed, p, d, warp, MTN_CREASE_EPS)
}

/// [`ridged_detail`] with an explicit crease rounding width (the crease test builds an almost
/// sharp twin of the same terrain with a tiny `eps`).
#[must_use]
pub fn ridged_detail_eps(seed: u64, p: &TerrainParams, d: DVec3, warp: DVec3, eps: f64) -> f64 {
    let f = p.mountains_frequency;
    let (x, y, z) = ((d.x + warp.x) * f, (d.y + warp.y) * f, (d.z + warp.z) * f);
    let mut sum = 0.0;
    let mut norm = 0.0;
    let mut freq = 1.0;
    let mut amp = 1.0;
    let mut prev = 1.0;
    for o in 0..p.mountains_octaves {
        let n = fast_noise_3d(
            splitmix64(seed ^ u64::from(o)),
            x * freq,
            y * freq,
            z * freq,
        );
        let r = 1.0 - round_abs_eps(2.0 * n - 1.0, eps);
        let u = r * r;
        let w = if o == 0 {
            1.0
        } else {
            RIDGED_W0 + (1.0 - RIDGED_W0) * prev
        };
        sum += amp * u * w;
        norm += amp;
        prev = u;
        freq *= 2.0;
        amp *= RIDGED_PERSISTENCE;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

/// Mountains shape in `[0, 1]` before the amplitude: range envelope times range-height
/// multiplier times the clamped, gained ridged multifractal of the warped coordinates (11-06E).
#[must_use]
pub fn mountains_shape(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    mountains_shape_eps(seed, p, d, MTN_CREASE_EPS)
}

/// [`mountains_shape`] with an explicit ridged crease rounding width.
#[must_use]
pub fn mountains_shape_eps(seed: u64, p: &TerrainParams, d: DVec3, eps: f64) -> f64 {
    mountains_shape_c(seed, p, d, eps, 1.0)
}

/// [`mountains_shape_eps`] with the continental preference of the point (see [`BELT_CONT_BIAS`]).
#[must_use]
pub fn mountains_shape_c(seed: u64, p: &TerrainParams, d: DVec3, eps: f64, pref: f64) -> f64 {
    let pl = plateau_shape(seed, d);
    let e = spine_envelope_c(seed, d, pref);
    if e <= 0.0 && pl <= 0.0 {
        return 0.0;
    }
    let warp = mountain_warp(seed, d);
    // Soft gain `t (G - (G - 1) t)`: slope `G` at 0 and `2 - G` at 1, no flat saturated crests.
    let t0 = ridged_detail_eps(seed, p, d, warp, eps);
    let t = t0 * (RIDGED_GAIN - (RIDGED_GAIN - 1.0) * t0);
    // Plateaus carry the same ridged texture (a rugged highland, not a smooth table).
    let plateau = pl * (PLATEAU_SMOOTH + (1.0 - PLATEAU_SMOOTH) * t);
    if e <= 0.0 {
        return plateau;
    }
    let v = valley_at(seed, d, warp);
    let spine = BELT_BACKBONE + (1.0 - BELT_BACKBONE) * t;
    (e * range_height_at(seed, d) * spine * (1.0 - VALLEY_DEPTH * v)).max(plateau)
}

/// `mountains_amplitude * mountains_shape`; gated in [`compose_v3`].
#[must_use]
pub fn mountains_at(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    p.mountains_amplitude * mountains_shape(seed, p, d)
}

/// [`mountains_at`] with the continental preference of the point; this is what the height function
/// uses (`mountains_at` is the `pref = 1` case).
#[must_use]
pub fn mountains_at_c(seed: u64, p: &TerrainParams, d: DVec3, pref: f64) -> f64 {
    p.mountains_amplitude * mountains_shape_c(seed, p, d, MTN_CREASE_EPS, pref)
}

/// Crease rounding width of the v3 ridge and mountains shapes (ADR-0020, 11-06C).
pub const CREASE_EPS: f64 = 0.1;

/// Smooth `|x|`: `sqrt(x * x + eps^2) - eps`. It is 1-Lipschitz like `abs`, zero at zero and
/// at most `|x|`, so `r = 1 - round_abs(x)` stays in `[0, 1]` for `|x| <= 1`. Only exact IEEE
/// operations (`*`, `+`, `-`, `sqrt`), so it is bit-identical across platforms.
#[must_use]
pub fn round_abs(x: f64) -> f64 {
    round_abs_eps(x, CREASE_EPS)
}

/// [`round_abs`] with an explicit rounding width `eps > 0`.
#[must_use]
pub fn round_abs_eps(x: f64, eps: f64) -> f64 {
    (x * x + eps * eps).sqrt() - eps
}

/// Rounding width of the ridged mountain octaves (11-06E): wider than [`CREASE_EPS`] because the
/// weighted fine octaves and the domain warp sharpen the crests.
pub const MTN_CREASE_EPS: f64 = 0.15;
/// `max (1 - u) u'` for `u = round_abs_eps(x, MTN_CREASE_EPS)` (0.7362 on a fine grid), rounded up:
/// `u_k = r_k^2` is `4 * RIDGED_SHAPE_SLOPE`-Lipschitz in the octave noise value.
pub const RIDGED_SHAPE_SLOPE: f64 = 0.74;

/// Generator v3 ridge shape: [`ridge_shape`] with the `|x|` crease rounded by [`round_abs`].
/// [`ridge_shape`] itself stays untouched for generator v2.
#[must_use]
pub fn ridge_shape_v3(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    let f = p.ridge_frequency;
    let v = fbm_3d(seed, d.x * f, d.y * f, d.z * f, p.ridge_octaves);
    let r = 1.0 - round_abs(2.0 * v - 1.0);
    r * r
}

/// `ridge_amplitude * ridge_shape_v3`; the v3 counterpart of [`ridge_at`].
#[must_use]
pub fn ridge_at_v3(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    p.ridge_amplitude * ridge_shape_v3(seed, p, d)
}

/// Generator v3 continent shift (m): subtracted from the base layer so that land covers about
/// 30 percent of the sphere (Earth 29 percent) instead of the v2 majority; a constant, so every
/// Lipschitz bound is unchanged and the height range only shrinks inside the proved one.
pub const V3_CONTINENT_SHIFT: f64 = 1050.0;

/// Orogens live on continents and their margins: the mountains term is multiplied by
/// `smoothstep(CONT_WIN.0, CONT_WIN.1, base - V3_CONTINENT_SHIFT - sea_level)` (metres), 0 in the
/// deep ocean, 1 well inland.
pub const V3_CONT_WIN: (f64, f64) = (-600.0, 300.0);

/// Continentalness factor in `[0, 1]` of the base layer value (see [`V3_CONT_WIN`]).
#[must_use]
pub fn continent_factor(p: &TerrainParams, base: f64) -> f64 {
    smoothstep(
        V3_CONT_WIN.0,
        V3_CONT_WIN.1,
        base - V3_CONTINENT_SHIFT - p.sea_level,
    )
}

/// Mean of the v3 ridge shape times the weight `w` (`r^2 (0.25 + 0.75 mask)`, measured), the part of
/// the ridge term that `relief_scale` should not raise.
pub const RELIEF_RIDGE_MEAN: f64 = 0.45;

/// Polynomial smoothstep (comparisons and arithmetic only); requires `b > a`.
#[must_use]
pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = (x - a) / (b - a);
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Generator v3 composition: the v2 sum plus `hills * (1 - 0.6 g) + mountains * g`, with
/// `g = smoothstep(range_gate_lo, range_gate_hi, mask)`, floored at sea level. `ridge`, `hills`
/// and `mtn` are multiplied by `relief_scale` first (exact at 1.0).
#[must_use]
pub fn compose_v3(
    p: &TerrainParams,
    base: f64,
    detail: f64,
    mask: f64,
    ridge: f64,
    hills: f64,
    mtn: f64,
) -> f64 {
    compose_v3_raw(p, base, detail, mask, ridge, hills, mtn).max(p.sea_level)
}

/// [`compose_v3`] before the floor at sea level.
#[must_use]
pub fn compose_v3_raw(
    p: &TerrainParams,
    base: f64,
    detail: f64,
    mask: f64,
    ridge: f64,
    hills: f64,
    mtn: f64,
) -> f64 {
    let w = 0.25 + 0.75 * mask;
    let g = smoothstep(p.range_gate_lo, p.range_gate_hi, mask);
    let s = p.relief_scale;
    let (ridge, hills, mtn) = (ridge * s, hills * s, mtn * s);
    let cf = continent_factor(p, base);
    // `relief_scale` must exaggerate relief, not raise the land: the ridge term has a positive mean,
    // which the scale would multiply, so the mean of the added part is removed (exactly 0 at scale 1).
    let mean_lift = (s - 1.0) * p.ridge_amplitude * RELIEF_RIDGE_MEAN;
    base - V3_CONTINENT_SHIFT + detail * w + ridge * w - mean_lift
        + hills * (1.0 - 0.6 * g)
        + mtn * g * cf
}

/// Combines the layers: `(base + detail * (0.25 + 0.75 * mask))`, floored at sea level.
#[must_use]
pub fn compose(p: &TerrainParams, base: f64, detail: f64, mask: f64) -> f64 {
    (base + detail * (0.25 + 0.75 * mask)).max(p.sea_level)
}

impl PlanetTerrain {
    /// Height and mask at unit direction `d`.
    #[must_use]
    pub fn sample(&self, d: DVec3) -> TerrainSample {
        let mut s = self.sample_base(d);
        if self.params.surface.has_craters() {
            s.height += self.surface_offset(d);
            s.raw = s.height;
        }
        s
    }

    /// Seed of the crater layer; the boulder scatter (ADR-0179) is hashed off it.
    pub(crate) fn crater_seed(&self) -> u64 {
        self.seeds.craters
    }

    /// Seeded strength of the airless maria-versus-highland albedo contrast (0.8..1.2 of the base).
    pub(crate) fn airless_maria_k(&self) -> f64 {
        use engine_sdk::procedural::{splitmix64, unit_f64};
        0.8 + 0.4 * unit_f64(splitmix64(self.seeds.mask ^ 0x3A21_A5E1))
    }

    /// Weathered desert craters at `d`: `(scaled height in metres before the floor cap, tone in
    /// -1..=1)`.
    pub(crate) fn desert_craters(&self, d: DVec3) -> (f64, f64) {
        let (h, tone) = crate::craters::crater_weathered(
            self.seeds.craters,
            self.params.radius,
            d,
            crate::craters::CRATER_BINS.len(),
        );
        (h * self.params.crater_scale, tone)
    }

    /// Weathered ice craters at `d`: `(scaled height in metres before the floor cap, tone in -1..=1)`.
    pub(crate) fn ice_craters(&self, d: DVec3) -> (f64, f64) {
        let (h, tone) = crate::craters::crater_weathered(
            self.seeds.craters,
            self.params.radius,
            d,
            ICE_CRATER_BINS,
        );
        (h * self.params.crater_scale, tone)
    }

    /// Height added on top of the generator by the surface family (basins, then craters); the one
    /// helper behind both `sample` and `patch_samples`.
    fn surface_offset(&self, d: DVec3) -> f64 {
        let basins = if self.params.surface == Surface::Desert {
            crate::basins::basin_height(self.seeds.basins, self.params.radius, d)
        } else {
            0.0
        };
        if self.params.surface == Surface::Desert {
            // Weathered craters. The bowl saturates smoothly towards the cap (sediment-filled
            // floors that still slope a little, so relief shading reads on them).
            let h = self.desert_craters(d).0;
            let cap = crate::basins::crater_floor_cap_m(self.params.radius);
            return basins + if h < 0.0 { h * cap / (cap - h) } else { h };
        }
        if self.params.surface == Surface::Ice {
            let lines = crate::lineae::lineae_height(self.seeds.lineae, self.params.radius, d);
            // Weathered ice craters: sizes follow a power law, so each seed has its own mix of one
            // or two large basins and many small pits; the floor saturates smoothly at the cap.
            let h = self.ice_craters(d).0;
            let cap = crate::lineae::crater_floor_cap_m(self.params.radius);
            return lines + if h < 0.0 { h * cap / (cap - h) } else { h };
        }
        let craters = if self.params.surface == Surface::Airless {
            crate::craters::crater_airless(self.seeds.craters, self.params.radius, d)
        } else {
            crate::craters::crater_height_bins(
                self.seeds.craters,
                self.params.radius,
                d,
                crate::craters::CRATER_BINS.len(),
            )
        } * self.params.crater_scale;
        basins + craters
    }

    fn sample_base(&self, d: DVec3) -> TerrainSample {
        if let Some(arm) = &self.dataset {
            return arm.sample(d, arm.finest_level());
        }
        let p = &self.params;
        let base = base_at(self.seeds.base, p, d);
        let detail = detail_at(self.seeds.detail, p, d);
        let mask = mask_at(self.seeds.mask, p, d);
        let mut raw = None;
        let height = if p.generator_version >= 3 {
            let ridge = ridge_at_v3(self.seeds.ridge, p, d);
            let hills = hills_at(self.seeds.hills, p, d);
            let mtn = if mask <= p.range_gate_lo || continent_factor(p, base) <= 0.0 {
                0.0
            } else {
                mountains_at_c(self.seeds.mountains, p, d, continent_pref(p, base))
            };
            let r = compose_v3_raw(p, base, detail, mask, ridge, hills, mtn);
            raw = Some(r);
            r.max(p.sea_level)
        } else if p.generator_version >= 2 {
            let ridge = ridge_at(self.seeds.ridge, p, d);
            compose_v2(p, base, detail, mask, ridge)
        } else {
            compose(p, base, detail, mask)
        };
        TerrainSample {
            height,
            mask,
            raw: raw.unwrap_or(height),
        }
    }

    /// Generator v3 sample split for the GPU detail kernel (`gpu_detail.rs`): everything except the
    /// `detail` and `hills` fBm layers, which the kernel adds. `height = max(c0 + n_d * w_d +
    /// n_h * w_h, sea_level) + off` reproduces [`PlanetTerrain::sample`] when `n_d` and `n_h`
    /// are [`detail_at`] and [`hills_at`]; the field order mirrors `sample_base`.
    pub(crate) fn v3_parts(&self, d: DVec3) -> V3Parts {
        let p = &self.params;
        let base = base_at(self.seeds.base, p, d);
        let mask = mask_at(self.seeds.mask, p, d);
        let ridge = ridge_at_v3(self.seeds.ridge, p, d);
        let mtn = if mask <= p.range_gate_lo || continent_factor(p, base) <= 0.0 {
            0.0
        } else {
            mountains_at_c(self.seeds.mountains, p, d, continent_pref(p, base))
        };
        let g = smoothstep(p.range_gate_lo, p.range_gate_hi, mask);
        V3Parts {
            c0: compose_v3_raw(p, base, 0.0, mask, ridge, 0.0, mtn),
            w_detail: 0.25 + 0.75 * mask,
            w_hills: p.relief_scale * (1.0 - 0.6 * g),
            off: if p.surface.has_craters() {
                self.surface_offset(d)
            } else {
                0.0
            },
        }
    }

    /// Pure terrain height at unit direction `d`.
    #[must_use]
    pub fn height_at_dir(&self, d: DVec3) -> f64 {
        self.sample(d).height
    }

    /// Surface position: `d * (radius + height)`, component-wise.
    #[must_use]
    pub fn surface_point(&self, d: DVec3) -> DVec3 {
        let r = self.params.radius + self.height_at_dir(d);
        DVec3::new(d.x * r, d.y * r, d.z * r)
    }
}
// BORDER-CRITICAL END

/// Fills `out` (row-major `(n + 1)^2`) with `f(direction)` for patch `raw`; zeros when the id
/// is invalid (`Generator::generate` cannot report errors).
fn fill_patch(raw: u64, n: u32, out: &mut [f64], f: impl Fn(DVec3) -> f64) {
    let Ok(id) = PatchId::from_raw(raw) else {
        out.fill(0.0);
        return;
    };
    let w = n + 1;
    for (k, slot) in out.iter_mut().enumerate() {
        let Ok(k) = u32::try_from(k) else {
            *slot = 0.0;
            continue;
        };
        *slot = f(vertex_dir(id, n, k % w, k / w));
    }
}

fn layer_len(n: u32) -> usize {
    ((u64::from(n) + 1) * (u64::from(n) + 1)) as usize
}

/// Large-scale shape layer, one value per patch vertex.
///
/// Configured by its immutable fields; the runtime `Params` argument is ignored.
#[derive(Clone, Copy, Debug)]
pub struct BaseLayer {
    pub params: TerrainParams,
    pub cells_per_edge: u32,
}

impl Generator for BaseLayer {
    fn name(&self) -> &'static str {
        BASE_LAYER
    }
    fn version(&self) -> u32 {
        LAYER_VERSION
    }
    fn output_len(&self) -> usize {
        layer_len(self.cells_per_edge)
    }
    fn generate(&self, id: StableId, seed: u64, _params: &Params, out: &mut [f64]) {
        let p = self.params;
        fill_patch(id.0, self.cells_per_edge, out, |d| base_at(seed, &p, d));
    }
}

/// High-frequency detail layer, one value per patch vertex.
///
/// Configured by its immutable fields; the runtime `Params` argument is ignored.
#[derive(Clone, Copy, Debug)]
pub struct DetailLayer {
    pub params: TerrainParams,
    pub cells_per_edge: u32,
}

impl Generator for DetailLayer {
    fn name(&self) -> &'static str {
        DETAIL_LAYER
    }
    fn version(&self) -> u32 {
        LAYER_VERSION
    }
    fn output_len(&self) -> usize {
        layer_len(self.cells_per_edge)
    }
    fn generate(&self, id: StableId, seed: u64, _params: &Params, out: &mut [f64]) {
        let p = self.params;
        fill_patch(id.0, self.cells_per_edge, out, |d| detail_at(seed, &p, d));
    }
}

/// Detail-strength mask layer in [0, 1), one value per patch vertex.
///
/// Configured by its immutable fields; the runtime `Params` argument is ignored.
#[derive(Clone, Copy, Debug)]
pub struct MaskLayer {
    pub params: TerrainParams,
    pub cells_per_edge: u32,
}

impl Generator for MaskLayer {
    fn name(&self) -> &'static str {
        MASK_LAYER
    }
    fn version(&self) -> u32 {
        LAYER_VERSION
    }
    fn output_len(&self) -> usize {
        layer_len(self.cells_per_edge)
    }
    fn generate(&self, id: StableId, seed: u64, _params: &Params, out: &mut [f64]) {
        let p = self.params;
        fill_patch(id.0, self.cells_per_edge, out, |d| mask_at(seed, &p, d));
    }
}

/// Ridged mountain-range layer (generator version 2), one value per patch vertex.
///
/// Configured by its immutable fields; the runtime `Params` argument is ignored.
#[derive(Clone, Copy, Debug)]
pub struct RidgeLayer {
    pub params: TerrainParams,
    pub cells_per_edge: u32,
}

impl Generator for RidgeLayer {
    fn name(&self) -> &'static str {
        RIDGE_LAYER
    }
    fn version(&self) -> u32 {
        RIDGE_LAYER_VERSION
    }
    fn output_len(&self) -> usize {
        layer_len(self.cells_per_edge)
    }
    fn generate(&self, id: StableId, seed: u64, _params: &Params, out: &mut [f64]) {
        let p = self.params;
        if p.generator_version >= 3 {
            fill_patch(id.0, self.cells_per_edge, out, |d| ridge_at_v3(seed, &p, d));
        } else {
            fill_patch(id.0, self.cells_per_edge, out, |d| ridge_at(seed, &p, d));
        }
    }
}

/// Small-scale hills layer (generator version 3), one value per patch vertex.
///
/// Configured by its immutable fields; the runtime `Params` argument is ignored.
#[derive(Clone, Copy, Debug)]
pub struct HillsLayer {
    pub params: TerrainParams,
    pub cells_per_edge: u32,
}

impl Generator for HillsLayer {
    fn name(&self) -> &'static str {
        HILLS_LAYER
    }
    fn version(&self) -> u32 {
        V3_LAYER_VERSION
    }
    fn output_len(&self) -> usize {
        layer_len(self.cells_per_edge)
    }
    fn generate(&self, id: StableId, seed: u64, _params: &Params, out: &mut [f64]) {
        let p = self.params;
        fill_patch(id.0, self.cells_per_edge, out, |d| hills_at(seed, &p, d));
    }
}

/// Large-scale mountains layer (generator version 3), one value per patch vertex.
///
/// Configured by its immutable fields; the runtime `Params` argument is ignored.
#[derive(Clone, Copy, Debug)]
pub struct MountainsLayer {
    pub params: TerrainParams,
    pub cells_per_edge: u32,
    /// Seed of the mask layer: the mountains term is multiplied by the range gate, which is
    /// exactly 0 where the mask is at or below `range_gate_lo`, so the (expensive) term is
    /// skipped there and written as 0 (11-06E; the composed height is bit-identical).
    pub mask_seed: u64,
    /// Seed of the base layer: the term is also multiplied by [`continent_factor`] of the base.
    pub base_seed: u64,
}

impl Generator for MountainsLayer {
    fn name(&self) -> &'static str {
        MOUNTAINS_LAYER
    }
    fn version(&self) -> u32 {
        V3_LAYER_VERSION
    }
    fn output_len(&self) -> usize {
        layer_len(self.cells_per_edge)
    }
    fn generate(&self, id: StableId, seed: u64, _params: &Params, out: &mut [f64]) {
        let p = self.params;
        let mask_seed = self.mask_seed;
        let base_seed = self.base_seed;
        fill_patch(id.0, self.cells_per_edge, out, |d| {
            if mask_at(mask_seed, &p, d) <= p.range_gate_lo {
                return 0.0;
            }
            let base = base_at(base_seed, &p, d);
            if continent_factor(&p, base) <= 0.0 {
                0.0
            } else {
                mountains_at_c(seed, &p, d, continent_pref(&p, base))
            }
        });
    }
}

/// A configured planet: parameters, derived layer seeds and the generator stack.
pub struct PlanetTerrain {
    params: TerrainParams,
    seeds: LayerSeeds,
    cells_per_edge: u32,
    stack: LayerStack,
    /// Dataset height source; `None` for a procedural planet.
    dataset: Option<DatasetArm>,
}

impl PlanetTerrain {
    pub fn new(
        world_seed: u64,
        params: TerrainParams,
        cells_per_edge: u32,
    ) -> Result<Self, TerrainError> {
        params.validate()?;
        if !is_valid_cells_per_edge(cells_per_edge) {
            return Err(TerrainError::CellsPerEdge(cells_per_edge));
        }
        let mut stack = LayerStack::new(world_seed)
            .with_layer(Box::new(BaseLayer {
                params,
                cells_per_edge,
            }))?
            .with_layer(Box::new(DetailLayer {
                params,
                cells_per_edge,
            }))?
            .with_layer(Box::new(MaskLayer {
                params,
                cells_per_edge,
            }))?;
        let v2 = params.generator_version >= 2;
        if v2 {
            stack = stack.with_layer(Box::new(RidgeLayer {
                params,
                cells_per_edge,
            }))?;
        }
        let v3 = params.generator_version >= 3;
        if v3 {
            stack = stack
                .with_layer(Box::new(HillsLayer {
                    params,
                    cells_per_edge,
                }))?
                .with_layer(Box::new(MountainsLayer {
                    params,
                    cells_per_edge,
                    mask_seed: layer_seed(world_seed, MASK_LAYER, LAYER_VERSION),
                    base_seed: layer_seed(world_seed, BASE_LAYER, LAYER_VERSION),
                }))?;
        }
        let seeds = LayerSeeds {
            base: layer_seed(world_seed, BASE_LAYER, LAYER_VERSION),
            detail: layer_seed(world_seed, DETAIL_LAYER, LAYER_VERSION),
            mask: layer_seed(world_seed, MASK_LAYER, LAYER_VERSION),
            ridge: if v2 {
                layer_seed(world_seed, RIDGE_LAYER, RIDGE_LAYER_VERSION)
            } else {
                0
            },
            hills: if v3 {
                layer_seed(world_seed, HILLS_LAYER, V3_LAYER_VERSION)
            } else {
                0
            },
            mountains: if v3 {
                layer_seed(world_seed, MOUNTAINS_LAYER, V3_LAYER_VERSION)
            } else {
                0
            },
            craters: if params.surface.has_craters() {
                layer_seed(world_seed, "planet.craters", 1)
            } else {
                0
            },
            basins: if params.surface == Surface::Desert {
                layer_seed(world_seed, "planet.basins", 1)
            } else {
                0
            },
            lineae: if params.surface == Surface::Ice {
                layer_seed(world_seed, "planet.lineae", 1)
            } else {
                0
            },
        };
        Ok(Self {
            params,
            seeds,
            cells_per_edge,
            stack,
            dataset: None,
        })
    }

    /// A dataset-backed planet (ADR-0021): heights come from `source`; `params` supplies the
    /// relief scale (`relief_scale` multiplies land and ice heights about sea level, 1.0 is the
    /// data as it is). Sea level is 0 and water is flat. The returned terrain's `params()` is a
    /// carrier: its radius is the dataset radius, `sea_level` 0 and `base_amplitude` the highest
    /// possible surface height, so `params().max_relief()` and the attribute normalisation in the
    /// mesh builders stay correct; the procedural layer amplitudes are unused.
    pub fn with_dataset(
        world_seed: u64,
        params: TerrainParams,
        cells_per_edge: u32,
        source: &DatasetSource,
    ) -> Result<Self, TerrainError> {
        if !(params.relief_scale.is_finite()
            && (RELIEF_SCALE_MIN..=RELIEF_SCALE_MAX).contains(&params.relief_scale))
        {
            return Err(TerrainError::InvalidParams("relief_scale out of range"));
        }
        if !(params.bathymetry_scale.is_finite()
            && (BATHYMETRY_SCALE_MIN..=BATHYMETRY_SCALE_MAX).contains(&params.bathymetry_scale))
        {
            return Err(TerrainError::InvalidParams("bathymetry_scale out of range"));
        }
        let arm = DatasetArm::new(
            world_seed,
            source,
            params.relief_scale,
            params.bathymetry_scale,
        )
        .map_err(TerrainError::InvalidParams)?;
        let mut t = Self::new(world_seed, TerrainParams::demo_v3(), cells_per_edge)?;
        t.params = TerrainParams {
            radius: arm.radius_m(),
            sea_level: 0.0,
            base_amplitude: arm.max_height_m(),
            detail_amplitude: 0.0,
            ridge_amplitude: 0.0,
            hills_amplitude: 0.0,
            mountains_amplitude: 0.0,
            relief_scale: params.relief_scale,
            bathymetry_scale: params.bathymetry_scale,
            ..TerrainParams::demo_v3()
        };
        t.dataset = Some(arm);
        Ok(t)
    }

    /// Whether heights come from a dataset (level-dependent, see [`PlanetTerrain::sample_lv`]).
    #[must_use]
    pub fn is_dataset(&self) -> bool {
        self.dataset.is_some()
    }

    pub(crate) fn dataset_arm(&self) -> Option<&DatasetArm> {
        self.dataset.as_ref()
    }

    /// Lowest possible surface height of a dataset planet (metres, at most zero): land below sea
    /// level and inland water below it, detail cap included. Zero for a procedural planet and
    /// for a dataset without a water class layer.
    #[must_use]
    pub fn min_surface_height(&self) -> f64 {
        self.dataset.as_ref().map_or(0.0, DatasetArm::min_height_m)
    }

    /// Height and tint at `d` as seen by a mesh of cell level `level` on a topology whose level-0
    /// sample spacing is `sample_angle0` (`Topology::sample_angle0`). A procedural terrain
    /// ignores the level (identical to [`PlanetTerrain::sample`]); a dataset terrain reads the
    /// pyramid level that matches the mesh level (a pure function of the level, never of tile
    /// residency). `mask` of a dataset sample is the water depth tint in `[0, 1]` (0 on land).
    #[must_use]
    pub fn sample_lv(&self, d: DVec3, level: u8, sample_angle0: f64) -> TerrainSample {
        match &self.dataset {
            None => self.sample(d),
            Some(arm) => {
                let (e, _) = level_offset(sample_angle0);
                arm.sample(d, level.saturating_add(e))
            }
        }
    }

    /// Whether the planet has per-vertex colour (a dataset with a colour layer).
    #[must_use]
    pub fn has_colour(&self) -> bool {
        self.dataset.as_ref().is_some_and(DatasetArm::has_colour)
    }

    /// Per-vertex colour at `d` for a mesh of cell level `level` (see
    /// [`PlanetTerrain::sample_lv`] for the level rule); `None` unless [`PlanetTerrain::has_colour`].
    #[must_use]
    pub fn vertex_colour_lv(
        &self,
        d: DVec3,
        level: u8,
        sample_angle0: f64,
    ) -> Option<VertexColour> {
        let arm = self.dataset.as_ref()?;
        let (e, _) = level_offset(sample_angle0);
        arm.vertex_colour(d, level.saturating_add(e))
    }

    /// Surface position `d * (radius + height)` at the mesh level of [`PlanetTerrain::sample_lv`].
    #[must_use]
    pub fn surface_point_lv(&self, d: DVec3, level: u8, sample_angle0: f64) -> DVec3 {
        let r = self.params.radius + self.sample_lv(d, level, sample_angle0).height;
        DVec3::new(d.x * r, d.y * r, d.z * r)
    }

    #[must_use]
    pub fn params(&self) -> &TerrainParams {
        &self.params
    }

    #[must_use]
    pub fn seeds(&self) -> LayerSeeds {
        self.seeds
    }

    #[must_use]
    pub fn cells_per_edge(&self) -> u32 {
        self.cells_per_edge
    }

    #[must_use]
    pub fn stack(&self) -> &LayerStack {
        &self.stack
    }

    /// `(n + 1)^2` samples, row-major index `j * (n + 1) + i`, produced through the layer stack.
    #[must_use]
    pub fn patch_samples(&self, id: PatchId) -> Vec<TerrainSample> {
        let mut v = self.patch_samples_base(id);
        if self.params.surface.has_craters() && !v.is_empty() {
            let n = self.cells_per_edge;
            let w = n + 1;
            for (k, s) in v.iter_mut().enumerate() {
                let k = k as u32;
                s.height += self.surface_offset(vertex_dir(id, n, k % w, k / w));
                s.raw = s.height;
            }
        }
        v
    }

    fn patch_samples_base(&self, id: PatchId) -> Vec<TerrainSample> {
        if self.dataset.is_some() {
            // Dataset heights are level-dependent: callers sample per vertex with `sample_lv`.
            return Vec::new();
        }
        let out = self.stack.generate(StableId(id.raw()), &Params::new());
        let (Some(b), Some(d), Some(m)) = (
            out.layer(BASE_LAYER),
            out.layer(DETAIL_LAYER),
            out.layer(MASK_LAYER),
        ) else {
            return Vec::new();
        };
        if self.params.generator_version >= 3 {
            let (Some(r), Some(h), Some(mt)) = (
                out.layer(RIDGE_LAYER),
                out.layer(HILLS_LAYER),
                out.layer(MOUNTAINS_LAYER),
            ) else {
                return Vec::new();
            };
            return b
                .iter()
                .zip(d)
                .zip(m)
                .zip(r)
                .zip(h)
                .zip(mt)
                .map(|(((((&base, &detail), &mask), &ridge), &hills), &mtn)| {
                    let raw = compose_v3_raw(&self.params, base, detail, mask, ridge, hills, mtn);
                    TerrainSample {
                        height: raw.max(self.params.sea_level),
                        mask,
                        raw,
                    }
                })
                .collect();
        }
        if self.params.generator_version >= 2 {
            let Some(r) = out.layer(RIDGE_LAYER) else {
                return Vec::new();
            };
            return b
                .iter()
                .zip(d)
                .zip(m)
                .zip(r)
                .map(|(((&base, &detail), &mask), &ridge)| {
                    let height = compose_v2(&self.params, base, detail, mask, ridge);
                    TerrainSample {
                        height,
                        mask,
                        raw: height,
                    }
                })
                .collect();
        }
        b.iter()
            .zip(d)
            .zip(m)
            .map(|((&base, &detail), &mask)| {
                let height = compose(&self.params, base, detail, mask);
                TerrainSample {
                    height,
                    mask,
                    raw: height,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn planet_terrain_is_send_sync() {
        assert_send_sync::<PlanetTerrain>();
    }
}
