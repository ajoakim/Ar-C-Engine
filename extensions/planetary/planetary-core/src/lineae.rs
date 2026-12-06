//! Seeded ridge ("lineae") layer for ice worlds (Phase 21, ARCH-03).
//!
//! Each of `LINES` fractures is a gently bent great circle: the signed offset `s` of a direction from
//! a seeded plane through the centre (`n . d`) plus a quadratic bend along the line, a double ridge
//! (two crests with a shallow trough between) of seeded width, and a smooth fade out towards both
//! ends so the line is long but finite. Only `+ - * /` and `sqrt` are used, so results are
//! bit-identical on every platform. Heights scale with the planet radius.

use engine_sdk::DVec3;
use engine_sdk::procedural::{splitmix64, unit_f64};

const LINES: u64 = 14;
/// Crest height on an Earth-sized planet (metres); scales with the radius.
const CREST_EARTH_M: f64 = 2500.0;
/// Trough depth as a fraction of the crest height.
const TROUGH_FRAC: f64 = 0.35;
/// Half-width range of a line (unit-sphere chord, about radians).
const WIDTH: (f64, f64) = (0.012, 0.030);
/// Cosine of the angular half-length of a line (0.88 is about 0.5 rad, 0.36 about 1.2 rad).
const COS_LEN: (f64, f64) = (0.36, 0.88);
/// Width (in cosine units) of the fade at each end.
const FADE: f64 = 0.25;
/// Largest bend coefficient (offset per squared along-line coordinate).
const BEND: f64 = 0.15;
/// Colour stain half-width in units of the line width.
const STAIN_WIDTH: f64 = 2.2;

/// Largest crest height in metres on a planet of `radius_m` (`lineae_height` never exceeds it).
#[must_use]
pub fn crest_max_m(radius_m: f64) -> f64 {
    CREST_EARTH_M * radius_m / 6_371_000.0
}

/// Deepest trough in metres (positive number).
#[must_use]
pub fn trough_max_m(radius_m: f64) -> f64 {
    TROUGH_FRAC * crest_max_m(radius_m)
}

/// Deepest an ice crater bowl goes: flat-floored, shallow impact pits.
#[must_use]
pub fn crater_floor_cap_m(radius_m: f64) -> f64 {
    1500.0 * radius_m / 6_371_000.0
}

fn smooth(x: f64) -> f64 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bump(x: f64) -> f64 {
    if x.abs() >= 1.0 {
        0.0
    } else {
        let q = 1.0 - x * x;
        q * q
    }
}

fn unit_or(v: DVec3, fallback: DVec3) -> DVec3 {
    let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
    if l2 < 1.0e-6 { fallback } else { v / l2.sqrt() }
}

fn cross(a: DVec3, b: DVec3) -> DVec3 {
    DVec3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn dot(a: DVec3, b: DVec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

/// Height (metres) and colour stain (`0..=1`) of the lines at `d`.
fn eval(seed: u64, radius_m: f64, d: DVec3) -> (f64, f64) {
    let crest = crest_max_m(radius_m);
    let (mut height, mut stain) = (0.0, 0.0_f64);
    for i in 0..LINES {
        let h = splitmix64(seed ^ i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let r = |k: u64| unit_f64(splitmix64(h ^ k)) * 2.0 - 1.0;
        let n = unit_or(DVec3::new(r(1), r(2), r(3)), DVec3::Z);
        let u = DVec3::new(r(4), r(5), r(6));
        let c = unit_or(u - n * dot(u, n), DVec3::X);
        // Fade along the line: 1 near the centre direction, 0 beyond the half-length.
        let cos_len = COS_LEN.0 + (COS_LEN.1 - COS_LEN.0) * unit_f64(splitmix64(h ^ 7));
        let fade = smooth((dot(d, c) - cos_len) / FADE);
        if fade <= 0.0 {
            continue;
        }
        let t = cross(n, c);
        let a = dot(d, t);
        let bend = BEND * r(8);
        let s = dot(d, n) + bend * a * a;
        let w = WIDTH.0 + (WIDTH.1 - WIDTH.0) * unit_f64(splitmix64(h ^ 9));
        let x = s.abs() / w;
        let strength = 0.5 + 0.5 * unit_f64(splitmix64(h ^ 10));
        let p = bump((x - 0.5) / 0.35) - TROUGH_FRAC * bump(x / 0.3);
        height += crest * strength * fade * p;
        let st = (1.0 - smooth(x / STAIN_WIDTH)) * fade * strength;
        stain = stain.max(st);
    }
    (height.clamp(-trough_max_m(radius_m), crest), stain)
}

/// Ridge height offset (metres, crests positive, central troughs negative) at unit direction `d`.
#[must_use]
pub fn lineae_height(seed: u64, radius_m: f64, d: DVec3) -> f64 {
    eval(seed, radius_m, d).0
}

/// Colour stain of the lines at `d`: 1 on a line, falling smoothly to 0 a couple of widths away.
#[must_use]
pub fn lineae_stain(seed: u64, d: DVec3) -> f64 {
    eval(seed, 1.0, d).1
}

/// Bound (metres) of the height change the layer can cause across a sample spacing of `angle`
/// radians (LOD residual): the profile slope is at most 6.3 crest heights per half-width, the
/// narrowest line is `WIDTH.0`, up to two lines overlap and the bend stretches the offset by at
/// most 1.5; never more than the full crest-to-trough range.
#[must_use]
pub fn residual_bound_m(radius_m: f64, angle: f64) -> f64 {
    let slope = 2.0 * 1.5 * 6.3 / WIDTH.0;
    (slope * crest_max_m(radius_m) * angle).min(crest_max_m(radius_m) + trough_max_m(radius_m))
}
