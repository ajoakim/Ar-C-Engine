//! Post-processing settings and the CPU reference of the tone-mapping curves (no GPU types).
//!
//! When an app sets [`PostSettings`] the backend renders the scene into a scene-referred HDR
//! target, composites sky and space where nothing was drawn, adds bloom and tone maps the result
//! to the display. Scene-referred scale: a white Lambertian surface facing the sun reads about
//! 1.0 before exposure (half-float targets top out at 65504, so physical lux are not used).
//!
//! References: Jimenez, SIGGRAPH 2014 Advances in Real-Time Rendering course (13-tap downsample
//! and tent upsample bloom); Narkowicz, "ACES Filmic Tone Mapping Curve" (the fit below).

use glam::Mat4;

use crate::atmosphere::AtmosphereSettings;
use crate::error::RenderError;
use crate::fog::FogSettings;
use crate::grade::GradeSettings;
use crate::taa::TaaSettings;
use crate::water::WaterSettings;

/// Tone-mapping curve applied after exposure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tonemap {
    /// Narkowicz fit of the ACES filmic curve (default).
    #[default]
    Aces,
    /// Extended Reinhard with a white point of 8.
    Reinhard,
    /// Clamp to [0, 1] (no curve).
    Clamp,
    /// Hable (Uncharted 2) filmic curve (Phase 27).
    Filmic,
    /// Khronos PBR Neutral: keeps hue and saturation below a shoulder (Phase 27).
    Neutral,
}

impl Tonemap {
    /// Numeric id used by the shader.
    pub fn id(self) -> u32 {
        match self {
            Tonemap::Aces => 0,
            Tonemap::Reinhard => 1,
            Tonemap::Clamp => 2,
            Tonemap::Filmic => 3,
            Tonemap::Neutral => 4,
        }
    }
}

/// Post-processing configuration for one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct PostSettings {
    /// Exposure in stops (EV); the scene is multiplied by `2^exposure_ev` before the curve.
    pub exposure_ev: f32,
    /// Tone-mapping curve.
    pub tonemap: Tonemap,
    /// Fraction of the blurred bright content added back (0 disables bloom).
    pub bloom_strength: f32,
    /// Saturation of the graded image (1 keeps it).
    pub saturation: f32,
    /// Contrast about mid grey (1 keeps it).
    pub contrast: f32,
    /// Star brightness in space (0 disables the star field).
    pub stars: f32,
    /// Inverse of the camera-relative view-projection matrix (filled by the runtime).
    pub inv_view_proj: Mat4,
    /// Near plane distance of the infinite reverse-Z projection (filled by the runtime).
    pub z_near: f32,
    /// Physically based atmosphere composited over the scene (sky, aerial perspective, limb
    /// glow); `None` leaves black space.
    pub atmosphere: Option<AtmosphereSettings>,
    /// Automatic exposure adaptation (plan 15-05): `None` keeps the fixed `exposure_ev`.
    pub auto_exposure: Option<AutoExposure>,
    /// Scale of the veiling glare around the sun (0 disables the glare passes, 1 is the default
    /// strength). Needs an atmosphere (the sun direction); see [`GlarePsf`].
    pub sun_glare: f32,
    /// Artistic multiplier of the sun disc's angular size (1 is the true size; the disc keeps its
    /// radiance, so larger values only make it wider). The sun's light on surfaces is unchanged.
    pub sun_size: f32,
    /// Faint lens streaks and ghosts driven by the sun (default off).
    pub sun_streaks: bool,
    /// Experimental hardware ray tracing (ADR-0029); `None` is the raster-only result.
    pub ray_tracing: Option<RayTracingSettings>,
    /// Camera movement since the previous frame in metres (world axes), subtracted in f64 and then
    /// cast. Filled by the runtime; apps leave it default. Used to reproject the denoiser history.
    pub camera_motion_m: [f32; 3],
    /// True on the first frame and after a resize: temporal history must not be used. Filled by
    /// the runtime; apps leave it default.
    pub history_reset: bool,
    /// Frame number driving the TAA jitter (filled by the runtime; apps leave it default).
    pub frame_index: u64,
    /// Colour look-up table and vignette applied after tone mapping (default: none; Phase 27).
    pub grade: GradeSettings,
    /// Depth of field after the temporal resolve (`None` = off, the default; v1.21).
    pub dof: Option<crate::dof::DepthOfField>,
    /// Screen-space reflections of the lit image, between the sky and the water (`None` = off, the
    /// default; v1.22). Needs an image-based lighting environment (the sky probe is the fallback
    /// it replaces where a ray hits).
    pub ssr: Option<crate::ssr::ScreenSpaceReflections>,
    /// Screen-space light shafts from the sun, after the fog and the transparent resolve (`None` =
    /// off, the default; v1.22).
    pub shafts: Option<crate::shafts::LightShafts>,
    /// Camera-relative view-projection of this frame (filled by the runtime; apps leave it
    /// default). The reflection march projects with it.
    pub view_proj: Mat4,
    /// Temporal anti-aliasing and the temporal upscaler (`None` = off, the default; Phase 27).
    pub taa: Option<TaaSettings>,
    /// Camera-relative view-projection of the previous frame (filled by the runtime; apps leave
    /// it default). Reprojects the motion vectors of static geometry.
    pub prev_view_proj: Mat4,
    /// Froxel volumetric fog (`None` = off, the default; Phase 28). Needs compute; without it
    /// the fog is skipped.
    pub fog: Option<FogSettings>,
    /// Water plane (`None` = off, the default; Phase 87). Needs the HDR chain: without `post`
    /// nothing is drawn.
    pub water: Option<WaterSettings>,
    /// Wind for the vertex sway of materials with `PbrMaterialDesc::sway` above 0 (`None` = off,
    /// the default; v1.30, ADR-0143).
    pub wind: Option<crate::wind::WindSettings>,
}

