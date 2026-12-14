//! Image-based lighting (Phase 85, ADR-0101): an [`Environment`] holds the diffuse irradiance of a
//! sky as nine spherical-harmonic coefficients and its specular radiance prefiltered for five
//! roughness levels in octahedral maps. It is built on the CPU from a radiance function or an
//! equirectangular image; the lit shader reads the same numbers from one storage buffer and does
//! the same arithmetic as [`Environment::irradiance`] and [`Environment::specular`] (`+ - * /`,
//! `floor`, `sqrt`; no `powf`, `sin` or `exp` in the lookups).
//!
//! Convention: radiance is linear RGB, +Y is up, and irradiance is returned divided by pi, so a
//! surface of albedo `a` under a constant sky `L` shades to `a * L` (the lit shader's convention,
//! see `pbr`).

use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicU64, Ordering};

use glam::Vec3;

use crate::error::RenderError;

/// Roughness levels of the specular map, at `roughness = level / (IBL_LEVELS - 1)`.
pub const IBL_LEVELS: usize = 5;
/// Edge in texels of the octahedral map of each level.
pub const IBL_LEVEL_RES: [u32; IBL_LEVELS] = [32, 32, 16, 8, 4];
/// First texel of each level in the texel array.
pub const IBL_LEVEL_OFFSET: [u32; IBL_LEVELS] = [0, 1024, 2048, 2304, 2368];
/// Texels of all levels.
pub const IBL_TEXELS: usize = 2384;
/// `vec4` words of the GPU buffer: nine coefficients, then the texels.
pub const IBL_WORDS: usize = 9 + IBL_TEXELS;
/// Bytes of the GPU buffer.
pub const IBL_BYTES: u64 = IBL_WORDS as u64 * 16;

/// Directions averaged when a radiance function is projected and prefiltered.
const SOURCE_SAMPLES: usize = 8192;
/// Phong-style lobe exponent of each prefiltered level (level 0 is the radiance itself).
const LOBE: [f32; IBL_LEVELS] = [0.0, 200.0, 30.0, 6.0, 1.0];

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// How the environment is used by a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IblSettings {
    /// Off by default: the frame keeps its constant ambient.
    pub enabled: bool,
    /// Scale of both the diffuse and the specular term, in `[0, 16]`.
    pub intensity: f32,
}

impl Default for IblSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 1.0,
        }
    }
}

/// A simple analytic sky: a vertical gradient with a ground colour and a soft sun glow. Used by the
/// demonstration scenes and the tests; any radiance function works with [`Environment`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyGradient {
    /// Radiance straight up.
    pub zenith: Vec3,
    /// Radiance at the horizon.
    pub horizon: Vec3,
    /// Radiance straight down.
    pub ground: Vec3,
    /// Unit vector towards the sun.
    pub sun_dir: Vec3,
    /// Radiance added at the sun's centre.
    pub sun: Vec3,
    /// Glow sharpness: the glow is `max(cos, 0)^sharpness`.
    pub sun_sharpness: f32,
}

impl SkyGradient {
    /// Radiance seen in direction `d` (unit).
    #[must_use]
    pub fn radiance(&self, d: Vec3) -> Vec3 {
        let up = d.y.max(0.0);
        let down = (-d.y).max(0.0);
        let t = up.sqrt();
        let base = self.horizon + (self.zenith - self.horizon) * t;
        let sky = base + (self.ground - base) * (down.sqrt()).min(1.0);
        let glow = d.dot(self.sun_dir).max(0.0).powf(self.sun_sharpness);
        sky + self.sun * glow
    }
}

/// Octahedral coordinates in `[0, 1]^2` of a unit direction (+Y is the map's centre).
#[must_use]
pub fn oct_encode(d: Vec3) -> (f32, f32) {
    let s = d.x.abs() + d.y.abs() + d.z.abs();
    let (x, y, z) = (d.x / s, d.y / s, d.z / s);
    let sign = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
    let (a, b) = if y < 0.0 {
        ((1.0 - z.abs()) * sign(x), (1.0 - x.abs()) * sign(z))
    } else {
        (x, z)
    };
    (a * 0.5 + 0.5, b * 0.5 + 0.5)
}

