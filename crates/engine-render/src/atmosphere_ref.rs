//! CPU reference of the precomputed atmosphere tables (ADR-0042, ATM-02): the same quadrature as
//! the GPU kernels (`shaders/atmo_trans_cs.wgsl`, `atmo_ms_cs.wgsl`, `atmo_skyview_cs.wgsl`) so
//! the parity tests compare like with like, and the lighting helper that turns an atmosphere and
//! a sun elevation into a directional light colour and an ambient colour.
//!
//! Lengths are kilometres and coefficients per kilometre, like the shaders. Tables are row-major
//! `[r, g, b, 1]` texels; texel `(x, y)` of a `w x h` table sits at `y * w + x`.

use std::f32::consts::PI;

use glam::Vec3;

use crate::atmosphere::{
    AtmosphereSettings, MULTISCATTER_SIZE, TRANSMITTANCE_SIZE, distance_to_top, medium,
    transmittance_params, transmittance_to_top, transmittance_uv,
};

/// Texels of the sky-view table: azimuth from the sun (0 to pi) by view zenith.
pub const SKYVIEW_SIZE: (u32, u32) = (96, 48);
/// Midpoint steps of the transmittance integral.
pub const TRANS_STEPS: u32 = 40;
/// Directions per axis and steps per direction of the multiple-scattering and irradiance tables.
pub const MS_DIRS: u32 = 8;
/// Steps along each multiple-scattering direction.
pub const MS_STEPS: u32 = 20;
/// Steps along each irradiance direction.
pub const IRR_STEPS: u32 = 16;
/// Steps along each sky-view ray.
pub const SKYVIEW_STEPS: u32 = 32;

fn v3(a: [f32; 3]) -> Vec3 {
    Vec3::from_array(a)
}

fn radii(a: &AtmosphereSettings) -> (f32, f32) {
    let bot = a.planet_radius_m / 1000.0;
    (bot, bot + a.atmosphere_height_m / 1000.0)
}

/// Distance to the ground sphere along a ray from radius `r`, or -1 when it does not hit.
pub fn distance_to_ground(bot: f32, r: f32, mu: f32) -> f32 {
    let disc = r * r * (mu * mu - 1.0) + bot * bot;
    if mu < 0.0 && disc >= 0.0 {
        -r * mu - disc.sqrt()
    } else {
        -1.0
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Fraction of the sun's disc above the horizon at radius `r` (km) for a sun at zenith cosine
/// `mu_s`: the planet's own shadow (reference of the shader's `sun_visibility`).
pub fn sun_visibility(a: &AtmosphereSettings, r: f32, mu_s: f32) -> f32 {
    let (bot, _) = radii(a);
    let sh = bot / r.max(bot);
    let cos_h = -(1.0 - sh * sh).max(0.0).sqrt();
    let delta = (a.sun_angular_radius * sh).max(1.0e-4);
    smoothstep(cos_h - delta, cos_h + delta, mu_s)
}

fn texel(t: &[[f32; 4]], w: u32, x: u32, y: u32) -> Vec3 {
    let p = t[(y * w + x) as usize];
    Vec3::new(p[0], p[1], p[2])
}

/// Bilinear fetch at fractional texel coordinates (clamped), like the sampler of the sky pass.
fn bilinear(t: &[[f32; 4]], w: u32, h: u32, fx: f32, fy: f32) -> Vec3 {
    let fx = fx.clamp(0.0, (w - 1) as f32);
    let fy = fy.clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let top = texel(t, w, x0, y0).lerp(texel(t, w, x1, y0), tx);
    let bottom = texel(t, w, x0, y1).lerp(texel(t, w, x1, y1), tx);
    top.lerp(bottom, ty)
}

/// Transmittance table (rgb) over (view zenith, radius).
pub fn transmittance_table(a: &AtmosphereSettings) -> Vec<[f32; 4]> {
    let (bot, top) = radii(a);
    let (w, h) = TRANSMITTANCE_SIZE;
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let (r, mu) = transmittance_params(
                bot,
                top,
                x as f32 / (w - 1) as f32,
                y as f32 / (h - 1) as f32,
            );
            let t = transmittance_to_top(a, r, mu, TRANS_STEPS);
            out.push([t[0], t[1], t[2], 1.0]);
        }
    }
    out
}

