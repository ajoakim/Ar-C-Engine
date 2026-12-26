//! Irradiance probe volume (Phase 26, GI-01/GI-02, ADR-0039): a regular grid of L1 spherical
//! harmonics baked on the CPU, sampled trilinearly in the lit shader in place of the constant
//! ambient term. Baking is the only producer today; real-time GI (screen-space or ray traced)
//! would feed the same volume later. No GPU API types.
//!
//! Each probe stores four RGB coefficients already convolved with the cosine lobe, so the
//! ambient colour seen by a surface with normal `n` is `c0 + c1 * n.y + c2 * n.z + c3 * n.x`
//! (clamped at 0); a uniform sky of radiance `L` gives `c0 = L` and no directional part.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::{DVec3, Vec3};

use crate::error::RenderError;

/// Most probes in one volume.
pub const MAX_PROBES: usize = 8192;
const Y00: f32 = 0.282_094_8;
const Y1: f32 = 0.488_602_5;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// One probe: the cosine-convolved L1 coefficients, RGB each: constant, y, z, x.
pub type ProbeSh = [[f32; 3]; 4];

/// Scene setting: use the baked volume instead of the constant ambient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProbeSettings {
    /// Sample the volume (off by default: the directional light's constant ambient is used).
    pub enabled: bool,
    /// Scale of the probe ambient.
    pub strength: f32,
    /// 0 (default): the volume replaces the ambient and clamps at its edge. Above 0 the volume is
    /// *added* to the ambient (the environment or the constant) and fades to nothing over this
    /// many metres outside the grid (v1.39: baked bounce light, see `bake_bounce_volume`).
    pub fade: f32,
}

impl Default for ProbeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            strength: 1.0,
            fade: 0.0,
        }
    }
}

/// A baked grid of probes in scene-local space.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeVolume {
    /// Changes whenever the contents do; the backend re-uploads on a new id.
    pub id: u64,
    /// Position of probe `(0, 0, 0)`.
    pub origin: DVec3,
    /// Distance between neighbouring probes in metres.
    pub spacing: f32,
    /// Probes along x, y, z.
    pub dims: [u32; 3],
    /// `(z * dims.y + y) * dims.x + x` order.
    pub coeffs: Arc<Vec<ProbeSh>>,
}

impl ProbeVolume {
    /// Volume from explicit coefficients.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] for an empty or too large grid, a wrong coefficient count or
    /// non-finite numbers.
    pub fn new(
        origin: DVec3,
        spacing: f32,
        dims: [u32; 3],
        coeffs: Vec<ProbeSh>,
    ) -> Result<Self, RenderError> {
        let n = dims.iter().map(|d| *d as usize).product::<usize>();
        let finite = coeffs.iter().flatten().flatten().all(|v| v.is_finite());
        if dims.contains(&0)
            || n > MAX_PROBES
            || coeffs.len() != n
            || !finite
            || !(spacing.is_finite() && spacing > 0.0)
            || !origin.is_finite()
        {
            return Err(RenderError::InvalidLight("probe volume is malformed"));
        }
        Ok(Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            origin,
            spacing,
            dims,
            coeffs: Arc::new(coeffs),
        })
    }

    /// Ambient colour at `p` (relative to the volume origin) for normal `n`, trilinear between the
    /// eight surrounding probes and clamped at the grid edge. The CPU twin of the shader.
    #[must_use]
    pub fn evaluate(&self, p: Vec3, n: Vec3) -> [f32; 3] {
        let g = p / self.spacing;
        let mut lo = [0usize; 3];
        let mut t = [0.0f32; 3];
        for a in 0..3 {
            let top = (self.dims[a] - 1) as f32;
            let c = g[a].clamp(0.0, top);
            let i = c.floor().min((self.dims[a] as f32 - 2.0).max(0.0));
            lo[a] = i as usize;
            t[a] = c - i;
        }
        let at = |x: usize, y: usize, z: usize| {
            let (x, y, z) = (
                x.min(self.dims[0] as usize - 1),
                y.min(self.dims[1] as usize - 1),
                z.min(self.dims[2] as usize - 1),
            );
            &self.coeffs[(z * self.dims[1] as usize + y) * self.dims[0] as usize + x]
        };
        let mut sh = [[0.0f32; 3]; 4];
        for corner in 0..8usize {
            let (dx, dy, dz) = (corner & 1, (corner >> 1) & 1, (corner >> 2) & 1);
            let w = [t[0], t[1], t[2]]
                .iter()
                .zip([dx, dy, dz])
                .map(|(t, d)| if d == 1 { *t } else { 1.0 - *t })
                .product::<f32>();
            let probe = at(lo[0] + dx, lo[1] + dy, lo[2] + dz);
            for (acc, p) in sh.iter_mut().zip(probe) {
                for (a, p) in acc.iter_mut().zip(p) {
                    *a += w * p;
                }
            }
        }
        std::array::from_fn(|c| {
            (sh[0][c] + sh[1][c] * n.y + sh[2][c] * n.z + sh[3][c] * n.x).max(0.0)
        })
    }
}

