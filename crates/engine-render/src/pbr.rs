//! Physically based surface shading of the lit path (Phase 64, ADR-0080): the CPU reference of the
//! `lit_textured.wgsl` PBR branch. GGX specular with height-correlated Smith visibility, Schlick
//! Fresnel, a clear-coat lobe, ambient diffuse and a hemispheric environment reflection.
//!
//! Radiometric convention of the lit shader: a surface of albedo `a` lit by colour `c` at cosine
//! `n.l` returns `a * c * n.l` (the `1/pi` of Lambert and the `pi` of the light cancel). The
//! specular lobes use the same convention, so `D` appears without its `1/pi`. Everything here is
//! `+ - * /` and `sqrt` in `f32`; the shader does the same arithmetic.

use glam::Vec3;

/// Environment factor of a reflected direction pointing straight down.
pub const ENV_GROUND: f32 = 0.5;
/// Environment factor of a reflected direction pointing straight up.
pub const ENV_SKY: f32 = 1.5;

/// Surface description of one shaded point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PbrSurface {
    /// Linear base colour (diffuse albedo of a dielectric, `F0` of a metal).
    pub albedo: Vec3,
    /// Perceptual roughness in `[0, 1]` (clamped to `[0.045, 1]` by the lobes).
    pub roughness: f32,
    /// Metallic factor in `[0, 1]`.
    pub metallic: f32,
    /// Strength of the clear-coat layer in `[0, 1]` (0 = none).
    pub clearcoat: f32,
    /// Perceptual roughness of the clear-coat layer.
    pub clearcoat_roughness: f32,
    /// Dielectric reflectance (`F0 = 0.16 r^2`, 0.5 gives the usual 4 percent).
    pub reflectance: f32,
    /// Baked ambient occlusion in `[0, 1]` (1 = open).
    pub occlusion: f32,
}

impl Default for PbrSurface {
    fn default() -> Self {
        Self {
            albedo: Vec3::ONE,
            roughness: 0.5,
            metallic: 0.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.1,
            reflectance: 0.5,
            occlusion: 1.0,
        }
    }
}

fn pow5(x: f32) -> f32 {
    let x2 = x * x;
    x2 * x2 * x
}

fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Lowest roughness the lobes use (a perfect mirror lobe would be a delta).
pub const MIN_ROUGHNESS: f32 = 0.045;

fn lobe_alpha(roughness: f32) -> f32 {
    let r = roughness.clamp(MIN_ROUGHNESS, 1.0);
    r * r
}

/// GGX distribution without its `1/pi` (see the module note).
fn ggx(ndh: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = ndh * ndh * (a2 - 1.0) + 1.0;
    a2 / (d * d)
}

/// Height-correlated Smith visibility `G / (4 n.l n.v)`.
fn smith_visibility(ndl: f32, ndv: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = ndl * (ndv * ndv * (1.0 - a2) + a2).sqrt();
    let gl = ndv * (ndl * ndl * (1.0 - a2) + a2).sqrt();
    0.5 / (gv + gl).max(1.0e-6)
}

fn dielectric_f0(reflectance: f32) -> f32 {
    0.16 * reflectance * reflectance
}

fn base_f0(s: &PbrSurface) -> Vec3 {
    let d = dielectric_f0(s.reflectance);
    Vec3::splat(d * (1.0 - s.metallic)) + s.albedo * s.metallic
}

/// Diffuse colour: the albedo of the non-metal part.
fn diffuse_colour(s: &PbrSurface) -> Vec3 {
    s.albedo * (1.0 - s.metallic)
}

const COAT_F0: f32 = 0.04;

/// Share of the base layer that survives the clear coat for a view cosine `ndv`.
#[must_use]
pub fn coat_transmission(s: &PbrSurface, ndv: f32) -> f32 {
    1.0 - s.clearcoat * (COAT_F0 + (1.0 - COAT_F0) * pow5(1.0 - saturate(ndv)))
}

