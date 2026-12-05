//! Seeded planet profile types (Phase 18). Plain data only; settings are not applied to
//! rendering here (D-03). Maths uses only `+ - * /` so results are bit-identical everywhere.

pub mod stream;
pub mod table;

use engine_sdk::procedural::{splitmix64, unit_f64};
use stream::{ProfileParam, stream_seed};
use table::{pick_archetype, spec_for};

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

/// (kelvin, linear rgb) knots for the star colour lookup.
const STAR_KNOTS: [(f64, [f64; 3]); 6] = [
    (3000.0, [1.0, 0.55, 0.25]),
    (4000.0, [1.0, 0.7, 0.45]),
    (5000.0, [1.0, 0.82, 0.65]),
    (6000.0, [1.0, 0.93, 0.85]),
    (7500.0, [0.9, 0.93, 1.0]),
    (9000.0, [0.78, 0.85, 1.0]),
];

fn star_colour(k: f64) -> [f64; 3] {
    let last = STAR_KNOTS.len() - 1;
    if k <= STAR_KNOTS[0].0 {
        return STAR_KNOTS[0].1;
    }
    for w in STAR_KNOTS.windows(2) {
        let ((k0, c0), (k1, c1)) = (w[0], w[1]);
        if k <= k1 {
            let t = (k - k0) / (k1 - k0);
            return [0, 1, 2].map(|i| c0[i] + (c1[i] - c0[i]) * t);
        }
    }
    STAR_KNOTS[last].1
}

impl PlanetProfile {
    /// Seed alone picks a weighted archetype; `Some(a)` forces it. Other parameters come from
    /// their own streams, so forcing the archetype the free pick chose gives the same profile.
    pub fn from_seed(seed: u64, archetype: Option<Archetype>) -> PlanetProfile {
        derive(seed, archetype, None)
    }

    /// Test hook: like `from_seed` but `param`'s stream seed is replaced (independence tests).
    #[doc(hidden)]
    pub fn from_seed_with_stream(
        seed: u64,
        archetype: Option<Archetype>,
        param: ProfileParam,
        replacement_stream_seed: u64,
    ) -> PlanetProfile {
        derive(seed, archetype, Some((param, replacement_stream_seed)))
    }

    /// Canonical bytes for goldens. Order: seed (u64 LE), archetype index, then f64 `to_bits` LE:
    /// radius, mass, gravity, rotation, tilt, star temperature, star distance, star rgb(3),
    /// thickness, atmosphere rgb(3); then atmosphere (0 none, 1 thin), clouds, water bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(124);
        b.extend_from_slice(&self.seed.to_le_bytes());
        // Exhaustive on purpose: a new archetype must get an index here (compile error otherwise).
        b.push(match self.archetype {
            Archetype::RockyAirless => 0,
            Archetype::Desert => 1,
            Archetype::Ice => 2,
        });
        let fs = [
            self.radius_earth,
            self.mass_earth,
            self.surface_gravity_ms2,
            self.rotation_period_h,
            self.axial_tilt_deg,
            self.star_temperature_k,
            self.star_distance_au,
            self.star_colour[0],
            self.star_colour[1],
            self.star_colour[2],
            self.atmosphere_thickness,
            self.atmosphere_colour[0],
            self.atmosphere_colour[1],
            self.atmosphere_colour[2],
        ];
        for f in fs {
            b.extend_from_slice(&f.to_bits().to_le_bytes());
        }
        b.push(matches!(self.atmosphere, AtmosphereLevel::Thin) as u8);
        b.push(self.clouds as u8);
        b.push(self.water as u8);
        b
    }
}

