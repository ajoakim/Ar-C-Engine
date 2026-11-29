//! Low-precision sun and moon ephemeris for the real-time sky (ADR-0027).
//!
//! Pure and deterministic: every function takes the instant as an argument (Unix seconds in UTC);
//! nothing in this module reads a clock.
//!
//! Sources (formulas implemented from the published expressions, no code copied):
//! - Jean Meeus, "Astronomical Algorithms", 2nd ed. (Willmann-Bell, 1998): chapter 7 (Julian
//!   day), chapter 12 (sidereal time, the IAU 1982 expression also used by the USNO), chapter 22
//!   (mean obliquity), chapter 25 (low-accuracy solar coordinates), chapter 47 (the principal
//!   terms of the lunar theory of Chapront-Touze and Chapront, ELP 2000-82), chapter 48
//!   (illuminated fraction).
//! - Howard Hinnant, "chrono-Compatible Low-Level Date Algorithms": days from civil date.
//!
//! Accuracy (checked in the tests): sun apparent longitude and declination about 0.01 degrees,
//! moon longitude and latitude about 0.1 to 0.3 degrees (the series is truncated to 32 longitude
//! and 14 latitude terms, no nutation), moon distance about 0.1 percent. Time: UTC is taken as UT1
//! (they differ by under 0.9 s, 0.004 degrees of Earth rotation); the ephemerides use terrestrial
//! time as `UTC + 69 s` (the 2026 value of TT - UTC, a constant here: the leap second table is
//! not modelled, so instants before 1972 or far in the future drift by a few tens of seconds,
//! which is 0.05 degrees of moon motion at most). No eclipses, no moon libration.
//!
//! World frame of the app: polar axis +Y, longitude 0 on +X, east towards -Z (see
//! `SunSetting::parse`). [`eci_to_world`] rotates the equatorial inertial frame by the sidereal
//! angle into it.

use engine_sdk::DVec3;

/// Julian date of the Unix epoch.
const JD_UNIX_EPOCH: f64 = 2_440_587.5;
/// Julian date of J2000.0 (2000-01-01 12:00 TT).
const JD_J2000: f64 = 2_451_545.0;
/// TT - UTC in seconds (32.184 + 37 leap seconds, the 2026 value), held constant.
pub const TT_MINUS_UTC_S: f64 = 69.184;
/// Astronomical unit in kilometres.
const AU_KM: f64 = 149_597_870.7;
/// Mean radius of the moon in kilometres.
pub const MOON_RADIUS_KM: f64 = 1_737.4;

/// Julian date (UT) of a Unix time.
#[must_use]
pub fn julian_date_utc(unix_s: f64) -> f64 {
    JD_UNIX_EPOCH + unix_s / 86_400.0
}

/// Greenwich mean sidereal time in radians in `[0, 2 pi)` for a Julian date in UT1 (Meeus 12.4,
/// the IAU 1982 expression): `280.46061837 + 360.98564736629 (JD - 2451545) + 0.000387933 T^2 -
/// T^3 / 38710000` degrees.
#[must_use]
pub fn gmst_rad(jd_ut: f64) -> f64 {
    let d = jd_ut - JD_J2000;
    let t = d / 36_525.0;
    // Reduce the dominant term first: 360.98564736629 d is ~1e7 degrees after a few decades.
    let whole = 360.0 * d.fract() + 0.985_647_366_29 * d;
    let deg = 280.460_618_37 + whole + 0.000_387_933 * t * t - t * t * t / 38_710_000.0;
    deg.rem_euclid(360.0).to_radians()
}

/// Rotates an equatorial inertial vector (x to the vernal equinox, z to the celestial pole) into
/// the app's Earth-fixed world axes for the sidereal angle `gmst` (radians).
#[must_use]
pub fn eci_to_world(v: DVec3, gmst: f64) -> DVec3 {
    let (s, c) = gmst.sin_cos();
    let x = v.x * c + v.y * s;
    let east = -v.x * s + v.y * c;
    DVec3::new(x, v.z, -east)
}

/// Mean obliquity of the ecliptic in degrees for `t` Julian centuries from J2000 (Meeus 22.2).
fn mean_obliquity_deg(t: f64) -> f64 {
    23.0 + 26.0 / 60.0 + 21.448 / 3600.0
        - (46.8150 * t + 0.00059 * t * t - 0.001813 * t * t * t) / 3600.0
}