/// One light's response of the base layer and the coat, both already multiplied by `n.l`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PbrLight {
    /// Diffuse factor to multiply by `diffuse_colour` and the light colour: `n.l`.
    pub diffuse: f32,
    /// Specular reflectance of the base layer (per channel, includes `n.l`).
    pub specular: Vec3,
    /// Specular reflectance of the clear coat (includes `n.l` and the coat strength).
    pub coat: f32,
}

/// Response to a light from direction `l` (unit, towards the light) seen from direction `v`
/// (unit, towards the viewer) on a surface of unit normal `n`. The caller multiplies by the
/// light's colour, attenuation and visibility.
#[must_use]
pub fn pbr_light(s: &PbrSurface, n: Vec3, v: Vec3, l: Vec3) -> PbrLight {
    let ndl = n.dot(l);
    if ndl <= 0.0 {
        return PbrLight {
            diffuse: 0.0,
            specular: Vec3::ZERO,
            coat: 0.0,
        };
    }
    let ndv = n.dot(v).max(1.0e-4);
    let h = (v + l).normalize();
    let ndh = saturate(n.dot(h));
    let vdh = saturate(v.dot(h));
    let alpha = lobe_alpha(s.roughness);
    let f0 = base_f0(s);
    let f = f0 + (Vec3::ONE - f0) * pow5(1.0 - vdh);
    let spec = f * (ggx(ndh, alpha) * smith_visibility(ndl, ndv, alpha) * ndl);
    let coat = if s.clearcoat > 0.0 {
        let ac = lobe_alpha(s.clearcoat_roughness);
        let fc = COAT_F0 + (1.0 - COAT_F0) * pow5(1.0 - vdh);
        // Kelemen visibility of the coat: 0.25 / (v.h)^2.
        s.clearcoat * fc * ggx(ndh, ac) * (0.25 / (vdh * vdh).max(1.0e-4)) * ndl
    } else {
        0.0
    };
    PbrLight {
        diffuse: ndl,
        specular: spec,
        coat,
    }
}

/// Radiance of the environment in direction `dir`: a bright sky and a dim ground around `ambient`.
#[must_use]
pub fn environment(ambient: Vec3, dir: Vec3) -> Vec3 {
    ambient * (ENV_GROUND + (ENV_SKY - ENV_GROUND) * (0.5 + 0.5 * dir.y))
}

/// Fresnel of the environment term with a roughness-limited rim.
fn env_fresnel(f0: Vec3, roughness: f32, ndv: f32) -> Vec3 {
    let top = Vec3::splat(1.0 - roughness).max(f0);
    f0 + (top - f0) * pow5(1.0 - saturate(ndv))
}

/// Complete reference shading: base layer lit by `lights` (direction to the light, radiance
/// already scaled by attenuation and visibility) plus the hemispheric `ambient`, under the clear
/// coat.
#[must_use]
pub fn pbr_shade(s: &PbrSurface, n: Vec3, v: Vec3, lights: &[(Vec3, Vec3)], ambient: Vec3) -> Vec3 {
    let r = (n * (2.0 * n.dot(v)) - v).normalize();
    let env = environment(ambient, r);
    shade_with(s, n, v, lights, ambient, env, env)
}

/// Like [`pbr_shade`] with the ambient light taken from an image-based [`crate::Environment`]
/// (ADR-0101): diffuse from its irradiance at `n`, the base reflection from its specular map at the
/// surface roughness and the coat reflection at the coat roughness, all scaled by `intensity`.
#[must_use]
pub fn pbr_shade_ibl(
    s: &PbrSurface,
    n: Vec3,
    v: Vec3,
    lights: &[(Vec3, Vec3)],
    env: &crate::Environment,
    intensity: f32,
) -> Vec3 {
    let r = (n * (2.0 * n.dot(v)) - v).normalize();
    shade_with(
        s,
        n,
        v,
        lights,
        env.irradiance(n) * intensity,
        env.specular(r, s.roughness) * intensity,
        env.specular(r, s.clearcoat_roughness) * intensity,
    )
}