/// Veiling glare of a bright point source (here the sun) as a sum of blur levels of the HDR scene.
///
/// The point-spread function of a lens or an eye has a sharp core and a wide soft halo whose
/// radial density falls roughly as a power law `theta^-p` with `p` about 3 (Spencer, Shirley,
/// Zimmerman and Greenberg, "Physically-based glare effects for digital images", SIGGRAPH 1995).
/// A pyramid of blurs, each half the resolution of the previous, carries the energy of an annulus
/// `[r, 2r]` of such a PSF in level `k` with weight `2^((2 - p) k)`, so with `p = 3` every level
/// holds half the energy of the one before it. The weights are normalised so that together the
/// levels hold `total` of the glare source level (the rest is the sharp core, drawn by the scene
/// itself). The source level saturates logarithmically with the exposed luminance (see
/// `fs_glare_src` in `post.wgsl`), so it is a perceptual, not a radiometric, quantity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlarePsf {
    /// Exponent `p` of the power-law tail.
    pub tail: f32,
    /// Fraction of the source energy that goes into the glare (before the user's scale).
    pub total: f32,
}

impl GlarePsf {
    /// Most levels of the glare pyramid.
    pub const MAX_LEVELS: usize = 6;

    /// Default shape: tail exponent 2.5 (a little flatter than the measured 3, which makes the halo
    /// wide enough to read at screen sizes), 0.18 of the source level in the glare.
    pub fn standard() -> Self {
        Self {
            tail: 2.5,
            total: 0.18,
        }
    }

    /// Energy weight of each of `levels` (1 to [`Self::MAX_LEVELS`]) pyramid levels, scaled by
    /// `scale`; unused entries are 0. Strictly decreasing, summing to `total * scale`.
    pub fn level_weights(&self, levels: usize, scale: f32) -> [f32; Self::MAX_LEVELS] {
        let n = levels.clamp(1, Self::MAX_LEVELS);
        let mut w = [0.0_f32; Self::MAX_LEVELS];
        let mut sum = 0.0;
        for (k, v) in w.iter_mut().enumerate().take(n) {
            *v = ((2.0 - self.tail) * k as f32).exp2();
            sum += *v;
        }
        let norm = self.total * scale.max(0.0) / sum;
        for v in &mut w {
            *v *= norm;
        }
        w
    }
}

