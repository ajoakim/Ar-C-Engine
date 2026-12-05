//! Offscreen pose-table renderer for the photographic-orbit review (phase 15). Ignored by
//! default; driven by environment variables:
//!
//! - `ARC_ORBIT_DIR`: output directory (required)
//! - `ARC_ORBIT_PACK`: dataset pack directory (default `target/earth/gebco-l6s`)
//! - `ARC_ORBIT_ONLY`: comma-separated pose names to render (default all)
//! - `ARC_ORBIT_POST`: `0` renders without the HDR chain (default `1`)
//! - `ARC_ORBIT_GLARE`, `ARC_ORBIT_SUNSIZE`: `--sun-glare` and `--sun-size` values; `ARC_ORBIT_STREAKS`: `1` adds
//!   the lens streaks
//! - `ARC_ORBIT_SOFTWARE`: `1` renders on the software adapter
//! - `ARC_ORBIT_CLOUDS`: `0` renders without clouds (default `1`)
//! - `ARC_ORBIT_QUALITY`: cloud quality `low`, `medium` (default) or `high`
//! - `ARC_ORBIT_SIZE`: `WxH` image size (default 1280x720, or 900x900 for disc poses)
//! - `ARC_ORBIT_ALT`: altitude in kilometres replacing the pose's own
//! - `ARC_ORBIT_TOPO`: `cube` renders on the cube-sphere topology (default hex)
//! - `ARC_ORBIT_POSE`: `lat,lon,alt_km,azimuth,pitch` replacing the pose's place and heading
//! - `ARC_ORBIT_RESIZE`: comma-separated `WxH` list; render at `ARC_ORBIT_SIZE`, resize the live
//!   backend to each in turn and render again before the image is taken
//! - `ARC_ORBIT_TIME`: `1` also prints the GPU timestamp timings of the post passes after 60 settled frames
//! - `ARC_ORBIT_PROC`: `1` renders the procedural planet (no dataset pack)
//! - `ARC_ORBIT_FRAMES`: minimum number of held frames replacing each pose's own `frames`
//! - `ARC_ORBIT_SUFFIX`: text appended to each output file name
//! - `ARC_ORBIT_RT`: experimental hardware ray tracing (ADR-0029): `shadows`, `ao`, `reflections`,
//!   `all` or a comma list (needs `--features raytracing` and a ray-query adapter; `0` or unset is
//!   the raster result). Frustum culling is turned off with it (shadow casters outside the view)
//!   unless `ARC_ORBIT_RT_CULL=1`. `ARC_ORBIT_RT_CASTERS=1` keeps frustum culling on and sends the
//!   off-screen cells whose shadow can reach the view to the acceleration structure only.
//!   `ARC_ORBIT_RT_SAMPLES=<shadow>,<ao>` and `ARC_ORBIT_RT_AO_M=<m>`
//!   tune the sampling; `ARC_RT_BACKEND=dx12|vulkan` picks the API; `ARC_RT_BIAS=<scale>` the ray bias.
//!
//! Each pose builds a fresh app on the dataset Earth, holds the pose with `set_pose_override`
//! (workers are awaited every frame, so the terrain is fully streamed) and writes a PNG. A
//! pose names a place by latitude, longitude and altitude, an aim (a surface point or a heading
//! and pitch) and a sun setting (`SunSetting::parse` syntax).

use std::path::{Path, PathBuf};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DQuat, DVec3, Engine, EngineConfig, Runtime};
use planetary_app::{AppSettings, PlanetaryApp, SunSetting};
use planetary_core::DetailConfig;

#[derive(Clone, Copy)]
enum Aim {
    /// Look at a surface point (latitude, longitude in degrees).
    At(f64, f64),
    /// Compass azimuth (degrees clockwise from north) and pitch (degrees, negative looks down).
    Heading(f64, f64),
}

struct Pose {
    name: &'static str,
    lat: f64,
    lon: f64,
    alt_km: f64,
    aim: Aim,
    sun: &'static str,
    /// Frames to hold the pose (the terrain streams in while it is held).
    frames: u32,
    /// Square image (disc views) instead of 16:9.
    square: bool,
}

const R: f64 = 6_371_000.0;