fn shade_with(
    s: &PbrSurface,
    n: Vec3,
    v: Vec3,
    lights: &[(Vec3, Vec3)],
    ambient: Vec3,
    env: Vec3,
    env_coat: Vec3,
) -> Vec3 {
    let ndv = n.dot(v).max(1.0e-4);
    let mut irradiance = Vec3::ZERO;
    let mut spec = Vec3::ZERO;
    let mut coat = Vec3::ZERO;
    for &(l, radiance) in lights {
        let t = pbr_light(s, n, v, l);
        irradiance += radiance * t.diffuse;
        spec += radiance * t.specular;
        coat += radiance * t.coat;
    }
    let f0 = base_f0(s);
    let spec_occlusion = s.occlusion;
    let env_spec = env * env_fresnel(f0, s.roughness, ndv) * spec_occlusion;
    let base = diffuse_colour(s) * (irradiance + ambient * s.occlusion) + spec + env_spec;
    let mut out = base * coat_transmission(s, ndv) + coat;
    if s.clearcoat > 0.0 {
        let fc = COAT_F0 + (1.0 - COAT_F0) * pow5(1.0 - saturate(ndv));
        out += env_coat * (s.clearcoat * fc * spec_occlusion);
    }
    out
}

/// One RGBA8 map of a [`PbrMaterialDesc`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PbrMap<'a> {
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba8: &'a [u8],
}

/// A surface material for the lit path: the sampled base colour (sRGB), an optional tangent-space
/// normal map and an optional occlusion-roughness-metallic map (both linear), and the factors.
///
/// Normal map: RGB = `n * 0.5 + 0.5`, +Y is the direction of decreasing `v` (glTF). Occlusion map:
/// R = occlusion, G = roughness, B = metallic (glTF packing); the factors multiply the map.
/// Every map gets a mip chain and is sampled trilinearly with 8x anisotropy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PbrMaterialDesc<'a> {
    /// Debug label.
    pub label: &'static str,
    /// Base colour map (sRGB, any size).
    pub base: PbrMap<'a>,
    /// Tangent-space normal map.
    pub normal: Option<PbrMap<'a>>,
    /// Occlusion (R), roughness (G), metallic (B) map.
    pub orm: Option<PbrMap<'a>>,
    /// Roughness factor (multiplies the map's G).
    pub roughness: f32,
    /// Metallic factor (multiplies the map's B).
    pub metallic: f32,
    /// Clear-coat strength.
    pub clearcoat: f32,
    /// Clear-coat perceptual roughness.
    pub clearcoat_roughness: f32,
    /// Dielectric reflectance (0.5 = 4 percent).
    pub reflectance: f32,
    /// Scale of the normal map's tilt (1 = as authored, 0 = flat).
    pub normal_strength: f32,
    /// Strength of the occlusion map (0 ignores it).
    pub occlusion_strength: f32,
    /// Linear emissive radiance added to the lit colour (`>= 0`; glTF emissive factor times
    /// `KHR_materials_emissive_strength`). The CPU twin adds it to `pbr_shade`'s result.
    pub emissive: [f32; 3],
    /// Alpha-test threshold (glTF `MASK`): a fragment whose base-colour alpha (map times factor) is
    /// below it is discarded; 0 draws every fragment.
    pub alpha_cutoff: f32,
    /// Parallax occlusion depth (v1.23, ADR-0131) in uv units: how far the uv slides across the
    /// surface at a grazing view when the ray goes from the top of the relief to its bottom. 0 is
    /// off. The height map is the alpha channel of `orm` (1 = high, 0 = low); it needs `orm`.
    pub parallax: f32,
    /// Wind sway in metres (v1.30, ADR-0143): the vertex shader moves every vertex of a mesh drawn
    /// with this material downwind by up to about this much while `PostSettings::wind` is set; an
    /// instanced mesh takes it by height above its foot. A negative value is ground cover (v1.31,
    /// ADR-0144): the amplitude is its magnitude and the weight reaches 1 at a third of a metre
    /// instead of 12 m. 0 (the default) never moves a vertex.
    pub sway: f32,
    /// Anti-tiling strength (v1.37, ADR-0150), 0 to 1, 0 (the default) off: the three maps are read
    /// through a hex tiling that gives every patch of the surface its own random offset into the
    /// tile (see [`hex_tile`]), and the albedo is varied by a large-scale mask ([`macro_gain`]) so
    /// a texture that repeats every few metres does not show its period. Costs up to three reads
    /// per map where two patches blend.
    pub anti_tile: f32,
}