impl Default for GlarePsf {
    fn default() -> Self {
        Self::standard()
    }
}

/// Mean luminance of the auto exposure metering grid as the shader computes it (CPU mirror of
/// `fs_lum`): each sample's luminance is clamped to 4 so a very bright pixel such as the sun disc
/// cannot pull the exposure down, black samples are ignored and the centre counts more. Returns
/// `None` when too little of the frame is lit. `samples` is a row-major `n x n` grid of
/// luminances.
pub fn metered_luminance(samples: &[f32], n: usize) -> Option<f32> {
    if n == 0 || samples.len() != n * n {
        return None;
    }
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (mut sum, mut wsum) = (0.0_f32, 0.0_f32);
    for y in 0..n {
        for x in 0..n {
            let l = samples[y * n + x].clamp(0.0, 4.0);
            let u = (x as f32 + 0.5) / n as f32 - 0.5;
            let v = (y as f32 + 0.5) / n as f32 - 0.5;
            let r = (u * u + v * v).sqrt();
            let w = smooth(2.0e-4, 2.0e-3, l) * (1.0 - 0.6 * smooth(0.0, 0.7, r));
            sum += w * (l + 1.0e-4).log2();
            wsum += w;
        }
    }
    (wsum > 0.2).then(|| (sum / wsum).exp2())
}

/// Experimental hardware ray tracing (ADR-0029, plan 17-01). Plain data: a backend without ray
/// query support (or built without its `raytracing` feature) ignores it and renders the raster
/// result. Each effect traces rays against the scene's acceleration structure from the surface
/// the deferred lighting step is about to shade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayTracingSettings {
    /// Sun (and moon) visibility rays: terrain self-shadowing with a physical penumbra.
    pub shadows: bool,
    /// Sky visibility (ambient occlusion) rays over the hemisphere of the surface normal.
    pub ambient_occlusion: bool,
    /// Water: a mirror ray against the scene, shaded from the visible surface it lands on.
    pub reflections: bool,
    /// Shadow rays per pixel across the sun disc (1 to 16).
    pub shadow_samples: u32,
    /// Ambient occlusion rays per pixel (1 to 32).
    pub ao_samples: u32,
    /// Ambient occlusion ray length in metres.
    pub ao_radius_m: f32,
    /// Advances the per-pixel sampling pattern (0 keeps stills reproducible).
    pub frame: u32,
    /// Temporal accumulation and spatial filter of the traced visibility, with blue-noise
    /// sampling (mode token `denoise`; default off, not part of `all`).
    pub denoise: bool,
    /// Trace the geomorphed surface the raster draws instead of the blend-0 mesh: a compute
    /// kernel writes each morph mesh's positions at the draw's blend and the BLAS is rebuilt
    /// when the blend moves (mode token `morph_blas`; default off, not part of `all`).
    pub morph_blas: bool,
    /// Shadow rays are traced only for pixels nearer than this many metres from the camera;
    /// farther pixels stay unshadowed (mode token `shadow_km=<km>`; 0 = no cap, the default).
    pub shadow_max_m: f32,
    /// Trace sun and moon shadows at half resolution and upsample them with depth and normal
    /// weights (mode token `shadow_half`; default off, not part of `all`).
    pub shadow_half: bool,
}

impl RayTracingSettings {
    /// Every effect on with the defaults the review poses used.
    pub fn all() -> Self {
        Self {
            shadows: true,
            ambient_occlusion: true,
            reflections: true,
            shadow_samples: 4,
            ao_samples: 8,
            ao_radius_m: 400.0,
            frame: 0,
            denoise: false,
            morph_blas: false,
            shadow_max_m: 0.0,
            shadow_half: false,
        }
    }

