//! Froxel volumetric fog (Phase 28, VOL-01 to VOL-04, ADR-0043): the settings, the layer
//! description (the generic interface a raymarched cloud layer would register through), the slice
//! distribution and the CPU reference of the ray integration (no GPU types).
//!
//! The volume is a view-aligned grid of froxels (frustum voxels): `grid[0] x grid[1]` columns over
//! the screen and `grid[2]` slices exponentially distributed in view depth between `near_m` and
//! `max_distance_m`. Three compute steps fill it each frame (inject the medium, light it with the
//! sun cascades and the clustered lights, integrate along each column) and a fullscreen pass
//! applies `scene * transmittance + scattering`. The integration is the energy-conserving form of
//! Hillaire, "Physically Based and Unified Volumetric Rendering in Frostbite", SIGGRAPH 2015.

use std::f32::consts::PI;

use crate::error::RenderError;

/// Most height layers of one fog volume.
pub const MAX_FOG_LAYERS: usize = 4;

/// A height-dependent density layer added to the uniform density: a generic medium description
/// (no planet, no topology) that the inject step evaluates per froxel. A cloud layer is the same
/// kind of thing: a slab with a density profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogLayer {
    /// Extinction per metre at and below `base_m`.
    pub density_per_m: f32,
    /// Height above the reference ground (metres) where the falloff starts.
    pub base_m: f32,
    /// Exponential falloff per metre above `base_m` (0 = constant up to `top_m`).
    pub falloff_per_m: f32,
    /// Height above which the layer is absent (`f32::INFINITY` for none).
    pub top_m: f32,
}

impl FogLayer {
    /// Extinction of this layer at `height_m`.
    pub fn density_at(&self, height_m: f32) -> f32 {
        if height_m > self.top_m {
            return 0.0;
        }
        self.density_per_m * (-self.falloff_per_m * (height_m - self.base_m).max(0.0)).exp()
    }
}

/// Settings of the froxel fog (`PostSettings::fog`; `None` = off, the default).
#[derive(Debug, Clone, PartialEq)]
pub struct FogSettings {
    /// Uniform extinction per metre (0.01 is a light haze, 0.05 a thick mist).
    pub density: f32,
    /// Single-scattering albedo per channel (1 = pure scattering).
    pub albedo: [f32; 3],
    /// Henyey-Greenstein anisotropy: positive scatters forward (light shafts towards the sun).
    pub anisotropy: f32,
    /// Extra height layers.
    pub layers: Vec<FogLayer>,
    /// Distance of the first slice in metres.
    pub near_m: f32,
    /// Distance of the last slice in metres; geometry and sky beyond it get the full volume.
    pub max_distance_m: f32,
    /// Froxel grid: columns across, columns down, depth slices.
    pub grid: [u32; 3],
    /// Weight of the reprojected previous volume (0 = no temporal filtering); the depth
    /// sample inside each slice is jittered per frame so the history integrates it.
    pub history_weight: f32,
    /// Strength of the constant ambient scattered by the medium.
    pub ambient: f32,
    /// Height of the camera above the reference ground in metres (the app refreshes it).
    pub camera_height_m: f32,
    /// Unit vector pointing away from the ground in the camera-relative world frame.
    pub up: [f32; 3],
}

impl Default for FogSettings {
    fn default() -> Self {
        Self::uniform(0.02)
    }
}

impl FogSettings {
    /// A uniform grey-white fog of extinction `density` per metre, forward scattering 0.4, a
    /// 64 x 36 x 48 grid out to 200 m.
    pub fn uniform(density: f32) -> Self {
        Self {
            density,
            albedo: [1.0; 3],
            anisotropy: 0.4,
            layers: Vec::new(),
            near_m: 0.5,
            max_distance_m: 200.0,
            grid: [64, 36, 48],
            history_weight: 0.85,
            ambient: 1.0,
            camera_height_m: 0.0,
            up: [0.0, 1.0, 0.0],
        }
    }