/// Transmittance to the top of the atmosphere from radius `r` km along zenith cosine `mu`, read
/// from `table` (bilinear, the shader's `trans_lookup`).
pub fn transmittance_lookup(a: &AtmosphereSettings, table: &[[f32; 4]], r: f32, mu: f32) -> Vec3 {
    let (bot, top) = radii(a);
    let (w, h) = TRANSMITTANCE_SIZE;
    let (x_mu, x_r) = transmittance_uv(bot, top, r.clamp(bot, top), mu.clamp(-1.0, 1.0));
    bilinear(table, w, h, x_mu * (w - 1) as f32, x_r * (h - 1) as f32)
}

/// Multiple-scattering table lookup by sun zenith cosine and radius (the shader's `ms_lookup`).
pub fn ms_lookup(a: &AtmosphereSettings, table: &[[f32; 4]], mu_s: f32, r: f32) -> Vec3 {
    let (bot, top) = radii(a);
    let (w, h) = MULTISCATTER_SIZE;
    let u = (mu_s * 0.5 + 0.5).clamp(0.0, 1.0);
    let v = ((r.clamp(bot, top) - bot) / (top - bot)).clamp(0.0, 1.0);
    bilinear(table, w, h, u * (w - 1) as f32, v * (h - 1) as f32)
}

fn ms_axes(a: &AtmosphereSettings, x: u32, y: u32) -> (f32, f32) {
    let (bot, top) = radii(a);
    let (w, h) = MULTISCATTER_SIZE;
    let mu_s = (x as f32 / (w - 1) as f32 * 2.0 - 1.0).clamp(-1.0, 1.0);
    let r = bot + (y as f32 / (h - 1) as f32) * (top - bot);
    (mu_s, r)
}

/// Multiple-scattering table (Hillaire 2020): the radiance of the higher orders per unit scattering
/// coefficient for a point at radius r and sun zenith cosine mu_s, for a sun of unit irradiance.
pub fn multiscatter_table(a: &AtmosphereSettings, trans: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let (bot, _) = radii(a);
    let (w, h) = MULTISCATTER_SIZE;
    let albedo = v3(a.ground_albedo);
    let n = MS_DIRS;
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let (mu_s, r) = ms_axes(a, x, y);
            let sun = Vec3::new((1.0 - mu_s * mu_s).max(0.0).sqrt(), mu_s, 0.0);
            let p0 = Vec3::new(0.0, r, 0.0);
            let (mut l2, mut fms) = (Vec3::ZERO, Vec3::ZERO);
            for ia in 0..n {
                for ib in 0..n {
                    let cz = 1.0 - 2.0 * (ia as f32 + 0.5) / n as f32;
                    let sz = (1.0 - cz * cz).max(0.0).sqrt();
                    let ph = 2.0 * PI * (ib as f32 + 0.5) / n as f32;
                    let dir = Vec3::new(sz * ph.cos(), cz, sz * ph.sin());
                    let gd = distance_to_ground(bot, r, cz);
                    let tmax = if gd > 0.0 {
                        gd
                    } else {
                        distance_to_top(r, cz, radii(a).1)
                    };
                    let ds = tmax / MS_STEPS as f32;
                    let (mut thr, mut ls, mut fm) = (Vec3::ONE, Vec3::ZERO, Vec3::ZERO);
                    for s in 0..MS_STEPS {
                        let p = p0 + dir * ((s as f32 + 0.5) * ds);
                        let rs = p.length();
                        let (ext, sr, sm) = medium(a, rs - bot);
                        let scat = v3(sr) + Vec3::splat(sm);
                        let ext = v3(ext);
                        let step_t = (-ext * ds).exp();
                        let mus = p.dot(sun) / rs;
                        let tsun =
                            transmittance_lookup(a, trans, rs, mus) * sun_visibility(a, rs, mus);
                        let integ = (Vec3::ONE - step_t) / ext.max(Vec3::splat(1.0e-9));
                        ls += thr * tsun * scat * (1.0 / (4.0 * PI)) * integ;
                        fm += thr * scat * integ;
                        thr *= step_t;
                    }
                    if gd > 0.0 {
                        let pg = p0 + dir * gd;
                        let mug = pg.dot(sun) / pg.length();
                        let tsun =
                            transmittance_lookup(a, trans, bot, mug) * sun_visibility(a, bot, mug);
                        ls += thr * tsun * mug.max(0.0) * albedo / PI;
                    }
                    l2 += ls;
                    fms += fm;
                }
            }
            let count = (n * n) as f32;
            let psi = (l2 / count) / (Vec3::ONE - (fms / count).min(Vec3::splat(0.99)));
            out.push([psi.x, psi.y, psi.z, 1.0]);
        }
    }
    out
}

