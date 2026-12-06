//! Shadow settings and cascaded shadow map math (Phase 25). Pure CPU functions, no GPU types;
//! the backend uploads the result.
//!
//! The cascades are orthographic fits of consecutive slices of the camera frustum. Each fit is
//! the bounding sphere of its slice, so its extent does not change when the camera turns, and its
//! centre is snapped to whole shadow texels on a grid that is fixed in the world: the snap is done
//! in f64 from the camera's world position, while the matrix itself stays camera-relative (small
//! numbers, exact in f32 even at planetary distances).

use engine_math::{DVec3, Vec3};
use glam::{Mat3, Mat4};

use crate::camera::Camera;
use crate::error::RenderError;

/// Most cascades.
pub const MAX_CASCADES: usize = 4;

/// Cascaded sun shadows (off by default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSettings {
    /// Render the cascade pass and shade with it.
    pub enabled: bool,
    /// Number of cascades, 1 to [`MAX_CASCADES`].
    pub cascades: u32,
    /// Shadow map resolution per cascade (power of two, 256 to 8192).
    pub resolution: u32,
    /// Distance from the camera (along the view axis) that the last cascade reaches.
    pub max_distance: f32,
    /// 0 = uniform splits, 1 = logarithmic splits.
    pub split_lambda: f32,
    /// How far toward the light casters outside the view still cast into it, in metres.
    pub caster_distance: f32,
    /// Normal offset in shadow texels, scaled by the sine of the angle to the light.
    pub normal_bias: f32,
    /// Depth bias in shadow texels, scaled by the slope.
    pub depth_bias: f32,
    /// Fraction of each cascade slice (at its far end) blended into the next cascade.
    pub blend_fraction: f32,
    /// How dark a fully shadowed surface gets, 0 (no effect) to 1 (no sun light at all).
    pub strength: f32,
    /// Tint pixels by cascade index (red, green, blue, yellow) for inspection.
    pub debug_tint: bool,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            cascades: 4,
            resolution: 2048,
            max_distance: 200.0,
            split_lambda: 0.7,
            caster_distance: 200.0,
            normal_bias: 1.5,
            depth_bias: 1.0,
            blend_fraction: 0.1,
            strength: 1.0,
            debug_tint: false,
        }
    }
}

impl ShadowSettings {
    /// Check ranges.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] naming the setting.
    pub fn validate(&self) -> Result<(), RenderError> {
        let unit = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        let pos = |v: f32| v.is_finite() && v >= 0.0;
        if !(1..=MAX_CASCADES as u32).contains(&self.cascades) {
            return Err(RenderError::InvalidLight("shadow cascades must be 1 to 4"));
        }
        if !(256..=8192).contains(&self.resolution) || !self.resolution.is_power_of_two() {
            return Err(RenderError::InvalidLight(
                "shadow resolution must be a power of two from 256 to 8192",
            ));
        }
        if !(self.max_distance.is_finite() && self.max_distance > 0.0) {
            return Err(RenderError::InvalidLight("shadow max_distance must be > 0"));
        }
        if !unit(self.split_lambda) || !unit(self.blend_fraction) || !unit(self.strength) {
            return Err(RenderError::InvalidLight(
                "shadow lambda, blend and strength must be in [0, 1]",
            ));
        }
        if !pos(self.caster_distance) || !pos(self.normal_bias) || !pos(self.depth_bias) {
            return Err(RenderError::InvalidLight(
                "shadow distance or bias negative",
            ));
        }
        Ok(())
    }
}

/// Screen-space contact shadows (off by default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactShadowSettings {
    /// Run the contact shadow pass.
    pub enabled: bool,
    /// Length of the ray toward the light, metres.
    pub ray_length: f32,
    /// Samples along the ray (1 to 64).
    pub steps: u32,
    /// How far behind the depth buffer a ray still counts as blocked, metres.
    pub thickness: f32,
    /// How dark a fully occluded pixel gets, 0 to 1.
    pub strength: f32,
}

impl Default for ContactShadowSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            ray_length: 0.6,
            steps: 16,
            thickness: 0.08,
            strength: 0.7,
        }
    }
}

impl ContactShadowSettings {
    /// Check ranges.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] naming the setting.
    pub fn validate(&self) -> Result<(), RenderError> {
        if !(self.ray_length.is_finite() && self.ray_length > 0.0)
            || !(self.thickness.is_finite() && self.thickness > 0.0)
            || !(self.strength.is_finite() && (0.0..=1.0).contains(&self.strength))
            || !(1..=64).contains(&self.steps)
        {
            return Err(RenderError::InvalidLight("invalid contact shadow settings"));
        }
        Ok(())
    }
}