    /// Check every value is finite and in range.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] when a value is out of range.
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = self.density.is_finite()
            && (0.0..=10.0).contains(&self.density)
            && self.albedo.iter().all(|v| (0.0..=1.0).contains(v))
            && self.anisotropy.is_finite()
            && self.anisotropy.abs() < 0.99
            && self.layers.len() <= MAX_FOG_LAYERS
            && self.layers.iter().all(|l| {
                l.density_per_m.is_finite()
                    && (0.0..=10.0).contains(&l.density_per_m)
                    && l.base_m.is_finite()
                    && l.falloff_per_m.is_finite()
                    && l.falloff_per_m >= 0.0
                    && !l.top_m.is_nan()
            })
            && self.near_m.is_finite()
            && self.near_m > 0.01
            && self.max_distance_m.is_finite()
            && self.max_distance_m > self.near_m * 2.0
            && (4..=160).contains(&self.grid[0])
            && (4..=90).contains(&self.grid[1])
            && (4..=128).contains(&self.grid[2])
            && (0.0..=0.98).contains(&self.history_weight)
            && self.ambient.is_finite()
            && (0.0..=8.0).contains(&self.ambient)
            && self.camera_height_m.is_finite()
            && self.up.iter().all(|v| v.is_finite())
            && self.up.iter().map(|v| v * v).sum::<f32>() > 0.5;
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("fog setting out of range"))
        }
    }

    /// Extinction per metre at `height_m` above the reference ground.
    pub fn density_at(&self, height_m: f32) -> f32 {
        self.layers
            .iter()
            .fold(self.density, |d, l| d + l.density_at(height_m))
            .max(0.0)
    }

    /// View depth of the slice boundary `k` (0 is the near distance, `grid[2]` the far one);
    /// fractional `k` interpolates in the exponential distribution.
    pub fn slice_depth(&self, k: f32) -> f32 {
        self.near_m * (self.max_distance_m / self.near_m).powf(k / self.grid[2] as f32)
    }

    /// Slice coordinate (the inverse of [`FogSettings::slice_depth`]) of view depth `z`.
    pub fn slice_of_depth(&self, z: f32) -> f32 {
        (z.max(self.near_m) / self.near_m).ln() / (self.max_distance_m / self.near_m).ln()
            * self.grid[2] as f32
    }
}

/// The Henyey-Greenstein phase function (integrates to 1 over the sphere) for the cosine
/// `cos` of the angle between the propagation direction of the light and the direction towards
/// the viewer.
pub fn henyey_greenstein(cos: f32, g: f32) -> f32 {
    let g2 = g * g;
    (1.0 - g2) / (4.0 * PI * (1.0 + g2 - 2.0 * g * cos).max(1.0e-4).powf(1.5))
}

/// One froxel as the integration sees it: the in-scattered radiance towards the viewer (already
/// multiplied by the scattering coefficient) and the extinction per metre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogSample {
    /// In-scattered radiance per metre of path.
    pub scatter: [f32; 3],
    /// Extinction per metre.
    pub extinction: f32,
}

/// The in-scattered radiance per metre of a medium with extinction `sigma_t` and albedo `albedo`
/// lit by a directional light of `color` (a white surface facing it reads `color`) at scattering
/// cosine `cos_theta`, plus an isotropic `ambient`.
pub fn fog_scatter(
    sigma_t: f32,
    albedo: [f32; 3],
    g: f32,
    color: [f32; 3],
    visibility: f32,
    cos_theta: f32,
    ambient: [f32; 3],
) -> FogSample {
    let phase = henyey_greenstein(cos_theta, g);
    let s = |k: usize| sigma_t * albedo[k] * (color[k] * PI * phase * visibility + ambient[k]);
    FogSample {
        scatter: [s(0), s(1), s(2)],
        extinction: sigma_t,
    }
}