    /// Parse a mode string: `shadows`, `ao`, `reflections`, `all` (comma-separated combinations
    /// such as `shadows,ao` work too) and the modifiers `denoise`, `morph_blas`, `shadow_half`,
    /// `shadow_rays=<1..16>` and `shadow_km=<km>`; `off`, `none` and `0` give `None`. A modifier
    /// alone enables no effect and so gives `None`. Unknown or out-of-range tokens are ignored.
    pub fn from_mode(text: &str) -> Option<Self> {
        let mut s = Self {
            shadows: false,
            ambient_occlusion: false,
            reflections: false,
            ..Self::all()
        };
        for part in text.split(',') {
            s.apply_token(part);
        }
        s.any().then_some(s)
    }

    /// Apply one mode token (trimmed; see `from_mode`). Returns whether it was known and valid;
    /// on false `self` is unchanged. The one parser behind the CLI, the settings file and the menu.
    pub fn apply_token(&mut self, token: &str) -> bool {
        match token.trim() {
            "denoise" => self.denoise = true,
            "morph_blas" => self.morph_blas = true,
            "shadow_half" => self.shadow_half = true,
            "shadows" => self.shadows = true,
            "ao" => self.ambient_occlusion = true,
            "reflections" => self.reflections = true,
            "all" => {
                self.shadows = true;
                self.ambient_occlusion = true;
                self.reflections = true;
            }
            t => {
                if let Some(v) = t.strip_prefix("shadow_rays=") {
                    match v.parse::<u32>() {
                        Ok(n) if (1..=16).contains(&n) => self.shadow_samples = n,
                        _ => return false,
                    }
                } else if let Some(v) = t.strip_prefix("shadow_km=") {
                    match v.parse::<f32>() {
                        Ok(km) if km.is_finite() && km > 0.0 && (km * 1000.0).is_finite() => {
                            self.shadow_max_m = km * 1000.0;
                        }
                        _ => return false,
                    }
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// True when at least one effect is on.
    pub fn any(&self) -> bool {
        self.shadows || self.ambient_occlusion || self.reflections
    }

    /// Check every value is finite and in range.
    pub fn validate(&self) -> bool {
        (1..=16).contains(&self.shadow_samples)
            && (1..=32).contains(&self.ao_samples)
            && self.ao_radius_m.is_finite()
            && self.ao_radius_m > 0.0
            && self.ao_radius_m <= 1.0e5
            && self.shadow_max_m.is_finite()
            && self.shadow_max_m >= 0.0
    }
}

/// Automatic exposure (plan 15-05). The post chain measures the mean log luminance of the lit
/// part of the scene (dark space and black pixels are ignored), derives the exposure in stops
/// that would bring it to `key`, clamps it to `[min_ev, max_ev]` and moves the current exposure
/// towards it by `adapt` per frame. The result is added to `PostSettings::exposure_ev`. The two
/// helper functions mirror the shader (`fs_lum` in `post.wgsl`) and carry the unit tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoExposure {
    /// Lowest adaptation in stops (a negative value darkens very bright scenes).
    pub min_ev: f32,
    /// Highest adaptation in stops (limits how much a dark scene is brightened).
    pub max_ev: f32,
    /// Mean scene luminance the adaptation aims for (scene-referred units, 1.0 is a sunlit
    /// white diffuse surface).
    pub key: f32,
    /// Fraction of the remaining distance covered per frame, in (0, 1].
    pub adapt: f32,
    /// Meter with a luminance histogram computed on the GPU (a compute pass with a CPU twin)
    /// instead of the 16x16 grid; falls back to the grid where compute is unavailable (default
    /// off, Phase 27).
    pub histogram: bool,
}

impl AutoExposure {
    /// Defaults tuned on the orbit review poses.
    pub fn earth_like() -> Self {
        Self {
            min_ev: -1.0,
            max_ev: 4.0,
            key: 0.14,
            adapt: 0.15,
            histogram: false,
        }
    }

    /// Exposure in stops that brings `mean_luminance` to the key, clamped to the range. Monotone
    /// non-increasing in the luminance; non-finite or non-positive input gives `max_ev`.
    pub fn target_ev(&self, mean_luminance: f32) -> f32 {
        if !(mean_luminance.is_finite() && mean_luminance > 0.0) {
            return self.max_ev;
        }
        (self.key / mean_luminance)
            .log2()
            .clamp(self.min_ev, self.max_ev)
    }

    /// One adaptation step from `current` towards `target` (never overshoots).
    pub fn step_ev(&self, current: f32, target: f32) -> f32 {
        current + (target - current) * self.adapt.clamp(0.0, 1.0)
    }

    /// Check every value is finite and in range.
    pub fn validate(&self) -> bool {
        self.min_ev.is_finite()
            && self.max_ev.is_finite()
            && self.min_ev <= self.max_ev
            && self.min_ev >= -12.0
            && self.max_ev <= 12.0
            && self.key.is_finite()
            && self.key > 0.0
            && self.adapt.is_finite()
            && self.adapt > 0.0
            && self.adapt <= 1.0
    }
}

impl Default for PostSettings {
    fn default() -> Self {
        Self {
            exposure_ev: 0.0,
            tonemap: Tonemap::Aces,
            bloom_strength: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            stars: 0.0,
            inv_view_proj: Mat4::IDENTITY,
            z_near: 0.1,
            atmosphere: None,
            auto_exposure: None,
            sun_glare: 0.0,
            sun_size: 1.0,
            sun_streaks: false,
            ray_tracing: None,
            camera_motion_m: [0.0; 3],
            history_reset: false,
            frame_index: 0,
            grade: GradeSettings::default(),
            dof: None,
            ssr: None,
            shafts: None,
            view_proj: Mat4::IDENTITY,
            taa: None,
            prev_view_proj: Mat4::IDENTITY,
            fog: None,
            water: None,
            wind: None,
        }
    }
}

impl PostSettings {
    /// A photographic starting point: filmic curve, modest bloom, a faint star field.
    pub fn photographic() -> Self {
        Self {
            exposure_ev: 0.0,
            tonemap: Tonemap::Aces,
            bloom_strength: 0.06,
            saturation: 1.05,
            contrast: 1.0,
            stars: 1.0,
            sun_glare: 1.0,
            ..Self::default()
        }
    }

    /// Check every value is finite and in range.
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = self.exposure_ev.is_finite()
            && self.exposure_ev.abs() <= 24.0
            && self.bloom_strength.is_finite()
            && (0.0..=1.0).contains(&self.bloom_strength)
            && self.saturation.is_finite()
            && (0.0..=4.0).contains(&self.saturation)
            && self.contrast.is_finite()
            && (0.1..=4.0).contains(&self.contrast)
            && self.stars.is_finite()
            && (0.0..=16.0).contains(&self.stars)
            && self.z_near.is_finite()
            && self.z_near > 0.0
            && self.sun_glare.is_finite()
            && (0.0..=8.0).contains(&self.sun_glare)
            && self.sun_size.is_finite()
            && (0.1..=16.0).contains(&self.sun_size)
            && self.grade.validate().is_ok()
            && self.dof.is_none_or(|d| d.validate().is_ok())
            && self.ssr.is_none_or(|s| s.validate().is_ok())
            && self.shafts.is_none_or(|s| s.validate().is_ok())
            && self.taa.is_none_or(|t| t.validate().is_ok())
            && self.wind.is_none_or(|w| w.validate())
            && self.auto_exposure.is_none_or(|a| a.validate())
            && self.ray_tracing.is_none_or(|r| r.validate())
            && self
                .atmosphere
                .as_ref()
                .is_none_or(|a| a.validate().is_ok());
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("post setting out of range"))
        }
    }

