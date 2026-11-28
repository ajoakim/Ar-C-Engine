//! Crease guard (11-06C, ADR-0020): the v3 mountains and ridge shapes must not carry a C0 crease.
//! Linear interpolation between mesh vertices cuts a crest by about `slope_jump * step`, which shows
//! as a regular tooth row that grows with `relief_scale`. The test interpolates true heights at
//! the vertex step along lines through mountain-mask sites and compares the interpolation error
//! divided by the step with the same terrain built with an almost sharp crease (the twin; 11-06E
//! replaced the absolute bound, see below). The negative control checks that the twin is clearly
//! worse, so the comparison can tell a rounded crease from a sharp one.

use engine_sdk::DVec3;
use engine_sdk::procedural::splitmix64;
use planetary_core::terrain::{
    compose_v3, continent_pref, hills_at, mountains_shape_c, smoothstep, spine_envelope,
};
use planetary_core::{PlanetTerrain, TerrainParams, base_at, detail_at, mask_at, ridge_at};

const SEED: u64 = 0x0007_5EED_2026_0011;
const SITES: usize = 320;
const INTERVALS: usize = 32;
/// Vertex steps in meters (about hex L12 / L10 spacing).
const STEPS: [f64; 2] = [17.0, 67.0];

fn unit_f(k: u64) -> f64 {
    (splitmix64(k) >> 11) as f64 / (1u64 << 53) as f64
}

fn dir(k: u64) -> DVec3 {
    let mut i = 0u64;
    loop {
        let base = k.wrapping_mul(0x9E37_79B9).wrapping_add(i.wrapping_mul(3));
        let v = DVec3::new(
            unit_f(base) * 2.0 - 1.0,
            unit_f(base + 1_000_003) * 2.0 - 1.0,
            unit_f(base + 2_000_003) * 2.0 - 1.0,
        );
        let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
        if l2 > 0.01 && l2 <= 1.0 {
            let l = l2.sqrt();
            return DVec3::new(v.x / l, v.y / l, v.z / l);
        }
        i += 1;
    }
}

fn scaled(scale: f64) -> TerrainParams {
    TerrainParams {
        relief_scale: scale,
        ..TerrainParams::demo_v3()
    }
}

/// Mountain sites: gate above 0.8, above sea level and on a belt (envelope above 0.3, 11-06F), so
/// the mountains term is active.
fn sites(t: &PlanetTerrain) -> Vec<DVec3> {
    let p = t.params();
    let mut out = Vec::new();
    let mut k = 0u64;
    while out.len() < SITES {
        let d = dir(k + 5000);
        k += 1;
        let s = t.sample(d);
        let g = smoothstep(p.range_gate_lo, p.range_gate_hi, s.mask);
        if g > 0.8 && s.height > p.sea_level + 50.0 && spine_envelope(t.seeds().mountains, d) > 0.3
        {
            out.push(d);
        }
        assert!(k < 200_000, "not enough mountain sites");
    }
    out
}

/// Height of the same terrain with an almost sharp mountains crease (`eps` 1e-4 instead of
/// `MTN_CREASE_EPS`) and the unrounded v2 ridge shape: the pre-11-06C look, rebuilt on the 11-06E
/// shape so that the control differs from the real terrain only by the crease rounding.
fn old_height(t: &PlanetTerrain, d: DVec3) -> f64 {
    let p = t.params();
    let s = t.seeds();
    let base = base_at(s.base, p, d);
    let detail = detail_at(s.detail, p, d);
    let mask = mask_at(s.mask, p, d);
    let ridge = ridge_at(s.ridge, p, d);
    let hills = hills_at(s.hills, p, d);
    // 11-06G: same continental preference as the real height, only the crease width differs.
    let mtn =
        p.mountains_amplitude * mountains_shape_c(s.mountains, p, d, 1e-4, continent_pref(p, base));
    compose_v3(p, base, detail, mask, ridge, hills, mtn)
}

