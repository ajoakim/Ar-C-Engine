//! Realism diagnostic (11-06G): the generator-v3 heightfield statistics against published
//! general figures for Earth. The numbers are printed (run with `--nocapture`) and recorded in the
//! plan summary; the asserted bands are wide on purpose (this is a procedural planet, not a
//! reconstruction) but they fail if the hypsometry drifts away from an Earth-like shape.
//!
//! Targets (approximate, general published figures: land share of the surface from NOAA/USGS
//! summaries, about 29.2 percent; the land hypsometric curve from Harrison et al. 1983 and
//! ETOPO1, Amante and Eakins 2009: mean land elevation about 840 m, roughly 25 percent of land
//! above 1 km, 10 percent above 2 km, 3 percent above 4 km, highest summits near 8.8 km; typical
//! land slope at 1 km resolution of a few degrees, rising with altitude).

use engine_sdk::DVec3;
use engine_sdk::procedural::splitmix64;
use planetary_core::terrain::spine_envelope_c;
use planetary_core::{PlanetTerrain, TerrainParams};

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

fn pct(v: &[f64], f: f64) -> f64 {
    v[((v.len() - 1) as f64 * f) as usize]
}

struct Stats {
    land_frac: f64,
    mean: f64,
    median: f64,
    above_1km: f64,
    above_2km: f64,
    above_4km: f64,
    p99: f64,
    slope_med: [f64; 3],
}

fn measure(relief: f64, seed: u64) -> Stats {
    let p = TerrainParams {
        relief_scale: relief,
        ..TerrainParams::demo_v3()
    };
    let t = PlanetTerrain::new(seed, p, 32).expect("terrain");
    let sea = p.sea_level;
    let n = 120_000u64;
    let mut land = Vec::new();
    // Slope samples (degrees over a 2 km baseline) split by altitude: below 500 m, 500 to 2000 m,
    // above 2000 m.
    let mut slopes: [Vec<f64>; 3] = [vec![], vec![], vec![]];
    let step = 2000.0 / p.radius;
    for k in 0..n {
        let d = dir(k + 17);
        let h = t.height_at_dir(d) - sea;
        if h <= 1.0 {
            continue;
        }
        land.push(h);
        let axis = if d.x.abs() < 0.9 {
            DVec3::new(1.0, 0.0, 0.0)
        } else {
            DVec3::new(0.0, 1.0, 0.0)
        };
        let e1 = d.cross(axis).normalize();
        let d2 = (d + e1 * step).normalize();
        let h2 = t.height_at_dir(d2) - sea;
        if h2 > 1.0 {
            let slope = ((h2 - h).abs() / 2000.0).atan().to_degrees();
            let band = if h < 500.0 {
                0
            } else if h < 2000.0 {
                1
            } else {
                2
            };
            slopes[band].push(slope);
        }
    }
    land.sort_by(|a, b| a.total_cmp(b));
    for s in &mut slopes {
        s.sort_by(|a, b| a.total_cmp(b));
    }
    let frac = |thr: f64| land.iter().filter(|h| **h > thr).count() as f64 / land.len() as f64;
    Stats {
        land_frac: land.len() as f64 / n as f64,
        mean: land.iter().sum::<f64>() / land.len() as f64,
        median: pct(&land, 0.5),
        above_1km: frac(1000.0),
        above_2km: frac(2000.0),
        above_4km: frac(4000.0),
        p99: pct(&land, 0.99),
        slope_med: [
            pct(&slopes[0], 0.5),
            pct(&slopes[1], 0.5),
            pct(&slopes[2], 0.5),
        ],
    }
}

fn show(tag: &str, s: &Stats) {
    eprintln!(
        "{tag}: land {:.3} (Earth 0.292) | land mean {:.0} m (840) median {:.0} m (about 400) p99 {:.0} m | above 1 km {:.3} (0.25) 2 km {:.3} (0.10) 4 km {:.3} (0.03) | median slope deg over 2 km, <500 m {:.2}, 500-2000 m {:.2}, >2000 m {:.2}",
        s.land_frac,
        s.mean,
        s.median,
        s.p99,
        s.above_1km,
        s.above_2km,
        s.above_4km,
        s.slope_med[0],
        s.slope_med[1],
        s.slope_med[2],
    );
}