fn rayleigh_phase(c: f32) -> f32 {
    3.0 / (16.0 * PI) * (1.0 + c * c)
}

fn mie_phase(c: f32, g: f32) -> f32 {
    let g2 = g * g;
    let k = 3.0 / (8.0 * PI) * (1.0 - g2) / (2.0 + g2);
    k * (1.0 + c * c) / (1.0 + g2 - 2.0 * g * c).max(1.0e-4).powf(1.5)
}

/// Sky irradiance on a horizontal plane per unit sun irradiance, for radius `r` and sun zenith
/// cosine `mu_s` (reference of the shader's irradiance table, single scattering plus the
/// multiple-scattering term, cosine-weighted).
pub fn sky_irradiance(
    a: &AtmosphereSettings,
    trans: &[[f32; 4]],
    ms: &[[f32; 4]],
    mu_s: f32,
    r: f32,
) -> Vec3 {
    let (bot, top) = radii(a);
    let sun = Vec3::new((1.0 - mu_s * mu_s).max(0.0).sqrt(), mu_s, 0.0);
    let p0 = Vec3::new(0.0, r, 0.0);
    let n = MS_DIRS;
    let mut acc = Vec3::ZERO;
    for ia in 0..n {
        for ib in 0..n {
            let cz = ((ia as f32 + 0.5) / n as f32).sqrt();
            let sz = (1.0 - cz * cz).max(0.0).sqrt();
            let ph = 2.0 * PI * (ib as f32 + 0.5) / n as f32;
            let dir = Vec3::new(sz * ph.cos(), cz, sz * ph.sin());
            let len = distance_to_top(r, cz, top);
            let cos_vs = dir.dot(sun);
            let (ph_r, ph_m) = (rayleigh_phase(cos_vs), mie_phase(cos_vs, a.mie_g));
            let (mut thr, mut ls) = (Vec3::ONE, Vec3::ZERO);
            for s in 0..IRR_STEPS {
                let y0 = s as f32 / IRR_STEPS as f32;
                let y1 = (s + 1) as f32 / IRR_STEPS as f32;
                let (ta, tb) = (len * y0 * y0, len * y1 * y1);
                let ds = tb - ta;
                let p = p0 + dir * (0.5 * (ta + tb));
                let rs = p.length();
                let (ext, sr, sm) = medium(a, rs - bot);
                let (ext, sr) = (v3(ext), v3(sr));
                let step_t = (-ext * ds).exp();
                let mus = p.dot(sun) / rs;
                let tsun = transmittance_lookup(a, trans, rs, mus) * sun_visibility(a, rs, mus);
                let sc = tsun * (sr * ph_r + Vec3::splat(sm * ph_m))
                    + ms_lookup(a, ms, mus, rs) * (sr + Vec3::splat(sm));
                let integ = (Vec3::ONE - step_t) / ext.max(Vec3::splat(1.0e-9));
                ls += thr * sc * integ;
                thr *= step_t;
            }
            acc += ls;
        }
    }
    acc * (PI / (n * n) as f32)
}

/// View zenith cosine of sky-view row `y`: squared around the horizon so the rows concentrate there.
pub fn skyview_mu(y: u32) -> f32 {
    let s = 1.0 - 2.0 * y as f32 / (SKYVIEW_SIZE.1 - 1) as f32;
    s * s.abs()
}

