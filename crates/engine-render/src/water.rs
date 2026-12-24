//! Water surface (Phase 87, WTR-01, ADR-0103): the settings and the CPU twin of the `water.wgsl`
//! pass. A horizontal plane at the camera height minus `camera_above_m` is shaded where it lies in
//! front of the scene: a Fresnel blend of a sky reflection (gradient plus sun glint) and the
//! refracted scene (offset tap, absorption with depth), shoreline foam from the water depth and
//! the normal of three summed travelling waves. No GPU types.

use glam::Vec3;

use crate::error::RenderError;

/// Directions (radians in the xz plane), relative wavelengths and relative amplitudes of the waves.
/// Five waves from scattered directions (ADR-0148): three parallel-looking sinusoids read as
/// regular stripes at close range; the steepness (amplitude over wavelength) falls for the short
/// ones, as in a sea spectrum.
const WAVES: [(f32, f32, f32); 5] = [
    (0.0, 1.0, 1.0),
    (0.9, 0.55, 0.4),
    (-1.7, 0.31, 0.2),
    (2.4, 0.8, 0.5),
    (-0.75, 0.43, 0.22),
];
const GRAVITY: f32 = 9.81;
/// Reflectance of water at normal incidence.
const F0: f32 = 0.02;

/// Settings of the water plane (`PostSettings::water`; `None` = off, the default). The plane is
/// horizontal (world +Y up) and needs the HDR post chain; without `post` nothing is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct WaterSettings {
    /// Height of the camera above the plane in metres (the app refreshes it; at most 0 draws no
    /// water: the camera is under the surface).
    pub camera_above_m: f32,
    /// Camera position in the horizontal plane in metres (the app refreshes it; keeps the waves
    /// fixed in the world while the camera moves).
    pub camera_xz: [f32; 2],
    /// Time in seconds that drives the waves (explicit, so frames reproduce).
    pub time_s: f32,
    /// Colour of deep water (what a long water column scatters back), linear.
    pub body: [f32; 3],
    /// Absorption per metre of water depth and channel (red goes first).
    pub absorption: [f32; 3],
    /// Height amplitude of the longest wave in metres.
    pub wave_amplitude_m: f32,
    /// Wavelength of the longest wave in metres.
    pub wave_length_m: f32,
    /// Largest refraction offset of the background in pixels.
    pub refract_px: f32,
    /// Depth in metres below which foam appears along the shore.
    pub foam_width_m: f32,
    /// Foam brightness (0 = none).
    pub foam: f32,
    /// Sky colour reflected at the horizon and overhead, linear.
    pub sky_horizon: [f32; 3],
    pub sky_zenith: [f32; 3],
    /// Unit direction towards the sun, its radiance and the sharpness of the glint.
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
    pub sun_sharpness: f32,
    /// Band-limit the waves by the pixel footprint on the plane (0 = off, the default; above 0 =
    /// on). A wave whose wavelength spans fewer than about two to eight footprints fades to a flat
    /// surface, so distant water does not alias into bands and moire (ADR-0148).
    pub band_limit: f32,
}

impl Default for WaterSettings {
    fn default() -> Self {
        Self {
            camera_above_m: 2.0,
            camera_xz: [0.0; 2],
            time_s: 0.0,
            body: [0.02, 0.09, 0.12],
            absorption: [0.45, 0.12, 0.08],
            wave_amplitude_m: 0.04,
            wave_length_m: 3.0,
            refract_px: 12.0,
            foam_width_m: 0.35,
            foam: 0.9,
            sky_horizon: [0.8, 0.85, 0.9],
            sky_zenith: [0.2, 0.4, 0.9],
            sun_dir: [0.5, 0.6, 0.62],
            sun_color: [3.0, 2.6, 2.0],
            sun_sharpness: 400.0,
            band_limit: 0.0,
        }
    }
}

impl WaterSettings {
    /// Check every value is finite and in range.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] when a value is out of range.
    pub fn validate(&self) -> Result<(), RenderError> {
        let colour = |c: &[f32; 3]| c.iter().all(|v| v.is_finite() && *v >= 0.0);
        let ok = self.camera_above_m.is_finite()
            && self.camera_xz.iter().all(|v| v.is_finite())
            && self.time_s.is_finite()
            && colour(&self.body)
            && colour(&self.absorption)
            && colour(&self.sky_horizon)
            && colour(&self.sky_zenith)
            && colour(&self.sun_color)
            && (0.0..=1.0).contains(&self.wave_amplitude_m)
            && (0.2..=500.0).contains(&self.wave_length_m)
            && (0.0..=64.0).contains(&self.refract_px)
            && (0.0..=50.0).contains(&self.foam_width_m)
            && (0.0..=8.0).contains(&self.foam)
            && self.sun_dir.iter().all(|v| v.is_finite())
            && Vec3::from(self.sun_dir).length_squared() > 0.5
            && (1.0..=10_000.0).contains(&self.sun_sharpness)
            && (0.0..=1.0).contains(&self.band_limit);
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("water setting out of range"))
        }
    }
}

