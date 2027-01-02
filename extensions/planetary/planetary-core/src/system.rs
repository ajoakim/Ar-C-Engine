//! Star systems on Keplerian rails (ADR-0186): authored Sol data, an orbit solver and a system
//! clock. Only `+ - * /`, `sqrt` and exact range reduction (ADR-0008), so positions are
//! bit-identical on every platform.
//!
//! Frame: heliocentric, J2000 mean ecliptic and equinox (x to the equinox, z to the ecliptic
//! north pole), metres. Time: seconds since J2000.0 (2000-01-01 12:00 TDB).
//!
//! Sources:
//! - Planets: E. M. Standish, JPL Solar System Dynamics, "Approximate Positions of the Planets",
//!   Table 1 (valid 1800-2050), <https://ssd.jpl.nasa.gov/planets/approx_pos.html>, retrieved
//!   2027-01-01. "Earth" is the Earth-Moon barycentre.
//! - Moon: mean elements from J. Meeus, "Astronomical Algorithms", 2nd ed., chapter 47, with
//!   1.397 degrees per century of precession removed from the longitudes (equinox of date to
//!   J2000). No periodic terms: errors reach about 2 degrees. Checked against JPL Horizons in
//!   the tests.

use engine_sdk::DVec3;

/// Astronomical unit in metres.
pub const AU_M: f64 = 149_597_870_700.0;
/// Seconds in a Julian century.
const CENTURY_S: f64 = 36_525.0 * 86_400.0;
/// Factor on Sol's heliocentric orbit sizes in the flyable system (satellite orbits stay real).
pub const SOL_HELIOCENTRIC_SCALE: f64 = 0.1;
/// Fastest system clock rate: ten Julian years per real second.
pub const MAX_SYSTEM_RATE: f64 = 10.0 * 365.25 * 86_400.0;

/// Sine and cosine of an angle in degrees, without libm.
#[must_use]
pub fn sin_cos_deg(deg: f64) -> (f64, f64) {
    let quarter = (deg / 90.0).round();
    // |x| <= pi/4, where the Taylor series below are exact to under 1e-16.
    let x = (deg - quarter * 90.0) * (core::f64::consts::PI / 180.0);
    let x2 = x * x;
    let (mut s, mut c) = (1.0, 1.0);
    for k in (1..=8).rev() {
        let n = f64::from(2 * k);
        s = 1.0 - x2 / (n * (n + 1.0)) * s;
        c = 1.0 - x2 / (n * (n - 1.0)) * c;
    }
    s *= x;
    match (quarter as i64).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// Eccentric anomaly in degrees solving `M = E - e sin E` (`E` in degrees) for a mean anomaly
/// `m_deg` in `[-180, 180]` and `0 <= e < 1`.
#[must_use]
pub fn eccentric_anomaly_deg(m_deg: f64, e: f64) -> f64 {
    let e_deg = e * (180.0 / core::f64::consts::PI);
    // Newton; for a high eccentricity only the start at +-180 is safe.
    let mut ea = if e < 0.8 {
        m_deg + e_deg * sin_cos_deg(m_deg).0
    } else {
        180.0_f64.copysign(m_deg)
    };
    for _ in 0..50 {
        let (s, c) = sin_cos_deg(ea);
        let step = (ea - e_deg * s - m_deg) / (1.0 - e * c);
        ea -= step;
        if step.abs() < 1e-11 {
            break;
        }
    }
    ea
}

/// Keplerian elements, or their change per Julian century.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Elements {
    /// Semi-major axis in AU.
    pub a_au: f64,
    /// Eccentricity.
    pub e: f64,
    /// Inclination to the ecliptic in degrees.
    pub i_deg: f64,
    /// Mean longitude in degrees.
    pub mean_lon_deg: f64,
    /// Longitude of perihelion (periapsis) in degrees.
    pub peri_lon_deg: f64,
    /// Longitude of the ascending node in degrees.
    pub node_deg: f64,
}

/// An orbit: elements at J2000 plus linear rates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orbit {
    /// Elements at J2000.
    pub at_j2000: Elements,
    /// Change per Julian century.
    pub per_century: Elements,
}