/// The unit direction of octahedral coordinates `(u, v)`.
#[must_use]
pub fn oct_decode(u: f32, v: f32) -> Vec3 {
    let (a, b) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
    let y = 1.0 - a.abs() - b.abs();
    let sign = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
    let (x, z) = if y < 0.0 {
        ((1.0 - b.abs()) * sign(a), (1.0 - a.abs()) * sign(b))
    } else {
        (a, b)
    };
    Vec3::new(x, y, z).normalize()
}

/// Spherical-harmonic basis (bands 0 to 2) of a unit direction.
fn basis(d: Vec3) -> [f32; 9] {
    let (x, y, z) = (d.x, d.y, d.z);
    [
        0.282_095,
        0.488_603 * y,
        0.488_603 * z,
        0.488_603 * x,
        1.092_548 * x * y,
        1.092_548 * y * z,
        0.315_392 * (3.0 * z * z - 1.0),
        1.092_548 * x * z,
        0.546_274 * (x * x - y * y),
    ]
}

/// Band factor of the cosine lobe divided by pi, per coefficient.
const BAND: [f32; 9] = [
    1.0,
    2.0 / 3.0,
    2.0 / 3.0,
    2.0 / 3.0,
    0.25,
    0.25,
    0.25,
    0.25,
    0.25,
];

/// The texel `(i, j)` of an `n` x `n` octahedral map with the fold across its borders (a texel
/// just outside is the mirrored texel just inside).
fn fold(mut i: i32, mut j: i32, n: i32) -> (usize, usize) {
    if i < 0 {
        i = -1 - i;
        j = n - 1 - j;
    } else if i >= n {
        i = 2 * n - 1 - i;
        j = n - 1 - j;
    }
    if j < 0 {
        j = -1 - j;
        i = n - 1 - i;
    } else if j >= n {
        j = 2 * n - 1 - j;
        i = n - 1 - i;
    }
    (i.clamp(0, n - 1) as usize, j.clamp(0, n - 1) as usize)
}

/// Diffuse irradiance and prefiltered specular radiance of an environment.
#[derive(Debug, Clone, PartialEq)]
pub struct Environment {
    id: u64,
    /// Irradiance divided by pi, as coefficients ready to multiply the basis.
    sh: [Vec3; 9],
    /// Texels of all levels (`IBL_TEXELS`).
    spec: Vec<Vec3>,
}

fn source_dirs() -> Vec<Vec3> {
    let golden = PI * (3.0 - 5.0f32.sqrt());
    (0..SOURCE_SAMPLES)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / SOURCE_SAMPLES as f32;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let a = golden * i as f32;
            Vec3::new(r * a.cos(), y, r * a.sin())
        })
        .collect()
}

impl Environment {
    /// Build from a radiance function (linear RGB per unit direction).
    ///
    /// Cost: `SOURCE_SAMPLES` evaluations of `radiance` plus about 11 million weights; around a
    /// tenth of a second in a release build.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] when the radiance is negative or not finite anywhere sampled.
    pub fn from_radiance(radiance: &dyn Fn(Vec3) -> Vec3) -> Result<Self, RenderError> {
        let dirs = source_dirs();
        let mut l = Vec::with_capacity(dirs.len());
        for d in &dirs {
            let v = radiance(*d);
            if !(v.is_finite() && v.min_element() >= 0.0) {
                return Err(RenderError::InvalidLight("environment radiance"));
            }
            l.push(v);
        }
        let mut sh = [Vec3::ZERO; 9];
        let w = 4.0 * PI / dirs.len() as f32;
        for (d, l) in dirs.iter().zip(&l) {
            for (acc, b) in sh.iter_mut().zip(basis(*d)) {
                *acc += *l * (b * w);
            }
        }
        for (acc, band) in sh.iter_mut().zip(BAND) {
            *acc *= band;
        }
        let mut spec = Vec::with_capacity(IBL_TEXELS);
        for level in 0..IBL_LEVELS {
            let n = IBL_LEVEL_RES[level];
            for j in 0..n {
                for i in 0..n {
                    let r = oct_decode((i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32);
                    if level == 0 {
                        spec.push(radiance(r));
                        continue;
                    }
                    let (mut sum, mut wsum) = (Vec3::ZERO, 0.0f32);
                    for (d, l) in dirs.iter().zip(&l) {
                        let c = r.dot(*d);
                        if c > 0.0 {
                            let w = c.powf(LOBE[level]);
                            sum += *l * w;
                            wsum += w;
                        }
                    }
                    spec.push(sum / wsum.max(1.0e-12));
                }
            }
        }
        Ok(Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            sh,
            spec,
        })
    }