/// Split distances along the view axis: entry 0 is `near`, entry `count` is `far`, entries past
/// `count` repeat `far`. `lambda` blends the uniform (0) and logarithmic (1) schemes.
#[must_use]
pub fn cascade_splits(near: f32, far: f32, count: u32, lambda: f32) -> [f32; MAX_CASCADES + 1] {
    let count = count.clamp(1, MAX_CASCADES as u32);
    let mut out = [far; MAX_CASCADES + 1];
    out[0] = near;
    for i in 1..count {
        let p = i as f32 / count as f32;
        let uniform = near + (far - near) * p;
        let log = near * (far / near).powf(p);
        out[i as usize] = uniform + (log - uniform) * lambda;
    }
    out[count as usize] = far;
    out
}

/// One cascade: camera-relative world position (world axes) to light clip space (x, y in
/// [-1, 1], z in [0, 1], 0 nearest the light).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cascade {
    /// Camera-relative world to light clip.
    pub view_proj: Mat4,
    /// World size of one shadow texel in metres.
    pub world_texel: f32,
    /// Light-space depth extent in metres (z 0 to 1 spans this).
    pub depth_range: f32,
    /// Radius of the fitted sphere in metres.
    pub radius: f32,
}

/// Light-space basis for a travel direction: (right, up, direction), deterministic.
#[must_use]
pub fn light_basis(dir: Vec3) -> Mat3 {
    let d = dir.normalize();
    let reference = if d.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let right = reference.cross(d).normalize();
    let up = d.cross(right);
    Mat3::from_cols(right, up, d)
}

/// What the cascade fit needs to know about the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraFrustum {
    /// World position (f64; any absolute coordinate that is consistent between frames).
    pub position: DVec3,
    /// Unit view axes in world axes.
    pub right: Vec3,
    /// Unit up.
    pub up: Vec3,
    /// Unit forward.
    pub forward: Vec3,
    /// Tangent of half the vertical field of view.
    pub tan_half_fov_y: f32,
    /// Width over height.
    pub aspect: f32,
}

impl CameraFrustum {
    /// Frustum of a camera at `position` (its local f64 coordinates) for `aspect`.
    #[must_use]
    pub fn of(camera: &Camera, position: DVec3, aspect: f32) -> Self {
        let q = camera.orientation.normalize();
        Self {
            position,
            right: q * Vec3::X,
            up: q * Vec3::Y,
            forward: q * Vec3::NEG_Z,
            tan_half_fov_y: (camera.fov_y_radians * 0.5).tan(),
            aspect,
        }
    }

    /// Corner of the slice at view distance `d`: signs pick left/right and bottom/top.
    #[must_use]
    pub fn corner(&self, d: f32, sx: f32, sy: f32) -> Vec3 {
        let hh = d * self.tan_half_fov_y;
        self.forward * d + self.right * (sx * hh * self.aspect) + self.up * (sy * hh)
    }
}

/// Fit one cascade to the frustum slice `[slice_near, slice_far]`.
#[must_use]
pub fn fit_cascade(
    cam: &CameraFrustum,
    slice_near: f32,
    slice_far: f32,
    light_dir: Vec3,
    resolution: u32,
    caster_distance: f32,
) -> Cascade {
    // Smallest sphere on the view axis that holds the slice (centre depth from equal distances
    // to the near and far corners, kept inside the slice).
    let k = cam.tan_half_fov_y * cam.tan_half_fov_y * (1.0 + cam.aspect * cam.aspect);
    let t = (0.5 * (slice_near + slice_far) * (1.0 + k)).clamp(slice_near, slice_far);
    let centre = cam.forward * t;
    let mut radius = 0.0f32;
    for d in [slice_near, slice_far] {
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            radius = radius.max((cam.corner(d, sx, sy) - centre).length());
        }
    }
    // Round up to 1/16 m so tiny changes of the lens do not change the texel size.
    let radius = ((radius * 16.0).ceil() / 16.0).max(1.0 / 16.0);
    let basis = light_basis(light_dir);
    let axes = [
        basis.x_axis.as_dvec3(),
        basis.y_axis.as_dvec3(),
        basis.z_axis.as_dvec3(),
    ];
    let texel = 2.0 * f64::from(radius) / f64::from(resolution);
    let centre_world = cam.position + centre.as_dvec3();
    let snap = |v: f64| (v / texel).round() * texel;
    let cx = snap(axes[0].dot(centre_world));
    let cy = snap(axes[1].dot(centre_world));
    let range = f64::from(2.0 * radius + caster_distance);
    let z_near = axes[2].dot(centre_world) - f64::from(radius) - f64::from(caster_distance);
    // Offsets of the camera from the cascade origin in light space (small, camera-relative).
    let tx = axes[0].dot(cam.position) - cx;
    let ty = axes[1].dot(cam.position) - cy;
    let tz = axes[2].dot(cam.position) - z_near;
    let r = f64::from(radius);
    let row = |axis: DVec3, scale: f64, off: f64| {
        let a = axis * scale;
        glam::Vec4::new(a.x as f32, a.y as f32, a.z as f32, (off * scale) as f32)
    };
    let rows = [
        row(axes[0], 1.0 / r, tx),
        row(axes[1], 1.0 / r, ty),
        row(axes[2], 1.0 / range, tz),
        glam::Vec4::new(0.0, 0.0, 0.0, 1.0),
    ];
    Cascade {
        view_proj: Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose(),
        world_texel: texel as f32,
        depth_range: range as f32,
        radius,
    }
}