/// Sky-view table (sky radiance per unit sun irradiance, single plus multiple scattering, no
/// ground) for a camera at radius `r` km and a sun at zenith cosine `mu_s`: column = azimuth from
/// the sun 0..pi, row = [`skyview_mu`].
pub fn skyview_table(
    a: &AtmosphereSettings,
    trans: &[[f32; 4]],
    ms: &[[f32; 4]],
    r: f32,
    mu_s: f32,
) -> Vec<[f32; 4]> {
    let (bot, top) = radii(a);
    let (w, h) = SKYVIEW_SIZE;
    let sun = Vec3::new((1.0 - mu_s * mu_s).max(0.0).sqrt(), mu_s, 0.0);
    let p0 = Vec3::new(0.0, r, 0.0);
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let mu = skyview_mu(y);
        let sin_t = (1.0 - mu * mu).max(0.0).sqrt();
        for x in 0..w {
            let phi = x as f32 / (w - 1) as f32 * PI;
            let dir = Vec3::new(sin_t * phi.cos(), mu, sin_t * phi.sin());
            let gd = distance_to_ground(bot, r, mu);
            let tmax = if gd > 0.0 {
                gd
            } else {
                distance_to_top(r, mu, top)
            };
            let ds = tmax / SKYVIEW_STEPS as f32;
            let cos_vs = dir.dot(sun);
            let (ph_r, ph_m) = (rayleigh_phase(cos_vs), mie_phase(cos_vs, a.mie_g));
            let (mut thr, mut ls) = (Vec3::ONE, Vec3::ZERO);
            for s in 0..SKYVIEW_STEPS {
                let p = p0 + dir * ((s as f32 + 0.5) * ds);
                let rs = p.length();
                let (ext, sr, sm) = medium(a, rs - bot);
                let (ext, sr) = (v3(ext), v3(sr));
                let step_t = (-ext * ds).exp();
                let mus = p.dot(sun) / rs;
                let tsun = transmittance_lookup(a, trans, rs, mus) * sun_visibility(a, rs, mus);
                let sc = tsun * (sr * ph_r + Vec3::splat(sm * ph_m))
                    + ms_lookup(a, ms, mus, rs) * (sr + Vec3::splat(sm));
                let integ = (Vec3::ONE - step_t) / ext.max(Vec3::splat(1.0e-9));
                ls += thr * sc * integ;
                thr *= step_t;
            }
            out.push([ls.x, ls.y, ls.z, 1.0]);
        }
    }
    out
}

/// The sun as a light at the ground for a time-of-day sun (ADR-0042): the direct colour is the
/// transmittance to the top times the planet's shadow, the ambient is the sky irradiance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunLight {
    /// Directional light colour in the lit shader's units (a white surface facing the sun reads
    /// this colour).
    pub color: [f32; 3],
    /// Ambient colour from the sky (a white surface reads this colour).
    pub ambient: [f32; 3],
}

/// The transmittance and multiple-scattering tables of an atmosphere on the CPU.
#[derive(Debug, Clone)]
pub struct AtmosphereTables {
    /// Transmittance table.
    pub trans: Vec<[f32; 4]>,
    /// Multiple-scattering table.
    pub ms: Vec<[f32; 4]>,
}

impl AtmosphereTables {
    /// Build both tables (about a second in a debug build).
    pub fn build(a: &AtmosphereSettings) -> Self {
        let trans = transmittance_table(a);
        let ms = multiscatter_table(a, &trans);
        Self { trans, ms }
    }

    /// Sun light for a camera `height_m` above the ground with "up" opposite the planet centre.
    pub fn sun_light(&self, a: &AtmosphereSettings, height_m: f32) -> SunLight {
        let (bot, _) = radii(a);
        let r = bot + height_m / 1000.0;
        let up = -v3(a.planet_center).normalize_or(Vec3::Y);
        let mu_s = v3(a.sun_direction).normalize_or(Vec3::Y).dot(up);
        let vis = sun_visibility(a, r, mu_s);
        let direct = transmittance_lookup(a, &self.trans, r, mu_s) * vis * (a.sun_irradiance / PI);
        let sky = sky_irradiance(a, &self.trans, &self.ms, mu_s, r) * (a.sun_irradiance / PI);
        SunLight {
            color: direct.to_array(),
            ambient: sky.to_array(),
        }
    }
}

