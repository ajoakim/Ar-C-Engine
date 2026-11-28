//! Belt envelope (11-06F): range, coverage, gaps and the Lipschitz bound used by the LOD model.

use engine_sdk::DVec3;
use engine_sdk::procedural::splitmix64;
use planetary_core::terrain::{
    BELT_ALONG_FREQ, BELT_ALONG_LO, BELT_SPUR_FREQ, BELT_SPUR_LO, belt_lipschitz, spine_envelope,
};

const SEED: u64 = 0x0007_5EED_2026_0011;

fn unit_f(k: u64) -> f64 {
    (splitmix64(k) >> 11) as f64 / (1u64 << 53) as f64
}

fn dir(k: u64) -> DVec3 {
    let z = 2.0 * unit_f(k * 3) - 1.0;
    let t = std::f64::consts::TAU * unit_f(k * 3 + 1);
    let s = (1.0 - z * z).sqrt();
    DVec3::new(s * t.cos(), s * t.sin(), z)
}

fn mountains_seed() -> u64 {
    planetary_core::PlanetTerrain::new(SEED, planetary_core::TerrainParams::demo_v3(), 32)
        .expect("terrain")
        .seeds()
        .mountains
}

#[test]
fn envelope_is_in_unit_range_with_belts_and_gaps() {
    let sd = mountains_seed();
    let n = 60_000u64;
    let (mut zero, mut half, mut full) = (0u64, 0u64, 0u64);
    for k in 0..n {
        let e = spine_envelope(sd, dir(k + 5));
        assert!((0.0..=1.0).contains(&e), "envelope {e}");
        if e == 0.0 {
            zero += 1;
        }
        if e > 0.5 {
            half += 1;
        }
        if e > 0.95 {
            full += 1;
        }
    }
    let (zero, half, full) = (
        zero as f64 / n as f64,
        half as f64 / n as f64,
        full as f64 / n as f64,
    );
    eprintln!("envelope: zero {zero:.3} above 0.5 {half:.3} above 0.95 {full:.3}");
    // Plains between the belts: most of the planet carries no belt at all.
    assert!(zero >= 0.45, "gaps share {zero}");
    // Belts exist: a few percent of the surface is above half height, some of it at crest height.
    assert!((0.02..=0.25).contains(&half), "belt share {half}");
    assert!(full > 0.003, "crest share {full}");
}

/// The envelope never changes faster than the Lipschitz constant proved in `LodModel`.
#[test]
fn envelope_respects_the_lipschitz_bound() {
    let sd = mountains_seed();
    let g = 1.5 * 3.0f64.sqrt();
    let mut worst = 0.0f64;
    for k in 0..30_000u64 {
        let a = dir(k + 11);
        let tangent = a.cross(dir(k + 40_000)).normalize();
        for s in [3e-5, 3e-4, 3e-3, 3e-2] {
            let b = (a + tangent * s).normalize();
            let angle = a.dot(b).clamp(-1.0, 1.0).acos();
            let de = (spine_envelope(sd, a) - spine_envelope(sd, b)).abs();
            let bound = belt_lipschitz() * angle
                + 1.5 * (1.0 - BELT_SPUR_LO) / BELT_SPUR_LO * (g * BELT_SPUR_FREQ * angle).min(1.0)
                + 1.5 * (1.0 - BELT_ALONG_LO) / 0.4 * (g * BELT_ALONG_FREQ * angle).min(1.0);
            assert!(
                de <= bound + 1e-12,
                "dE {de} > bound {bound} at angle {angle}"
            );
            worst = worst.max(de / bound);
        }
    }
    eprintln!("worst dE / bound = {worst:.3}");
}

/// Belts are elongated: from a belt point (envelope above 0.5) walk in 12 directions until the
/// envelope drops below 0.2; the longest run (along the belt) is much longer than the shortest
/// (across it) for most belt points.
#[test]
fn belts_are_elongated() {
    let sd = mountains_seed();
    let step = 0.002; // about 13 km
    let max_steps = 120; // about 1500 km
    let mut ratios = Vec::new();
    for k in 0..40_000u64 {
        let a = dir(k + 3);
        if spine_envelope(sd, a) <= 0.5 {
            continue;
        }
        let t0 = a.cross(dir(k + 90_000)).normalize();
        let t1 = a.cross(t0).normalize();
        let (mut longest, mut shortest) = (0u32, u32::MAX);
        for i in 0..12 {
            let ang = std::f64::consts::TAU * f64::from(i) / 12.0;
            let v = t0 * ang.cos() + t1 * ang.sin();
            let mut run = 0u32;
            for j in 1..=max_steps {
                let p = (a + v * (step * f64::from(j))).normalize();
                if spine_envelope(sd, p) < 0.2 {
                    break;
                }
                run = j;
            }
            longest = longest.max(run);
            shortest = shortest.min(run);
        }
        ratios.push(f64::from(longest.max(1)) / f64::from(shortest.max(1)));
    }
    ratios.sort_by(|a, b| a.total_cmp(b));
    let med = ratios[ratios.len() / 2];
    eprintln!(
        "belt points {}: median longest/shortest run {med:.2}",
        ratios.len()
    );
    assert!(ratios.len() > 300);
    assert!(med >= 3.0, "median elongation {med}");
}
