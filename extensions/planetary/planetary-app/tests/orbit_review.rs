//! Offscreen pose-table renderer for the photographic-orbit review (phase 15). Ignored by
//! default; driven by environment variables:
//!
//! - `ARC_ORBIT_DIR`: output directory (required)
//! - `ARC_ORBIT_PACK`: dataset pack directory (default `target/earth/gebco-l6s`)
//! - `ARC_ORBIT_ONLY`: comma-separated pose names to render (default all)
//! - `ARC_ORBIT_POST`: `0` renders without the HDR chain (default `1`)
//! - `ARC_ORBIT_SOFTWARE`: `1` renders on the software adapter
//! - `ARC_ORBIT_CLOUDS`: `0` renders without clouds (default `1`)
//! - `ARC_ORBIT_QUALITY`: cloud quality `low`, `medium` (default) or `high`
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
    let mut written = 0;
    for p in POSES {
        if only
            .as_ref()
            .is_some_and(|o| !o.iter().any(|n| n == p.name))
        {
            continue;
        }
        let (w, h) = if p.square { (900, 900) } else { (1280, 720) };
        let mut s = AppSettings::default();
        s.set_generator(3);
        s.set_dataset(&pack, DetailConfig::recommended())
            .expect("dataset pack");
        s.terrain.settle_each_frame = true;
        s.viewport_width = w;
        s.viewport_height = h;
        s.post = post;
        s.clouds = std::env::var("ARC_ORBIT_CLOUDS").map_or(true, |v| v != "0");
        s.cloud_quality = match std::env::var("ARC_ORBIT_QUALITY").as_deref() {
            Ok("low") => engine_sdk::CloudQuality::Low,
            Ok("high") => engine_sdk::CloudQuality::High,
            _ => engine_sdk::CloudQuality::Medium,
        };
        if let Some(t) = std::env::var("ARC_ORBIT_TAU")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
        {
            s.terrain.lod.tau_px = t;
        }
        s.sun = pose_sun(p);
        let backend = if software {
            WgpuBackend::new_offscreen_software(w, h)
        } else {
            WgpuBackend::new_offscreen(w, h)
        }
        .expect("offscreen backend");
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
        let mut app = PlanetaryApp::new(s).expect("app");
        rt.setup(&mut app).expect("setup");
        let (pos, rot) = pose_camera(p);
        app.set_pose_override(Some((pos, rot)));
        // Hold the pose until the drawn cut equals the wanted one for a few frames in a row
        // (at least `p.frames`, at most 800): detail streams in over many frames.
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
            if frames >= p.frames && stable >= 4 {
                break;
            }
        }
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        write_png(&dir.join(format!("{}.png", p.name)), &rgba, w, h);
        let levels = app.drawn_levels();
        println!(
            "{}: {w}x{h}, {} frames, drawn cells {} max level {:?}",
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
