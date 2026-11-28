//! Belt envelope (11-06G): coverage, clustering, gaps and the Lipschitz bounds used by the LOD model.

use engine_sdk::DVec3;
use engine_sdk::procedural::splitmix64;
use planetary_core::terrain::{
    VALLEY_FREQS, belt_lipschitz, mountain_warp, plateau_lipschitz, plateau_shape,
    spine_envelope_c, valley_at,
};

/// Envelope with a neutral continental preference (0.5, no density shift).
fn env(sd: u64, d: DVec3) -> f64 {
    spine_envelope_c(sd, d, 0.5)
}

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
        let e = env(sd, dir(k + 5));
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
    assert!(zero >= 0.5, "gaps share {zero}");
    // Belts exist: a few percent of the surface is above half height, some of it at crest height.
    assert!((0.02..=0.3).contains(&half), "belt share {half}");
    assert!(full > 0.003, "crest share {full}");
}

/// Belts cluster: coverage per 12-degree cap is very uneven (large empty regions next to dense
/// ones), unlike a regular lattice where every cap holds about the same share.
#[test]
fn belts_cluster_and_leave_empty_regions() {
    let sd = mountains_seed();
    let caps = 240u64;
    let mut shares = Vec::new();
    for c in 0..caps {
        let centre = dir(c + 700);
        let t0 = centre.cross(dir(c + 9_000)).normalize();
        let t1 = centre.cross(t0).normalize();
        let (mut n, mut hit) = (0u32, 0u32);
        for i in 0..160u32 {
            let r = 0.21 * (f64::from(i % 16) + 0.5) / 16.0;
            let a = std::f64::consts::TAU * f64::from(i / 16) / 10.0 + f64::from(i % 16) * 0.7;
            let p = (centre + (t0 * a.cos() + t1 * a.sin()) * r).normalize();
            n += 1;
            if env(sd, p) > 0.3 {
                hit += 1;
            }
        }
        shares.push(f64::from(hit) / f64::from(n));
    }
    let empty = shares.iter().filter(|s| **s < 0.01).count() as f64 / caps as f64;
    let dense = shares.iter().filter(|s| **s > 0.15).count() as f64 / caps as f64;
    eprintln!("caps empty {empty:.3} dense {dense:.3}");
    assert!(empty >= 0.2, "empty caps {empty}");
    assert!(dense >= 0.05, "dense caps {dense}");
}

/// The envelope never changes faster than the Lipschitz constant proved in `LodModel`.
#[test]
fn envelope_respects_the_lipschitz_bound() {
    let sd = mountains_seed();
    let mut worst = 0.0f64;
    for k in 0..30_000u64 {
        let a = dir(k + 11);
        let tangent = a.cross(dir(k + 40_000)).normalize();
        for s in [3e-5, 3e-4, 3e-3, 3e-2] {
            let b = (a + tangent * s).normalize();
            let angle = a.dot(b).clamp(-1.0, 1.0).acos();
            for pref in [0.0, 1.0] {
                let de = (spine_envelope_c(sd, a, pref) - spine_envelope_c(sd, b, pref)).abs();
                let bound = belt_lipschitz() * angle;
                assert!(
                    de <= bound + 1e-12,
                    "dE {de} > bound {bound} at angle {angle}"
                );
                worst = worst.max(de / bound);
            }
            let dp = (plateau_shape(sd, a) - plateau_shape(sd, b)).abs();
            assert!(dp <= plateau_lipschitz() * angle + 1e-12, "plateau {dp}");
        }
    }
    eprintln!("worst dE / bound = {worst:.3}");
}

/// The valley field is in `[0, 1]` and obeys the bound used in the LOD proof.
#[test]
fn valley_field_is_bounded_and_lipschitz() {
    let sd = mountains_seed();
    let g = 1.5 * 3.0f64.sqrt();
    let jm = planetary_core::terrain::warp_jacobian_bound();
    let mut mean = 0.0;
    let n = 20_000u64;
    for k in 0..n {
        let a = dir(k + 31);
        let wa = mountain_warp(sd, a);
        let va = valley_at(sd, a, wa);
        assert!((0.0..=1.0).contains(&va), "valley {va}");
        mean += va;
        let tangent = a.cross(dir(k + 60_000)).normalize();
        for s in [1e-4, 1e-3, 1e-2] {
            let b = (a + tangent * s).normalize();
            let angle = a.dot(b).clamp(-1.0, 1.0).acos();
            let vb = valley_at(sd, b, mountain_warp(sd, b));
            let l = |i: usize| (g * VALLEY_FREQS[i] * jm * angle).min(1.0);
            let bound = ((6.65 * l(0) + 3.0 * l(1)) / 1.5).min(1.0);
            assert!(
                (va - vb).abs() <= bound + 1e-12,
                "dV {} > {bound}",
                (va - vb).abs()
            );
        }
    }
    eprintln!("valley mean {:.3}", mean / n as f64);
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
        if env(sd, a) <= 0.5 {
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
                if env(sd, p) < 0.2 {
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
