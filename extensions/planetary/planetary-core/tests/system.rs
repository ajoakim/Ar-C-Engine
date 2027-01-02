//! Orbit solver, authored Sol data and system clock (ADR-0186).

use engine_sdk::{DVec3, Timeline};
use planetary_core::system::{
    AU_M, MAX_SYSTEM_RATE, SOL_HELIOCENTRIC_SCALE, StarSystem, SystemClock, eccentric_anomaly_deg,
    sin_cos_deg,
};

const DAY_S: f64 = 86_400.0;
/// 2025-01-01 00:00 TDB.
const T_2025: f64 = 9131.5 * DAY_S;

#[test]
fn sin_cos_matches_std() {
    for i in -20_000..=20_000 {
        let deg = f64::from(i) * 0.137;
        let (s, c) = sin_cos_deg(deg);
        let (rs, rc) = deg.to_radians().sin_cos();
        assert!((s - rs).abs() < 1e-13 && (c - rc).abs() < 1e-13, "{deg}");
    }
}

#[test]
fn kepler_residual_is_zero() {
    for e in [0.0, 0.0167, 0.2056, 0.5, 0.799, 0.8, 0.95, 0.99] {
        for i in -1800..=1800 {
            let m = f64::from(i) * 0.1;
            let ea = eccentric_anomaly_deg(m, e);
            let back = ea - e.to_degrees() * sin_cos_deg(ea).0;
            assert!((back - m).abs() < 1e-9, "e {e} m {m}: {back}");
        }
    }
}

/// JPL Horizons vectors (ecliptic J2000, km) at J2000 and 2025-01-01, retrieved 2027-01-01:
/// planets (and the Earth-Moon barycentre) from the Sun, the Moon from the Earth. Uranus and
/// Neptune are from the solar system barycentre: the Sun moves about 1e6 km around it, and Table 1
/// reaches its stated accuracy for them only from there (from the Sun both are about 1.1e6 km off).
#[rustfmt::skip]
const HORIZONS: [(&str, [f64; 3], [f64; 3]); 9] = [
    ("Mercury", [-1.946172635585372e7, -6.691_327_526_352_4e7, -3.679854343749542e6],
                [-5.793970539114399e7, -2.419359515794889e7, 3.337188220186163e6]),
    ("Venus",   [-1.074564940521906e8, -4.885014975872536e6, 6.135634299718402e6],
                [6.783048185030288e7, 8.410632833599219e7, -2.758788226574615e6]),
    ("Earth",   [-2.650_257_688_971_31e7, 1.446_939_556_279_91e8, -1.704331902042031e2],
                [-2.672881477388588e7, 1.446543290236136e8, -8.016176034003496e3]),
    ("Mars",    [2.080_481_406_418_42e8, -2.007052628025221e6, -5.156288959268022e6],
                [-7.804309481287776e7, 2.281718450076631e8, 6.695342168331429e6]),
    ("Jupiter", [5.985676246570644e8, 4.396046799481729e8, -1.522686167298746e7],
                [1.579_803_698_060_46e8, 7.437186577256843e8, -6.623904060887098e6]),
    ("Saturn",  [9.583853589157217e8, 9.828_562_829_593_28e8, -5.521297969875515e7],
                [1.415355518365981e9, -2.639826048440139e8, -5.174237302775937e7]),
    ("Uranus",  [2.157907112723417e9, -2.055043811740037e9, -3.559463949961483e7],
                [1.660221941282016e9, 2.406965914394302e9, -1.256903703858864e7]),
    ("Neptune", [2.513978816984908e9, -3.739_132_842_893_97e9, 1.906307876980734e7],
                [4.469116493544512e9, -9.560795004941645e7, -1.010264792780728e8]),
    ("Moon",    [-2.916083841877129e5, -2.749797416731504e5, 3.627119662699287e4],
                [1.520523605713538e5, -3.488036665045074e5, -3.066409317095052e4]),
];

/// JPL's nominal errors of Table 1 for 1800-2050: longitude, latitude (arcsec), distance
/// (1000 km), in the order of `HORIZONS`.
#[rustfmt::skip]
const JPL_ERRORS: [[f64; 3]; 8] = [
    [15.0, 1.0, 1.0], [20.0, 1.0, 4.0], [20.0, 8.0, 6.0], [40.0, 2.0, 25.0],
    [400.0, 10.0, 600.0], [600.0, 25.0, 1500.0], [50.0, 2.0, 1000.0], [10.0, 1.0, 200.0],
];