    /// Build from an equirectangular image of linear RGB floats (`width * height * 3` values, row
    /// 0 at the top). The image's centre column faces -Z and its columns run towards +X.
    ///
    /// # Errors
    /// [`RenderError::InvalidTexture`] for a size of 0 or a wrong length;
    /// [`RenderError::InvalidLight`] for a negative or non-finite value.
    pub fn from_equirect(width: u32, height: u32, rgb: &[f32]) -> Result<Self, RenderError> {
        if width == 0 || height == 0 || rgb.len() != width as usize * height as usize * 3 {
            return Err(RenderError::InvalidTexture("equirect size or length"));
        }
        if rgb.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Err(RenderError::InvalidLight("environment image"));
        }
        let (w, h) = (width as usize, height as usize);
        let px = |x: usize, y: usize| {
            Vec3::new(
                rgb[(y * w + x) * 3],
                rgb[(y * w + x) * 3 + 1],
                rgb[(y * w + x) * 3 + 2],
            )
        };
        let radiance = move |d: Vec3| {
            let u = 0.5 + d.x.atan2(-d.z) / TAU;
            let v = 0.5 - d.y.clamp(-1.0, 1.0).asin() / PI;
            let (fx, fy) = (
                u * w as f32 - 0.5,
                (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0),
            );
            let (x0, y0) = (fx.floor(), fy.floor());
            let (tx, ty) = (fx - x0, fy - y0);
            let wrap = |x: f32| (x as i32).rem_euclid(w as i32) as usize;
            let (xa, xb) = (wrap(x0), wrap(x0 + 1.0));
            let (ya, yb) = (y0 as usize, (y0 as usize + 1).min(h - 1));
            let top = px(xa, ya).lerp(px(xb, ya), tx);
            let bottom = px(xa, yb).lerp(px(xb, yb), tx);
            top.lerp(bottom, ty)
        };
        Self::from_radiance(&radiance)
    }

    /// Identity of this environment; changes with every build (the backend re-uploads on change).
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Irradiance over pi at normal `n` (unit): what an albedo-1 diffuse surface returns.
    #[must_use]
    pub fn irradiance(&self, n: Vec3) -> Vec3 {
        let b = basis(n);
        let mut out = Vec3::ZERO;
        for (c, b) in self.sh.iter().zip(b) {
            out += *c * b;
        }
        out.max(Vec3::ZERO)
    }

    fn texel(&self, level: usize, i: i32, j: i32) -> Vec3 {
        let n = IBL_LEVEL_RES[level];
        let (i, j) = fold(i, j, n as i32);
        self.spec[IBL_LEVEL_OFFSET[level] as usize + j * n as usize + i]
    }

    fn sample_level(&self, level: usize, d: Vec3) -> Vec3 {
        let n = IBL_LEVEL_RES[level] as f32;
        let (u, v) = oct_encode(d);
        let (fx, fy) = (u * n - 0.5, v * n - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let (i, j) = (x0 as i32, y0 as i32);
        let top = self
            .texel(level, i, j)
            .lerp(self.texel(level, i + 1, j), tx);
        let bottom = self
            .texel(level, i, j + 1)
            .lerp(self.texel(level, i + 1, j + 1), tx);
        top.lerp(bottom, ty)
    }

    /// Prefiltered radiance in direction `d` (unit) for perceptual `roughness` in `[0, 1]`.
    #[must_use]
    pub fn specular(&self, d: Vec3, roughness: f32) -> Vec3 {
        let lf = roughness.clamp(0.0, 1.0) * (IBL_LEVELS - 1) as f32;
        let l0 = (lf.floor() as usize).min(IBL_LEVELS - 2);
        let t = lf - l0 as f32;
        self.sample_level(l0, d)
            .lerp(self.sample_level(l0 + 1, d), t)
    }

    /// The GPU buffer: nine coefficient words (`rgb`, 0), then the texels (`rgb`, 0).
    #[must_use]
    pub fn gpu_words(&self) -> Vec<[f32; 4]> {
        self.sh
            .iter()
            .chain(&self.spec)
            .map(|c| [c.x, c.y, c.z, 0.0])
            .collect()
    }
}