impl Orbit {
    /// The elements at `t_s`. The eccentricity is clamped, because linear rates leave the valid
    /// range far outside their fit interval.
    #[must_use]
    pub fn elements(&self, t_s: f64) -> Elements {
        let t = t_s / CENTURY_S;
        let (a, r) = (&self.at_j2000, &self.per_century);
        Elements {
            a_au: a.a_au + r.a_au * t,
            e: (a.e + r.e * t).clamp(0.0, 0.99),
            i_deg: a.i_deg + r.i_deg * t,
            mean_lon_deg: a.mean_lon_deg + r.mean_lon_deg * t,
            peri_lon_deg: a.peri_lon_deg + r.peri_lon_deg * t,
            node_deg: a.node_deg + r.node_deg * t,
        }
    }

    /// Position relative to the parent body in metres.
    #[must_use]
    pub fn offset_m(&self, t_s: f64) -> DVec3 {
        let el = self.elements(t_s);
        let mut m = (el.mean_lon_deg - el.peri_lon_deg).rem_euclid(360.0);
        if m > 180.0 {
            m -= 360.0;
        }
        let (se, ce) = sin_cos_deg(eccentric_anomaly_deg(m, el.e));
        let a = el.a_au * AU_M;
        // In the orbital plane, x towards periapsis.
        let x = a * (ce - el.e);
        let y = a * (1.0 - el.e * el.e).sqrt() * se;
        let (sw, cw) = sin_cos_deg(el.peri_lon_deg - el.node_deg);
        let (so, co) = sin_cos_deg(el.node_deg);
        let (si, ci) = sin_cos_deg(el.i_deg);
        DVec3::new(
            (cw * co - sw * so * ci) * x + (-sw * co - cw * so * ci) * y,
            (cw * so + sw * co * ci) * x + (-sw * so + cw * co * ci) * y,
            sw * si * x + cw * si * y,
        )
    }
}

/// What a body is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    /// A light source with its effective temperature.
    Star {
        /// Effective temperature in kelvin.
        temperature_k: u32,
    },
    /// A world with a solid surface.
    Rocky,
    /// A gas or ice giant: orbit only, no landing.
    Giant,
}

/// One body of a system.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// Display name.
    pub name: &'static str,
    /// What it is.
    pub kind: BodyKind,
    /// Index of the body it orbits; `None` for the central star.
    pub parent: Option<usize>,
    /// Mean radius in metres.
    pub radius_m: f64,
    /// Orbit around the parent; `None` for the central star.
    pub orbit: Option<Orbit>,
}

/// A star with its planets and moons. A parent always comes before its children.
#[derive(Debug, Clone, PartialEq)]
pub struct StarSystem {
    /// The bodies; index 0 is the central star.
    pub bodies: Vec<Body>,
}

const fn elements([a_au, e, i_deg, mean_lon_deg, peri_lon_deg, node_deg]: [f64; 6]) -> Elements {
    Elements {
        a_au,
        e,
        i_deg,
        mean_lon_deg,
        peri_lon_deg,
        node_deg,
    }
}

fn body(
    name: &'static str,
    kind: BodyKind,
    parent: usize,
    radius_km: f64,
    at_j2000: [f64; 6],
    per_century: [f64; 6],
) -> Body {
    Body {
        name,
        kind,
        parent: Some(parent),
        radius_m: radius_km * 1000.0,
        orbit: Some(Orbit {
            at_j2000: elements(at_j2000),
            per_century: elements(per_century),
        }),
    }
}

