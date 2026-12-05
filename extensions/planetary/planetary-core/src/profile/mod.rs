//! Seeded planet profile types (Phase 18). Plain data only; settings are not applied to
//! rendering here (D-03). `from_seed` and the archetype table arrive in plan 18-02.

pub mod stream;
pub mod table;

/// First-phase archetypes (D-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archetype {
    RockyAirless,
    Desert,
    Ice,
}

impl Archetype {
    pub const ALL: [Archetype; 3] = [Archetype::RockyAirless, Archetype::Desert, Archetype::Ice];

    pub const fn name(self) -> &'static str {
        match self {
            Archetype::RockyAirless => "rocky-airless",
            Archetype::Desert => "desert",
            Archetype::Ice => "ice",
        }
    }

    /// Exact match against the fixed list; unknown text is `None` (untrusted CLI input).
    pub fn from_name(name: &str) -> Option<Archetype> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }
}

/// Atmosphere presence for the first-phase archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtmosphereLevel {
    None,
    Thin,
}

/// Complete planet description derived from a world seed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanetProfile {
    /// World seed the profile was derived from.
    pub seed: u64,
    pub archetype: Archetype,
    /// Radius in Earth radii.
    pub radius_earth: f64,
    /// Mass in Earth masses.
    pub mass_earth: f64,
    /// Surface gravity in m/s^2.
    pub surface_gravity_ms2: f64,
    /// Sidereal rotation period in hours.
    pub rotation_period_h: f64,
    /// Axial tilt in degrees.
    pub axial_tilt_deg: f64,
    /// Star effective temperature in kelvin.
    pub star_temperature_k: f64,
    /// Orbital distance in astronomical units.
    pub star_distance_au: f64,
    /// Star colour, linear RGB in [0, 1].
    pub star_colour: [f64; 3],
    pub atmosphere: AtmosphereLevel,
    /// Relative atmosphere thickness (0 = none).
    pub atmosphere_thickness: f64,
    /// Atmosphere scattering colour, linear RGB in [0, 1].
    pub atmosphere_colour: [f64; 3],
    pub clouds: bool,
    pub water: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archetype_name_round_trip() {
        for a in Archetype::ALL {
            assert_eq!(Archetype::from_name(a.name()), Some(a));
        }
        assert_eq!(Archetype::from_name("gas-giant"), None);
        assert_eq!(Archetype::from_name(""), None);
    }
}
