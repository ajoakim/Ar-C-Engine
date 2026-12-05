//! Archetype table: weights, parameter ranges and per-archetype settings (D-01, D-03).
//! Only the three first-phase archetypes exist; ranges narrow the catalog's common ranges.

use super::{Archetype, AtmosphereLevel};

/// Ranges are `(lo, hi)`; Earth = 1 for radius, density and thickness.
#[derive(Debug, Clone, Copy)]
pub struct ArchetypeSpec {
    pub archetype: Archetype,
    pub weight: u32,
    pub radius_earth: (f64, f64),
    pub density_earth: (f64, f64),
    pub rotation_h: (f64, f64),
    pub tilt_deg: (f64, f64),
    pub star_k: (f64, f64),
    pub star_au: (f64, f64),
    pub atmosphere: AtmosphereLevel,
    pub thickness: (f64, f64),
    /// Atmosphere colour before the grey shift; unused when there is no atmosphere.
    pub hue_base: [f64; 3],
    /// How far (0..1) the hue can move toward neutral grey.
    pub hue_span: f64,
    pub clouds: bool,
    /// For ice this means a frozen ocean; rendering comes in a later phase.
    pub water: bool,
}

pub const TOTAL_WEIGHT: u32 = 36;

pub const TABLE: [ArchetypeSpec; 3] = [
    ArchetypeSpec {
        archetype: Archetype::RockyAirless,
        weight: 14,
        radius_earth: (0.3, 0.9),
        density_earth: (0.6, 1.0),
        rotation_h: (20.0, 700.0),
        tilt_deg: (0.0, 10.0),
        star_k: (4500.0, 7500.0),
        star_au: (0.4, 1.2),
        atmosphere: AtmosphereLevel::None,
        thickness: (0.0, 0.0),
        hue_base: [0.0, 0.0, 0.0],
        hue_span: 0.0,
        clouds: false,
        water: false,
    },
    ArchetypeSpec {
        archetype: Archetype::Desert,
        weight: 14,
        radius_earth: (0.4, 1.3),
        density_earth: (0.6, 1.0),
        rotation_h: (10.0, 40.0),
        tilt_deg: (0.0, 40.0),
        star_k: (4500.0, 7000.0),
        star_au: (1.2, 2.0),
        atmosphere: AtmosphereLevel::Thin,
        thickness: (0.02, 0.3),
        hue_base: [0.85, 0.6, 0.35],
        hue_span: 0.5,
        clouds: false,
        water: false,
    },
    ArchetypeSpec {
        archetype: Archetype::Ice,
        weight: 8,
        radius_earth: (0.3, 0.9),
        density_earth: (0.4, 0.8),
        rotation_h: (40.0, 200.0),
        tilt_deg: (0.0, 15.0),
        star_k: (4500.0, 7000.0),
        star_au: (3.0, 10.0),
        atmosphere: AtmosphereLevel::None,
        thickness: (0.0, 0.0),
        hue_base: [0.0, 0.0, 0.0],
        hue_span: 0.0,
        clouds: false,
        water: true,
    },
];

pub fn spec_for(a: Archetype) -> &'static ArchetypeSpec {
    TABLE
        .iter()
        .find(|s| s.archetype == a)
        .expect("every archetype has a table row")
}

/// Walks cumulative weights in table order; `u` in `[0, 1)`.
pub fn pick_archetype(u: f64) -> &'static ArchetypeSpec {
    let x = ((u * TOTAL_WEIGHT as f64) as u32).min(TOTAL_WEIGHT - 1);
    let mut acc = 0;
    for s in &TABLE {
        acc += s.weight;
        if x < acc {
            return s;
        }
    }
    &TABLE[TABLE.len() - 1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::stream::{ProfileParam, stream_unit};

    #[test]
    fn weights_sum_and_boundaries() {
        assert_eq!(TABLE.iter().map(|s| s.weight).sum::<u32>(), TOTAL_WEIGHT);
        assert_eq!(pick_archetype(0.0).archetype, Archetype::RockyAirless);
        assert_eq!(
            pick_archetype(13.9 / 36.0).archetype,
            Archetype::RockyAirless
        );
        assert_eq!(pick_archetype(14.0 / 36.0).archetype, Archetype::Desert);
        assert_eq!(pick_archetype(28.0 / 36.0).archetype, Archetype::Ice);
        assert_eq!(pick_archetype(1.0 - f64::EPSILON).archetype, Archetype::Ice);
        assert_eq!(pick_archetype(1.0).archetype, Archetype::Ice); // clamped, no OOB
    }

    #[test]
    fn ranges_sane() {
        for s in &TABLE {
            for (r, lo, hi) in [
                (s.radius_earth, 0.3, 2.0),
                (s.tilt_deg, 0.0, 40.0),
                (s.star_k, 3000.0, 9000.0),
                (s.density_earth, 0.1, 5.0),
                (s.rotation_h, 1.0, 1000.0),
                (s.star_au, 0.1, 50.0),
                (s.thickness, 0.0, 1.0),
            ] {
                assert!(
                    r.0 <= r.1 && r.0 >= lo && r.1 <= hi,
                    "{:?} {:?}",
                    s.archetype,
                    r
                );
            }
            assert_eq!(
                s.atmosphere == AtmosphereLevel::None,
                s.thickness == (0.0, 0.0)
            );
            assert!(!s.clouds);
        }
    }

    #[test]
    fn distribution_within_three_points() {
        let n = 20000u64;
        let mut c = [0u32; 3];
        for seed in 0..n {
            let a = pick_archetype(stream_unit(seed, ProfileParam::Archetype)).archetype;
            c[Archetype::ALL.iter().position(|&x| x == a).unwrap()] += 1;
        }
        for (i, s) in TABLE.iter().enumerate() {
            let got = c[i] as f64 / n as f64;
            let want = s.weight as f64 / TOTAL_WEIGHT as f64;
            assert!(
                (got - want).abs() < 0.03,
                "{:?} {got} vs {want}",
                s.archetype
            );
        }
    }
}
