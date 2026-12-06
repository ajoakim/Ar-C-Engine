//! Pose helpers shared by review-style tests (copied from generated_review.rs, which stays untouched).
#![allow(dead_code)]
use std::path::Path;

use engine_sdk::{DQuat, DVec3};
use planetary_app::SunSetting;

/// A pose: place and heading, with the altitude as a fraction of the planet radius (or metres).
#[derive(Clone, Copy)]
pub struct Pose {
    pub name: &'static str,
    pub alt_radii: f64,
    pub alt_m: f64,
    pub azimuth: f64,
    pub pitch: f64,
    /// `local:elevation,azimuth` sun at the camera's location (degrees).
    pub sun: &'static str,
    /// Aim at the planet centre instead of using azimuth and pitch.
    pub at_centre: bool,
}

pub const POSES: [Pose; 4] = [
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

pub fn lat_lon_dir(lat: f64, lon: f64) -> DVec3 {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin())
}

/// Unit quaternion of the rotation whose columns are the images of the x, y and z axes
/// (Shepperd's method).
pub fn quat_from_axes(x: DVec3, y: DVec3, z: DVec3) -> DQuat {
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
pub fn frame() -> (DVec3, DVec3, DVec3) {
    let up = lat_lon_dir(0.0, 0.0);
    let north = (DVec3::Y - up * up.y).normalize_or(DVec3::Z);
    (up, north, north.cross(up))
}

/// Camera position and orientation for a pose on a planet of radius `r` metres.
/// `r` is the radius of the surface below the camera (nominal radius plus the terrain height there).
pub fn pose_camera(p: &Pose, r: f64) -> (DVec3, DQuat) {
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
pub fn pose_sun(text: &str) -> SunSetting {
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

pub fn write_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgba).expect("png data");
}