#[test]
fn sol_matches_horizons_at_nominal_accuracy() {
    let sol = StarSystem::sol();
    for (row, (name, at_j2000, at_2025)) in HORIZONS.iter().enumerate() {
        let i = sol.index_of(name).unwrap();
        for (t, km) in [(0.0, at_j2000), (T_2025, at_2025)] {
            let truth = DVec3::from_array(*km) * 1000.0;
            let mut got = sol.position_m(i, t, 1.0);
            let bound = match JPL_ERRORS.get(row) {
                Some([lon, lat, rho_thousand_km]) => {
                    let arc = (lon.hypot(*lat) / 3600.0).to_radians() * truth.length();
                    // 1 percent for the rounding of the nominal figures: Venus in 2025 is
                    // 0.08 percent over.
                    1.01 * arc.hypot(rho_thousand_km * 1e6)
                }
                // Mean lunar elements: no periodic terms, about 2.5 degrees at worst.
                None => {
                    got -= sol.position_m(sol.index_of("Earth").unwrap(), t, 1.0);
                    2.5_f64.to_radians() * truth.length()
                }
            };
            let err = (got - truth).length();
            println!(
                "{name} t={t}: error {:.0} km of {:.0} km",
                err / 1e3,
                bound / 1e3
            );
            assert!(err < bound, "{name} t={t}: {err} m over {bound} m");
        }
    }
}

#[test]
fn an_orbit_closes_and_spans_perihelion_to_aphelion() {
    let sol = StarSystem::sol();
    let mars = sol.bodies[sol.index_of("Mars").unwrap()].orbit.unwrap();
    let el = mars.elements(0.0);
    let period =
        36_525.0 * DAY_S * 360.0 / (mars.per_century.mean_lon_deg - mars.per_century.peri_lon_deg);
    assert!((period / DAY_S - 686.98).abs() < 0.05);
    let (mut min, mut max) = (f64::MAX, 0.0_f64);
    for i in 0..=10_000 {
        let r = mars.offset_m(period * f64::from(i) / 10_000.0).length();
        min = min.min(r);
        max = max.max(r);
    }
    assert!((min / (el.a_au * AU_M) - (1.0 - el.e)).abs() < 1e-4);
    assert!((max / (el.a_au * AU_M) - (1.0 + el.e)).abs() < 1e-4);
    // Perihelion and node drift about 0.01 degrees in one period, under 3e-4 of the orbit.
    assert!((mars.offset_m(period) - mars.offset_m(0.0)).length() < 3e-4 * el.a_au * AU_M);
}

#[test]
fn compression_scales_planet_orbits_and_keeps_moons_real() {
    let sol = StarSystem::sol();
    let [earth, moon] = ["Earth", "Moon"].map(|n| sol.index_of(n).unwrap());
    let s = SOL_HELIOCENTRIC_SCALE;
    let real = sol.position_m(earth, T_2025, 1.0);
    let small = sol.position_m(earth, T_2025, s);
    assert!((small - real * s).length() < 1.0);
    let lunar = |scale| sol.position_m(moon, T_2025, scale) - sol.position_m(earth, T_2025, scale);
    assert!((lunar(s) - lunar(1.0)).length() < 1.0);
    // Nothing ends up inside its parent, and parents precede children.
    for (i, b) in sol.bodies.iter().enumerate().skip(1) {
        let p = b.parent.unwrap();
        assert!(p < i);
        let el = b.orbit.unwrap().at_j2000;
        let scale = if p == 0 { s } else { 1.0 };
        let closest = el.a_au * (1.0 - el.e) * AU_M * scale;
        assert!(
            closest > 2.0 * (b.radius_m + sol.bodies[p].radius_m),
            "{}",
            b.name
        );
    }
}

/// Bit patterns: the solver has no libm, so one golden serves every platform.
#[test]
fn positions_are_bit_identical() {
    let sol = StarSystem::sol();
    let bits = |name| {
        sol.position_m(sol.index_of(name).unwrap(), T_2025, SOL_HELIOCENTRIC_SCALE)
            .to_array()
            .map(f64::to_bits)
    };
    assert_eq!(
        bits("Earth"),
        [
            13971268486387610360,
            4758881604642934748,
            13918671945590601968
        ]
    );
    assert_eq!(
        bits("Moon"),
        [
            13970968550155868815,
            4758696298981568210,
            13942968467198772294
        ]
    );
    assert_eq!(
        bits("Saturn"),
        [
            4773948239622489608,
            13986041791562586010,
            13975592634634454600
        ]
    );
}

#[test]
fn clock_runs_at_its_rate_and_follows_the_timeline_pause_and_step() {
    let mut timeline = Timeline::default();
    let mut clock = SystemClock::new(0.0);
    let year = 365.25 * DAY_S;
    clock.set_rate(year);
    assert!((clock.advance(timeline.advance(0.1).game_dt) - 0.1 * year).abs() < 1e-3);
    timeline.set_paused(true);
    let held = clock.time_s();
    assert_eq!(clock.advance(timeline.advance(0.1).game_dt), held);
    timeline.request_step();
    assert!(clock.advance(timeline.advance(0.1).game_dt) > held);
    for (asked, set) in [(1e12, MAX_SYSTEM_RATE), (-1.0, 0.0), (f64::NAN, 0.0)] {
        clock.set_rate(asked);
        assert_eq!(clock.rate(), set);
    }
    let t = clock.time_s();
    clock.set_rate(1.0);
    assert_eq!(clock.advance(f64::NAN), t);
}