/// What the backend needs of an environment this frame.
#[derive(Debug, Clone, PartialEq)]
pub struct IblFrame {
    /// The environment (the backend uploads it when `id` changes).
    pub env: std::sync::Arc<Environment>,
    /// Scale of the diffuse and specular terms.
    pub intensity: f32,
}

impl IblFrame {
    /// Frame of `env` under `settings`.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] for a non-finite or out-of-range intensity.
    pub fn of(
        env: &std::sync::Arc<Environment>,
        settings: &IblSettings,
    ) -> Result<Self, RenderError> {
        if !(settings.intensity.is_finite()
            && settings.intensity > 0.0
            && settings.intensity <= 16.0)
        {
            return Err(RenderError::InvalidLight("ibl intensity out of range"));
        }
        Ok(Self {
            env: env.clone(),
            intensity: settings.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3, tol: f32) -> bool {
        (a - b).abs().max_element() <= tol * (1.0 + b.abs().max_element())
    }

    fn sky() -> SkyGradient {
        SkyGradient {
            zenith: Vec3::new(0.2, 0.4, 0.9),
            horizon: Vec3::new(0.7, 0.8, 0.9),
            ground: Vec3::new(0.15, 0.13, 0.1),
            sun_dir: Vec3::new(0.4, 0.5, 0.3).normalize(),
            sun: Vec3::new(3.0, 2.6, 2.0),
            sun_sharpness: 40.0,
        }
    }

    #[test]
    fn a_constant_sky_gives_that_constant_everywhere() {
        let c = Vec3::new(0.3, 0.5, 0.7);
        let e = Environment::from_radiance(&|_| c).unwrap();
        for n in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::new(1.0, 1.0, -1.0).normalize(),
        ] {
            assert!(close(e.irradiance(n), c, 1e-3), "{:?}", e.irradiance(n));
            for r in [0.0, 0.3, 0.7, 1.0] {
                assert!(close(e.specular(n, r), c, 2e-3), "{r}");
            }
        }
    }

    #[test]
    fn octahedral_maps_round_trip_and_fold_is_an_involution() {
        for k in 0..2000 {
            let a = k as f32 * 0.7;
            let d = Vec3::new(a.sin() * 3.0, (a * 1.3).cos(), (a * 0.31).sin()).normalize();
            let (u, v) = oct_encode(d);
            assert!((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v));
            assert!(oct_decode(u, v).distance(d) < 1e-4, "{d:?}");
        }
        let n = 8;
        for (i, j) in [(-1, 3), (8, 2), (3, -1), (4, 8), (-1, -1), (8, 8)] {
            let (a, b) = fold(i, j, n);
            assert!(a < 8 && b < 8);
        }
        assert_eq!(fold(-1, 3, 8), (0, 4));
    }

    #[test]
    fn a_linear_sky_has_the_analytic_irradiance() {
        // L = 1 + 0.5 y: the cosine convolution of the band-one term is 2/3 of it.
        let e = Environment::from_radiance(&|d| Vec3::splat(1.0 + 0.5 * d.y)).unwrap();
        for n in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::new(0.3, 0.8, -0.5).normalize(),
        ] {
            let want = 1.0 + 0.5 * (2.0 / 3.0) * n.y;
            assert!(
                (e.irradiance(n).x - want).abs() < 5e-3,
                "{n:?}: {} vs {want}",
                e.irradiance(n).x
            );
        }
    }