#[rustfmt::skip]
const POSES: &[Pose] = &[
    // The orbit disc of Africa and the Atlantic, sun to the left front, night falling on the right.
    Pose { name: "orbit_disc_africa", lat: 5.0, lon: 5.0, alt_km: 9000.0, aim: Aim::At(5.0, 5.0), sun: "subsolar:12,-48", frames: 40, square: true },
    Pose { name: "orbit_12000km", lat: 15.0, lon: 20.0, alt_km: 12000.0, aim: Aim::At(15.0, 20.0), sun: "subsolar:15,-55", frames: 40, square: true },
    Pose { name: "orbit_1500km", lat: 20.0, lon: 25.0, alt_km: 1500.0, aim: Aim::At(33.0, 33.0), sun: "local:30,120", frames: 40, square: false },
    // Oblique limb over the Mediterranean and Middle East at 400 km, sun low behind the horizon.
    Pose { name: "limb_400km_med", lat: 30.0, lon: 12.0, alt_km: 400.0, aim: Aim::Heading(55.0, -14.0), sun: "local:6,70", frames: 40, square: false },
    Pose { name: "limb_400km_med_back", lat: 30.0, lon: 12.0, alt_km: 400.0, aim: Aim::Heading(55.0, -14.0), sun: "local:35,235", frames: 40, square: false },
    // Sun glint on the ocean near the limb.
    Pose { name: "glint_400km_ocean", lat: -8.0, lon: -30.0, alt_km: 400.0, aim: Aim::Heading(80.0, -9.0), sun: "local:20,80", frames: 40, square: false },
    Pose { name: "night_side_400km", lat: 40.0, lon: 10.0, alt_km: 400.0, aim: Aim::Heading(60.0, -22.0), sun: "local:-40,240", frames: 40, square: false },
    Pose { name: "alt_100km_med", lat: 33.0, lon: 18.0, alt_km: 100.0, aim: Aim::Heading(80.0, -18.0), sun: "local:25,200", frames: 50, square: false },
    Pose { name: "sahara_oblique_150km", lat: 22.0, lon: 14.0, alt_km: 150.0, aim: Aim::Heading(10.0, -20.0), sun: "local:20,100", frames: 50, square: false },
    Pose { name: "himalaya_oblique_120km", lat: 24.0, lon: 86.0, alt_km: 120.0, aim: Aim::Heading(0.0, -14.0), sun: "local:25,90", frames: 50, square: false },
    // Photograph look-alikes: ISS-style oblique over the Mediterranean at the terminator, the
    // Bahamas shallows with cloud, full disc over the Atlantic with the sun behind the camera.
    Pose { name: "iss_med_terminator", lat: 31.0, lon: 14.0, alt_km: 420.0, aim: Aim::Heading(75.0, -10.0), sun: "local:4,165", frames: 60, square: false },
    Pose { name: "bahamas_oblique", lat: 22.0, lon: -78.0, alt_km: 400.0, aim: Aim::Heading(200.0, -16.0), sun: "local:50,190", frames: 60, square: false },
    Pose { name: "disc_atlantic_noon", lat: 10.0, lon: -20.0, alt_km: 12000.0, aim: Aim::At(10.0, -20.0), sun: "subsolar:10,-5", frames: 40, square: true },
    // Orbit over the western Mediterranean looking at North Africa (cloud pass review, quick task 16).
    Pose { name: "cloud_med_2200km", lat: 22.0, lon: -4.0, alt_km: 2217.9, aim: Aim::At(32.0, 14.0), sun: "subsolar:20,15", frames: 40, square: false },
    // Coast reviews: gentle slope, steep coast, lake, river mouth, depression (quick task 16).
    Pose { name: "coast_bahamas", lat: 24.55, lon: -77.80, alt_km: 0.3, aim: Aim::Heading(150.0, -25.0), sun: "local:45,170", frames: 60, square: false },
    Pose { name: "coast_norway", lat: 61.10, lon: 6.55, alt_km: 0.8, aim: Aim::Heading(300.0, -22.0), sun: "local:35,200", frames: 60, square: false },
    Pose { name: "coast_victoria", lat: -0.30, lon: 32.85, alt_km: 0.3, aim: Aim::Heading(90.0, -25.0), sun: "local:45,150", frames: 60, square: false },
    Pose { name: "coast_nile", lat: 31.25, lon: 31.20, alt_km: 0.5, aim: Aim::Heading(0.0, -25.0), sun: "local:45,180", frames: 60, square: false },
    Pose { name: "coast_deadsea", lat: 31.40, lon: 35.45, alt_km: 0.6, aim: Aim::Heading(90.0, -22.0), sun: "local:40,200", frames: 60, square: false },
    // Cloud structure and land relief from orbit (plan 15-05).
    Pose { name: "midlat_3000km", lat: 35.0, lon: -15.0, alt_km: 3000.0, aim: Aim::At(52.0, -15.0), sun: "subsolar:30,-10", frames: 40, square: false },
    Pose { name: "himalaya_1500km", lat: 20.0, lon: 86.0, alt_km: 900.0, aim: Aim::At(29.0, 86.0), sun: "subsolar:30,70", frames: 50, square: false },
    Pose { name: "andes_1500km", lat: -36.0, lon: -78.0, alt_km: 900.0, aim: Aim::At(-31.0, -69.0), sun: "subsolar:-10,-90", frames: 50, square: false },
    Pose { name: "alps_800km", lat: 38.0, lon: 10.0, alt_km: 600.0, aim: Aim::At(46.5, 10.0), sun: "subsolar:30,0", frames: 50, square: false },
    Pose { name: "greenland_2500km", lat: 56.0, lon: -45.0, alt_km: 1800.0, aim: Aim::At(70.0, -42.0), sun: "subsolar:40,-60", frames: 50, square: false },
    Pose { name: "reef_oblique_400km", lat: -26.0, lon: 150.0, alt_km: 400.0, aim: Aim::Heading(350.0, -22.0), sun: "local:55,40", frames: 60, square: false },
    Pose { name: "redsea_oblique_400km", lat: 15.0, lon: 40.0, alt_km: 400.0, aim: Aim::Heading(330.0, -20.0), sun: "local:50,150", frames: 60, square: false },
    Pose { name: "sahara_3km", lat: 27.0, lon: 20.0, alt_km: 3.0, aim: Aim::Heading(88.0, -25.0), sun: "local:12,88", frames: 80, square: false },
    Pose { name: "sahara_3km_noon", lat: 27.0, lon: 20.0, alt_km: 3.0, aim: Aim::Heading(200.0, -35.0), sun: "local:60,100", frames: 80, square: false },
    Pose { name: "ground_sunrise_sahara", lat: 27.0, lon: 20.0, alt_km: 1.5, aim: Aim::Heading(88.0, 3.0), sun: "local:3,88", frames: 80, square: false },
    Pose { name: "ground_sunset_ocean", lat: 12.0, lon: -40.0, alt_km: 0.05, aim: Aim::Heading(268.0, 2.0), sun: "local:2,268", frames: 80, square: false },
    // Sun and moon of the real-time sky (quick task 17): the sun-follow report over Antarctica at two
    // altitudes, both poles from above, a full moon night, a young moon at dusk and a midsummer sunrise.
    Pose { name: "sun17_antarctica_6982", lat: -78.0, lon: 160.0, alt_km: 6982.0, aim: Aim::At(-85.0, 160.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_antarctica_6891", lat: -78.0, lon: 160.0, alt_km: 6891.6, aim: Aim::At(-85.0, 160.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_north_a", lat: 88.0, lon: 0.0, alt_km: 3000.0, aim: Aim::At(90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_north_b", lat: 89.5, lon: 90.0, alt_km: 3000.0, aim: Aim::At(90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_north_c", lat: 89.95, lon: 180.0, alt_km: 3000.0, aim: Aim::At(90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_north_d", lat: 88.5, lon: 270.0, alt_km: 3000.0, aim: Aim::At(90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_south_a", lat: -88.0, lon: 0.0, alt_km: 3000.0, aim: Aim::At(-90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_south_b", lat: -89.5, lon: 90.0, alt_km: 3000.0, aim: Aim::At(-90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_south_c", lat: -89.95, lon: 180.0, alt_km: 3000.0, aim: Aim::At(-90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_south_d", lat: -88.5, lon: 270.0, alt_km: 3000.0, aim: Aim::At(-90.0, 0.0), sun: "utc:2026-11-29T12:00:00Z", frames: 40, square: true },
    Pose { name: "sun17_full_moon_night", lat: -6.0, lon: 80.0, alt_km: 2.0, aim: Aim::Heading(90.0, 72.0), sun: "utc:2025-09-07T18:11:00Z", frames: 60, square: false },
    Pose { name: "sun17_crescent_dusk", lat: 10.0, lon: 0.0, alt_km: 0.5, aim: Aim::Heading(293.0, 30.0), sun: "utc:2024-04-11T18:20:00Z", frames: 60, square: false },
    Pose { name: "sun17_reykjavik_sunrise", lat: 64.15, lon: -21.9, alt_km: 0.6, aim: Aim::Heading(15.0, 3.0), sun: "utc:2026-06-21T03:05:00Z", frames: 60, square: false },
    Pose { name: "sun19_limb_sunrise", lat: 30.0, lon: 12.0, alt_km: 400.0, aim: Aim::Heading(55.0, -17.5), sun: "local:-19.4,55", frames: 40, square: false },
    Pose { name: "sun19_limb_behind", lat: 30.0, lon: 12.0, alt_km: 400.0, aim: Aim::Heading(55.0, -17.5), sun: "local:-21.0,55", frames: 40, square: false },
    Pose { name: "sun19_ground_high", lat: 12.0, lon: -40.0, alt_km: 0.05, aim: Aim::Heading(268.0, 18.0), sun: "local:38,268", frames: 80, square: false },
    Pose { name: "sun19_ground_night", lat: 12.0, lon: -40.0, alt_km: 0.05, aim: Aim::Heading(268.0, 18.0), sun: "local:-40,268", frames: 80, square: false },
    Pose { name: "sun17_reykjavik_0500", lat: 64.15, lon: -21.9, alt_km: 0.6, aim: Aim::Heading(60.0, 6.0), sun: "utc:2026-06-21T05:00:00Z", frames: 60, square: false },
    // Ray tracing spike review poses (ADR-0029): long mountain shadows, a fjord, the terminator over
    // mountains from orbit, coast reflections near the water.
    Pose { name: "rt_himalaya_lowsun", lat: 27.0, lon: 86.9, alt_km: 9.0, aim: Aim::Heading(0.0, -4.0), sun: "local:6,70", frames: 80, square: false },
    Pose { name: "rt_alps_lowsun", lat: 43.5, lon: 8.0, alt_km: 20.0, aim: Aim::Heading(0.0, -9.0), sun: "local:6,100", frames: 80, square: false },
    Pose { name: "rt_andes_lowsun", lat: -35.0, lon: -71.5, alt_km: 20.0, aim: Aim::Heading(90.0, -9.0), sun: "local:7,5", frames: 80, square: false },
    Pose { name: "rt_fjord_8km", lat: 61.0, lon: 6.3, alt_km: 8.0, aim: Aim::Heading(30.0, -20.0), sun: "local:12,200", frames: 80, square: false },
    Pose { name: "rt_terminator_himalaya", lat: 20.0, lon: 86.0, alt_km: 900.0, aim: Aim::At(29.0, 86.0), sun: "subsolar:10,-5", frames: 60, square: false },
    Pose { name: "rt_coast_norway_150m", lat: 61.10, lon: 6.55, alt_km: 0.15, aim: Aim::Heading(300.0, -4.0), sun: "local:14,200", frames: 80, square: false },
];

fn lat_lon_dir(lat: f64, lon: f64) -> DVec3 {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin())
}

/// Unit quaternion of the rotation whose columns are the images of the x, y and z axes
/// (Shepperd's method).
fn quat_from_axes(x: DVec3, y: DVec3, z: DVec3) -> DQuat {
    let (m00, m10, m20) = (x.x, x.y, x.z);
    let (m01, m11, m21) = (y.x, y.y, y.z);
    let (m02, m12, m22) = (z.x, z.y, z.z);
    let tr = m00 + m11 + m22;
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        DQuat::from_xyzw((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s)
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        DQuat::from_xyzw(0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s)
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        DQuat::from_xyzw((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s)
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        DQuat::from_xyzw((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s)
    };
    q.normalize()
}

/// Camera position and orientation for a pose (right-handed, -Z forward, local up toward the sky).
fn pose_camera(p: &Pose) -> (DVec3, DQuat) {
    let up = lat_lon_dir(p.lat, p.lon);
    let pos = up * (R + p.alt_km * 1000.0);
    let north = (DVec3::Y - up * up.y).normalize_or(DVec3::Z);
    let east = north.cross(up);
    let fwd = match p.aim {
        Aim::At(la, lo) => (lat_lon_dir(la, lo) * R - pos).normalize(),
        Aim::Heading(az, pitch) => {
            let (a, e) = (az.to_radians(), pitch.to_radians());
            (north * a.cos() + east * a.sin()) * e.cos() + up * e.sin()
        }
    };
    let hint = if fwd.dot(up).abs() > 0.9999 {
        north
    } else {
        up
    };
    let right = fwd.cross(hint).normalize();
    let cam_up = right.cross(fwd);
    (pos, quat_from_axes(right, cam_up, -fwd))
}

/// The sun of a pose: `local:elevation,azimuth` (degrees at the camera's location; azimuth
/// clockwise from north) or any [`SunSetting::parse`] string.
fn pose_sun(p: &Pose) -> SunSetting {
    if let Some(rest) = p.sun.strip_prefix("local:") {
        let (e, a) = rest.split_once(',').expect("local:elev,az");
        let (e, a) = (
            e.parse::<f64>().expect("elevation").to_radians(),
            a.parse::<f64>().expect("azimuth").to_radians(),
        );
        let up = lat_lon_dir(p.lat, p.lon);
        let north = (DVec3::Y - up * up.y).normalize_or(DVec3::Z);
        let east = north.cross(up);
        let to_sun = up * e.sin() + (north * a.cos() + east * a.sin()) * e.cos();
        let t = -to_sun;
        return SunSetting::Fixed(engine_sdk::Vec3::new(t.x as f32, t.y as f32, t.z as f32));
    }
    SunSetting::parse(p.sun).expect("sun")
}

/// Sets the pose's sun on the settings: `utc:<ISO-8601>` freezes the real-time sky at that instant,
/// anything else is [`pose_sun`]. `ARC_ORBIT_SUN` replaces the pose's sun string for every pose.
fn apply_sun(s: &mut AppSettings, p: &Pose) {
    let text = std::env::var("ARC_ORBIT_SUN").unwrap_or_else(|_| p.sun.to_string());
    if let Some(iso) = text.strip_prefix("utc:") {
        s.sun = SunSetting::Utc;
        s.utc_start = Some(planetary_app::ephemeris::parse_iso_utc(iso).expect("ISO-8601 UTC"));
        s.time_scale = 0.0;
    } else if text == "follow" {
        // A pose override freezes the headlight sun, so evaluate it for the camera of the pose.
        let (pos, _) = pose_camera(p);
        s.sun = SunSetting::Fixed(planetary_app::sun_direction_for_target(pos));
    } else {
        s.sun = pose_sun(&Pose {
            sun: Box::leak(text.into_boxed_str()),
            ..*p
        });
    }
}

fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}

#[test]
#[ignore = "needs ARC_ORBIT_DIR, a baked dataset pack and a GPU adapter"]
fn orbit_review() {
    let dir = PathBuf::from(std::env::var("ARC_ORBIT_DIR").expect("set ARC_ORBIT_DIR"));
    std::fs::create_dir_all(&dir).expect("create dir");
    let pack = std::env::var("ARC_ORBIT_PACK").map_or_else(
        |_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s"),
        PathBuf::from,
    );
    let only: Option<Vec<String>> = std::env::var("ARC_ORBIT_ONLY")
        .ok()
        .map(|v| v.split(',').map(|s| s.trim().to_string()).collect());
    let post = std::env::var("ARC_ORBIT_POST").map_or(true, |v| v != "0");
    let software = std::env::var("ARC_ORBIT_SOFTWARE").is_ok_and(|v| v == "1");
    let suffix = std::env::var("ARC_ORBIT_SUFFIX").unwrap_or_default();
    let mut written = 0;
    for p in POSES {
        if only
            .as_ref()
            .is_some_and(|o| !o.iter().any(|n| n == p.name))
        {
            continue;
        }
        let (w, h) = std::env::var("ARC_ORBIT_SIZE")
            .ok()
            .and_then(|v| {
                let (a, b) = v.split_once('x')?;
                Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
            })
            .unwrap_or(if p.square { (900, 900) } else { (1280, 720) });
        let alt_km = std::env::var("ARC_ORBIT_ALT")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(p.alt_km);
        let mut custom = Pose { alt_km, ..*p };
        if let Some(v) = std::env::var("ARC_ORBIT_POSE").ok().map(|v| {
            v.split(',')
                .map(|x| x.trim().parse::<f64>().expect("ARC_ORBIT_POSE number"))
                .collect::<Vec<_>>()
        }) {
            assert_eq!(v.len(), 5, "ARC_ORBIT_POSE is lat,lon,alt_km,azimuth,pitch");
            custom.lat = v[0];
            custom.lon = v[1];
            custom.alt_km = v[2];
            custom.aim = Aim::Heading(v[3], v[4]);
        }
        let p = &custom;
        let mut s = AppSettings::default();
        s.set_generator(3);
        if std::env::var("ARC_ORBIT_TOPO").is_ok_and(|v| v == "cube") {
            s.topology = planetary_app::TopologyKind::Cube;
            s.terrain.cells_per_edge = 32;
        }
        if std::env::var("ARC_ORBIT_PROC").is_err() {
            s.set_dataset(&pack, DetailConfig::recommended())
                .expect("dataset pack");
        }
        s.terrain.settle_each_frame = true;
        s.viewport_width = w;
        s.viewport_height = h;
        s.post = post;
        if let Some(v) = std::env::var("ARC_ORBIT_GLARE")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            s.sun_glare = v;
        }
        if let Some(v) = std::env::var("ARC_ORBIT_SUNSIZE")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            s.sun_size = v;
        }
        s.sun_streaks = std::env::var("ARC_ORBIT_STREAKS").is_ok_and(|v| v == "1");
        let rt_mode = std::env::var("ARC_ORBIT_RT").unwrap_or_default();
        s.ray_tracing = engine_sdk::RayTracingSettings::from_mode(&rt_mode).map(|mut r| {
            if let Ok(v) = std::env::var("ARC_ORBIT_RT_SAMPLES") {
                let v: Vec<u32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                r.shadow_samples = v.first().copied().unwrap_or(r.shadow_samples);
                r.ao_samples = v.get(1).copied().unwrap_or(r.ao_samples);
            }
            if let Some(m) = std::env::var("ARC_ORBIT_RT_AO_M")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
            {
                r.ao_radius_m = m;
            }
            r
        });
        s.rt_casters = std::env::var("ARC_ORBIT_RT_CASTERS").is_ok_and(|v| v == "1");
        if s.ray_tracing.is_some()
            && !s.rt_casters
            && !std::env::var("ARC_ORBIT_RT_CULL").is_ok_and(|v| v == "1")
        {
            s.frustum_culling = false;
        }
        s.clouds = std::env::var("ARC_ORBIT_CLOUDS").map_or(true, |v| v != "0");
        s.cloud_quality = match std::env::var("ARC_ORBIT_QUALITY").as_deref() {
            Ok("low") => engine_sdk::CloudQuality::Low,
            Ok("high") => engine_sdk::CloudQuality::High,
            _ => engine_sdk::CloudQuality::Medium,
        };
        s.orbit_detail = std::env::var("ARC_ORBIT_NODETAIL").is_err();
        if let Some(t) = std::env::var("ARC_ORBIT_TAU")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
        {
            s.terrain.lod.tau_px = t;
        }
        apply_sun(&mut s, p);
        let want_rt = s.ray_tracing.is_some();
        let backend = if want_rt {
            match WgpuBackend::new_offscreen_ray_tracing(w, h) {
                Ok(b) => Ok(b),
                Err(e) => {
                    println!("ray tracing unavailable ({e}): rendering the raster path");
                    s.ray_tracing = None;
                    WgpuBackend::new_offscreen(w, h)
                }
            }
        } else if software {
            WgpuBackend::new_offscreen_software(w, h)
        } else {
            WgpuBackend::new_offscreen(w, h)
        }
        .expect("offscreen backend");
        println!("adapter: {}", backend.adapter_summary());
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
        let mut app = PlanetaryApp::new(s).expect("app");
        rt.setup(&mut app).expect("setup");
        let (pos, rot) = pose_camera(p);
        app.set_pose_override(Some((pos, rot)));
        // Hold the pose until the drawn cut equals the wanted one for a few frames in a row
        // (at least `p.frames`, at most 800): detail streams in over many frames.
        let min_frames = std::env::var("ARC_ORBIT_FRAMES")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(p.frames);
        let mut frames = 0u32;
        let mut stable = 0;
        while frames < 800 {
            rt.frame(&mut app, 1.0 / 30.0).expect("frame");
            frames += 1;
            let r = app.report();
            if r.wanted_leaves == r.drawn_leaves && r.stream.pending == 0 {
                stable += 1;
            } else {
                stable = 0;
            }
            if frames >= min_frames && stable >= 4 {
                break;
            }
        }
        let (mut w, mut h) = (w, h);
        let dump_map = |rt: &Runtime<WgpuBackend>, tag: &str| {
            if std::env::var("ARC_ORBIT_CLOUDMAP").is_ok_and(|v| v == "1")
                && let Some((mw, mh, px)) = rt.backend().read_cloud_map()
            {
                let flat: Vec<u8> = px.iter().flatten().copied().collect();
                write_png(
                    &dir.join(format!("{}_map_{tag}.png", p.name)),
                    &flat,
                    mw,
                    mh,
                );
            }
        };
        dump_map(&rt, "before");
        for step in std::env::var("ARC_ORBIT_RESIZE")
            .unwrap_or_default()
            .split(',')
        {
            let Some((nw, nh)) = step.split_once('x').and_then(|(a, b)| {
                Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?))
            }) else {
                continue;
            };
            use engine_render::RenderBackend;
            rt.backend_mut().resize(nw, nh);
            (w, h) = (nw, nh);
            for _ in 0..6 {
                rt.frame(&mut app, 1.0 / 30.0).expect("frame after resize");
            }
            if std::env::var("ARC_ORBIT_EACH").is_ok_and(|v| v == "1") {
                let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
                write_png(
                    &dir.join(format!("{}{}_{nw}x{nh}.png", p.name, suffix)),
                    &rgba,
                    nw,
                    nh,
                );
            }
        }
        if std::env::var("ARC_ORBIT_TIME").is_ok_and(|v| v == "1") {
            for _ in 0..60 {
                rt.frame(&mut app, 1.0 / 30.0).expect("frame");
            }
            let _ = rt.backend().read_offscreen_rgba8().expect("sync readback");
            // GPU timestamps of the post passes (no wall clock in tests).
            println!(
                "{}: post GPU timings at {w}x{h}: {:?}",
                p.name,
                rt.backend_mut().post_timings()
            );
        }
        dump_map(&rt, "after");
        if want_rt && let Some(st) = rt.backend().rt_stats() {
            // Minimum over 15 frames of each pass: other GPU clients on the machine inflate single
            // readings.
            use engine_render::RenderBackend;
            let mut t = rt.backend_mut().post_timings();
            // GPU spans from the backend (AS build bracket, glare, rt, denoise), minimum of 15.
            let mut g = [f64::INFINITY; 4];
            for _ in 0..15 {
                rt.frame(&mut app, 1.0 / 30.0).expect("frame");
                let post = rt.backend_mut().post_timings();
                if let Some(b) = rt.backend_mut().timings().gpu {
                    let v = [b.as_build_ms, b.glare_ms, b.rt_ms, b.denoise_ms];
                    for (m, x) in g.iter_mut().zip(v) {
                        *m = m.min(x);
                    }
                }
                if let (Some(a), Some(b)) = (t.as_mut(), post) {
                    a.sky_ms = a.sky_ms.min(b.sky_ms);
                    a.clouds_ms = a.clouds_ms.min(b.clouds_ms);
                    a.rt_ms = a.rt_ms.min(b.rt_ms);
                    a.bloom_ms = a.bloom_ms.min(b.bloom_ms);
                }
            }
            println!(
                "{}: rt {:?}; post timings {:?}; gpu min as_build_ms {:.3} glare_ms {:.3} rt_ms {:.3} denoise_ms {:.3}; gpu allocated {:?} bytes",
                p.name,
                st,
                t,
                g[0],
                g[1],
                g[2],
                g[3],
                rt.backend().gpu_allocated_bytes()
            );
        }
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        write_png(&dir.join(format!("{}{}.png", p.name, suffix)), &rgba, w, h);
        let levels = app.drawn_levels();
        let (raster, rt_only) = app.draw_counts();
        let morphs = app.drawn_morphs();
        let mid = morphs.iter().filter(|&&m| (0.2..0.8).contains(&m)).count();
        let part = morphs.iter().filter(|&&m| m > 0.0 && m < 1.0).count();
        println!(
            "{}: morph cells {} of which 0<m<1 {part}, 0.2<=m<0.8 {mid}",
            p.name,
            morphs.len()
        );
        println!(
            "{}: {w}x{h}, {} frames, raster draws {raster} rt-only {rt_only}, drawn cells {} max level {:?}",
            p.name,
            frames,
            levels.len(),
            levels.iter().max()
        );
        app.shutdown();
        written += 1;
    }
    assert!(written > 0, "no pose matched ARC_ORBIT_ONLY");
}

#[test]
fn pose_camera_looks_where_it_says() {
    let p = &POSES[0];
    let (pos, q) = pose_camera(p);
    let fwd = q * DVec3::NEG_Z;
    let to_target = (lat_lon_dir(5.0, 5.0) * R - pos).normalize();
    assert!(
        (fwd - to_target).length() < 1e-9,
        "{fwd:?} vs {to_target:?}"
    );
    assert!(
        (q * DVec3::Y).dot(DVec3::Y) > 0.0,
        "camera up points north-ish"
    );
    // A heading pose: level view along the local horizon has no vertical component.
    let flat = Pose {
        aim: Aim::Heading(90.0, 0.0),
        ..POSES[3]
    };
    let (pos, q) = pose_camera(&flat);
    let up = pos.normalize();
    assert!(((q * DVec3::NEG_Z).dot(up)).abs() < 1e-9);
}

/// Mean absolute second difference of the row means and the column means of the luminance in the
/// left-hand sea and cloud region (rows from 30 to 95 percent of the height, columns from 5 to 45
/// percent of the width). Smooth cloud fields keep it near 0.1; stripes push it above 0.35.
fn stripe_ripple(rgba: &[u8], w: usize, h: usize) -> (f64, f64) {
    let lum = |x: usize, y: usize| {
        let p = &rgba[(y * w + x) * 4..];
        0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2])
    };
    let (x0, x1, y0, y1) = (w / 20, w * 9 / 20, h * 3 / 10, h * 19 / 20);
    let rows: Vec<f64> = (y0..y1)
        .map(|y| (x0..x1).map(|x| lum(x, y)).sum::<f64>() / (x1 - x0) as f64)
        .collect();
    let cols: Vec<f64> = (x0..x1)
        .map(|x| (y0..y1).map(|y| lum(x, y)).sum::<f64>() / (y1 - y0) as f64)
        .collect();
    let second = |v: &[f64]| {
        v.windows(3)
            .map(|t| (t[1] - 0.5 * (t[0] + t[2])).abs())
            .sum::<f64>()
            / (v.len() - 2) as f64
    };
    (second(&rows), second(&cols))
}