    /// Exposure as a linear multiplier.
    pub fn exposure_scale(&self) -> f32 {
        self.exposure_ev.exp2()
    }
}

/// Narkowicz ACES filmic fit for one channel: `x (2.51 x + 0.03) / (x (2.43 x + 0.59) + 0.14)`,
/// clamped to [0, 1]. Monotone increasing, 0 at 0.
pub fn aces_channel(x: f32) -> f32 {
    // Half-float scene values never exceed 65504; clamping keeps the polynomial finite for any
    // input.
    let x = x.clamp(0.0, 65_504.0);
    let y = x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14);
    y.clamp(0.0, 1.0)
}

/// Extended Reinhard (white point 8) for one channel.
pub fn reinhard_channel(x: f32) -> f32 {
    let x = x.max(0.0);
    let w2 = 64.0;
    (x * (1.0 + x / w2) / (1.0 + x)).clamp(0.0, 1.0)
}

/// Tone map a linear scene-referred colour (after exposure) to display-linear [0, 1].
pub fn tonemap_rgb(c: [f32; 3], mode: Tonemap) -> [f32; 3] {
    let f = match mode {
        Tonemap::Aces => aces_channel,
        Tonemap::Reinhard => reinhard_channel,
        Tonemap::Clamp => |x: f32| x.clamp(0.0, 1.0),
        Tonemap::Filmic => crate::grade::filmic_channel,
        Tonemap::Neutral => {
            let n = crate::grade::neutral_rgb(c);
            return [
                n[0].clamp(0.0, 1.0),
                n[1].clamp(0.0, 1.0),
                n[2].clamp(0.0, 1.0),
            ];
        }
    };
    [f(c[0]), f(c[1]), f(c[2])]
}