/// Everything the backend needs to render and sample the cascades of one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowFrame {
    /// Settings the frame was built from.
    pub settings: ShadowSettings,
    /// Contact shadow settings (the pass is independent of the cascades).
    pub contact: ContactShadowSettings,
    /// One entry per active cascade.
    pub cascades: Vec<Cascade>,
    /// Split distances ([`cascade_splits`]).
    pub splits: [f32; MAX_CASCADES + 1],
    /// Unit view axis in world axes.
    pub camera_forward: Vec3,
    /// Unit light travel direction.
    pub light_dir: Vec3,
    /// Camera-relative view-projection (contact shadows reproject with it).
    pub view_proj: Mat4,
}

/// Build the frame's cascades. `settings` is validated here.
///
/// # Errors
/// Invalid settings or a zero light direction.
pub fn build_shadow_frame(
    settings: &ShadowSettings,
    contact: &ContactShadowSettings,
    camera: &Camera,
    camera_world: DVec3,
    aspect: f32,
    light_dir: Vec3,
    view_proj: Mat4,
) -> Result<ShadowFrame, RenderError> {
    settings.validate()?;
    contact.validate()?;
    if !light_dir.is_finite() || light_dir.length() <= 1e-6 {
        return Err(RenderError::InvalidLight("zero light direction"));
    }
    let light_dir = light_dir.normalize();
    let cam = CameraFrustum::of(camera, camera_world, aspect);
    let far = settings.max_distance.max(camera.z_near * 2.0);
    let splits = cascade_splits(camera.z_near, far, settings.cascades, settings.split_lambda);
    let cascades = (0..settings.cascades as usize)
        .map(|i| {
            fit_cascade(
                &cam,
                splits[i],
                splits[i + 1],
                light_dir,
                settings.resolution,
                settings.caster_distance,
            )
        })
        .collect();
    Ok(ShadowFrame {
        settings: *settings,
        contact: *contact,
        cascades,
        splits,
        camera_forward: cam.forward,
        light_dir,
        view_proj,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    fn frustum(pos: DVec3, yaw: f32) -> CameraFrustum {
        let mut c = Camera::new(
            engine_math::WorldPos::from_xyz(
                engine_math::FrameRegistry::new().root(),
                0.0,
                0.0,
                0.0,
            )
            .unwrap(),
        );
        c.orientation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-0.3);
        CameraFrustum::of(&c, pos, 16.0 / 9.0)
    }

    fn project(c: &Cascade, p: Vec3) -> Vec3 {
        let v = c.view_proj * p.extend(1.0);
        v.truncate() / v.w
    }

    #[test]
    fn splits_are_monotonic_and_bounded() {
        for count in 1..=4u32 {
            for lambda in [0.0, 0.3, 0.7, 1.0] {
                let s = cascade_splits(0.1, 300.0, count, lambda);
                assert_eq!(s[0], 0.1);
                assert_eq!(s[count as usize], 300.0);
                for i in 0..count as usize {
                    assert!(s[i] < s[i + 1], "{count} {lambda} {s:?}");
                }
                for e in &s[count as usize..] {
                    assert_eq!(*e, 300.0);
                }
            }
        }
        let one = cascade_splits(0.5, 10.0, 1, 0.7);
        assert_eq!((one[0], one[1]), (0.5, 10.0));
    }

    #[test]
    fn lambda_selects_uniform_or_logarithmic() {
        let u = cascade_splits(1.0, 101.0, 4, 0.0);
        assert!((u[1] - 26.0).abs() < 1e-3 && (u[2] - 51.0).abs() < 1e-3);
        let l = cascade_splits(1.0, 10_000.0, 4, 1.0);
        assert!(
            (l[1] - 10.0).abs() < 1e-2 && (l[2] - 100.0).abs() < 0.1,
            "{l:?}"
        );
    }

    #[test]
    fn every_slice_corner_projects_inside_its_cascade() {
        let light = Vec3::new(-0.4, -1.0, -0.3).normalize();
        for yaw in [0.0, 0.7, 2.0, -1.3] {
            let cam = frustum(DVec3::new(6.4e6 + 3.3, 12.0, -1.0e3 + 0.7), yaw);
            let s = cascade_splits(0.1, 250.0, 4, 0.7);
            for i in 0..4 {
                let c = fit_cascade(&cam, s[i], s[i + 1], light, 2048, 200.0);
                for d in [s[i], s[i + 1]] {
                    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let q = project(&c, cam.corner(d, sx, sy));
                        assert!(
                            q.x.abs() <= 1.0 + 1e-4
                                && q.y.abs() <= 1.0 + 1e-4
                                && (-1e-4..=1.0 + 1e-4).contains(&q.z),
                            "yaw {yaw} cascade {i} depth {d}: {q:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn casters_toward_the_light_stay_inside_the_depth_range() {
        let light = Vec3::new(0.2, -1.0, 0.1).normalize();
        let cam = frustum(DVec3::ZERO, 0.3);
        let c = fit_cascade(&cam, 0.1, 30.0, light, 2048, 150.0);
        let p = cam.forward * 15.0 - light * 140.0;
        let q = project(&c, p);
        assert!((0.0..=1.0).contains(&q.z), "{q:?}");
    }

    #[test]
    fn texel_coordinates_do_not_swim_when_the_camera_moves() {
        let light = Vec3::new(-0.4, -1.0, -0.3).normalize();
        let world_point = DVec3::new(6_400_010.3, 4.7, -1_000.6);
        let frac_texel = |cam_pos: DVec3| {
            let cam = frustum(cam_pos, 0.0);
            let c = fit_cascade(&cam, 0.1, 40.0, light, 2048, 100.0);
            let p = (world_point - cam_pos).as_vec3();
            let q = project(&c, p);
            let u = (f64::from(q.x) * 0.5 + 0.5) * 2048.0;
            let v = (f64::from(q.y) * 0.5 + 0.5) * 2048.0;
            ((u - u.floor()), (v - v.floor()))
        };
        let base = DVec3::new(6_400_000.0, 2.0, -1_000.0);
        let want = frac_texel(base);
        // Deterministic pseudo-random translations (LCG), up to 9 m.
        let mut s = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((s >> 11) as f64 / (1u64 << 53) as f64) * 2.0 - 1.0
        };
        for _ in 0..200 {
            let moved = base + DVec3::new(next() * 9.0, next() * 9.0, next() * 9.0);
            let got = frac_texel(moved);
            let d = |a: f64, b: f64| {
                let x = (a - b).abs();
                x.min(1.0 - x)
            };
            assert!(
                d(got.0, want.0) < 2e-2 && d(got.1, want.1) < 2e-2,
                "{moved:?}: {got:?} vs {want:?}"
            );
        }
    }

    #[test]
    fn radius_does_not_depend_on_camera_rotation() {
        let light = Vec3::NEG_Y;
        let a = fit_cascade(&frustum(DVec3::ZERO, 0.0), 1.0, 50.0, light, 1024, 10.0);
        let b = fit_cascade(&frustum(DVec3::ZERO, 2.2), 1.0, 50.0, light, 1024, 10.0);
        assert_eq!(a.radius, b.radius);
        assert_eq!(a.world_texel, b.world_texel);
    }

    #[test]
    fn settings_validation() {
        assert!(ShadowSettings::default().validate().is_ok());
        let bad = |f: fn(&mut ShadowSettings)| {
            let mut s = ShadowSettings::default();
            f(&mut s);
            assert!(s.validate().is_err());
        };
        bad(|s| s.cascades = 5);
        bad(|s| s.cascades = 0);
        bad(|s| s.resolution = 1000);
        bad(|s| s.resolution = 16384);
        bad(|s| s.max_distance = f32::NAN);
        bad(|s| s.strength = 1.5);
        bad(|s| s.normal_bias = -1.0);
        assert!(ContactShadowSettings::default().validate().is_ok());
        let c = ContactShadowSettings {
            steps: 0,
            ..ContactShadowSettings::default()
        };
        assert!(c.validate().is_err());
    }
}
