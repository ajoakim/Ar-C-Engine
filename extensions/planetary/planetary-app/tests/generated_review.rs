//! Offscreen review renders of a generated planet (Phase 19, ARCH-04). Ignored by default; driven by:
//!
//! - `ARC_GEN_DIR`: output directory (required)
//! - `ARC_GEN_SEED`: planet seed (default 1)
//! - `ARC_GEN_ARCHETYPE`: archetype name (default `rocky-airless`; `desert` and `ice` also work)
//! - `ARC_GEN_SOFTWARE`: `1` renders on the software adapter
//! - `ARC_GEN_SIZE`: `WxH` image size (default 1280x720)
//! - `ARC_GEN_CRATER_SCALE`: crater height multiplier (0 renders without craters)
//! - `ARC_GEN_NO_ATMOSPHERE`: set to render without the physical atmosphere (debugging)
//! - `ARC_GEN_ONLY`: comma-separated pose names (default all four)
//!
//! Writes `<dir>/<archetype>_<seed>_<pose>.png` for the poses `orbit`, `limb`, `near_surface` and
//! `terminator`, each relative to the profile radius so any archetype and seed works. The planet
//! is built through `AppSettings::set_generated`, the same entry point as the CLI flags. See
//! `docs/planet-review-routine.md`.

use std::path::{Path, PathBuf};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DQuat, DVec3, Engine, EngineConfig, Runtime};
use planetary_app::{AppSettings, PlanetaryApp, SunSetting};
use planetary_core::{Archetype, PlanetProfile};

/// A pose: place and heading, with the altitude as a fraction of the planet radius (or metres).
#[derive(Clone, Copy)]
struct Pose {
    name: &'static str,
    alt_radii: f64,
    alt_m: f64,
    azimuth: f64,
    pitch: f64,
    /// `local:elevation,azimuth` sun at the camera's location (degrees).
    sun: &'static str,
    /// Aim at the planet centre instead of using azimuth and pitch.
    at_centre: bool,
}