/// Saturation and contrast grade of a display-linear colour (CPU reference of the shader).
pub fn grade_rgb(c: [f32; 3], saturation: f32, contrast: f32) -> [f32; 3] {
    let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let mut out = [0.0; 3];
    for k in 0..3 {
        let s = lum + (c[k] - lum) * saturation;
        // Contrast about mid grey (0.18 display-linear) in a gamma-ish space, kept in [0, 1].
        let v = s.clamp(0.0, 1.0);
        out[k] = (0.18 * (v / 0.18).powf(contrast)).clamp(0.0, 1.0);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn denoise_is_a_modifier_token_and_off_by_default() {
        assert!(!RayTracingSettings::from_mode("all").unwrap().denoise);
        assert!(
            RayTracingSettings::from_mode("all,denoise")
                .unwrap()
                .denoise
        );
        assert!(
            RayTracingSettings::from_mode("shadows, denoise")
                .unwrap()
                .denoise
        );
        assert!(RayTracingSettings::from_mode("denoise").is_none());
        assert!(!RayTracingSettings::all().denoise);
    }

    #[test]
    fn morph_blas_is_a_modifier_token_and_off_by_default() {
        assert!(!RayTracingSettings::from_mode("all").unwrap().morph_blas);
        assert!(
            RayTracingSettings::from_mode("all,morph_blas")
                .unwrap()
                .morph_blas
        );
        assert!(RayTracingSettings::from_mode("morph_blas").is_none());
    }

    #[test]
    fn shadow_cost_tokens_are_modifiers_with_checked_values() {
        let plain = RayTracingSettings::from_mode("shadows").unwrap();
        assert_eq!(plain.shadow_max_m, 0.0);
        assert!(!plain.shadow_half);
        assert_eq!(plain.shadow_samples, 4);
        let capped = RayTracingSettings::from_mode("shadows,shadow_km=30").unwrap();
        assert_eq!(capped.shadow_max_m, 30_000.0);
        assert_eq!(
            RayTracingSettings::from_mode("shadows, shadow_rays=1")
                .unwrap()
                .shadow_samples,
            1
        );
        assert!(
            RayTracingSettings::from_mode("shadows,shadow_half")
                .unwrap()
                .shadow_half
        );
        for bad in [
            "shadow_rays=0",
            "shadow_rays=17",
            "shadow_rays=x",
            "shadow_km=-1",
            "shadow_km=0",
            "shadow_km=nan",
            "shadow_km=inf",
            "shadow_km=x",
            "shadow_km=",
        ] {
            let s = RayTracingSettings::from_mode(&format!("shadows,{bad}")).unwrap();
            assert_eq!(s, plain, "{bad} is ignored");
            let mut t = RayTracingSettings::all();
            assert!(!t.apply_token(bad), "{bad} rejected");
            assert_eq!(t, RayTracingSettings::all(), "{bad} leaves the value");
        }
        for good in [
            "shadows",
            "ao",
            "reflections",
            "all",
            "denoise",
            "morph_blas",
            "shadow_half",
            "shadow_rays=16",
            "shadow_km=0.5",
        ] {
            assert!(RayTracingSettings::all().apply_token(good), "{good}");
        }
        assert!(!RayTracingSettings::all().apply_token("foo"));
        assert!(RayTracingSettings::from_mode("shadow_km=30").is_none());
        assert!(RayTracingSettings::from_mode("shadow_half,shadow_rays=2").is_none());
        let mut v = RayTracingSettings::all();
        v.shadow_max_m = -1.0;
        assert!(!v.validate());
        v.shadow_max_m = f32::NAN;
        assert!(!v.validate());
        v.shadow_max_m = 0.0;
        assert!(v.validate());
    }

    use super::*;

    #[test]
    fn curves_are_monotone_finite_and_start_at_zero() {
        for mode in [Tonemap::Aces, Tonemap::Reinhard, Tonemap::Clamp] {
            assert_eq!(tonemap_rgb([0.0; 3], mode), [0.0; 3], "{mode:?}");
            let mut last = [0.0f32; 3];
            let mut x = 0.0f32;
            while x < 1.0e5 {
                let y = tonemap_rgb([x; 3], mode);
                for k in 0..3 {
                    assert!(
                        y[k].is_finite() && (0.0..=1.0).contains(&y[k]),
                        "{mode:?} {x}"
                    );
                    assert!(y[k] >= last[k] - 1e-6, "{mode:?} not monotone at {x}");
                }
                last = y;
                x = x * 1.05 + 0.001;
            }
        }
    }

    #[test]
    fn aces_maps_mid_grey_near_the_published_value_and_saturates() {
        let mid = aces_channel(0.18);
        assert!((0.26..0.30).contains(&mid), "{mid}");
        assert!(aces_channel(100.0) > 0.99);
        assert_eq!(aces_channel(-5.0), 0.0);
        assert_eq!(aces_channel(1.0e30), 1.0);
    }

    #[test]
    fn grade_is_identity_at_one_and_bounded() {
        let c = [0.2, 0.5, 0.1];
        let g = grade_rgb(c, 1.0, 1.0);
        for k in 0..3 {
            assert!((g[k] - c[k]).abs() < 1e-5);
        }
        let grey = grade_rgb(c, 0.0, 1.0);
        assert!((grey[0] - grey[1]).abs() < 1e-6 && (grey[1] - grey[2]).abs() < 1e-6);
        for s in [0.0, 0.5, 2.0, 4.0] {
            for k in [0.5, 1.0, 2.0] {
                let g = grade_rgb([2.0, 0.0, 0.7], s, k);
                assert!(g.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
            }
        }
    }

    #[test]
    fn auto_exposure_is_clamped_monotone_and_never_overshoots() {
        let a = AutoExposure::earth_like();
        // Brighter scenes never get a higher target.
        let mut prev = f32::INFINITY;
        for k in 0..60 {
            let lum = 1.0e-5 * 1.4_f32.powi(k);
            let t = a.target_ev(lum);
            assert!(t <= prev + 1e-6, "monotone at {lum}");
            assert!((a.min_ev..=a.max_ev).contains(&t), "clamped {t}");
            prev = t;
        }
        assert_eq!(a.target_ev(1.0e-9), a.max_ev);
        assert_eq!(a.target_ev(1.0e9), a.min_ev);
        assert_eq!(a.target_ev(f32::NAN), a.max_ev);
        assert_eq!(a.target_ev(0.0), a.max_ev);
        assert!(
            a.target_ev(a.key).abs() < 1e-6,
            "the key luminance needs no change"
        );
        // The step moves towards the target and stays between the two.
        let mut cur = 0.0;
        for _ in 0..50 {
            let n = a.step_ev(cur, 3.0);
            assert!(n >= cur && n <= 3.0);
            cur = n;
        }
        assert!((cur - 3.0).abs() < 0.01, "converges: {cur}");
        assert!(a.validate());
        assert!(!AutoExposure { adapt: 0.0, ..a }.validate());
        assert!(
            !AutoExposure {
                min_ev: 2.0,
                max_ev: 1.0,
                ..a
            }
            .validate()
        );
    }

    #[test]
    fn glare_weights_decrease_and_are_energy_normalised() {
        let psf = GlarePsf::standard();
        for n in 1..=GlarePsf::MAX_LEVELS {
            for scale in [0.5_f32, 1.0, 3.0] {
                let w = psf.level_weights(n, scale);
                let sum: f32 = w.iter().sum();
                assert!(
                    (sum - psf.total * scale).abs() < 1e-6,
                    "energy {sum} for {n} levels"
                );
                for k in 1..n {
                    assert!(w[k] < w[k - 1], "monotone at {k} of {n}");
                }
                assert!(w[n..].iter().all(|v| *v == 0.0));
            }
        }
        // Each octave carries 2^(2 - p) of the energy of the one inside it.
        let w = psf.level_weights(6, 1.0);
        let ratio = (2.0 - psf.tail).exp2();
        for k in 1..6 {
            assert!((w[k] / w[k - 1] - ratio).abs() < 1e-5);
        }
        // A steeper tail concentrates the energy in the inner levels.
        let steep = GlarePsf { tail: 3.0, ..psf }.level_weights(6, 1.0);
        assert!(steep[0] > w[0] && steep[5] < w[5]);
        assert!(psf.level_weights(4, 0.0).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn metering_is_not_dominated_by_a_very_bright_pixel() {
        let n = 16;
        let mut g = vec![0.2_f32; n * n];
        let base = metered_luminance(&g, n).unwrap();
        // The sun disc: a few pixels of tens of thousands of units.
        for i in [n * 8 + 8, n * 8 + 9] {
            g[i] = 46_000.0;
        }
        let with_sun = metered_luminance(&g, n).unwrap();
        // The disc counts at most as the clamp (4): the mean moves by well under one stop.
        assert!(with_sun / base < 1.5, "{base} -> {with_sun}");
        // Black space is ignored rather than dragging the mean down.
        let mut half = vec![0.0_f32; n * n];
        for v in half.iter_mut().take(n * n / 2) {
            *v = 0.2;
        }
        let lit = metered_luminance(&half, n).unwrap();
        assert!((lit / 0.2 - 1.0).abs() < 0.01, "{lit}");
        assert!(metered_luminance(&vec![0.0; n * n], n).is_none());
    }

    #[test]
    fn sun_glare_and_size_are_validated() {
        let mut p = PostSettings::photographic();
        assert_eq!(p.sun_glare, 1.0);
        assert!(p.validate().is_ok());
        p.sun_glare = -1.0;
        assert!(p.validate().is_err());
        p = PostSettings::photographic();
        p.sun_size = 0.0;
        assert!(p.validate().is_err());
        p.sun_size = 3.0;
        assert!(p.validate().is_ok());
    }

    #[test]
    fn exposure_is_a_power_of_two_and_validation_rejects_garbage() {
        let mut p = PostSettings::photographic();
        assert!(p.validate().is_ok());
        p.exposure_ev = 1.0;
        assert_eq!(p.exposure_scale(), 2.0);
        p.exposure_ev = f32::NAN;
        assert!(p.validate().is_err());
        p = PostSettings::photographic();
        p.bloom_strength = 2.0;
        assert!(p.validate().is_err());
        p = PostSettings::photographic();
        p.z_near = 0.0;
        assert!(p.validate().is_err());
    }
}
