//! Planet-space terrain: three independently seeded layers (base shape, detail, mask) built on
//! `engine_sdk::procedural`, composed by one pure `height_at_dir` of the unit direction.
//!
//! Heights depend only on the direction (never on a patch-local coordinate or on the LOD level),
//! so vertices shared by two patches agree bit-for-bit.

use std::fmt;

use engine_sdk::DVec3;
use engine_sdk::procedural::{
    Generator, LayerStack, Params, ProcError, StableId, fbm_3d, layer_seed, splitmix64,
    value_noise_3d,
};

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
            range_gate_lo: 0.42,
            range_gate_hi: 0.72,
            relief_scale: 1.0,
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
    /// (ridge 1800 m / 3 octaves, hills 600 m f200 x4, mountains 4700 m f470 x5 times the range-height multiplier, gate 0.42..0.72;
    /// the v3 ridge and mountains shapes use the rounded crease, 11-06C)
    /// are calibrated by `tests/relief_v3.rs` at `relief_scale` 1.0 (the optional exaggeration).
    #[must_use]
    pub fn demo_v3() -> Self {
        Self {
            generator_version: 3,
            ridge_amplitude: 1000.0,
            ridge_octaves: 2,
            detail_octaves: 8,
            ..Self::demo_v2()
        }
    }

    /// Upper bound of any height above the reference radius.
    #[must_use]
    pub fn max_relief(&self) -> f64 {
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
}

/// Height (meters above the reference radius) and mask at one direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainSample {
    pub height: f64,
    pub mask: f64,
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
pub const RANGE_HEIGHT_CENTER: f64 = 0.55;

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
        sum += fbm_3d(sd, d.x * f, d.y * f, d.z * f, 1);
    }
    let a = sum / RANGE_HEIGHT_FREQS.len() as f64;
    let t = (RANGE_HEIGHT_CENTER + RANGE_HEIGHT_GAIN * (a - 0.5)).clamp(0.0, 1.0);
    RANGE_HEIGHT_LO + (1.0 - RANGE_HEIGHT_LO) * t
}

/// Frequency of the domain-warp noise (about 265 km features) and the largest displacement it
/// applies, in unit-sphere direction units (about 29 km), generator >= 3 mountains only.
pub const WARP_FREQ: f64 = 24.0;
pub const WARP_DISP: f64 = 0.0045;
/// Range-spine field: `SPINE_OCTAVES` octaves of value noise at `SPINE_FREQ` (about 245 km); the
/// crest lines of the ranges are where the field crosses 0.5.
pub const SPINE_FREQ: f64 = 26.0;
pub const SPINE_OCTAVES: u32 = 2;
/// The spine ridge value `1 - round_abs(2 f - 1)` is mapped by `smoothstep(SPINE_LO, SPINE_HI, .)`
/// into the range envelope: 0 in basins, 1 on the spine.
pub const SPINE_LO: f64 = 0.84;
pub const SPINE_HI: f64 = 0.98;
/// Ridged multifractal weight floor: octave `k > 0` is weighted `W0 + (1 - W0) u_{k-1}`.
pub const RIDGED_W0: f64 = 0.4;
/// Per-octave amplitude ratio of the ridged multifractal (`a_k = RIDGED_PERSISTENCE^k`).
pub const RIDGED_PERSISTENCE: f64 = 0.5;
/// Operator-norm bound of the Jacobian of `d -> d + warp(d)`: `1 + 2 WARP_DISP WARP_FREQ sqrt(3) G`
/// with `G = 1.5 sqrt(3)` the value-noise gradient bound (so `sqrt(3) G = 4.5`).
#[must_use]
pub fn warp_jacobian_bound() -> f64 {
    1.0 + 2.0 * WARP_DISP * WARP_FREQ * 4.5
}

