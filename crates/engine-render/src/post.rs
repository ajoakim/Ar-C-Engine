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
}

impl Tonemap {
    /// Numeric id used by the shader.
    pub fn id(self) -> u32 {
        match self {
            Tonemap::Aces => 0,
            Tonemap::Reinhard => 1,
            Tonemap::Clamp => 2,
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