/// Equatorial unit vector of an ecliptic direction (`lon`, `lat` radians) for obliquity `eps`.
fn ecliptic_to_equatorial(lon: f64, lat: f64, eps: f64) -> DVec3 {
    let (sl, cl) = lon.sin_cos();
    let (sb, cb) = lat.sin_cos();
    let (se, ce) = eps.sin_cos();
    DVec3::new(cb * cl, cb * sl * ce - sb * se, cb * sl * se + sb * ce)
}

/// The sun, geocentric and apparent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunPosition {
    /// Apparent ecliptic longitude in degrees.
    pub longitude_deg: f64,
    /// Distance in astronomical units.
    pub distance_au: f64,
    /// Equatorial inertial unit vector towards the sun (of date).
    pub eci: DVec3,
}

/// Low-accuracy solar coordinates (Meeus chapter 25) for `jde`, a Julian ephemeris day (TT).
#[must_use]
pub fn sun_position_jde(jde: f64) -> SunPosition {
    let t = (jde - JD_J2000) / 36_525.0;
    let l0 = 280.466_46 + 36_000.769_83 * t + 0.000_303_2 * t * t;
    let m = (357.529_11 + 35_999.050_29 * t - 0.000_153_7 * t * t).to_radians();
    let e = 0.016_708_634 - 0.000_042_037 * t - 0.000_000_126_7 * t * t;
    let c = (1.914_602 - 0.004_817 * t - 0.000_014 * t * t) * m.sin()
        + (0.019_993 - 0.000_101 * t) * (2.0 * m).sin()
        + 0.000_289 * (3.0 * m).sin();
    let true_lon = l0 + c;
    let nu = m + c.to_radians();
    let r = 1.000_001_018 * (1.0 - e * e) / (1.0 + e * nu.cos());
    let omega = (125.04 - 1_934.136 * t).to_radians();
    let lon = true_lon - 0.005_69 - 0.004_78 * omega.sin();
    let eps = mean_obliquity_deg(t) + 0.002_56 * omega.cos();
    SunPosition {
        longitude_deg: lon.rem_euclid(360.0),
        distance_au: r,
        eci: ecliptic_to_equatorial(lon.to_radians(), 0.0, eps.to_radians()),
    }
}

/// One row of the lunar series: multiples of D, M, M', F, then the longitude coefficient
/// (1e-6 degree) and the distance coefficient (1e-3 km).
type LonRow = (i8, i8, i8, i8, f64, f64);
/// Principal terms of Meeus table 47.A (longitude and distance).
const MOON_LON_DIST: [LonRow; 32] = [
    (0, 0, 1, 0, 6_288_774.0, -20_905_355.0),
    (2, 0, -1, 0, 1_274_027.0, -3_699_111.0),
    (2, 0, 0, 0, 658_314.0, -2_955_968.0),
    (0, 0, 2, 0, 213_618.0, -569_925.0),
    (0, 1, 0, 0, -185_116.0, 48_888.0),
    (0, 0, 0, 2, -114_332.0, -3_149.0),
    (2, 0, -2, 0, 58_793.0, 246_158.0),
    (2, -1, -1, 0, 57_066.0, -152_138.0),
    (2, 0, 1, 0, 53_322.0, -170_733.0),
    (2, -1, 0, 0, 45_758.0, -204_586.0),
    (0, 1, -1, 0, -40_923.0, -129_620.0),
    (1, 0, 0, 0, -34_720.0, 108_743.0),
    (0, 1, 1, 0, -30_383.0, 104_755.0),
    (2, 0, 0, -2, 15_327.0, 10_321.0),
    (0, 0, 1, 2, -12_528.0, 0.0),
    (0, 0, 1, -2, 10_980.0, 79_661.0),
    (4, 0, -1, 0, 10_675.0, -34_782.0),
    (0, 0, 3, 0, 10_034.0, -23_210.0),
    (4, 0, -2, 0, 8_548.0, -21_636.0),
    (2, 1, -1, 0, -7_888.0, 24_208.0),
    (2, 1, 0, 0, -6_766.0, 30_824.0),
    (1, 0, -1, 0, -5_163.0, -8_379.0),
    (1, 1, 0, 0, 4_987.0, -16_675.0),
    (2, -1, 1, 0, 4_036.0, -12_831.0),
    (2, 0, 2, 0, 3_994.0, -10_445.0),
    (4, 0, 0, 0, 3_861.0, -11_650.0),
    (2, 0, -3, 0, 3_665.0, 14_403.0),
    (0, 1, -2, 0, -2_689.0, -7_003.0),
    (2, 0, -1, 2, -2_602.0, 0.0),
    (2, -1, -2, 0, 2_390.0, 10_056.0),
    (1, 0, 1, 0, -2_348.0, 6_322.0),
    (2, -2, 0, 0, 2_236.0, -9_884.0),
];
/// Principal terms of Meeus table 47.B (latitude): D, M, M', F, coefficient (1e-6 degree).
const MOON_LAT: [(i8, i8, i8, i8, f64); 14] = [
    (0, 0, 0, 1, 5_128_122.0),
    (0, 0, 1, 1, 280_602.0),
    (0, 0, 1, -1, 277_693.0),
    (2, 0, 0, -1, 173_237.0),
    (2, 0, -1, 1, 55_413.0),
    (2, 0, -1, -1, 46_271.0),
    (2, 0, 0, 1, 32_573.0),
    (0, 0, 2, 1, 17_198.0),
    (2, 0, 1, -1, 9_266.0),
    (0, 0, 2, -1, 8_822.0),
    (2, -1, 0, -1, 8_216.0),
    (2, 0, -2, -1, 4_324.0),
    (2, 0, 1, 1, 4_200.0),
    (2, 1, 0, -1, -3_359.0),
];