#[test]
fn hypsometry_is_earth_like() {
    for seed in [SEED, SEED ^ 0x1234_5678, SEED ^ 0x9ABC_DEF0] {
        let s = measure(1.0, seed);
        show(&format!("seed {seed:#x} relief 1"), &s);
        // Land share: a minority of the sphere near Earth's 29 percent; the continent layer is a
        // low-frequency fbm, so the share depends on the seed (0.125 to 0.30 over the seeds tried).
        assert!(
            (0.10..=0.42).contains(&s.land_frac),
            "land share {}",
            s.land_frac
        );
        // Land is mostly low: median far below the mean (right-skewed curve), mean in the
        // few-hundred-metre range of Earth (840 m).
        assert!(s.median < s.mean, "median {} mean {}", s.median, s.mean);
        assert!((300.0..=1300.0).contains(&s.mean), "land mean {}", s.mean);
        // Upper tail: a real but small share of the land is high.
        assert!(
            (0.08..=0.45).contains(&s.above_1km),
            "above 1 km {}",
            s.above_1km
        );
        assert!(
            (0.01..=0.20).contains(&s.above_2km),
            "above 2 km {}",
            s.above_2km
        );
        assert!(s.above_4km <= 0.08, "above 4 km {}", s.above_4km);
        assert!(s.p99 > 2000.0 && s.p99 < 9000.0, "p99 {}", s.p99);
        // Slopes rise with altitude.
        assert!(
            s.slope_med[0] <= s.slope_med[1] && s.slope_med[1] <= s.slope_med[2],
            "slope medians {:?}",
            s.slope_med
        );
    }
}

#[test]
fn relief_scale_only_raises_the_upper_tail() {
    let a = measure(1.0, SEED);
    let b = measure(3.0, SEED);
    show("relief 3", &b);
    assert!(b.p99 > a.p99 * 1.3, "p99 {} vs {}", b.p99, a.p99);
    assert!(b.above_2km > a.above_2km);
    // Exaggerating relief must not flood or raise the land (the ridge mean is removed).
    assert!(
        (b.land_frac - a.land_frac).abs() < 0.12,
        "land share {} vs {}",
        b.land_frac,
        a.land_frac
    );
}

/// Slope inside the belt cores (envelope above 0.6, land above 1.5 km): over a 1 km baseline the ranges are steep, as
/// Earth mountain slopes are (SRTM-class DEMs: median 15 to 30 degrees in high-relief terrain).
#[test]
fn belts_are_steep() {
    let p = TerrainParams::demo_v3();
    let t = PlanetTerrain::new(0x0007_5EED_2026_0001, p, 32).expect("terrain");
    let step = 1000.0 / p.radius;
    let mut sl = Vec::new();
    for k in 0..400_000u64 {
        let d = dir(k + 5);
        if t.height_at_dir(d) - p.sea_level < 1500.0
            || spine_envelope_c(t.seeds().mountains, d, 1.0) < 0.6
        {
            continue;
        }
        let axis = if d.x.abs() < 0.9 {
            DVec3::new(1.0, 0.0, 0.0)
        } else {
            DVec3::new(0.0, 1.0, 0.0)
        };
        let e1 = d.cross(axis).normalize();
        let d2 = (d + e1 * step).normalize();
        let dh = (t.height_at_dir(d2) - t.height_at_dir(d)).abs();
        sl.push((dh / 1000.0).atan().to_degrees());
        if sl.len() >= 6000 {
            break;
        }
    }
    sl.sort_by(|a, b| a.total_cmp(b));
    eprintln!(
        "slope over 1 km in belt cores: n {} p50 {:.1} p90 {:.1} p99 {:.1} deg",
        sl.len(),
        pct(&sl, 0.5),
        pct(&sl, 0.9),
        pct(&sl, 0.99)
    );
    assert!(sl.len() > 500);
    assert!(pct(&sl, 0.9) > 7.0, "p90 {}", pct(&sl, 0.9));
}