/// The half-resolution cloud pass must not stripe at any window size, nor after a live resize
/// (quick task 16: the depth texel of the march end was picked through a float round trip of the
/// uv, which hit a neighbouring row or column at some sizes). Renders the orbit pose of the
/// report at awkward sizes, odd ones included, first fresh and then by resizing one live backend,
/// and checks the targets follow the size and the stripe measure stays low.
#[test]
#[ignore = "needs a baked dataset pack and a GPU adapter"]
fn cloud_pass_does_not_stripe_at_any_size_or_after_resize() {
    let pack = std::env::var("ARC_ORBIT_PACK").map_or_else(
        |_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s"),
        PathBuf::from,
    );
    if !pack.exists() {
        println!("skipped: no pack at {}", pack.display());
        return;
    }
    use engine_render::RenderBackend;
    let pose = Pose {
        name: "stripes",
        lat: 30.0,
        lon: -5.0,
        alt_km: 2217.9,
        aim: Aim::Heading(40.0, -55.0),
        sun: "subsolar:20,15",
        frames: 40,
        square: false,
    };
    let sizes: [(u32, u32); 8] = [
        (1000, 656),
        (1300, 756),
        (1123, 944),
        (1121, 943),
        (957, 801),
        (1281, 721),
        (1000, 700),
        (1920, 1080),
    ];
    let mut s = AppSettings::default();
    s.set_generator(3);
    s.set_dataset(&pack, DetailConfig::recommended())
        .expect("dataset pack");
    s.terrain.settle_each_frame = true;
    s.viewport_width = sizes[0].0;
    s.viewport_height = sizes[0].1;
    s.post = true;
    s.clouds = true;
    apply_sun(&mut s, &pose);
    let backend = WgpuBackend::new_offscreen(sizes[0].0, sizes[0].1).expect("offscreen backend");
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let (pos, rot) = pose_camera(&pose);
    app.set_pose_override(Some((pos, rot)));
    let mut worst: f64 = 0.0;
    for (k, (w, h)) in sizes.iter().copied().enumerate() {
        if k > 0 {
            rt.backend_mut().resize(w, h);
        }
        for _ in 0..90 {
            rt.frame(&mut app, 1.0 / 30.0).expect("frame");
        }
        assert_eq!(rt.backend().size(), (w, h), "backend follows the resize");
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        assert_eq!(rgba.len(), (w * h * 4) as usize, "target matches {w}x{h}");
        let (r, c) = stripe_ripple(&rgba, w as usize, h as usize);
        println!("{w}x{h}: row ripple {r:.3}, column ripple {c:.3}");
        worst = worst.max(r).max(c);
    }
    app.shutdown();
    assert!(worst < 0.32, "cloud stripes: worst ripple {worst:.3}");
}