impl AtmosphereSettings {
    /// An atmosphere for a scene standing on a ground plane: the planet centre is placed
    /// `planet_radius + camera_height` below the camera along -Y (up is +Y) and the sun at
    /// `elevation` radians above the horizon toward `azimuth` (0 = +X, towards +Z).
    pub fn ground_scene(elevation: f32, azimuth: f32, camera_height_m: f32) -> Self {
        let base = Self::earth_like();
        Self {
            planet_center: [0.0, -(base.planet_radius_m + camera_height_m), 0.0],
            sun_direction: [
                elevation.cos() * azimuth.cos(),
                elevation.sin(),
                elevation.cos() * azimuth.sin(),
            ],
            ..base
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn earth() -> AtmosphereSettings {
        AtmosphereSettings::earth_like()
    }

    #[test]
    fn the_transmittance_table_matches_the_direct_integral_and_its_lookup() {
        let a = earth();
        let t = transmittance_table(&a);
        assert_eq!(
            t.len(),
            (TRANSMITTANCE_SIZE.0 * TRANSMITTANCE_SIZE.1) as usize
        );
        let (bot, _) = radii(&a);
        // Interior lookups agree with the direct 200-step integral within table interpolation.
        for mu in [0.9, 0.5, 0.2] {
            let l = transmittance_lookup(&a, &t, bot + 0.5, mu);
            let d = transmittance_to_top(&a, bot + 0.5, mu, 200);
            for k in 0..3 {
                assert!((l[k] - d[k]).abs() < 0.01, "{mu} {k}: {l} vs {d:?}");
            }
        }
    }

    #[test]
    fn multiple_scattering_adds_light_and_the_sky_is_blue() {
        let a = earth();
        let tabs = AtmosphereTables::build(&a);
        let (bot, _) = radii(&a);
        let psi = ms_lookup(&a, &tabs.ms, 0.8, bot + 0.1);
        assert!(psi.min_element() > 0.0 && psi.max_element() < 1.0, "{psi}");
        // Sky irradiance on the ground at noon: blue over red, and a fraction of the direct sun.
        let e = sky_irradiance(&a, &tabs.trans, &tabs.ms, 0.9, bot + 0.001);
        assert!(e.z > e.x && e.x > 0.0, "{e}");
        assert!(e.max_element() < 0.5, "{e}");
        // The sky-view zenith is bluer than a ray towards the sun's side at the horizon is dark.
        let sv = skyview_table(&a, &tabs.trans, &tabs.ms, bot + 0.001, 0.9);
        let zenith = sv[0];
        assert!(zenith[2] > zenith[0] && zenith[0] > 0.0, "{zenith:?}");
    }

    #[test]
    fn the_sun_reddens_towards_the_horizon_and_the_planet_shadow_darkens_the_ambient() {
        let tabs = AtmosphereTables::build(&earth());
        let light = |elev_deg: f32| {
            let a = AtmosphereSettings::ground_scene(elev_deg.to_radians(), 0.0, 1.7);
            tabs.sun_light(&a, 1.7)
        };
        let noon = light(60.0);
        let low = light(3.0);
        let night = light(-15.0);
        assert!(noon.color[2] / noon.color[0] > 0.7, "{noon:?}");
        let red_over_blue = low.color[0] / low.color[2].max(1.0e-6);
        assert!(
            red_over_blue > 2.5 * noon.color[0] / noon.color[2],
            "{low:?}"
        );
        assert!(low.color[0] < noon.color[0], "dimmer near the horizon");
        // In the planet's shadow the sun is gone and the sky light is a small part of noon's.
        assert_eq!(night.color, [0.0; 3]);
        assert!(
            night.ambient[2] < noon.ambient[2] * 0.05,
            "{night:?} {noon:?}"
        );
    }
}
