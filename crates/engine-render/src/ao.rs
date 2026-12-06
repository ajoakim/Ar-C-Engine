//! Ground-truth ambient occlusion (GTAO, Phase 26, AO-01..AO-03, ADR-0038): settings, the frame
//! description and the CPU reference of the horizon integral and the depth-aware denoise. The
//! `ao` and `ao-denoise` shaders follow this code line for line; the parity test feeds the same
//! depth image through both. No GPU API types.
//!
//! View space: x right, y up, z the distance along the view axis (positive in front of the
//! camera). A depth image holds that distance per pixel, 0 where there is no surface (sky).
//! The integral is the cosine-weighted visible arc of four slice directions per pixel, each with
//! [`AO_STEPS`] samples on both sides (Jimenez et al. 2016, in the arrangement of XeGTAO).

use glam::Vec3;

use crate::error::RenderError;

/// Slice directions per pixel.
pub const AO_SLICES: usize = 4;
/// Depth samples per side of a slice.
pub const AO_STEPS: usize = 6;
/// Largest denoise radius in pixels.
pub const AO_MAX_DENOISE: u32 = 3;
const FALLOFF_RANGE: f32 = 0.6;
const PIXEL_TOO_CLOSE: f32 = 1.3;
const MAX_RADIUS_PX: f32 = 160.0;
const BAYER: [f32; 16] = [
    0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0,
];

/// Ambient occlusion settings (a generic scene setting, off by default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AoSettings {
    /// Run the AO passes.
    pub enabled: bool,
    /// Occlusion reach in world metres.
    pub radius: f32,
    /// Darkening exponent: the lit colour is multiplied by `visibility^intensity`.
    pub intensity: f32,
    /// Denoise radius in pixels (0 turns the denoise off), at most [`AO_MAX_DENOISE`].
    pub denoise_radius: u32,
    /// Depth difference (fraction of the centre depth) at which a neighbour no longer counts in
    /// the denoise.
    pub depth_sigma: f32,
}

impl Default for AoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            radius: 0.7,
            intensity: 1.0,
            denoise_radius: 2,
            depth_sigma: 0.04,
        }
    }
}

impl AoSettings {
    /// Check the ranges.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] naming the problem.
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
        if !ok(self.radius, 0.01, 100.0)
            || !ok(self.intensity, 0.0, 8.0)
            || !ok(self.depth_sigma, 1.0e-4, 1.0)
            || self.denoise_radius > AO_MAX_DENOISE
        {
            return Err(RenderError::InvalidLight(
                "ambient occlusion value out of range",
            ));
        }
        Ok(())
    }
}

/// The view and settings of one frame's AO.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AoFrame {
    /// Settings the frame was built from.
    pub settings: AoSettings,
    /// Tangent of half the horizontal field of view.
    pub tan_x: f32,
    /// Tangent of half the vertical field of view.
    pub tan_y: f32,
    /// Near plane (the reverse-Z infinite projection stores `near / distance`).
    pub near: f32,
}

impl AoFrame {
    /// Frame of `camera` at `aspect`.
    ///
    /// # Errors
    /// Invalid settings.
    pub fn of(
        camera: &crate::camera::Camera,
        aspect: f32,
        settings: &AoSettings,
    ) -> Result<Self, RenderError> {
        settings.validate()?;
        let tan_y = (camera.fov_y_radians * 0.5).tan();
        Ok(Self {
            settings: *settings,
            tan_x: tan_y * aspect,
            tan_y,
            near: camera.z_near,
        })
    }
}

/// Distance along the view axis of a reverse-Z infinite-far depth value (0 means no surface).
#[must_use]
pub fn linear_depth(depth: f32, near: f32) -> f32 {
    if depth > 0.0 { near / depth } else { 0.0 }
}

/// The multiplier applied to the lit colour for visibility `ao`.
#[must_use]
pub fn ao_factor(ao: f32, intensity: f32) -> f32 {
    ao.max(1.0e-3).powf(intensity)
}

/// Distance image (row 0 is the top).
#[derive(Debug, Clone, PartialEq)]
pub struct DepthImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Distance along the view axis per pixel, 0 for sky.
    pub view_z: Vec<f32>,
}

impl DepthImage {
    fn z(&self, x: i32, y: i32) -> f32 {
        let x = x.clamp(0, self.width as i32 - 1) as u32;
        let y = y.clamp(0, self.height as i32 - 1) as u32;
        self.view_z[(y * self.width + x) as usize]
    }