/// The moon, geocentric.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoonPosition {
    /// Ecliptic longitude of date in degrees.
    pub longitude_deg: f64,
    /// Ecliptic latitude in degrees.
    pub latitude_deg: f64,
    /// Distance from the centre of the earth in kilometres.
    pub distance_km: f64,
    /// Equatorial inertial unit vector towards the moon (of date).
    pub eci: DVec3,
}

/// Geocentric moon (Meeus chapter 47, truncated) for `jde`, a Julian ephemeris day (TT).
#[must_use]
pub fn moon_position_jde(jde: f64) -> MoonPosition {
    let t = (jde - JD_J2000) / 36_525.0;
    let t2 = t * t;
    let t3 = t2 * t;
    let lp = 218.316_447_7 + 481_267.881_234_21 * t - 0.001_578_6 * t2 + t3 / 538_841.0;
    let d =
        (297.850_192_1 + 445_267.111_403_4 * t - 0.001_881_9 * t2 + t3 / 545_868.0).to_radians();
    let m = (357.529_109_2 + 35_999.050_290_9 * t - 0.000_153_6 * t2).to_radians();
    let mp =
        (134.963_396_4 + 477_198.867_505_5 * t + 0.008_741_4 * t2 + t3 / 69_699.0).to_radians();
    let f =
        (93.272_095_0 + 483_202.017_523_3 * t - 0.003_653_9 * t2 - t3 / 3_526_000.0).to_radians();
    let a1 = (119.75 + 131.849 * t).to_radians();
    let a2 = (53.09 + 479_264.290 * t).to_radians();
    let a3 = (313.45 + 481_266.484 * t).to_radians();
    let e = 1.0 - 0.002_516 * t - 0.000_007_4 * t2;
    let ef = |mm: i8| match mm.abs() {
        1 => e,
        2 => e * e,
        _ => 1.0,
    };
    let arg = |cd: i8, cm: i8, cmp: i8, cf: i8| {
        f64::from(cd) * d + f64::from(cm) * m + f64::from(cmp) * mp + f64::from(cf) * f
    };
    let (mut sl, mut sr) = (0.0, 0.0);
    for &(cd, cm, cmp, cf, l, r) in &MOON_LON_DIST {
        let a = arg(cd, cm, cmp, cf);
        sl += l * ef(cm) * a.sin();
        sr += r * ef(cm) * a.cos();
    }
    let mut sb = 0.0;
    for &(cd, cm, cmp, cf, b) in &MOON_LAT {
        sb += b * ef(cm) * arg(cd, cm, cmp, cf).sin();
    }
    let lp_r = lp.to_radians();
    sl += 3_958.0 * a1.sin() + 1_962.0 * (lp_r - f).sin() + 318.0 * a2.sin();
    sb += -2_235.0 * lp_r.sin()
        + 382.0 * a3.sin()
        + 175.0 * (a1 - f).sin()
        + 175.0 * (a1 + f).sin()
        + 127.0 * (lp_r - mp).sin()
        - 115.0 * (lp_r + mp).sin();
    let lon = (lp + sl / 1.0e6).rem_euclid(360.0);
    let lat = sb / 1.0e6;
    let dist = 385_000.56 + sr / 1_000.0;
    let eps = mean_obliquity_deg(t).to_radians();
    MoonPosition {
        longitude_deg: lon,
        latitude_deg: lat,
        distance_km: dist,
        eci: ecliptic_to_equatorial(lon.to_radians(), lat.to_radians(), eps),
    }
}