/// One background sample: its linear colour and its distance along the view ray in metres
/// (`f32::INFINITY` for the sky).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterTap {
    pub color: [f32; 3],
    pub dist: f32,
}

/// Distance along the view ray `dir` (unit, camera-relative) to the plane, if the plane is hit
/// before `scene_dist`.
pub fn water_hit(s: &WaterSettings, dir: Vec3, scene_dist: f32) -> Option<f32> {
    if s.camera_above_m <= 0.0 || dir.y >= 0.0 {
        return None;
    }
    let t = s.camera_above_m / -dir.y;
    (t < scene_dist).then_some(t)
}

/// Weight of a wave of wavelength `wave_m` for a pixel that covers `footprint_m` on the plane:
/// 0 below two footprints, 1 above eight, a smoothstep between (the sea's rule in `lit_textured.wgsl`). Always 1 when off.
fn band_weight(s: &WaterSettings, wave_m: f32, footprint_m: f32) -> f32 {
    if s.band_limit <= 0.0 {
        return 1.0;
    }
    let u = ((wave_m - 2.0 * footprint_m) / (6.0 * footprint_m).max(1.0e-6)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Size in metres of a pixel on the plane: the larger step to the plane point of the ray one
/// pixel across (`dir_x`) or down (`dir_y`) from `dir`.
pub fn water_footprint(s: &WaterSettings, dir: Vec3, dir_x: Vec3, dir_y: Vec3) -> f32 {
    let at = |d: Vec3| {
        let t = s.camera_above_m / (-d.y).max(1.0e-4);
        [d.x * t, d.z * t]
    };
    let (a, b, c) = (at(dir), at(dir_x), at(dir_y));
    let len = |q: [f32; 2]| ((q[0] - a[0]) * (q[0] - a[0]) + (q[1] - a[1]) * (q[1] - a[1])).sqrt();
    len(b).max(len(c))
}

/// Normal of the wave surface at the horizontal position `p` (world metres).
pub fn water_normal(s: &WaterSettings, p: [f32; 2]) -> Vec3 {
    water_normal_at(s, p, 0.0)
}

/// [`water_normal`] with the waves band-limited for a pixel of `footprint_m` metres.
pub fn water_normal_at(s: &WaterSettings, p: [f32; 2], footprint_m: f32) -> Vec3 {
    let (mut dx, mut dz) = (0.0f32, 0.0f32);
    for (angle, len, amp) in WAVES {
        let k = std::f32::consts::TAU / (s.wave_length_m * len);
        let band = band_weight(s, s.wave_length_m * len, footprint_m);
        let (cx, cz) = (angle.cos(), angle.sin());
        let phase = k * (cx * p[0] + cz * p[1]) - (GRAVITY * k).sqrt() * s.time_s;
        let slope = s.wave_amplitude_m * amp * band * k * phase.cos();
        dx += slope * cx;
        dz += slope * cz;
    }
    Vec3::new(-dx, 1.0, -dz).normalize()
}

/// Pixel offset of the refracted background tap for the wave normal `n`.
pub fn refraction_offset_px(s: &WaterSettings, n: Vec3) -> [f32; 2] {
    [n.x * s.refract_px * 2.0, n.z * s.refract_px * 2.0]
}

fn reflection(s: &WaterSettings, r: Vec3) -> Vec3 {
    let sky = Vec3::from(s.sky_horizon).lerp(Vec3::from(s.sky_zenith), r.y.clamp(0.0, 1.0).sqrt());
    let glint = r
        .dot(Vec3::from(s.sun_dir).normalize())
        .max(0.0)
        .powf(s.sun_sharpness);
    sky + Vec3::from(s.sun_color) * glint
}

/// Colour of the water at a pixel whose view ray `dir` hits the plane at distance `t`.
/// `footprint_m` is [`water_footprint`] (ignored unless `band_limit` is on).
/// `centre` is the background behind the pixel, `offset` the one at `refraction_offset_px`; an
/// offset tap in front of the plane (a bank or a post) is not used, the centre one is.
pub fn water_shade(
    s: &WaterSettings,
    dir: Vec3,
    t: f32,
    centre: WaterTap,
    offset: WaterTap,
    footprint_m: f32,
) -> [f32; 3] {
    let p = [s.camera_xz[0] + dir.x * t, s.camera_xz[1] + dir.z * t];
    let n = water_normal_at(s, p, footprint_m);
    let cos_i = (-dir.dot(n)).clamp(0.0, 1.0);
    let fresnel = F0 + (1.0 - F0) * (1.0 - cos_i).powi(5);
    let mut r = dir - 2.0 * dir.dot(n) * n;
    r.y = r.y.abs().max(0.01);
    let refl = reflection(s, r.normalize());
    let tap = if offset.dist > t { offset } else { centre };
    // Vertical depth of the water under the pixel, from the view ray to the background.
    let depth = ((tap.dist - t) * -dir.y).max(0.0);
    let trans = Vec3::from(s.absorption)
        .to_array()
        .map(|a| (-a * depth).exp());
    let body = Vec3::from(s.body);
    let refr = Vec3::from(tap.color) * Vec3::from(trans) + body * (Vec3::ONE - Vec3::from(trans));
    let shore = ((centre.dist - t) * -dir.y).max(0.0);
    let foam = if s.foam_width_m > 0.0 {
        let edge = (1.0 - shore / s.foam_width_m).clamp(0.0, 1.0);
        s.foam * edge * edge * (3.0 - 2.0 * edge)
    } else {
        0.0
    };
    (refr * (1.0 - fresnel) + refl * fresnel + Vec3::splat(foam)).to_array()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap(c: f32, d: f32) -> WaterTap {
        WaterTap {
            color: [c; 3],
            dist: d,
        }
    }

    #[test]
    fn the_plane_is_hit_below_the_horizon_and_in_front_of_the_scene_only() {
        let s = WaterSettings::default();
        let down = Vec3::new(0.0, -1.0, 0.0);
        assert_eq!(water_hit(&s, down, f32::INFINITY), Some(2.0));
        assert_eq!(water_hit(&s, down, 1.0), None);
        assert_eq!(
            water_hit(&s, Vec3::new(0.0, 0.5, 0.8).normalize(), f32::INFINITY),
            None
        );
        let under = WaterSettings {
            camera_above_m: -1.0,
            ..s
        };
        assert_eq!(water_hit(&under, down, f32::INFINITY), None);
    }

    #[test]
    fn grazing_views_reflect_and_steep_views_show_the_bottom() {
        let s = WaterSettings {
            wave_amplitude_m: 0.0,
            foam: 0.0,
            ..WaterSettings::default()
        };
        let bottom = tap(0.5, 14.0);
        let steep = Vec3::new(0.0, -1.0, 0.0);
        let graze = Vec3::new(0.0, -0.03, 1.0).normalize();
        let a = water_shade(&s, steep, 2.0, bottom, bottom, 0.0);
        let b = water_shade(&s, graze, s.camera_above_m / 0.03, bottom, bottom, 0.0);
        // Looking down the colour is the refracted bottom (absorbed, a little reflection) and at a
        // grazing angle it is nearly the horizon sky.
        assert!(a[0] < 0.1 && a[0] < a[1] && a[1] < a[2], "{a:?}");
        assert!((b[0] - s.sky_horizon[0]).abs() < 0.15, "{b:?}");
    }

    #[test]
    fn deeper_water_hides_the_bottom_and_the_shore_gets_foam() {
        let s = WaterSettings {
            wave_amplitude_m: 0.0,
            ..WaterSettings::default()
        };
        let d = Vec3::new(0.0, -1.0, 0.0);
        let shallow = water_shade(&s, d, 2.0, tap(0.8, 2.1), tap(0.8, 2.1), 0.0);
        let deep = water_shade(&s, d, 2.0, tap(0.8, 12.0), tap(0.8, 12.0), 0.0);
        assert!(shallow[0] > deep[0] + 0.2, "{shallow:?} {deep:?}");
        let on_shore = water_shade(&s, d, 2.0, tap(0.8, 2.0), tap(0.8, 2.0), 0.0);
        let off_shore = water_shade(&s, d, 2.0, tap(0.8, 2.5), tap(0.8, 2.5), 0.0);
        assert!(
            on_shore[2] > off_shore[2] + 0.3,
            "{on_shore:?} {off_shore:?}"
        );
    }

    #[test]
    fn waves_tilt_the_normal_move_with_time_and_a_front_tap_is_ignored() {
        let s = WaterSettings::default();
        let n0 = water_normal(&s, [3.0, 1.0]);
        let n1 = water_normal(
            &WaterSettings {
                time_s: 0.7,
                ..s.clone()
            },
            [3.0, 1.0],
        );
        assert!(n0.y < 1.0 && (n0 - n1).length() > 1e-3);
        assert!((n0.length() - 1.0).abs() < 1e-5);
        let d = Vec3::new(0.0, -1.0, 0.0);
        let centre = tap(0.8, 12.0);
        let front = tap(0.1, 1.0);
        assert_eq!(
            water_shade(&s, d, 2.0, centre, front, 0.0),
            water_shade(&s, d, 2.0, centre, centre, 0.0)
        );
        assert!(WaterSettings { foam: -1.0, ..s }.validate().is_err());
    }

    #[test]
    fn band_limit_flattens_waves_a_pixel_cannot_resolve_and_is_inert_when_off() {
        let on = WaterSettings {
            band_limit: 1.0,
            ..WaterSettings::default()
        };
        let off = WaterSettings::default();
        let p = [3.0, 1.0];
        // A footprint of 10 m flattens waves of 3 m and shorter; 1 cm leaves them.
        assert_eq!(water_normal_at(&on, p, 10.0), Vec3::Y);
        assert_eq!(water_normal_at(&on, p, 0.01), water_normal(&off, p));
        // Off: the footprint is ignored.
        assert_eq!(water_normal_at(&off, p, 10.0), water_normal(&off, p));
        let d = Vec3::new(0.0, -1.0, 0.0);
        let f = water_footprint(&on, d, Vec3::new(0.1, -1.0, 0.0), Vec3::new(0.0, -1.0, 0.2));
        assert!((f - 0.4).abs() < 1e-3, "{f}");
    }
}