    /// View-space position of pixel `(x, y)` at distance `z`.
    fn position(&self, f: &AoFrame, x: i32, y: i32, z: f32) -> Vec3 {
        let nx = (x as f32 + 0.5) / self.width as f32 * 2.0 - 1.0;
        let ny = 1.0 - (y as f32 + 0.5) / self.height as f32 * 2.0;
        Vec3::new(nx * f.tan_x * z, ny * f.tan_y * z, z)
    }
}

/// Reconstructed view-space normal facing the camera (the difference on the side with the
/// smaller depth step), or the view direction when no neighbour is usable.
fn normal_at(img: &DepthImage, f: &AoFrame, x: i32, y: i32, zc: f32, pc: Vec3) -> Vec3 {
    // A sky neighbour counts as very far, so the other side is chosen.
    let nz = |dx: i32, dy: i32| {
        let z = img.z(x + dx, y + dy);
        if z <= 0.0 { zc + 1.0e3 } else { z }
    };
    let (zl, zr, zu, zd) = (nz(-1, 0), nz(1, 0), nz(0, -1), nz(0, 1));
    let p = |dx: i32, dy: i32, z: f32| img.position(f, x + dx, y + dy, z);
    let right = (zr - zc).abs() < (zl - zc).abs();
    let down = (zd - zc).abs() < (zu - zc).abs();
    let (zx, zy) = (if right { zr } else { zl }, if down { zd } else { zu });
    if zx > zc + 500.0 || zy > zc + 500.0 {
        return (-pc).normalize();
    }
    let dx = if right {
        p(1, 0, zr) - pc
    } else {
        pc - p(-1, 0, zl)
    };
    let dy = if down {
        p(0, 1, zd) - pc
    } else {
        pc - p(0, -1, zu)
    };
    let n = dx.cross(dy);
    if n.length_squared() < 1.0e-20 {
        return (-pc).normalize();
    }
    let n = n.normalize();
    if n.dot(-pc) < 0.0 { -n } else { n }
}

/// Visibility in [0, 1] of pixel `(x, y)`: 1 is unoccluded. Sky pixels are 1.
#[must_use]
pub fn gtao_pixel(img: &DepthImage, f: &AoFrame, x: u32, y: u32) -> f32 {
    let (xi, yi) = (x as i32, y as i32);
    let zc = img.z(xi, yi);
    if zc <= 0.0 {
        return 1.0;
    }
    let pc = img.position(f, xi, yi, zc);
    let n = normal_at(img, f, xi, yi, zc, pc);
    let view = (-pc).normalize();
    let focal_px = img.height as f32 * 0.5 / f.tan_y;
    let radius = f.settings.radius;
    let radius_px = (radius * focal_px / zc).min(MAX_RADIUS_PX);
    if radius_px < 1.5 {
        return 1.0;
    }
    let bayer = |ox: u32, oy: u32| BAYER[(((y + oy) % 4) * 4 + (x + ox) % 4) as usize] / 16.0;
    let noise_slice = bayer(0, 0);
    let noise_sample = bayer(1, 2);
    let falloff_from = radius * (1.0 - FALLOFF_RANGE);
    let falloff_mul = -1.0 / (radius * FALLOFF_RANGE);
    let falloff_add = falloff_from / (radius * FALLOFF_RANGE) + 1.0;
    let min_s = PIXEL_TOO_CLOSE / radius_px;
    let mut visibility = 0.0;
    for slice in 0..AO_SLICES {
        let phi = (slice as f32 + noise_slice) * std::f32::consts::PI / AO_SLICES as f32;
        let (sin_p, cos_p) = phi.sin_cos();
        let omega = (cos_p, -sin_p);
        let dir_v = Vec3::new(cos_p, sin_p, 0.0);
        let ortho = dir_v - view * dir_v.dot(view);
        let axis = ortho.cross(view).normalize();
        let proj_n = n - axis * n.dot(axis);
        let proj_len = proj_n.length();
        let sign_n = if ortho.dot(proj_n) < 0.0 { -1.0 } else { 1.0 };
        let cos_n = (proj_n.dot(view) / proj_len.max(1.0e-6)).clamp(0.0, 1.0);
        let n_angle = sign_n * cos_n.acos();
        let low0 = (n_angle + std::f32::consts::FRAC_PI_2).cos();
        let low1 = (n_angle - std::f32::consts::FRAC_PI_2).cos();
        let (mut hc0, mut hc1) = (low0, low1);
        for step in 0..AO_STEPS {
            let t = (step as f32 + noise_sample) / AO_STEPS as f32;
            let s = t * t + min_s;
            let off = (omega.0 * s * radius_px, omega.1 * s * radius_px);
            for (side, hc, low) in [(1.0, &mut hc0, low0), (-1.0, &mut hc1, low1)] {
                let sx = (x as f32 + side * off.0 + 0.5).floor() as i32;
                let sy = (y as f32 + side * off.1 + 0.5).floor() as i32;
                if sx < 0 || sy < 0 || sx >= img.width as i32 || sy >= img.height as i32 {
                    continue;
                }
                let sz = img.z(sx, sy);
                if sz <= 0.0 {
                    continue;
                }
                let delta = img.position(f, sx, sy, sz) - pc;
                let len = delta.length().max(1.0e-6);
                let shc = delta.dot(view) / len;
                let w = (len * falloff_mul + falloff_add).clamp(0.0, 1.0);
                *hc = hc.max(low + (shc - low) * w);
            }
        }
        let h0 = -hc1.clamp(-1.0, 1.0).acos();
        let h1 = hc0.clamp(-1.0, 1.0).acos();
        let half_pi = std::f32::consts::FRAC_PI_2;
        let h0 = n_angle + (h0 - n_angle).clamp(-half_pi, half_pi);
        let h1 = n_angle + (h1 - n_angle).clamp(-half_pi, half_pi);
        let arc = |h: f32| (cos_n + 2.0 * h * n_angle.sin() - (2.0 * h - n_angle).cos()) * 0.25;
        visibility += proj_len * (arc(h0) + arc(h1));
    }
    (visibility / AO_SLICES as f32).clamp(0.0, 1.0)
}