/// Everything the renderer and the app need to know about the sky at one instant, in the app's
/// Earth-fixed world axes (geocentric: the moon's parallax is applied by the caller).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyState {
    /// Unix time (UTC, seconds) of the state.
    pub unix_s: f64,
    /// Greenwich mean sidereal angle in radians.
    pub gmst: f64,
    /// Unit vector from the earth's centre towards the sun.
    pub sun_dir: DVec3,
    /// Unit vector from the earth's centre towards the moon.
    pub moon_dir: DVec3,
    /// Moon distance from the earth's centre in metres.
    pub moon_dist_m: f64,
    /// Moon phase angle in radians (sun-moon-earth angle at the moon): 0 is full, pi is new.
    pub moon_phase_angle: f64,
    /// Illuminated fraction of the moon's disc, 0 (new) to 1 (full).
    pub moon_illuminated: f64,
    /// True while the moon waxes (between new and full).
    pub moon_waxing: bool,
}

/// Sky at `unix_s` (UTC seconds since 1970-01-01). Pure: the same instant gives the same state.
#[must_use]
pub fn sky_at(unix_s: f64) -> SkyState {
    let jd_ut = julian_date_utc(unix_s);
    let jde = jd_ut + TT_MINUS_UTC_S / 86_400.0;
    let gmst = gmst_rad(jd_ut);
    let sun = sun_position_jde(jde);
    let moon = moon_position_jde(jde);
    let sun_dir = eci_to_world(sun.eci, gmst).normalize();
    let moon_dir = eci_to_world(moon.eci, gmst).normalize();
    // Phase angle from the geocentric elongation (Meeus 48.2): tan i = R sin psi / (D - R cos psi).
    let cos_psi = sun.eci.dot(moon.eci).clamp(-1.0, 1.0);
    let psi = cos_psi.acos();
    let r_km = sun.distance_au * AU_KM;
    let phase = (r_km * psi.sin()).atan2(moon.distance_km - r_km * psi.cos());
    // The moon waxes while it stands east of the sun (ecliptic longitude difference 0..180).
    let waxing = (moon.longitude_deg - sun.longitude_deg).rem_euclid(360.0) < 180.0;
    SkyState {
        unix_s,
        gmst,
        sun_dir,
        moon_dir,
        moon_dist_m: moon.distance_km * 1_000.0,
        moon_phase_angle: phase,
        moon_illuminated: 0.5 * (1.0 + phase.cos()),
        moon_waxing: waxing,
    }
}

/// Subsolar point (latitude, east longitude, degrees) of a world direction towards the sun.
#[must_use]
pub fn subpoint_deg(dir: DVec3) -> (f64, f64) {
    let lat = dir.y.clamp(-1.0, 1.0).asin().to_degrees();
    let lon = (-dir.z).atan2(dir.x).to_degrees();
    (lat, lon)
}