impl ProbeVolume {
    /// The additive form of [`evaluate`](Self::evaluate): the ambient of the volume times a weight
    /// that is 1 inside the grid and falls smoothly to 0 over `fade` metres outside it. The CPU
    /// twin of the shader's additive mode (`ProbeSettings::fade > 0`).
    #[must_use]
    pub fn evaluate_added(&self, p: Vec3, n: Vec3, fade: f32) -> [f32; 3] {
        let top = Vec3::new(
            (self.dims[0] - 1) as f32,
            (self.dims[1] - 1) as f32,
            (self.dims[2] - 1) as f32,
        ) * self.spacing;
        let t = (1.0 - (p - p.clamp(Vec3::ZERO, top)).length() / fade).clamp(0.0, 1.0);
        let w = t * t * (3.0 - 2.0 * t);
        self.evaluate(p, n).map(|c| c * w)
    }
}

/// An axis-aligned box that blocks the sky.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Occluder {
    /// Minimum corner.
    pub min: DVec3,
    /// Maximum corner.
    pub max: DVec3,
}

impl Occluder {
    fn hit(&self, o: DVec3, d: DVec3) -> bool {
        let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
        for a in 0..3 {
            if d[a].abs() < 1.0e-12 {
                if o[a] < self.min[a] || o[a] > self.max[a] {
                    return false;
                }
            } else {
                let (a0, a1) = ((self.min[a] - o[a]) / d[a], (self.max[a] - o[a]) / d[a]);
                t0 = t0.max(a0.min(a1));
                t1 = t1.min(a0.max(a1));
            }
        }
        t0 <= t1
    }
}

/// Bake a volume: at every probe `samples` Fibonacci directions are tested against `occluders`
/// and, when open, contribute `sky(direction)` (radiance, linear RGB); blocked directions are
/// black. Deterministic. Probes inside an occluder come out black.
///
/// # Errors
/// The volume parameters are invalid (see [`ProbeVolume::new`]) or `samples` is 0.
pub fn bake_probe_volume(
    origin: DVec3,
    spacing: f32,
    dims: [u32; 3],
    samples: u32,
    sky: &dyn Fn(Vec3) -> [f32; 3],
    occluders: &[Occluder],
) -> Result<ProbeVolume, RenderError> {
    if samples == 0 {
        return Err(RenderError::InvalidLight("probe bake needs samples"));
    }
    let golden = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
    let dirs: Vec<DVec3> = (0..samples)
        .map(|i| {
            let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(samples);
            let r = (1.0 - y * y).sqrt();
            let phi = golden * f64::from(i);
            DVec3::new(r * phi.cos(), y, r * phi.sin())
        })
        .collect();
    let (w, h, d) = (dims[0], dims[1], dims[2]);
    let mut coeffs = Vec::with_capacity((w * h * d) as usize);
    // Projection of L(dir) on the L1 basis, times the cosine-lobe convolution (see the module
    // doc): c0 = Y00 * L00, c_k = (2/3) * Y1 * L1k; each integral is a mean times 4 pi.
    let four_pi = 4.0 * std::f32::consts::PI;
    let norm = four_pi / samples as f32;
    for z in 0..d {
        for y in 0..h {
            for x in 0..w {
                let p = origin
                    + DVec3::new(f64::from(x), f64::from(y), f64::from(z)) * f64::from(spacing);
                let mut sh = [[0.0f32; 3]; 4];
                for dir in &dirs {
                    if occluders.iter().any(|o| o.hit(p, *dir)) {
                        continue;
                    }
                    let v = dir.as_vec3();
                    let l = sky(v);
                    let basis = [Y00, Y1 * v.y, Y1 * v.z, Y1 * v.x];
                    for (acc, b) in sh.iter_mut().zip(basis) {
                        for (a, l) in acc.iter_mut().zip(l) {
                            *a += l * b;
                        }
                    }
                }
                let scale = [Y00, 2.0 / 3.0 * Y1, 2.0 / 3.0 * Y1, 2.0 / 3.0 * Y1];
                for (acc, k) in sh.iter_mut().zip(scale) {
                    acc.iter_mut().for_each(|a| *a *= norm * k);
                }
                coeffs.push(sh);
            }
        }
    }
    ProbeVolume::new(origin, spacing, dims, coeffs)
}