fn derive(
    seed: u64,
    forced: Option<Archetype>,
    override_: Option<(ProfileParam, u64)>,
) -> PlanetProfile {
    let unit = |p: ProfileParam| {
        let s = match override_ {
            Some((q, rs)) if q == p => rs,
            _ => stream_seed(seed, p),
        };
        unit_f64(splitmix64(s))
    };
    let range = |p: ProfileParam, r: (f64, f64)| r.0 + (r.1 - r.0) * unit(p);
    // The archetype stream is read only when no archetype is forced (D-02).
    let spec = match forced {
        Some(a) => spec_for(a),
        None => pick_archetype(unit(ProfileParam::Archetype)),
    };
    let radius = range(ProfileParam::Radius, spec.radius_earth);
    let density = range(ProfileParam::Density, spec.density_earth);
    let mass = density * (radius * radius * radius);
    let star_k = range(ProfileParam::StarTemperature, spec.star_k);
    let (thickness, colour) = if spec.atmosphere == AtmosphereLevel::None {
        (0.0, [0.0; 3])
    } else {
        let t = spec.hue_span * unit(ProfileParam::AtmosphereHue);
        let grey = 0.6;
        (
            range(ProfileParam::AtmosphereThickness, spec.thickness),
            spec.hue_base.map(|c| c + (grey - c) * t),
        )
    };
    PlanetProfile {
        seed,
        archetype: spec.archetype,
        radius_earth: radius,
        mass_earth: mass,
        surface_gravity_ms2: 9.80665 * mass / (radius * radius),
        rotation_period_h: range(ProfileParam::RotationPeriod, spec.rotation_h),
        axial_tilt_deg: range(ProfileParam::AxialTilt, spec.tilt_deg),
        star_temperature_k: star_k,
        star_distance_au: range(ProfileParam::StarDistance, spec.star_au),
        star_colour: star_colour(star_k),
        atmosphere: spec.atmosphere,
        atmosphere_thickness: thickness,
        atmosphere_colour: colour,
        clouds: spec.clouds,
        water: spec.water,
    }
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

    #[test]
    fn forced_matches_free_pick() {
        for seed in (0..2000u64).chain([u64::MAX]) {
            let free = PlanetProfile::from_seed(seed, None);
            assert_eq!(free, PlanetProfile::from_seed(seed, Some(free.archetype)));
            assert_eq!(
                free.to_bytes(),
                PlanetProfile::from_seed(seed, Some(free.archetype)).to_bytes()
            );
        }
    }

    #[test]
    fn total_finite_in_range_constant_length() {
        let len = PlanetProfile::from_seed(0, None).to_bytes().len();
        for seed in (0..20000u64).chain([u64::MAX]) {
            for forced in [
                None,
                Some(Archetype::RockyAirless),
                Some(Archetype::Desert),
                Some(Archetype::Ice),
            ] {
                let p = PlanetProfile::from_seed(seed, forced);
                let s = spec_for(p.archetype);
                let ok = |v: f64, r: (f64, f64)| v.is_finite() && v >= r.0 && v <= r.1;
                assert!(ok(p.radius_earth, s.radius_earth));
                assert!(ok(p.rotation_period_h, s.rotation_h));
                assert!(ok(p.axial_tilt_deg, s.tilt_deg));
                assert!(ok(p.star_temperature_k, s.star_k));
                assert!(ok(p.star_distance_au, s.star_au));
                assert!(ok(p.atmosphere_thickness, s.thickness));
                assert!(p.mass_earth.is_finite() && p.mass_earth > 0.0);
                assert!(p.surface_gravity_ms2.is_finite() && p.surface_gravity_ms2 > 0.0);
                assert!(
                    p.star_colour
                        .iter()
                        .chain(&p.atmosphere_colour)
                        .all(|c| (0.0..=1.0).contains(c))
                );
                assert_eq!(p.to_bytes().len(), len);
                if p.archetype != Archetype::Desert {
                    assert_eq!(
                        (p.atmosphere, p.atmosphere_thickness),
                        (AtmosphereLevel::None, 0.0)
                    );
                }
                assert!(!p.clouds);
                assert_eq!(p.water, p.archetype == Archetype::Ice);
            }
        }
    }

    #[test]
    fn mass_gravity_formula_and_star_colour_ends() {
        let p = PlanetProfile::from_seed(5, Some(Archetype::Desert));
        let r = p.radius_earth;
        let d = p.mass_earth / (r * r * r);
        // Desert density range of the table (0.6 to 1.0 Earth), with division round-trip slack.
        assert!((0.6 - 1e-12..=1.0 + 1e-12).contains(&d), "density {d}");
        assert!((p.mass_earth - d * (r * r * r)).abs() <= 1e-12 * p.mass_earth);
        assert_eq!(p.surface_gravity_ms2, 9.80665 * p.mass_earth / (r * r));
        assert_eq!(star_colour(1000.0), STAR_KNOTS[0].1);
        assert_eq!(star_colour(9500.0), STAR_KNOTS[5].1);
        assert_eq!(star_colour(5000.0), STAR_KNOTS[2].1);
    }

    #[test]
    fn override_changes_only_its_param() {
        let a = PlanetProfile::from_seed(9, Some(Archetype::Desert));
        let b = PlanetProfile::from_seed_with_stream(
            9,
            Some(Archetype::Desert),
            ProfileParam::Radius,
            12345,
        );
        assert_ne!(a.radius_earth, b.radius_earth);
        assert_eq!(a.rotation_period_h, b.rotation_period_h);
        assert_eq!(a.axial_tilt_deg, b.axial_tilt_deg);
        assert_eq!(a.star_temperature_k, b.star_temperature_k);
    }
}