/// Roughness of the shoreline in an image, in pixels: per column the row of the strongest
/// vertical change of "blueness" (blue minus red, the teal sea against brown or green land) in
/// the rows from 25 to 95 percent of the height, located to a fraction of a pixel by the centroid
/// of the change over seven rows; the mean absolute second difference of that row along the
/// columns (columns without a clear edge, and jumps over eight pixels, left out). A smooth
/// shore of any shape scores low; a staircase of mesh teeth scores higher. Returns the score and
/// the number of columns used.
fn shore_roughness(rgba: &[u8], w: usize, h: usize) -> (f64, usize) {
    let blue = |x: usize, y: usize| {
        let p = &rgba[(y * w + x) * 4..];
        f64::from(p[2]) - f64::from(p[0])
    };
    let (lo, hi) = (h / 4, h * 19 / 20);
    let rows: Vec<Option<f64>> = (0..w)
        .map(|x| {
            let g: Vec<f64> = (lo..hi).map(|y| blue(x, y + 1) - blue(x, y)).collect();
            let (i, peak) = g
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                .map(|(i, v)| (i, v.abs()))?;
            if peak < 40.0 {
                return None;
            }
            let (a, b) = (i.saturating_sub(3), (i + 4).min(g.len()));
            let wsum: f64 = g[a..b].iter().map(|v| v.abs()).sum();
            let moment: f64 = (a..b).map(|k| g[k].abs() * k as f64).sum();
            Some(lo as f64 + moment / wsum)
        })
        .collect();
    let mut sum = 0.0;
    let mut n = 0usize;
    for t in rows.windows(3) {
        if let [Some(a), Some(b), Some(c)] = t {
            let d = (b - 0.5 * (a + c)).abs();
            if d < 8.0 {
                sum += d;
                n += 1;
            }
        }
    }
    (if n > 0 { sum / n as f64 } else { f64::NAN }, n)
}