    #[test]
    fn prefiltering_keeps_the_mean_and_roughness_blurs() {
        let s = sky();
        let e = Environment::from_radiance(&|d| s.radiance(d)).unwrap();
        let dirs = source_dirs();
        let mean_src: Vec3 = dirs.iter().map(|d| s.radiance(*d)).sum::<Vec3>() / dirs.len() as f32;
        for r in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let mean: Vec3 =
                dirs.iter().map(|d| e.specular(*d, r)).sum::<Vec3>() / dirs.len() as f32;
            assert!(
                close(mean, mean_src, 0.08),
                "roughness {r}: {mean:?} vs {mean_src:?}"
            );
        }
        // The sun is a peak at roughness 0 and spreads out at roughness 1.
        let at_sun = |r: f32| e.specular(s.sun_dir, r).x;
        assert!(at_sun(0.0) > at_sun(0.5) && at_sun(0.5) > at_sun(1.0));
        // Roughness 0 follows the radiance away from the sun within texel quantisation.
        let d = Vec3::new(-0.5, 0.6, 0.2).normalize();
        assert!(close(e.specular(d, 0.0), s.radiance(d), 0.06));
        // Diffuse never goes negative even with a bright sun.
        assert!(e.irradiance(Vec3::NEG_Y).min_element() >= 0.0);
        assert!(e.irradiance(Vec3::Y).x > e.irradiance(Vec3::NEG_Y).x);
    }

    #[test]
    fn equirect_matches_a_constant_and_a_half_bright_image() {
        let e = Environment::from_equirect(8, 4, &vec![0.4; 8 * 4 * 3]).unwrap();
        assert!(close(e.irradiance(Vec3::Z), Vec3::splat(0.4), 2e-3));
        // Top half bright, bottom half dark: up is brighter than down.
        let mut img = vec![0.0f32; 16 * 8 * 3];
        for y in 0..4 {
            for x in 0..16 {
                img[(y * 16 + x) * 3..][..3].copy_from_slice(&[1.0, 1.0, 1.0]);
            }
        }
        let e = Environment::from_equirect(16, 8, &img).unwrap();
        assert!(e.irradiance(Vec3::Y).x > 0.85 && e.irradiance(Vec3::NEG_Y).x < 0.15);
        assert!(e.specular(Vec3::Y, 0.0).x > 0.99 && e.specular(Vec3::NEG_Y, 0.0).x < 0.01);
        assert!(Environment::from_equirect(0, 4, &[]).is_err());
        assert!(Environment::from_equirect(2, 2, &[0.0; 5]).is_err());
        assert!(Environment::from_equirect(1, 1, &[f32::NAN, 0.0, 0.0]).is_err());
    }

    #[test]
    fn building_is_deterministic_and_the_gpu_words_have_the_stated_size() {
        let s = sky();
        let a = Environment::from_radiance(&|d| s.radiance(d)).unwrap();
        let b = Environment::from_radiance(&|d| s.radiance(d)).unwrap();
        assert_eq!(a.gpu_words(), b.gpu_words());
        assert_ne!(a.id(), b.id());
        assert_eq!(a.gpu_words().len(), IBL_WORDS);
        assert_eq!(
            IBL_LEVEL_RES
                .iter()
                .map(|n| (n * n) as usize)
                .sum::<usize>(),
            IBL_TEXELS
        );
        assert!(Environment::from_radiance(&|_| Vec3::NEG_ONE).is_err());
        let settings = IblSettings {
            enabled: true,
            intensity: 0.0,
        };
        assert!(IblFrame::of(&std::sync::Arc::new(a), &settings).is_err());
    }
}
