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
    /// First cascade whose map is kept between frames (v1.37, ADR-0150): a cascade from this index
    /// on is fitted with `cache_margin` of extra radius and drawn again only when the camera's
    /// slice no longer fits it or it is `cache_max_age` frames old. [`MAX_CASCADES`] (the default)
    /// caches nothing, so every cascade is drawn every frame.
    pub cache_from: u32,
    /// Extra radius of a cached cascade as a fraction of the slice's own, 0 to 1.
    pub cache_margin: f32,
    /// Frames a cached cascade is kept (the next one may be kept up to half as long again, so
    /// that the cached cascades do not all refresh in the same frame); 0 redraws every frame.
    pub cache_max_age: u32,
    /// Shadow level of detail (v1.41, ADR-0154): a cascade draws a bucket's proxy mesh
    /// ([`crate::InstanceBatch::shadow_lods`]) when the proxy's error, seen from the nearest
    /// receiver the cascade serves, is at most this many radians (error over distance; a pixel
    /// of a screen `h` pixels high is `2 tan(fov/2) / h`). 0 (the default) draws every bucket's
    /// own mesh in every cascade.
    pub lod_angle: f32,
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
            cache_from: MAX_CASCADES as u32,
            cache_margin: 0.0,
            cache_max_age: 0,
            lod_angle: 0.0,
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
        if !unit(self.cache_margin) || self.cache_from > MAX_CASCADES as u32 {
            return Err(RenderError::InvalidLight(
                "shadow cache margin must be in [0, 1] and cache_from at most 4",
            ));
        }
        if !pos(self.lod_angle) {
            return Err(RenderError::InvalidLight("shadow lod angle negative"));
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

/// Where a cascade sits in the world: everything of its matrix except the camera's own position.
/// Reusing an anchor on a later frame draws the same shadow map texels (a cached cascade).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CascadeAnchor {
    /// Light-space axes (right, up, direction).
    axes: [DVec3; 3],
    /// Snapped centre of the sphere in light space (x, y), and the world position of the centre.
    cx: f64,
    cy: f64,
    centre_world: DVec3,
    /// Light-space depth of the near plane.
    z_near: f64,
    /// Radius of the sphere in metres and the depth range in metres.
    radius: f32,
    range: f64,
    /// Light travel direction, resolution and caster distance the anchor was made for.
    light_dir: Vec3,
    resolution: u32,
    caster_distance: f32,
}

impl CascadeAnchor {
    /// World size of one shadow texel in metres.
    #[must_use]
    pub fn world_texel(&self) -> f32 {
        (2.0 * f64::from(self.radius) / f64::from(self.resolution)) as f32
    }

    /// Whether a sphere of `radius` around `centre` (world) lies inside this cascade's sphere with
    /// `slack` metres to spare, and the anchor was made for the same light and map.
    #[must_use]
    pub fn contains(
        &self,
        centre: DVec3,
        radius: f32,
        slack: f32,
        light_dir: Vec3,
        resolution: u32,
        caster_distance: f32,
    ) -> bool {
        self.light_dir == light_dir
            && self.resolution == resolution
            && self.caster_distance == caster_distance
            && (centre - self.centre_world).length() + f64::from(radius) + f64::from(slack)
                <= f64::from(self.radius)
    }
}