const POSES: [Pose; 4] = [
    Pose {
        name: "orbit",
        alt_radii: 1.5,
        alt_m: 0.0,
        azimuth: 0.0,
        pitch: 0.0,
        sun: "local:30,90",
        at_centre: true,
    },
    Pose {
        name: "limb",
        alt_radii: 0.15,
        alt_m: 0.0,
        azimuth: 55.0,
        pitch: -32.0,
        sun: "local:55,235",
        at_centre: false,
    },
    Pose {
        name: "near_surface",
        alt_radii: 0.0,
        alt_m: 2000.0,
        azimuth: 0.0,
        pitch: -20.0,
        sun: "local:20,90",
        at_centre: false,
    },
    Pose {
        name: "terminator",
        alt_radii: 0.05,
        alt_m: 0.0,
        azimuth: 0.0,
        pitch: -15.0,
        sun: "local:1,90",
        at_centre: false,
    },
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

/// Local frame at the camera's place (latitude 0, longitude 0): `(up, north, east)`.
fn frame() -> (DVec3, DVec3, DVec3) {
    let up = lat_lon_dir(0.0, 0.0);
    let north = (DVec3::Y - up * up.y).normalize_or(DVec3::Z);
    (up, north, north.cross(up))
}

/// Camera position and orientation for a pose on a planet of radius `r` metres.
/// `r` is the radius of the surface below the camera (nominal radius plus the terrain height there).
fn pose_camera(p: &Pose, r: f64) -> (DVec3, DQuat) {
    let (up, north, east) = frame();
    let pos = up * (r * (1.0 + p.alt_radii) + p.alt_m);
    let fwd = if p.at_centre {
        -up
    } else {
        let (a, e) = (p.azimuth.to_radians(), p.pitch.to_radians());
        (north * a.cos() + east * a.sin()) * e.cos() + up * e.sin()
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

/// `local:elevation,azimuth` sun as the light travel direction.
fn pose_sun(text: &str) -> SunSetting {
    let rest = text.strip_prefix("local:").expect("local:elev,az");
    let (e, a) = rest.split_once(',').expect("local:elev,az");
    let (e, a) = (
        e.parse::<f64>().expect("elevation").to_radians(),
        a.parse::<f64>().expect("azimuth").to_radians(),
    );
    let (up, north, east) = frame();
    let t = -(up * e.sin() + (north * a.cos() + east * a.sin()) * e.cos());
    SunSetting::Fixed(engine_sdk::Vec3::new(t.x as f32, t.y as f32, t.z as f32))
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
#[ignore = "needs ARC_GEN_DIR and a GPU adapter"]
fn generated_review() {
    let dir = PathBuf::from(std::env::var("ARC_GEN_DIR").expect("set ARC_GEN_DIR"));
    std::fs::create_dir_all(&dir).expect("create dir");
    let seed = std::env::var("ARC_GEN_SEED")
        .ok()
        .map_or(1, |v| v.parse::<u64>().expect("ARC_GEN_SEED is a u64"));
    let name = std::env::var("ARC_GEN_ARCHETYPE").unwrap_or_else(|_| "rocky-airless".into());
    let archetype = Archetype::from_name(&name).unwrap_or_else(|| {
        let valid: Vec<&str> = Archetype::ALL.iter().map(|a| a.name()).collect();
        panic!(
            "unknown ARC_GEN_ARCHETYPE {name:?}; valid: {}",
            valid.join(", ")
        )
    });
    let (w, h) = std::env::var("ARC_GEN_SIZE")
        .ok()
        .and_then(|v| {
            let (a, b) = v.split_once('x')?;
            Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?))
        })
        .unwrap_or((1280, 720));
    let software = std::env::var("ARC_GEN_SOFTWARE").is_ok_and(|v| v == "1");
    let only: Option<Vec<String>> = std::env::var("ARC_GEN_ONLY")
        .ok()
        .map(|v| v.split(',').map(|s| s.trim().to_string()).collect());
    let profile = PlanetProfile::from_seed(seed, Some(archetype));
    let radius = if std::env::var("ARC_GEN_CONTROL").is_ok() {
        6_371_000.0
    } else {
        profile.radius_earth * 6_371_000.0
    };
    for p in &POSES {
        if only
            .as_ref()
            .is_some_and(|o| !o.iter().any(|n| n == p.name))
        {
            continue;
        }
        let mut s = AppSettings::default();
        if std::env::var("ARC_GEN_CONTROL").is_ok() {
            s.set_generator(3);
        } else {
            s.set_generated(&profile).expect("generated planet");
        }
        if let Some(c) = std::env::var("ARC_GEN_CRATER_SCALE")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
        {
            s.terrain.terrain.crater_scale = c;
        }
        s.terrain.morph_enabled = std::env::var("ARC_GEN_NOMORPH").is_err();
        s.terrain.settle_each_frame = true;
        s.viewport_width = w;
        s.viewport_height = h;
        s.post = true;
        if std::env::var("ARC_GEN_NO_ATMOSPHERE").is_ok() {
            s.atmosphere = false;
        }
        s.sun = pose_sun(p.sun);
        let (s_seed, s_params) = (s.terrain.world_seed, s.terrain.terrain);
        let backend = if software {
            WgpuBackend::new_offscreen_software(w, h)
        } else {
            WgpuBackend::new_offscreen(w, h)
        }
        .expect("offscreen backend");
        println!("adapter: {}", backend.adapter_summary());
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
        let mut app = PlanetaryApp::new(s).expect("app");
        rt.setup(&mut app).expect("setup");
        let alt = std::env::var("ARC_GEN_ALT_M")
            .ok()
            .and_then(|v| v.parse::<f64>().ok());
        let p = &Pose {
            alt_m: alt.unwrap_or(p.alt_m),
            alt_radii: if alt.is_some() { 0.0 } else { p.alt_radii },
            ..*p
        };
        // Altitudes are above the terrain under the camera, so a crater rim cannot swallow the eye.
        let ground = {
            let (up, _, _) = frame();
            let t = planetary_core::PlanetTerrain::new(s_seed, s_params, 16).expect("terrain");
            radius + t.sample(up).height
        };
        let (pos, rot) = pose_camera(p, ground);
        app.set_pose_override(Some((pos, rot)));
        let (mut frames, mut stable) = (0u32, 0);
        while frames < 800 {
            rt.frame(&mut app, 1.0 / 30.0).expect("frame");
            frames += 1;
            let r = app.report();
            if r.wanted_leaves == r.drawn_leaves && r.stream.pending == 0 {
                stable += 1;
            } else {
                stable = 0;
            }
            if frames >= 40 && stable >= 4 {
                break;
            }
        }
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        let file = dir.join(format!("{}_{seed}_{}.png", archetype.name(), p.name));
        write_png(&file, &rgba, w, h);
        println!("{}: {frames} frames -> {}", p.name, file.display());
        assert!(
            rgba.chunks(4).any(|px| px[..3].iter().any(|&c| c > 12)),
            "{} is black",
            p.name
        );
        if p.name == "orbit" {
            let (w, h) = (w as usize, h as usize);
            for (x, y) in [(2, 2), (w - 3, 2), (2, h - 3), (w - 3, h - 3)] {
                let px = &rgba[(y * w + x) * 4..];
                assert!(
                    px[..3].iter().all(|&c| c < 12),
                    "sky corner {x},{y} is {:?}",
                    &px[..3]
                );
            }
        }
        if p.name == "limb" && archetype == Archetype::Desert {
            // A thin atmosphere lights the sky above the horizon (the airless sky is black).
            let (w, h) = (w as usize, h as usize);
            let top: u64 = rgba[..h / 10 * w * 4]
                .chunks(4)
                .map(|px| px[..3].iter().map(|&c| u64::from(c)).sum::<u64>())
                .sum();
            assert!(top > 0, "desert limb sky is pure black");
        }
        if p.name == "limb" && archetype == Archetype::Ice {
            // No atmosphere: the sky above the horizon is black apart from stars.
            let (w, h) = (w as usize, h as usize);
            let top: u64 = rgba[..h / 10 * w * 4]
                .chunks(4)
                .map(|px| px[..3].iter().map(|&c| u64::from(c)).sum::<u64>())
                .sum();
            let mean = top as f64 / (h / 10 * w) as f64;
            assert!(mean < 8.0, "ice limb sky is not black: mean {mean}");
        }
        app.shutdown();
    }
}