impl StarSystem {
    /// The Sun, the eight planets and the Moon.
    #[rustfmt::skip]
    #[must_use]
    pub fn sol() -> Self {
        use self::BodyKind::{Giant, Rocky};
        let sun = Body {
            name: "Sun",
            kind: BodyKind::Star { temperature_k: 5772 },
            parent: None,
            radius_m: 695_700_000.0,
            orbit: None,
        };
        // Columns: a (au), e, I, L, longitude of perihelion, node (degrees); then per century.
        let bodies = vec![
            sun,
            body("Mercury", Rocky, 0, 2439.7,
                [0.38709927, 0.20563593, 7.00497902, 252.25032350, 77.45779628, 48.33076593],
                [0.00000037, 0.00001906, -0.00594749, 149472.67411175, 0.16047689, -0.12534081]),
            body("Venus", Rocky, 0, 6051.8,
                [0.72333566, 0.00677672, 3.39467605, 181.97909950, 131.60246718, 76.67984255],
                [0.00000390, -0.00004107, -0.00078890, 58517.81538729, 0.00268329, -0.27769418]),
            body("Earth", Rocky, 0, 6371.0,
                [1.00000261, 0.01671123, -0.00001531, 100.46457166, 102.93768193, 0.0],
                [0.00000562, -0.00004392, -0.01294668, 35999.37244981, 0.32327364, 0.0]),
            body("Mars", Rocky, 0, 3389.5,
                [1.52371034, 0.09339410, 1.84969142, -4.55343205, -23.94362959, 49.55953891],
                [0.00001847, 0.00007882, -0.00813131, 19140.30268499, 0.44441088, -0.29257343]),
            body("Jupiter", Giant, 0, 69911.0,
                [5.20288700, 0.04838624, 1.30439695, 34.39644051, 14.72847983, 100.47390909],
                [-0.00011607, -0.00013253, -0.00183714, 3034.74612775, 0.21252668, 0.20469106]),
            body("Saturn", Giant, 0, 58232.0,
                [9.53667594, 0.05386179, 2.48599187, 49.95424423, 92.59887831, 113.66242448],
                [-0.00125060, -0.00050991, 0.00193609, 1222.49362201, -0.41897216, -0.28867794]),
            body("Uranus", Giant, 0, 25362.0,
                [19.18916464, 0.04725744, 0.77263783, 313.23810451, 170.95427630, 74.01692503],
                [-0.00196176, -0.00004397, -0.00242939, 428.48202785, 0.40805281, 0.04240589]),
            body("Neptune", Giant, 0, 24622.0,
                [30.06992276, 0.00859048, 1.77004347, -55.12002969, 44.96476227, 131.78422574],
                [0.00026291, 0.00005105, 0.00035372, 218.45945325, -0.32241464, -0.00508664]),
            // a = 384400 km; the parent is Earth (index 3).
            body("Moon", Rocky, 3, 1737.4,
                [0.002_569_555_3, 0.0549, 5.145396, 218.3164477, 83.3532465, 125.0445479],
                [0.0, 0.0, 0.0, 481_266.484_02, 4067.6165, -1935.5333]),
        ];
        Self { bodies }
    }

    /// Index of the body called `name`.
    #[must_use]
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.bodies.iter().position(|b| b.name == name)
    }

    /// Position of body `index` relative to the central star in metres. `heliocentric_scale`
    /// shrinks the orbits around the star only (1.0 is physical): directions between planets
    /// stay true and moons keep their real distance.
    ///
    /// # Panics
    ///
    /// If `index` is out of range.
    #[must_use]
    pub fn position_m(&self, index: usize, t_s: f64, heliocentric_scale: f64) -> DVec3 {
        let body = &self.bodies[index];
        let (Some(parent), Some(orbit)) = (body.parent, body.orbit) else {
            return DVec3::ZERO;
        };
        let scale = if self.bodies[parent].parent.is_none() {
            heliocentric_scale
        } else {
            1.0
        };
        self.position_m(parent, t_s, heliocentric_scale) + orbit.offset_m(t_s) * scale
    }
}

/// Simulated time of a system. Feed it the engine timeline's `game_dt` (which provides pause and
/// single-step); the rate lives here because system playback goes far beyond the timeline's
/// maximum time scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemClock {
    time_s: f64,
    rate: f64,
}

impl SystemClock {
    /// A clock at `time_s` (seconds since J2000) running at real time.
    #[must_use]
    pub fn new(time_s: f64) -> Self {
        Self { time_s, rate: 1.0 }
    }

    /// Simulated seconds since J2000.
    #[must_use]
    pub fn time_s(&self) -> f64 {
        self.time_s
    }

    /// Simulated seconds per timeline second.
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Set the rate, clamped to `0..=MAX_SYSTEM_RATE`; NaN and infinities stop the clock.
    pub fn set_rate(&mut self, rate: f64) {
        self.rate = if rate.is_finite() {
            rate.clamp(0.0, MAX_SYSTEM_RATE)
        } else {
            0.0
        };
    }

    /// Advance by a timeline delta in seconds; returns the new time.
    pub fn advance(&mut self, game_dt_s: f64) -> f64 {
        if game_dt_s.is_finite() {
            self.time_s += game_dt_s * self.rate;
        }
        self.time_s
    }
}