/// Layers of the parallax march (the shader's `POM_STEPS` is the same).
pub const POM_STEPS: u32 = 16;
/// Smallest `v.n` the parallax march divides by, so a grazing ray cannot shoot across the map.
pub const POM_MIN_COS: f32 = 0.12;

/// CPU twin of the shader's parallax occlusion mapping: the uv a view ray hits the relief at.
///
/// `view_ts` is the unit direction to the eye in tangent space (x along +u, y along +v, z along the
/// geometric normal), `height(uv)` the map (1 = high) and `depth` the uv units of
/// [`PbrMaterialDesc::parallax`]. The ray steps down [`POM_STEPS`] layers until it is under the
/// surface, then the hit is interpolated between the last two layers (parallax occlusion mapping).
#[must_use]
pub fn parallax_uv(
    height: impl Fn(glam::Vec2) -> f32,
    uv: glam::Vec2,
    view_ts: Vec3,
    depth: f32,
) -> glam::Vec2 {
    let layer = 1.0 / POM_STEPS as f32;
    let delta = -glam::Vec2::new(view_ts.x, view_ts.y) / view_ts.z.max(POM_MIN_COS) * depth * layer;
    let mut cur = uv;
    let mut cur_d = 1.0 - height(cur);
    let mut ray = 0.0_f32;
    if cur_d <= 0.0 {
        return uv;
    }
    for _ in 0..POM_STEPS {
        if ray >= cur_d {
            break;
        }
        cur += delta;
        cur_d = 1.0 - height(cur);
        ray += layer;
    }
    let prev = cur - delta;
    let after = cur_d - ray;
    let before = (1.0 - height(prev)) - (ray - layer);
    let w = after / (after - before).min(-1.0e-6);
    cur + (prev - cur) * w.clamp(0.0, 1.0)
}

/// CPU twin of the shader's alpha test: whether a fragment of `alpha` survives `cutoff` (0 = no
/// test).
#[must_use]
pub fn alpha_test_passes(alpha: f32, cutoff: f32) -> bool {
    cutoff <= 0.0 || alpha >= cutoff
}

/// CPU twin of the shader's back-face handling: the normal a surface is lit with, flipped to face
/// the viewer for a back face of a double-sided material.
#[must_use]
pub fn two_sided_normal(n: Vec3, front_facing: bool) -> Vec3 {
    if front_facing { n } else { -n }
}