/// Days since 1970-01-01 of a proleptic Gregorian civil date (Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date of a day count since 1970-01-01 (Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Parses an ISO-8601 UTC instant: `YYYY-MM-DDThh:mm[:ss[.fff]]` with an optional trailing `Z`
/// (a space may replace the `T`; a bare date means 00:00). Years 1800 to 2200. Leap seconds are
/// not modelled (`:60` is rejected). Returns Unix seconds, `None` for anything malformed.
#[must_use]
pub fn parse_iso_utc(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches(['Z', 'z']);
    let (date, time) = match s.split_once(['T', 't', ' ']) {
        Some((d, t)) => (d, Some(t)),
        None => (s, None),
    };
    let mut dp = date.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let m: i64 = dp.next()?.parse().ok()?;
    let d: i64 = dp.next()?.parse().ok()?;
    if dp.next().is_some() || !(1800..=2200).contains(&y) || !(1..=12).contains(&m) {
        return None;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let dim = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=dim[(m - 1) as usize]).contains(&d) {
        return None;
    }
    let mut secs = 0.0;
    if let Some(t) = time {
        let mut tp = t.split(':');
        let hh: f64 = tp.next()?.parse().ok()?;
        let mm: f64 = tp.next()?.parse().ok()?;
        let ss: f64 = match tp.next() {
            Some(x) => x.parse().ok()?,
            None => 0.0,
        };
        if tp.next().is_some()
            || !(0.0..24.0).contains(&hh)
            || !(0.0..60.0).contains(&mm)
            || !(0.0..60.0).contains(&ss)
            || hh.fract() != 0.0
            || mm.fract() != 0.0
        {
            return None;
        }
        secs = hh * 3600.0 + mm * 60.0 + ss;
    }
    Some(days_from_civil(y, m, d) as f64 * 86_400.0 + secs)
}