/// What the backend needs of a volume this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeFrame {
    /// The volume (the backend uploads it when `id` changes).
    pub volume: ProbeVolume,
    /// Origin of the volume relative to the camera.
    pub origin_rel: Vec3,
    /// Scale of the probe ambient.
    pub strength: f32,
    /// Fade distance of the additive mode (0 = the volume replaces the ambient).
    pub fade: f32,
}

impl ProbeFrame {
    /// Frame of `volume` seen from `camera_local` (scene-local camera position).
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] for a non-finite or negative strength.
    pub fn of(
        volume: &ProbeVolume,
        camera_local: DVec3,
        settings: &ProbeSettings,
    ) -> Result<Self, RenderError> {
        if !(settings.strength.is_finite() && (0.0..=16.0).contains(&settings.strength)) {
            return Err(RenderError::InvalidLight("probe strength out of range"));
        }
        if !(settings.fade.is_finite() && (0.0..=1.0e3).contains(&settings.fade)) {
            return Err(RenderError::InvalidLight("probe fade out of range"));
        }
        Ok(Self {
            volume: volume.clone(),
            origin_rel: (volume.origin - camera_local).as_vec3(),
            strength: settings.strength,
            fade: settings.fade,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniform_sky(v: Vec3) -> [f32; 3] {
        let _ = v;
        [0.4, 0.5, 0.6]
    }

    #[test]
    fn an_open_uniform_sky_bakes_to_a_constant_ambient() {
        let vol = bake_probe_volume(DVec3::ZERO, 1.0, [3, 3, 3], 256, &uniform_sky, &[]).unwrap();
        for n in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::new(1.0, 1.0, 1.0).normalize(),
        ] {
            let a = vol.evaluate(Vec3::splat(1.0), n);
            for (got, want) in a.iter().zip([0.4, 0.5, 0.6]) {
                assert!((got - want).abs() < 0.02, "{a:?} for {n:?}");
            }
        }
    }

    #[test]
    fn a_gradient_sky_lights_up_facing_normals_and_a_roof_darkens_the_probe_below() {
        let sky = |v: Vec3| if v.y > 0.0 { [1.0; 3] } else { [0.1; 3] };
        let open = bake_probe_volume(DVec3::ZERO, 1.0, [2, 2, 2], 512, &sky, &[]).unwrap();
        let up = open.evaluate(Vec3::splat(0.5), Vec3::Y)[0];
        let down = open.evaluate(Vec3::splat(0.5), Vec3::NEG_Y)[0];
        assert!(up > down + 0.3, "up {up} down {down}");
        let roof = Occluder {
            min: DVec3::new(-5.0, 0.8, -5.0),
            max: DVec3::new(5.0, 1.0, 5.0),
        };
        let covered = bake_probe_volume(DVec3::ZERO, 0.5, [2, 1, 2], 512, &sky, &[roof]).unwrap();
        let under = covered.evaluate(Vec3::new(0.25, 0.0, 0.25), Vec3::Y)[0];
        assert!(under < up * 0.35, "under the roof {under}, open {up}");
    }

    #[test]
    fn evaluate_interpolates_and_clamps_and_validation_rejects_bad_volumes() {
        let mut a = [[0.0; 3]; 4];
        let mut b = [[0.0; 3]; 4];
        a[0] = [0.0; 3];
        b[0] = [1.0; 3];
        let vol = ProbeVolume::new(DVec3::ZERO, 2.0, [2, 1, 1], vec![a, b]).unwrap();
        assert!((vol.evaluate(Vec3::new(1.0, 0.0, 0.0), Vec3::Y)[0] - 0.5).abs() < 1e-6);
        assert!((vol.evaluate(Vec3::new(-9.0, 5.0, 0.0), Vec3::Y)[0]).abs() < 1e-6);
        assert!((vol.evaluate(Vec3::new(9.0, 0.0, 0.0), Vec3::Y)[0] - 1.0).abs() < 1e-6);
        assert!(ProbeVolume::new(DVec3::ZERO, 1.0, [2, 1, 1], vec![a]).is_err());
        assert!(ProbeVolume::new(DVec3::ZERO, 0.0, [1, 1, 1], vec![a]).is_err());
        assert!(ProbeVolume::new(DVec3::ZERO, 1.0, [26, 26, 26], vec![a; 17576]).is_err());
    }
}