/// Domain-warp displacement of direction `d` (three one-octave value-noise fields), each component
/// in `[-WARP_DISP, WARP_DISP)`.
#[must_use]
pub fn mountain_warp(seed: u64, d: DVec3) -> DVec3 {
    let mut c = [0.0f64; 3];
    for (i, slot) in c.iter_mut().enumerate() {
        let sd = splitmix64(seed ^ (0x5741_5250_0000_0000 + i as u64));
        let n = value_noise_3d(sd, d.x * WARP_FREQ, d.y * WARP_FREQ, d.z * WARP_FREQ);
        *slot = WARP_DISP * (2.0 * n - 1.0);
    }
    DVec3::new(c[0], c[1], c[2])
}

/// Range envelope in `[0, 1]`: `smoothstep(SPINE_LO, SPINE_HI, 1 - round_abs(2 f - 1))` of the
/// low-frequency spine field. Linear structure (crest lines), basins between ranges.
#[must_use]
pub fn spine_envelope(seed: u64, d: DVec3) -> f64 {
    let sd = splitmix64(seed ^ 0x5350_494E_4500_0000);
    let f = fbm_3d(
        sd,
        d.x * SPINE_FREQ,
        d.y * SPINE_FREQ,
        d.z * SPINE_FREQ,
        SPINE_OCTAVES,
    );
    smoothstep(SPINE_LO, SPINE_HI, 1.0 - round_abs(2.0 * f - 1.0))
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
        let n = value_noise_3d(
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
    let e = spine_envelope(seed, d);
    if e <= 0.0 {
        return 0.0;
    }
    let warp = mountain_warp(seed, d);
    let t = ridged_detail_eps(seed, p, d, warp, eps);
    e * range_height_at(seed, d) * t
}

/// `mountains_amplitude * mountains_shape`; gated in [`compose_v3`].
#[must_use]
pub fn mountains_at(seed: u64, p: &TerrainParams, d: DVec3) -> f64 {
    p.mountains_amplitude * mountains_shape(seed, p, d)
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
    let w = 0.25 + 0.75 * mask;
    let g = smoothstep(p.range_gate_lo, p.range_gate_hi, mask);
    let s = p.relief_scale;
    let (ridge, hills, mtn) = (ridge * s, hills * s, mtn * s);
    (base + detail * w + ridge * w + hills * (1.0 - 0.6 * g) + mtn * g).max(p.sea_level)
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
        let p = &self.params;
        let base = base_at(self.seeds.base, p, d);
        let detail = detail_at(self.seeds.detail, p, d);
        let mask = mask_at(self.seeds.mask, p, d);
        let height = if p.generator_version >= 3 {
            let ridge = ridge_at_v3(self.seeds.ridge, p, d);
            let hills = hills_at(self.seeds.hills, p, d);
            let mtn = if mask <= p.range_gate_lo {
                0.0
            } else {
                mountains_at(self.seeds.mountains, p, d)
            };
            compose_v3(p, base, detail, mask, ridge, hills, mtn)
        } else if p.generator_version >= 2 {
            let ridge = ridge_at(self.seeds.ridge, p, d);
            compose_v2(p, base, detail, mask, ridge)
        } else {
            compose(p, base, detail, mask)
        };
        TerrainSample { height, mask }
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
        fill_patch(id.0, self.cells_per_edge, out, |d| {
            if mask_at(mask_seed, &p, d) <= p.range_gate_lo {
                0.0
            } else {
                mountains_at(seed, &p, d)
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
        };
        Ok(Self {
            params,
            seeds,
            cells_per_edge,
            stack,
        })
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
                .map(
                    |(((((&base, &detail), &mask), &ridge), &hills), &mtn)| TerrainSample {
                        height: compose_v3(&self.params, base, detail, mask, ridge, hills, mtn),
                        mask,
                    },
                )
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
                .map(|(((&base, &detail), &mask), &ridge)| TerrainSample {
                    height: compose_v2(&self.params, base, detail, mask, ridge),
                    mask,
                })
                .collect();
        }
        b.iter()
            .zip(d)
            .zip(m)
            .map(|((&base, &detail), &mask)| TerrainSample {
                height: compose(&self.params, base, detail, mask),
                mask,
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