/// Max over a 2 km-class line of `|true - linear interpolation between vertices| / step`.
fn crease_error(
    t: &PlanetTerrain,
    site: DVec3,
    k: u64,
    step: f64,
    height: &dyn Fn(DVec3) -> f64,
) -> f64 {
    let radius = t.params().radius;
    let axis = if site.x.abs() < 0.8 {
        DVec3::new(1.0, 0.0, 0.0)
    } else {
        DVec3::new(0.0, 1.0, 0.0)
    };
    let e1 = site.cross(axis).normalize();
    let e2 = site.cross(e1);
    let a = unit_f(k + 91) * std::f64::consts::TAU;
    let tangent = e1 * a.cos() + e2 * a.sin();
    let at = |s: f64| (site + tangent * (s / radius)).normalize();
    let phase = unit_f(k + 7) * step;
    let h: Vec<f64> = (0..=INTERVALS)
        .map(|i| height(at(phase + i as f64 * step)))
        .collect();
    let mut worst = 0.0f64;
    for i in 0..INTERVALS {
        for f in [0.25, 0.5, 0.75] {
            let truth = height(at(phase + (i as f64 + f) * step));
            let lerp = h[i] + (h[i + 1] - h[i]) * f;
            worst = worst.max((truth - lerp).abs() / step);
        }
    }
    worst
}

fn stats(
    t: &PlanetTerrain,
    sites: &[DVec3],
    step: f64,
    height: &dyn Fn(DVec3) -> f64,
) -> (f64, f64) {
    let mut v: Vec<f64> = sites
        .iter()
        .enumerate()
        .map(|(k, s)| crease_error(t, *s, k as u64, step, height))
        .collect();
    v.sort_by(|a, b| a.total_cmp(b));
    (v[(v.len() - 1) * 9 / 10], v[v.len() - 1])
}

/// The rounded crease must remove most of the interpolation error of its sharp twin (the same
/// terrain with `eps` 1e-4): the regular tooth row of a C0 crease is exactly that excess. The error
/// of rough fine octaves under-sampled by a long step is common to both and is not the sawtooth, so
/// the bound is relative to the twin (11-06E; the pre-11-06E absolute bound of 0.05 per relief unit
/// measured the roughness of the finest octave at the 67 m step, which the 11-06E octaves raise).
const MAX_RATIO_TO_SHARP_TWIN: f64 = 0.8;
/// At the 67 m step the 11-06E fine octaves (105 m and 53 m wavelengths) are under-sampled, so the
/// roughness they add is common to the rounded terrain and its twin; the bound there is only that
/// rounding does not make it worse.
const MAX_RATIO_UNDERSAMPLED: f64 = 0.95;

#[test]
fn rounded_crease_keeps_interpolation_error_small_at_relief_1_2_3() {
    let mut bad = Vec::new();
    for scale in [1.0, 2.0, 3.0] {
        let t = PlanetTerrain::new(SEED, scaled(scale), 32).expect("terrain");
        let s = sites(&t);
        for step in STEPS {
            let (p90, max) = stats(&t, &s, step, &|d| t.height_at_dir(d));
            let (op90, omax) = stats(&t, &s, step, &|d| old_height(&t, d));
            eprintln!(
                "relief {scale} step {step}: rounded p90 {p90:.4} max {max:.4} | sharp twin p90 {op90:.4} max {omax:.4} | ratio p90 {:.3} max {:.3}",
                p90 / op90,
                max / omax
            );
            let lim = if step < 30.0 {
                MAX_RATIO_TO_SHARP_TWIN
            } else {
                MAX_RATIO_UNDERSAMPLED
            };
            if p90 > lim * op90 || max > lim * omax {
                bad.push(format!("relief {scale} step {step}"));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "rounding does not beat the sharp twin: {bad:?}"
    );
}

/// Negative control: the sharp twin has a clearly larger error than the rounded terrain at the
/// short step (so the comparison above can tell a rounded crease from a sharp one),.
#[test]
fn negative_control_sharp_twin_violates_the_bound() {
    for scale in [1.0, 2.0, 3.0] {
        let t = PlanetTerrain::new(SEED, scaled(scale), 32).expect("terrain");
        let s = sites(&t);
        let step = STEPS[0];
        let (_, max) = stats(&t, &s, step, &|d| t.height_at_dir(d));
        let (_, omax) = stats(&t, &s, step, &|d| old_height(&t, d));
        assert!(
            omax > 1.25 * max,
            "relief {scale}: sharp {omax:.4} vs rounded {max:.4}"
        );
    }
}