/// Integrate froxel samples front to back along one ray: `dts[k]` is the path length through
/// sample `k` in metres. Returns the accumulated scattering and the transmittance. Within a
/// slice the scattering is integrated analytically for the constant extinction,
/// `(S - S * T_slice) / sigma_t`, which conserves energy for any slice length.
pub fn fog_integrate_ray(samples: &[FogSample], dts: &[f32]) -> ([f32; 3], f32) {
    let (mut l, mut t) = ([0.0f32; 3], 1.0f32);
    for (s, dt) in samples.iter().zip(dts) {
        let t_slice = (-s.extinction * dt).exp();
        let k = if s.extinction > 1.0e-6 {
            (1.0 - t_slice) / s.extinction
        } else {
            *dt
        };
        for (acc, sc) in l.iter_mut().zip(s.scatter) {
            *acc += t * sc * k;
        }
        t *= t_slice;
    }
    (l, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn henyey_greenstein_is_normalised_and_forward_for_positive_g() {
        for g in [-0.5f32, 0.0, 0.4, 0.8] {
            // Integrate over the sphere: 2 pi * integral of p(cos) d cos.
            let n = 20_000;
            let sum: f32 = (0..n)
                .map(|i| henyey_greenstein(-1.0 + 2.0 * (i as f32 + 0.5) / n as f32, g))
                .sum::<f32>()
                * 2.0
                / n as f32
                * 2.0
                * PI;
            assert!((sum - 1.0).abs() < 2e-3, "g {g}: {sum}");
        }
        assert!(henyey_greenstein(1.0, 0.6) > henyey_greenstein(-1.0, 0.6));
    }

    #[test]
    fn the_ray_integral_matches_the_closed_form_for_a_uniform_medium() {
        // Constant extinction and scattering: L = S / sigma (1 - exp(-sigma d)), T = exp(-sigma d)
        // however the ray is cut into slices.
        let (sigma, s) = (0.05f32, 0.02f32);
        let d_total = 80.0f32;
        for n in [1usize, 7, 48] {
            let sample = FogSample {
                scatter: [s, 0.5 * s, 0.25 * s],
                extinction: sigma,
            };
            let samples = vec![sample; n];
            let dts = vec![d_total / n as f32; n];
            let (l, t) = fog_integrate_ray(&samples, &dts);
            let t_exact = (-sigma * d_total).exp();
            assert!((t - t_exact).abs() < 1e-5, "{n}: {t}");
            let l_exact = s / sigma * (1.0 - t_exact);
            assert!(
                (l[0] - l_exact).abs() < 1e-4 * l_exact.max(1.0),
                "{n}: {l:?}"
            );
            assert!((l[2] - 0.25 * l_exact).abs() < 1e-4, "{n}: {l:?}");
        }
        // No medium: nothing scatters, everything passes.
        let (l, t) = fog_integrate_ray(
            &[FogSample {
                scatter: [1.0; 3],
                extinction: 0.0,
            }],
            &[10.0],
        );
        assert_eq!(t, 1.0);
        assert!((l[0] - 10.0).abs() < 1e-5);
    }

    #[test]
    fn slices_are_exponential_and_invertible_and_layers_add_density() {
        let f = FogSettings::uniform(0.02);
        assert!((f.slice_depth(0.0) - f.near_m).abs() < 1e-5);
        assert!((f.slice_depth(f.grid[2] as f32) - f.max_distance_m).abs() < 1e-2);
        for k in [0.0f32, 5.5, 23.0, 47.9] {
            assert!((f.slice_of_depth(f.slice_depth(k)) - k).abs() < 1e-3);
        }
        let mut g = f.clone();
        g.layers.push(FogLayer {
            density_per_m: 0.1,
            base_m: 2.0,
            falloff_per_m: 0.5,
            top_m: 10.0,
        });
        assert!(g.density_at(0.0) > f.density_at(0.0));
        assert!(g.density_at(6.0) < g.density_at(2.0));
        assert_eq!(g.density_at(11.0), f.density_at(11.0));
        assert!(g.validate().is_ok());
        let mut bad = f;
        bad.anisotropy = 1.0;
        assert!(bad.validate().is_err());
    }
}