/// The shore of a gentle beach (Andros, Bahamas) and of a river mouth (Nile delta), seen from
/// 300 m, is a smooth curve: no tooth per mesh vertex (quick task 16). The scores are those of the
/// build before the shoreline field (0.27 and 0.42 on hex) against 0.17 and 0.31 after.
#[test]
#[ignore = "needs a baked dataset pack and a GPU adapter"]
fn shoreline_is_smooth_at_300_m() {
    let pack = std::env::var("ARC_ORBIT_PACK").map_or_else(
        |_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s"),
        PathBuf::from,
    );
    if !pack.exists() {
        println!("skipped: no pack at {}", pack.display());
        return;
    }
    // (name, camera latitude, longitude, azimuth, cube topology, bound on the score)
    let cases = [
        ("bahamas hex", 24.548, -77.7405, 270.0, false, 0.22),
        ("nile hex", 31.5017, 31.10, 180.0, false, 0.36),
        ("nile cube", 31.5017, 31.10, 180.0, true, 0.27),
    ];
    for (name, lat, lon, az, cube, bound) in cases {
        let pose = Pose {
            name: "shore",
            lat,
            lon,
            alt_km: 0.3,
            aim: Aim::Heading(az, -30.0),
            sun: "local:45,170",
            frames: 60,
            square: false,
        };
        let (w, h) = (960u32, 540u32);
        let mut s = AppSettings::default();
        if cube {
            s.topology = planetary_app::TopologyKind::Cube;
            s.terrain.cells_per_edge = 32;
        }
        s.set_generator(3);
        if std::env::var("ARC_ORBIT_PROC").is_err() {
            s.set_dataset(&pack, DetailConfig::recommended())
                .expect("dataset pack");
        }
        s.terrain.settle_each_frame = true;
        s.viewport_width = w;
        s.viewport_height = h;
        s.post = true;
        s.clouds = false;
        apply_sun(&mut s, &pose);
        let backend = WgpuBackend::new_offscreen(w, h).expect("offscreen backend");
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
        let mut app = PlanetaryApp::new(s).expect("app");
        rt.setup(&mut app).expect("setup");
        let (pos, rot) = pose_camera(&pose);
        app.set_pose_override(Some((pos, rot)));
        let mut stable = 0;
        for _ in 0..800 {
            rt.frame(&mut app, 1.0 / 30.0).expect("frame");
            let r = app.report();
            stable = if r.wanted_leaves == r.drawn_leaves && r.stream.pending == 0 {
                stable + 1
            } else {
                0
            };
            if stable >= 4 {
                break;
            }
        }
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        let (score, n) = shore_roughness(&rgba, w as usize, h as usize);
        println!("{name}: shore roughness {score:.3} over {n} columns (bound {bound})");
        app.shutdown();
        assert!(n > 400, "{name}: the shore is in the frame ({n} columns)");
        assert!(score < bound, "{name}: shoreline is jagged: {score:.3}");
    }
}