impl PbrMaterialDesc<'_> {
    /// Check sizes, data lengths and factor ranges.
    ///
    /// # Errors
    /// `RenderError::InvalidTexture` for a map whose data length is not `w*h*4` or whose size is 0
    /// or above `MAX_TEXTURE_DIMENSION`; `RenderError::InvalidLight` for a non-finite factor.
    pub fn validate(&self) -> Result<(), crate::RenderError> {
        for m in [Some(self.base), self.normal, self.orm]
            .into_iter()
            .flatten()
        {
            if m.width == 0
                || m.height == 0
                || m.width > crate::MAX_TEXTURE_DIMENSION
                || m.height > crate::MAX_TEXTURE_DIMENSION
            {
                return Err(crate::RenderError::InvalidTexture("map size out of range"));
            }
            if m.rgba8.len() != m.width as usize * m.height as usize * 4 {
                return Err(crate::RenderError::InvalidTexture("map data length"));
            }
        }
        let f = [
            self.roughness,
            self.metallic,
            self.clearcoat,
            self.clearcoat_roughness,
            self.reflectance,
            self.normal_strength,
            self.occlusion_strength,
            self.emissive[0],
            self.emissive[1],
            self.emissive[2],
            self.alpha_cutoff,
            self.parallax,
        ];
        // A negative sway is ground cover (v1.31): only a non-finite one is refused.
        if !f.iter().all(|x| x.is_finite() && *x >= 0.0)
            || !self.sway.is_finite()
            || !(0.0..=1.0).contains(&self.anti_tile)
        {
            return Err(crate::RenderError::InvalidLight(
                "pbr factor not finite or negative",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallax_leaves_flat_and_head_on_views_and_slides_pits_away_from_the_eye() {
        use glam::Vec2;
        let uv = Vec2::new(0.4, 0.6);
        let grazing = Vec3::new(0.6, 0.0, 0.8);
        // A map at the top (a flat top), no depth, or a view along the normal: no shift.
        assert_eq!(parallax_uv(|_| 1.0, uv, grazing, 0.1), uv);
        assert_eq!(parallax_uv(|_| 0.0, uv, grazing, 0.0), uv);
        assert!((parallax_uv(|_| 0.0, uv, Vec3::Z, 0.1) - uv).length() < 1.0e-6);
        // A flat pit at the bottom (height 0) seen at tan = 0.75: the ray slides `depth * tan`
        // away from the eye along the tangent.
        let hit = parallax_uv(|_| 0.0, uv, grazing, 0.1);
        assert!(
            (hit - Vec2::new(0.4 - 0.075, 0.6)).length() < 2.0e-3,
            "{hit}"
        );
        // The half-depth floor gives half the slide.
        let half = parallax_uv(|_| 0.5, uv, grazing, 0.1);
        assert!(
            (half - Vec2::new(0.4 - 0.0375, 0.6)).length() < 2.0e-3,
            "{half}"
        );
        // A grazing ray is capped by POM_MIN_COS and stays finite.
        let g = parallax_uv(|_| 0.0, uv, Vec3::new(1.0, 0.0, 0.0), 0.1);
        assert!(g.is_finite() && (g.x - uv.x).abs() <= 0.1 / POM_MIN_COS + 1.0e-3);
    }

    #[test]
    fn alpha_test_and_two_sided_normal() {
        assert!(alpha_test_passes(0.0, 0.0), "no cutoff draws everything");
        assert!(alpha_test_passes(0.5, 0.5) && !alpha_test_passes(0.49, 0.5));
        assert_eq!(two_sided_normal(Vec3::Y, true), Vec3::Y);
        assert_eq!(two_sided_normal(Vec3::Y, false), -Vec3::Y);
    }

    fn frame() -> (Vec3, Vec3) {
        (Vec3::Y, Vec3::new(0.3, 0.8, 0.2).normalize())
    }

    #[test]
    fn a_rough_dielectric_is_lambert_plus_a_small_sheen() {
        let s = PbrSurface {
            albedo: Vec3::new(0.5, 0.4, 0.3),
            roughness: 1.0,
            ..PbrSurface::default()
        };
        let (n, v) = frame();
        let l = Vec3::new(-0.2, 0.9, 0.1).normalize();
        let t = pbr_light(&s, n, v, l);
        assert!((t.diffuse - n.dot(l)).abs() < 1e-6);
        assert!(t.specular.x < 0.1 * t.diffuse, "{:?}", t.specular);
    }

    #[test]
    fn metal_has_no_diffuse_and_tinted_specular() {
        let s = PbrSurface {
            albedo: Vec3::new(1.0, 0.5, 0.1),
            roughness: 0.3,
            metallic: 1.0,
            ..PbrSurface::default()
        };
        let (n, v) = frame();
        let l = (v + Vec3::new(0.05, 0.0, 0.0)).normalize();
        let out = pbr_shade(&s, n, v, &[(l, Vec3::ONE)], Vec3::ZERO);
        assert!(out.x > out.y && out.y > out.z, "{out:?}");
        assert_eq!(diffuse_colour(&s), Vec3::ZERO);
    }

    #[test]
    fn a_lower_roughness_gives_a_brighter_and_narrower_highlight() {
        let (n, v) = (Vec3::Y, Vec3::Y);
        let at = |rough: f32, tilt: f32| {
            let s = PbrSurface {
                roughness: rough,
                ..PbrSurface::default()
            };
            let l = Vec3::new(tilt, 1.0, 0.0).normalize();
            pbr_light(&s, n, v, l).specular.x
        };
        assert!(at(0.1, 0.0) > 10.0 * at(0.6, 0.0));
        assert!(at(0.1, 0.0) > 100.0 * at(0.1, 0.4));
    }

    #[test]
    fn the_clear_coat_adds_a_sharp_lobe_and_dims_the_base() {
        let plain = PbrSurface {
            roughness: 0.8,
            ..PbrSurface::default()
        };
        let coated = PbrSurface {
            clearcoat: 1.0,
            clearcoat_roughness: 0.05,
            ..plain
        };
        let (n, v) = frame();
        let l = Vec3::new(-0.9, 0.5, -0.4).normalize();
        let aligned = pbr_light(&coated, n, v, l);
        assert!(aligned.coat >= 0.0);
        assert!(coat_transmission(&coated, n.dot(v)) < 1.0);
        assert_eq!(coat_transmission(&plain, n.dot(v)), 1.0);
        // The half vector is not on the normal here, so the coat is far weaker than at the peak.
        let peak = pbr_light(&coated, Vec3::Y, Vec3::Y, Vec3::Y).coat;
        assert!(
            peak > 50.0 * aligned.coat.max(1e-6),
            "{peak} {}",
            aligned.coat
        );
    }

    #[test]
    fn nothing_is_lit_from_behind_and_the_result_is_finite() {
        let s = PbrSurface::default();
        let t = pbr_light(&s, Vec3::Y, Vec3::Y, -Vec3::Y);
        assert_eq!(t.diffuse, 0.0);
        let out = pbr_shade(
            &PbrSurface {
                roughness: 0.0,
                clearcoat: 1.0,
                ..s
            },
            Vec3::Y,
            Vec3::Y,
            &[(Vec3::Y, Vec3::splat(3.0))],
            Vec3::splat(0.2),
        );
        assert!(out.is_finite());
    }

    #[test]
    fn the_environment_is_brighter_above_than_below() {
        let a = Vec3::splat(0.3);
        assert!(environment(a, Vec3::Y).x > environment(a, -Vec3::Y).x);
        assert!((environment(a, Vec3::X).x - 0.3).abs() < 1e-6);
    }

    #[test]
    fn a_negative_sway_is_ground_cover_but_a_non_finite_one_is_refused() {
        let rgba = [255u8; 4];
        let desc = |sway: f32| PbrMaterialDesc {
            label: "t",
            base: PbrMap {
                width: 1,
                height: 1,
                rgba8: &rgba,
            },
            normal: None,
            orm: None,
            roughness: 0.5,
            metallic: 0.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.1,
            reflectance: 0.5,
            normal_strength: 1.0,
            occlusion_strength: 1.0,
            emissive: [0.0; 3],
            alpha_cutoff: 0.0,
            parallax: 0.0,
            sway,
            anti_tile: 0.0,
        };
        assert!(desc(-0.1).validate().is_ok() && desc(0.2).validate().is_ok());
        assert!(desc(f32::NAN).validate().is_err() && desc(f32::INFINITY).validate().is_err());
        assert!(
            PbrMaterialDesc {
                roughness: -1.0,
                ..desc(0.0)
            }
            .validate()
            .is_err()
        );
    }
}
