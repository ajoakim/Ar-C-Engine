//! Independent seeded streams for planet profile parameters (D-05).
//!
//! Each parameter owns one stream derived with the terrain's `layer_seed` scheme, so a value
//! depends only on (world seed, parameter name, stream version): never on other parameters or
//! call order. Integer hash only, no RNG crate; arithmetic is `+ - *` so results are bit-identical
//! across platforms.

use engine_sdk::procedural::{layer_seed, splitmix64, unit_f64};

/// Bump to reshuffle every profile parameter for every seed.
pub const PROFILE_STREAM_VERSION: u32 = 1;

/// One profile parameter, one stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileParam {
    Archetype,
    Radius,
    Density,
    RotationPeriod,
    AxialTilt,
    StarTemperature,
    StarDistance,
    AtmosphereThickness,
    AtmosphereHue,
}

impl ProfileParam {
    pub const ALL: [ProfileParam; 9] = [
        ProfileParam::Archetype,
        ProfileParam::Radius,
        ProfileParam::Density,
        ProfileParam::RotationPeriod,
        ProfileParam::AxialTilt,
        ProfileParam::StarTemperature,
        ProfileParam::StarDistance,
        ProfileParam::AtmosphereThickness,
        ProfileParam::AtmosphereHue,
    ];

    /// Stream name; the "profile." prefix keeps it disjoint from terrain layer names.
    pub const fn name(self) -> &'static str {
        match self {
            ProfileParam::Archetype => "profile.archetype",
            ProfileParam::Radius => "profile.radius",
            ProfileParam::Density => "profile.density",
            ProfileParam::RotationPeriod => "profile.rotation_period",
            ProfileParam::AxialTilt => "profile.axial_tilt",
            ProfileParam::StarTemperature => "profile.star_temperature",
            ProfileParam::StarDistance => "profile.star_distance",
            ProfileParam::AtmosphereThickness => "profile.atmosphere_thickness",
            ProfileParam::AtmosphereHue => "profile.atmosphere_hue",
        }
    }
}

/// Seed of the parameter's stream.
pub fn stream_seed(world_seed: u64, p: ProfileParam) -> u64 {
    layer_seed(world_seed, p.name(), PROFILE_STREAM_VERSION)
}

/// The parameter's first value, in `[0, 1)`.
pub fn stream_unit(world_seed: u64, p: ProfileParam) -> f64 {
    unit_f64(splitmix64(stream_seed(world_seed, p)))
}

/// The parameter's second value (own stream, never a sibling's), in `[0, 1)`.
pub fn stream_unit2(world_seed: u64, p: ProfileParam) -> f64 {
    unit_f64(splitmix64(stream_seed(world_seed, p) ^ 1))
}

/// `lo + (hi - lo) * stream_unit`.
pub fn stream_range(world_seed: u64, p: ProfileParam, lo: f64, hi: f64) -> f64 {
    lo + (hi - lo) * stream_unit(world_seed, p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn names_distinct_and_prefixed() {
        let names: BTreeSet<_> = ProfileParam::ALL.iter().map(|p| p.name()).collect();
        assert_eq!(names.len(), ProfileParam::ALL.len());
        assert!(names.iter().all(|n| n.starts_with("profile.")));
    }

    #[test]
    fn seed_matches_layer_seed_and_unit_formula() {
        for p in ProfileParam::ALL {
            let s = stream_seed(42, p);
            assert_eq!(s, layer_seed(42, p.name(), PROFILE_STREAM_VERSION));
            let u = stream_unit(42, p);
            assert!((0.0..1.0).contains(&u));
            assert_eq!(u, unit_f64(splitmix64(s)));
            let u2 = stream_unit2(42, p);
            assert!((0.0..1.0).contains(&u2));
            assert_ne!(u, u2);
        }
    }

    #[test]
    fn range_formula() {
        let p = ProfileParam::Radius;
        assert_eq!(
            stream_range(7, p, 2.0, 5.0),
            2.0 + (5.0 - 2.0) * stream_unit(7, p)
        );
    }

    #[test]
    fn streams_independent_across_params_and_seeds() {
        for seed in [0u64, 1, 42, u64::MAX] {
            let seeds: BTreeSet<_> = ProfileParam::ALL
                .iter()
                .map(|&p| stream_seed(seed, p))
                .collect();
            assert_eq!(seeds.len(), ProfileParam::ALL.len());
            for p in ProfileParam::ALL {
                assert_ne!(stream_seed(seed, p), stream_seed(seed.wrapping_add(1), p));
            }
        }
    }
}