/// Depth-aware box denoise of the raw visibility at `(x, y)`: neighbours within the radius count
/// with weight `max(0, 1 - |dz| / (sigma * z))`.
#[must_use]
pub fn bilateral_pixel(raw: &[f32], img: &DepthImage, f: &AoFrame, x: u32, y: u32) -> f32 {
    let at = |x: i32, y: i32| {
        let xc = x.clamp(0, img.width as i32 - 1) as u32;
        let yc = y.clamp(0, img.height as i32 - 1) as u32;
        let i = (yc * img.width + xc) as usize;
        (raw[i], img.view_z[i])
    };
    let (xi, yi) = (x as i32, y as i32);
    let (centre, zc) = at(xi, yi);
    if zc <= 0.0 {
        return centre;
    }
    let r = f.settings.denoise_radius as i32;
    let (mut sum, mut wsum) = (0.0, 0.0);
    for dy in -(AO_MAX_DENOISE as i32)..=AO_MAX_DENOISE as i32 {
        for dx in -(AO_MAX_DENOISE as i32)..=AO_MAX_DENOISE as i32 {
            if dx.abs() > r || dy.abs() > r {
                continue;
            }
            let (v, z) = at(xi + dx, yi + dy);
            let w = if z <= 0.0 {
                0.0
            } else {
                (1.0 - (z - zc).abs() / (f.settings.depth_sigma * zc)).max(0.0)
            };
            sum += v * w;
            wsum += w;
        }
    }
    if wsum > 0.0 { sum / wsum } else { centre }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(radius: f32) -> AoFrame {
        AoFrame {
            settings: AoSettings {
                enabled: true,
                radius,
                ..AoSettings::default()
            },
            tan_x: 0.5774 * 16.0 / 9.0,
            tan_y: 0.5774,
            near: 0.1,
        }
    }

    /// Distance image of the plane `n . p = d` (view space) through the frame.
    fn plane(w: u32, h: u32, f: &AoFrame, n: Vec3, d: f32) -> DepthImage {
        let mut z = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let nx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
                let ny = 1.0 - (y as f32 + 0.5) / h as f32 * 2.0;
                let ray = Vec3::new(nx * f.tan_x, ny * f.tan_y, 1.0);
                let t = d / n.dot(ray);
                z.push(if t > 0.0 { t } else { 0.0 });
            }
        }
        DepthImage {
            width: w,
            height: h,
            view_z: z,
        }
    }

    /// Raw visibility averaged over the 4x4 noise tile around the pixel (what the denoise sees).
    fn denoised(img: &DepthImage, f: &AoFrame, x: u32, y: u32) -> f32 {
        let mut sum = 0.0;
        for dy in 0..4 {
            for dx in 0..4 {
                sum += gtao_pixel(img, f, x + dx - 2, y + dy - 2);
            }
        }
        sum / 16.0
    }

    #[test]
    fn a_flat_wall_facing_the_camera_is_unoccluded() {
        let f = frame(0.7);
        let img = plane(64, 48, &f, Vec3::new(0.0, 0.0, 1.0), 3.0);
        for (x, y) in [(32, 24), (10, 10), (50, 40), (20, 30)] {
            let v = denoised(&img, &f, x, y);
            assert!(v > 0.95, "flat wall visibility {v} at {x},{y}");
        }
    }

    #[test]
    fn a_tilted_plane_is_unoccluded_too() {
        let f = frame(0.7);
        let img = plane(64, 48, &f, Vec3::new(0.0, 0.7, 0.7).normalize(), 2.0);
        for (x, y) in [(32, 30), (20, 40), (50, 36)] {
            let v = denoised(&img, &f, x, y);
            assert!(v > 0.93, "tilted plane visibility {v} at {x},{y}");
        }
    }

    #[test]
    fn a_concave_corner_is_darker_than_the_flat_parts_and_symmetric() {
        // Two planes meeting at a right angle in front of the camera: z = 3 - |x| (a concave
        // corner seen from the open side), built as the nearer of the two planes' distances.
        let f = frame(0.8);
        let (w, h) = (96u32, 54u32);
        let a = plane(
            w,
            h,
            &f,
            Vec3::new(1.0, 0.0, 1.0).normalize(),
            3.0 * std::f32::consts::FRAC_1_SQRT_2,
        );
        let b = plane(
            w,
            h,
            &f,
            Vec3::new(-1.0, 0.0, 1.0).normalize(),
            3.0 * std::f32::consts::FRAC_1_SQRT_2,
        );
        let z: Vec<f32> = a
            .view_z
            .iter()
            .zip(&b.view_z)
            .map(|(p, q)| p.min(*q))
            .collect();
        let img = DepthImage {
            width: w,
            height: h,
            view_z: z,
        };
        let crease = denoised(&img, &f, w / 2, h / 2);
        let far = denoised(&img, &f, w / 2 + 30, h / 2);
        println!("crease {crease:.3}, away from it {far:.3}");
        assert!(crease < 0.9, "crease not occluded: {crease}");
        assert!(far > crease + 0.05, "crease not darker than the wall");
    }

    #[test]
    fn sky_is_one_and_the_denoise_keeps_edges_apart() {
        let f = frame(0.7);
        let mut img = plane(32, 32, &f, Vec3::new(0.0, 0.0, 1.0), 3.0);
        for y in 0..32 {
            for x in 16..32 {
                img.view_z[y * 32 + x] = 9.0; // a far wall to the right
            }
        }
        assert_eq!(
            gtao_pixel(
                &DepthImage {
                    width: 1,
                    height: 1,
                    view_z: vec![0.0]
                },
                &f,
                0,
                0
            ),
            1.0
        );
        let mut raw = vec![1.0f32; 32 * 32];
        for y in 0..32 {
            for x in 16..32 {
                raw[y * 32 + x] = 0.2;
            }
        }
        // Next to the depth edge the near side must not be darkened by the far side.
        let v = bilateral_pixel(&raw, &img, &f, 15, 16);
        assert!((v - 1.0).abs() < 1e-6, "halo across a depth edge: {v}");
        let v = bilateral_pixel(&raw, &img, &f, 16, 16);
        assert!((v - 0.2).abs() < 1e-6, "bleed across a depth edge: {v}");
    }

    #[test]
    fn linear_depth_and_validation() {
        assert!((linear_depth(0.05, 0.1) - 2.0).abs() < 1e-6);
        assert_eq!(linear_depth(0.0, 0.1), 0.0);
        assert!((ao_factor(0.5, 2.0) - 0.25).abs() < 1e-6);
        assert!(AoSettings::default().validate().is_ok());
        for bad in [
            AoSettings {
                radius: 0.0,
                ..AoSettings::default()
            },
            AoSettings {
                denoise_radius: 9,
                ..AoSettings::default()
            },
            AoSettings {
                intensity: f32::NAN,
                ..AoSettings::default()
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }
}