/// `YYYY-MM-DDThh:mm:ssZ` of Unix seconds (truncated to whole seconds).
#[must_use]
pub fn format_iso_utc(unix_s: f64) -> String {
    let whole = unix_s.floor();
    let days = (whole / 86_400.0).floor() as i64;
    let rem = (whole - days as f64 * 86_400.0) as i64;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem / 60) % 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix(s: &str) -> f64 {
        parse_iso_utc(s).expect(s)
    }

    /// Angle between two unit vectors in degrees.
    fn sep_deg(a: DVec3, b: DVec3) -> f64 {
        a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
    }

    #[test]
    fn iso_round_trip_and_known_epochs() {
        assert_eq!(unix("1970-01-01T00:00:00Z"), 0.0);
        assert_eq!(unix("2000-01-01T12:00:00Z"), 946_728_000.0);
        assert_eq!(unix("2026-11-29T12:00:00Z"), 1_795_953_600.0);
        assert_eq!(unix("2024-02-29"), 1_709_164_800.0);
        assert_eq!(
            unix("2026-06-21 05:30:15.5"),
            unix("2026-06-21T05:30:15.5Z")
        );
        for s in [
            "1999-12-31T23:59:59Z",
            "2026-11-29T12:00:00Z",
            "2100-03-01T00:00:00Z",
        ] {
            assert_eq!(format_iso_utc(unix(s)), s);
        }
        for bad in [
            "",
            "2026",
            "2026-13-01",
            "2026-02-30",
            "2025-02-29",
            "2026-06-21T25:00:00Z",
            "2026-06-21T12:61",
            "2026-06-21T12:00:60Z",
            "abc",
            "2026-06-21T12",
            "1700-01-01",
        ] {
            assert_eq!(parse_iso_utc(bad), None, "{bad}");
        }
    }

    #[test]
    fn julian_date_and_sidereal_time_match_published_values() {
        // Meeus example 7.a: 1957-10-04 19:26:24 UT is JD 2436116.31.
        let jd = julian_date_utc(unix("1957-10-04T19:26:24Z"));
        assert!((jd - 2_436_116.31).abs() < 1e-5, "{jd}");
        // J2000.0 noon: GMST 280.46061837 degrees.
        let g = gmst_rad(2_451_545.0).to_degrees();
        assert!((g - 280.460_618_37).abs() < 1e-6, "{g}");
        // Meeus example 12.a: 1987-04-10 0h UT, theta0 = 197.693195 degrees (13h10m46.3668s).
        let g = gmst_rad(julian_date_utc(unix("1987-04-10T00:00:00Z"))).to_degrees();
        assert!((g - 197.693_195).abs() < 1e-4, "{g}");
    }

    #[test]
    fn sun_matches_meeus_example_25a() {
        // 1992-10-13 0h TD (JDE 2448908.5): apparent longitude 199.90895, R 0.99766,
        // RA 198.38083, declination -7.78507 degrees.
        let s = sun_position_jde(2_448_908.5);
        assert!(
            (s.longitude_deg - 199.908_95).abs() < 0.005,
            "{}",
            s.longitude_deg
        );
        assert!((s.distance_au - 0.997_66).abs() < 1e-4, "{}", s.distance_au);
        let ra = s.eci.y.atan2(s.eci.x).to_degrees().rem_euclid(360.0);
        let dec = s.eci.z.asin().to_degrees();
        assert!((ra - 198.380_83).abs() < 0.01, "{ra}");
        assert!((dec + 7.785_07).abs() < 0.01, "{dec}");
        // J2000.0: apparent longitude about 280.37 degrees.
        let s = sun_position_jde(2_451_545.0);
        assert!(
            (s.longitude_deg - 280.37).abs() < 0.02,
            "{}",
            s.longitude_deg
        );
    }

    #[test]
    fn subsolar_point_follows_the_seasons_and_the_time_of_day() {
        // June solstice 2026 (08:24 UTC): declination at the tropic; March equinox (14:46 UTC): 0.
        let (lat, _) = subpoint_deg(sky_at(unix("2026-06-21T08:24:00Z")).sun_dir);
        assert!((lat - 23.44).abs() < 0.05, "{lat}");
        let (lat, _) = subpoint_deg(sky_at(unix("2026-03-20T14:46:00Z")).sun_dir);
        assert!(lat.abs() < 0.05, "{lat}");
        let (lat, _) = subpoint_deg(sky_at(unix("2026-12-21T20:50:00Z")).sun_dir);
        assert!((lat + 23.44).abs() < 0.05, "{lat}");
        // Subsolar longitude = -15 degrees per hour after 12:00 UTC, minus 15 degrees per hour of the
        // equation of time (apparent minus mean solar time): -1.9 min on 2026-06-21 puts the sun
        // 0.47 degrees east, +16.4 min on 2026-11-03 puts it 4.1 degrees west.
        let (_, lon) = subpoint_deg(sky_at(unix("2026-06-21T12:00:00Z")).sun_dir);
        assert!((lon - 0.47).abs() < 0.1, "{lon}");
        let (_, lon) = subpoint_deg(sky_at(unix("2026-11-03T12:00:00Z")).sun_dir);
        assert!((lon + 4.1).abs() < 0.15, "{lon}");
        let (_, lon) = subpoint_deg(sky_at(unix("2026-06-21T18:00:00Z")).sun_dir);
        assert!((lon + 89.53).abs() < 0.1, "{lon}");
    }

    #[test]
    fn moon_matches_meeus_example_47a() {
        // 1992-04-12 0h TD (JDE 2448724.5): longitude 133.162655, latitude -3.229126 degrees,
        // distance 368409.7 km. The truncated series is allowed 0.3 degrees and 0.15 percent.
        let m = moon_position_jde(2_448_724.5);
        assert!(
            (m.longitude_deg - 133.162_655).abs() < 0.3,
            "{}",
            m.longitude_deg
        );
        assert!(
            (m.latitude_deg + 3.229_126).abs() < 0.3,
            "{}",
            m.latitude_deg
        );
        assert!(
            (m.distance_km / 368_409.7 - 1.0).abs() < 0.0015,
            "{}",
            m.distance_km
        );
    }

    #[test]
    fn moon_phase_matches_known_new_and_full_moons() {
        // Published phase instants (UTC): new 2000-01-06 18:14, full 2000-01-21 04:40,
        // new 2024-04-08 18:21 (total solar eclipse), full 2025-09-07 18:11 (total lunar eclipse).
        for (t, new) in [
            ("2000-01-06T18:14:00Z", true),
            ("2024-04-08T18:21:00Z", true),
            ("2000-01-21T04:40:00Z", false),
            ("2025-09-07T18:11:00Z", false),
        ] {
            // New and full moon are defined by the ecliptic longitude difference (the moon's
            // latitude keeps the elongation up to 5 degrees away from 0 or 180 outside eclipses).
            let jde = julian_date_utc(unix(t)) + TT_MINUS_UTC_S / 86_400.0;
            let diff = (moon_position_jde(jde).longitude_deg - sun_position_jde(jde).longitude_deg
                + 180.0)
                .rem_euclid(360.0)
                - 180.0;
            let s = sky_at(unix(t));
            if new {
                assert!(diff.abs() < 0.6, "{t}: longitude difference {diff}");
                assert!(s.moon_illuminated < 0.01, "{t}: {}", s.moon_illuminated);
            } else {
                assert!(
                    (diff.abs() - 180.0).abs() < 0.6,
                    "{t}: longitude difference {diff}"
                );
                assert!(s.moon_illuminated > 0.99, "{t}: {}", s.moon_illuminated);
            }
        }
        // The waxing flag agrees with the direction the lit fraction moves.
        for k in 0..300 {
            let t = unix("2026-01-01T00:00:00Z") + f64::from(k) * 86_400.0 * 0.97;
            let (a, b) = (sky_at(t), sky_at(t + 3600.0));
            if a.moon_illuminated > 0.98 || a.moon_illuminated < 0.02 {
                continue; // the extremum falls within the hour
            }
            assert_eq!(
                a.moon_waxing,
                b.moon_illuminated > a.moon_illuminated,
                "{k}"
            );
        }
    }

    #[test]
    fn moon_phase_angle_is_consistent_with_the_geometry() {
        // The lit fraction follows the elongation: phase angle + elongation is about 180 degrees
        // (exactly so for an infinitely distant sun; the moon's parallax of the sun is 0.15 deg).
        for k in 0..400 {
            let s = sky_at(unix("2026-01-01T00:00:00Z") + f64::from(k) * 86_400.0 * 0.73);
            let elong = sep_deg(s.sun_dir, s.moon_dir);
            let phase = s.moon_phase_angle.to_degrees();
            assert!((phase + elong - 180.0).abs() < 0.3, "{k}: {phase} {elong}");
            let frac = 0.5 * (1.0 + s.moon_phase_angle.cos());
            assert!((frac - s.moon_illuminated).abs() < 1e-12);
            // The terminator normal (sun direction seen from the moon) makes `phase` with the
            // direction to the earth.
            let to_earth = -s.moon_dir;
            let from_moon_to_sun = s.sun_dir;
            let g = sep_deg(to_earth, from_moon_to_sun);
            assert!((g - phase).abs() < 0.3, "{k}: {g} {phase}");
        }
    }

    #[test]
    fn no_nan_and_sane_ranges_from_1900_to_2100() {
        let (a, b) = (-2_208_988_800.0, 4_102_444_800.0);
        for k in 0..20_000 {
            let t = a + (b - a) * f64::from(k) / 19_999.0;
            let s = sky_at(t);
            for v in [s.sun_dir, s.moon_dir] {
                assert!(v.is_finite() && (v.length() - 1.0).abs() < 1e-9, "{t}");
            }
            assert!(s.gmst.is_finite() && (0.0..std::f64::consts::TAU).contains(&s.gmst));
            assert!(
                (356_000e3..407_000e3).contains(&s.moon_dist_m),
                "{t}: {}",
                s.moon_dist_m
            );
            assert!((0.0..=1.0).contains(&s.moon_illuminated));
        }
    }

    #[test]
    fn earth_rotation_carries_the_sky_round_in_a_sidereal_day() {
        // A sidereal day later (23h56m04.0905s) the same star direction is back in the same world
        // direction; the sun has moved by about a degree in the inertial frame.
        let star = DVec3::new(0.3, -0.5, 0.8).normalize();
        let t0 = unix("2026-06-21T00:00:00Z");
        let w0 = eci_to_world(star, sky_at(t0).gmst);
        let w1 = eci_to_world(star, sky_at(t0 + 86_164.090_5).gmst);
        assert!(sep_deg(w0, w1) < 0.001, "{}", sep_deg(w0, w1));
        // The conversion keeps the pole and sends RA = GMST to longitude 0.
        let g: f64 = 1.234;
        let w = eci_to_world(DVec3::new(g.cos(), g.sin(), 0.0), g);
        assert!((w - DVec3::X).length() < 1e-12, "{w:?}");
        assert_eq!(eci_to_world(DVec3::Z, 0.7), DVec3::Y);
    }

    #[test]
    fn sky_is_a_pure_function_of_the_instant() {
        let t = unix("2026-11-29T12:00:00Z");
        assert_eq!(sky_at(t), sky_at(t));
    }
}