/// The anchor of the cascade for the frustum slice `[slice_near, slice_far]`, its sphere grown by
/// `margin` (a fraction of the radius; 0 is the tight fit).
#[must_use]
pub fn anchor_cascade(
    cam: &CameraFrustum,
    slice_near: f32,
    slice_far: f32,
    light_dir: Vec3,
    resolution: u32,
    caster_distance: f32,
    margin: f32,
) -> CascadeAnchor {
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
    if margin > 0.0 {
        radius *= 1.0 + margin;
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
    CascadeAnchor {
        axes,
        cx,
        cy,
        centre_world,
        z_near,
        radius,
        range,
        light_dir,
        resolution,
        caster_distance,
    }
}

/// The cascade of `anchor` seen from the camera at world position `cam_position`.
#[must_use]
pub fn cascade_at(anchor: &CascadeAnchor, cam_position: DVec3) -> Cascade {
    let axes = anchor.axes;
    // Offsets of the camera from the cascade origin in light space (small, camera-relative).
    let tx = axes[0].dot(cam_position) - anchor.cx;
    let ty = axes[1].dot(cam_position) - anchor.cy;
    let tz = axes[2].dot(cam_position) - anchor.z_near;
    let r = f64::from(anchor.radius);
    let range = anchor.range;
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
    let texel = 2.0 * r / f64::from(anchor.resolution);
    Cascade {
        view_proj: Mat4::from_cols(rows[0], rows[1], rows[2], rows[3]).transpose(),
        world_texel: texel as f32,
        depth_range: range as f32,
        radius: anchor.radius,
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
    cascade_at(
        &anchor_cascade(
            cam,
            slice_near,
            slice_far,
            light_dir,
            resolution,
            caster_distance,
            0.0,
        ),
        cam.position,
    )
}

/// The cascades kept between frames (see [`ShadowSettings::cache_from`]): the anchor of each and
/// how many frames it has been in use. Owned by whoever builds the frames.
#[derive(Debug, Clone, Default)]
pub struct ShadowCache {
    /// Anchor, frames in use and frames it may be kept in all.
    slots: [Option<(CascadeAnchor, u32, u32)>; MAX_CASCADES],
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
    /// Whether each cascade's map must be drawn this frame; `false` keeps the map of the frame
    /// the cascade was last drawn in (a cached cascade, [`ShadowSettings::cache_from`]).
    pub redraw: [bool; MAX_CASCADES],
}

impl ShadowFrame {
    /// Distance from the camera of the nearest receiver that samples cascade `c`: the start of
    /// its slice, less the part of the previous slice that blends into it.
    #[must_use]
    pub fn nearest_receiver(&self, c: usize) -> f32 {
        if c == 0 {
            return self.splits[0];
        }
        let prev = self.splits[c - 1];
        self.splits[c] - self.settings.blend_fraction * (self.splits[c] - prev)
    }
}

/// The proxy a cascade whose nearest receiver is `near` metres away draws for a bucket: the index
/// into `errors` (world-space error of each proxy, in metres) of the coarsest one whose error
/// seen from `near` is at most `angle` radians, or `None` for the bucket's own mesh. The error of
/// a proxy grows with its coarseness, so the coarsest allowed is the one with the largest error.
#[must_use]
pub fn shadow_lod_choice(errors: &[f32], near: f32, angle: f32) -> Option<usize> {
    if angle <= 0.0 || near <= 0.0 {
        return None;
    }
    let limit = angle * near;
    errors
        .iter()
        .enumerate()
        .filter(|(_, e)| **e <= limit)
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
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
    build_shadow_frame_cached(
        &mut ShadowCache::default(),
        settings,
        contact,
        camera,
        camera_world,
        aspect,
        light_dir,
        view_proj,
    )
}

/// [`build_shadow_frame`] keeping the cascades from [`ShadowSettings::cache_from`] on in `cache`
/// between calls: such a cascade keeps its anchor (and so its map texels) while the camera's slice
/// still fits inside it and it is younger than `cache_max_age` frames, and is refitted with
/// `cache_margin` of extra radius, and flagged in [`ShadowFrame::redraw`], when not.
///
/// # Errors
/// Invalid settings or a zero light direction.
#[allow(clippy::too_many_arguments)]
pub fn build_shadow_frame_cached(
    cache: &mut ShadowCache,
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
    let mut redraw = [true; MAX_CASCADES];
    let cascades = (0..settings.cascades as usize)
        .map(|i| {
            let fit = |margin: f32| {
                anchor_cascade(
                    &cam,
                    splits[i],
                    splits[i + 1],
                    light_dir,
                    settings.resolution,
                    settings.caster_distance,
                    margin,
                )
            };
            if (i as u32) < settings.cache_from || settings.cache_max_age == 0 {
                cache.slots[i] = None;
                return fit_cascade(
                    &cam,
                    splits[i],
                    splits[i + 1],
                    light_dir,
                    settings.resolution,
                    settings.caster_distance,
                );
            }
            let need = fit(0.0);
            let kept = cache.slots[i].filter(|(a, age, life)| {
                *age < *life
                    && a.contains(
                        need.centre_world,
                        need.radius,
                        // Two texels of the cached map: the filter's reach.
                        2.0 * a.world_texel(),
                        light_dir,
                        settings.resolution,
                        settings.caster_distance,
                    )
            });
            let (anchor, age, life) = match kept {
                Some((a, age, life)) => {
                    redraw[i] = false;
                    (a, age + 1, life)
                }
                None => {
                    let others = cache
                        .slots
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .filter_map(|(_, s)| s.map(|(_, age, life)| life.saturating_sub(age)));
                    (
                        fit(settings.cache_margin),
                        0,
                        staggered_life(settings.cache_max_age, others),
                    )
                }
            };
            cache.slots[i] = Some((anchor, age, life));
            cascade_at(&anchor, cam.position)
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
        redraw,
    })
}

/// How many frames a cascade drawn now is kept: at least `max_age` and at most half as many more,
/// the shortest that leaves its next redraw 3 frames or `max_age / 4` away from the next redraw of
/// every other kept cascade (`remaining`: the frames they have left), else the one farthest from
/// them. Cascades that redraw in the same frame cost the sum of both (v1.40, ADR-0153).
fn staggered_life(max_age: u32, remaining: impl Iterator<Item = u32> + Clone) -> u32 {
    let gap = (max_age / 4).max(1);
    let score = |life: u32| {
        remaining
            .clone()
            .map(|r| life.abs_diff(r))
            .min()
            .unwrap_or(u32::MAX)
    };
    let tries = max_age..=max_age + max_age / 2;
    tries.clone().find(|l| score(*l) >= gap).unwrap_or_else(|| {
        tries
            .max_by_key(|l| (score(*l), std::cmp::Reverse(*l)))
            .unwrap_or(max_age)
    })
}

impl ShadowSettings {
    #[cfg(test)]
    fn with_far(mut self, d: f32) -> Self {
        self.max_distance = d;
        self
    }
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

    fn frame_of(
        cache: &mut ShadowCache,
        settings: &ShadowSettings,
        pos: DVec3,
        yaw: f32,
    ) -> ShadowFrame {
        let mut cam = Camera::new(
            engine_math::WorldPos::from_xyz(
                engine_math::FrameRegistry::new().root(),
                0.0,
                0.0,
                0.0,
            )
            .unwrap(),
        );
        cam.orientation = glam::Quat::from_rotation_y(yaw) * glam::Quat::from_rotation_x(-0.3);
        build_shadow_frame_cached(
            cache,
            settings,
            &ContactShadowSettings::default(),
            &cam,
            pos,
            16.0 / 9.0,
            Vec3::new(-0.4, -1.0, -0.3),
            Mat4::IDENTITY,
        )
        .unwrap()
    }

    #[test]
    fn a_cascade_draws_the_coarsest_proxy_whose_error_is_small_from_its_nearest_receiver() {
        // Errors in metres, finest first; 0.01 rad from 30 m allows 0.3 m.
        let errors = [0.05, 0.25, 0.9];
        assert_eq!(shadow_lod_choice(&errors, 30.0, 0.01), Some(1));
        assert_eq!(shadow_lod_choice(&errors, 100.0, 0.01), Some(2));
        assert_eq!(shadow_lod_choice(&errors, 3.0, 0.01), None, "too near");
        // Off, or nothing to choose from, keeps the bucket's own mesh.
        assert_eq!(shadow_lod_choice(&errors, 30.0, 0.0), None);
        assert_eq!(shadow_lod_choice(&[], 30.0, 0.01), None);
        // Whatever the order, the largest error that passes wins.
        assert_eq!(shadow_lod_choice(&[0.25, 0.05], 30.0, 0.01), Some(0));
    }

    #[test]
    fn the_nearest_receiver_of_a_cascade_is_inside_the_blend_band_of_the_one_before() {
        let settings = ShadowSettings {
            enabled: true,
            max_distance: 180.0,
            blend_fraction: 0.1,
            ..ShadowSettings::default()
        };
        let f = frame_of(&mut ShadowCache::default(), &settings, DVec3::ZERO, 0.0);
        assert_eq!(f.nearest_receiver(0), f.splits[0]);
        for c in 1..4 {
            let near = f.nearest_receiver(c);
            assert!(near < f.splits[c] && near > f.splits[c - 1], "{c}: {near}");
            let band = 0.1 * (f.splits[c] - f.splits[c - 1]);
            assert!((near - (f.splits[c] - band)).abs() < 1e-3);
        }
    }

    #[test]
    fn a_negative_lod_angle_is_refused() {
        let s = ShadowSettings {
            lod_angle: -0.1,
            ..ShadowSettings::default()
        };
        assert!(s.validate().is_err());
    }

    #[test]
    fn a_cached_cascade_is_kept_while_the_slice_fits_and_refitted_when_it_does_not() {
        let settings = ShadowSettings {
            enabled: true,
            max_distance: 180.0,
            cache_from: 2,
            cache_margin: 0.2,
            cache_max_age: 8,
            ..ShadowSettings::default()
        };
        let mut cache = ShadowCache::default();
        let first = frame_of(&mut cache, &settings, DVec3::new(100.0, 2.0, 50.0), 0.3);
        assert_eq!(
            first.redraw, [true; MAX_CASCADES],
            "everything is drawn at first"
        );
        // A step of 0.5 m: the near cascades follow the camera, the far ones stay.
        let next = frame_of(&mut cache, &settings, DVec3::new(100.5, 2.0, 50.0), 0.3);
        assert_eq!(next.redraw, [true, true, false, false]);
        // A kept cascade keeps its texel size and its world mapping: the camera-relative matrix
        // moves by exactly the camera's step.
        assert_eq!(next.cascades[3].radius, first.cascades[3].radius);
        let p = Vec3::new(3.0, 1.0, -7.0);
        let q = |c: &Cascade, shift: f32| {
            let v = c.view_proj * (p + Vec3::new(shift, 0.0, 0.0)).extend(1.0);
            v.truncate() / v.w
        };
        let (a, b) = (q(&first.cascades[3], 0.5), q(&next.cascades[3], 0.0));
        assert!((a - b).length() < 1e-4, "{a} {b}");
        // The cache has a margin: the far cascade is larger than the tight fit.
        let tight = build_shadow_frame(
            &ShadowSettings::default().with_far(180.0),
            &ContactShadowSettings::default(),
            &Camera::new(
                engine_math::WorldPos::from_xyz(
                    engine_math::FrameRegistry::new().root(),
                    0.0,
                    0.0,
                    0.0,
                )
                .unwrap(),
            ),
            DVec3::ZERO,
            16.0 / 9.0,
            Vec3::new(-0.4, -1.0, -0.3),
            Mat4::IDENTITY,
        )
        .unwrap();
        assert!(first.cascades[3].radius > tight.cascades[3].radius);
        // A jump of 80 m leaves the cached sphere: refitted and redrawn.
        let far = frame_of(&mut cache, &settings, DVec3::new(180.0, 2.0, 50.0), 0.3);
        assert!(far.redraw[3], "{:?}", far.redraw);
        // Old cascades are redrawn at their age limit.
        let mut cache = ShadowCache::default();
        let _ = frame_of(&mut cache, &settings, DVec3::ZERO, 0.0);
        let mut redraws = 0;
        for _ in 0..40 {
            redraws += usize::from(frame_of(&mut cache, &settings, DVec3::ZERO, 0.0).redraw[2]);
        }
        assert!((3..=5).contains(&redraws), "{redraws}");
    }

    #[test]
    fn cached_cascades_do_not_all_redraw_in_the_same_frame() {
        let settings = ShadowSettings {
            enabled: true,
            max_distance: 180.0,
            cache_from: 1,
            cache_margin: 0.2,
            cache_max_age: 8,
            ..ShadowSettings::default()
        };
        let mut cache = ShadowCache::default();
        let _ = frame_of(&mut cache, &settings, DVec3::ZERO, 0.0);
        let (mut together, mut redraws) = (0, 0);
        for _ in 0..200 {
            let f = frame_of(&mut cache, &settings, DVec3::ZERO, 0.0);
            let n = f.redraw[1..4].iter().filter(|r| **r).count();
            together += usize::from(n > 1);
            redraws += n;
        }
        assert_eq!(together, 0, "{redraws} redraws, {together} frames with two");
        // Three cascades each kept 8 to 12 frames: no more redraws than the plain 8-frame cycle.
        assert!(redraws <= 3 * 200 / 8, "{redraws}");
    }

    #[test]
    fn without_a_cache_setting_the_frame_is_the_plain_fit() {
        let settings = ShadowSettings {
            enabled: true,
            ..ShadowSettings::default()
        };
        let mut cache = ShadowCache::default();
        for step in 0..3 {
            let f = frame_of(
                &mut cache,
                &settings,
                DVec3::new(step as f64, 0.0, 0.0),
                0.7,
            );
            assert_eq!(f.redraw, [true; MAX_CASCADES]);
        }
    }
}
