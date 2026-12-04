//! Hypsometric plausibility (plan 14-08, DATA-07): a bake that is geometrically valid but not
//! Earth (flipped axis, wrong units, missing hemisphere) fails here.
//!
//! Samples cube-face lattice nodes weighted by solid angle, through the public `HeightProvider`
//! and water-class API only. The fixture test checks the machinery; the real-pack test checks
//! Earth facts and is skipped with a message when `target/earth/gebco-l6s` (or `gebco-l5`) is
//! absent.

use std::path::{Path, PathBuf};

use planetary_core::{Face, HeightProvider, SurfaceClass, lattice_dir};
use planetary_dataset::Dataset;

const BIN_M: f64 = 100.0;
const BINS: usize = 100; // land 0..10000 m
const MAX_SAMPLES: f64 = 2.0e6;

#[derive(Debug, PartialEq)]
struct Stats {
    ocean_fraction: f64,
    mean_land: f64,
    p99_land: f64,
    min: f64,
    max: f64,
}

fn dot(a: [i32; 3], d: engine_sdk::DVec3) -> f64 {
    f64::from(a[0]) * d.x + f64::from(a[1]) * d.y + f64::from(a[2]) * d.z
}

fn stats(ds: &dyn HeightProvider) -> Stats {
    // Largest level whose six lattices stay under the sample budget, capped by the pack.
    let mut k = ds.max_sample_level();
    while 6.0 * (f64::from(1u32 << k) + 1.0).powi(2) > MAX_SAMPLES {
        k -= 1;
    }
    let g = 1u64 << k;
    let (mut w_ocean, mut w_land, mut w_land_h) = (0.0, 0.0, 0.0);
    let mut hist = [0.0f64; BINS];
    for face in Face::ALL {
        let b = face.basis();
        for gv in 0..=g {
            for gu in 0..=g {
                let d = lattice_dir(face, gu, gv, g);
                let h = ds.height_at_dir(d, k).expect("height");
                // Solid angle of an equal-angle node: (1+a^2)(1+b^2)/(1+a^2+b^2)^1.5 = (1+a^2)(1+b^2) dn^3
                // with a, b the face tangent coordinates; shared face borders count half.
                let dn = dot(b.n, d);
                let (a, c) = (dot(b.u, d) / dn, dot(b.v, d) / dn);
                let edge = |i: u64| if i == 0 || i == g { 0.5 } else { 1.0 };
                let w = (1.0 + a * a) * (1.0 + c * c) * dn * dn * dn * edge(gu) * edge(gv);
                let ocean = match ds.surface_at_dir(d, h) {
                    Some(s) => s.class == SurfaceClass::Ocean,
                    None => h <= 0.0,
                };
                if ocean {
                    w_ocean += w;
                } else {
                    w_land += w;
                    w_land_h += w * h;
                    let bin = ((h.max(0.0) / BIN_M) as usize).min(BINS - 1);
                    hist[bin] += w;
                }
            }
        }
    }
    let mut acc = 0.0;
    let mut p99 = 0.0;
    for (i, wb) in hist.iter().enumerate() {
        acc += wb;
        if acc >= 0.99 * w_land {
            p99 = (i as f64 + 1.0) * BIN_M;
            break;
        }
    }
    // Extremes are single nodes a coarse lattice misses (Everest), so read the stored extent.
    let (min, max) = ds.height_extent();
    Stats {
        ocean_fraction: w_ocean / (w_ocean + w_land),
        mean_land: w_land_h / w_land,
        p99_land: p99,
        min,
        max,
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn earth_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../target/earth")
        .join(name)
}

#[test]
fn fixture_stats_are_deterministic_and_mixed() {
    let ds = Dataset::open(&fixture_dir()).expect("fixture");
    let (a, b) = (stats(&ds), stats(&ds));
    assert_eq!(a, b);
    assert!(a.ocean_fraction > 0.0 && a.ocean_fraction < 1.0, "{a:?}");
}

#[test]
fn real_pack_is_earth_like() {
    let Some(ds) = ["gebco-l6s", "gebco-l5"]
        .iter()
        .find_map(|n| Dataset::open(&earth_dir(n)).ok().map(|d| (*n, d)))
    else {
        eprintln!(
            "SKIP real pack: target/earth/gebco-l6s and gebco-l5 not available; run planetary-bake"
        );
        return;
    };
    let (name, ds) = ds;
    let s = stats(&ds);
    eprintln!("hypsometry {name}: {s:?}");
    // Earth facts: about 71 percent ocean, mean land elevation about 840 m. Bounds are wide
    // because GEBCO here is ice-surface (Antarctica and Greenland count as land at ice height).
    assert!((0.68..=0.74).contains(&s.ocean_fraction), "ocean {s:?}");
    assert!((600.0..=1000.0).contains(&s.mean_land), "mean land {s:?}");
    assert!((2500.0..=5500.0).contains(&s.p99_land), "p99 land {s:?}");
    assert!(s.min < -10000.0, "min {s:?}");
    assert!(s.max > 8000.0, "max {s:?}");
}
