//! Scene lights (directional, point, spot), their camera-relative extraction and the CPU twin of
//! the lit shader's light evaluation (Phase 25). No GPU API types.
//!
//! BRDF input contract (the lit shader implements exactly this, `light_irradiance` is its
//! reference): for a surface point at camera-relative position `p` with unit normal `n`,
//! a light contributes `colour * intensity * attenuation * spot * max(dot(n, L), 0)` of incident
//! radiance, and the surface adds `albedo` times that. `L` is the direction from the point to the
//! light. Directional lights have no attenuation. Point and spot lights use an inverse-square law
//! with a smooth range window, `attenuation(d, range) = w^2 / max(d^2, 0.01)` with
//! `w = clamp(1 - (d / range)^4, 0, 1)`. A spot multiplies by
//! `smoothstep(cos_outer, cos_inner, cos_angle)`. There is no 1/pi: the existing single-sun look
//! (`albedo * colour * n.l`) is the same contract with one directional light.

use engine_math::{FrameRegistry, Vec3, WorldPos};

use crate::camera::Camera;
use crate::error::RenderError;

/// Most lights one frame can carry (the shader's fixed array).
pub const MAX_LIGHTS: usize = 16;
/// Most lights a scene may declare (Phase 26): up to [`MAX_LIGHTS`] use the uniform loop, more use
/// the storage pool with the loop fallback or clustered culling (ADR-0038).
pub const MAX_POOL_LIGHTS: usize = 1024;

/// A light declared in the scene (world space, f64 positions).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Light {
    /// Parallel light travelling along `direction` (in addition to the scene's primary sun).
    Directional {
        /// Travel direction in world axes.
        direction: Vec3,
        /// Linear RGB colour.
        color: [f32; 3],
        /// Intensity multiplier (>= 0).
        intensity: f32,
    },
    /// Omnidirectional light.
    Point {
        /// World position.
        position: WorldPos,
        /// Linear RGB colour.
        color: [f32; 3],
        /// Intensity multiplier (>= 0); radiance at one metre.
        intensity: f32,
        /// Distance at which the light has faded to zero (> 0).
        range: f32,
    },
    /// Cone light.
    Spot {
        /// World position.
        position: WorldPos,
        /// Travel direction (the cone axis) in world axes.
        direction: Vec3,
        /// Linear RGB colour.
        color: [f32; 3],
        /// Intensity multiplier (>= 0); radiance at one metre on the axis.
        intensity: f32,
        /// Distance at which the light has faded to zero (> 0).
        range: f32,
        /// Half angle in radians of the full-intensity cone.
        inner_angle: f32,
        /// Half angle in radians where the light has faded to zero (>= inner, < pi/2).
        outer_angle: f32,
    },
}

impl Light {
    /// Check all values are finite and in range.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] naming the problem.
    pub fn validate(&self) -> Result<(), RenderError> {
        let (color, intensity) = match self {
            Light::Directional {
                color, intensity, ..
            }
            | Light::Point {
                color, intensity, ..
            }
            | Light::Spot {
                color, intensity, ..
            } => (color, *intensity),
        };
        if !color.iter().all(|c| c.is_finite()) || !intensity.is_finite() {
            return Err(RenderError::InvalidLight("non-finite light value"));
        }
        if intensity < 0.0 || color.iter().any(|c| *c < 0.0) {
            return Err(RenderError::InvalidLight(
                "negative light colour or intensity",
            ));
        }
        if let Light::Directional { direction, .. } | Light::Spot { direction, .. } = self
            && (!direction.is_finite() || direction.length() <= 1e-6)
        {
            return Err(RenderError::InvalidLight(
                "zero or non-finite light direction",
            ));
        }
        if let Light::Point { range, .. } | Light::Spot { range, .. } = self
            && !(range.is_finite() && *range > 0.0)
        {
            return Err(RenderError::InvalidLight(
                "light range must be finite and > 0",
            ));
        }
        if let Light::Spot {
            inner_angle,
            outer_angle,
            ..
        } = self
            && !(inner_angle.is_finite()
                && outer_angle.is_finite()
                && *inner_angle >= 0.0
                && inner_angle <= outer_angle
                && *outer_angle < std::f32::consts::FRAC_PI_2)
        {
            return Err(RenderError::InvalidLight(
                "spot angles need 0 <= inner <= outer < pi/2",
            ));
        }
        Ok(())
    }
}

/// Kind of an extracted light (the shader's `kind` field: 0, 1, 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    /// Parallel.
    Directional,
    /// Omnidirectional.
    Point,
    /// Cone.
    Spot,
}

impl LightKind {
    /// Numeric id used by the shader.
    #[must_use]
    pub fn id(self) -> u32 {
        match self {
            LightKind::Directional => 0,
            LightKind::Point => 1,
            LightKind::Spot => 2,
        }
    }
}

/// A light in camera-relative f32 space (what the backend receives).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtractedLight {
    /// Kind.
    pub kind: LightKind,
    /// Camera-relative position (unused for directional lights).
    pub position: Vec3,
    /// Unit travel direction (unused for point lights).
    pub direction: Vec3,
    /// Linear RGB colour times intensity.
    pub color: [f32; 3],
    /// Range in metres (unused for directional lights).
    pub range: f32,
    /// Cosine of the inner cone half angle (spot only).
    pub cos_inner: f32,
    /// Cosine of the outer cone half angle (spot only).
    pub cos_outer: f32,
}

/// Extract the declared lights camera-relative (positions subtracted in f64 before the cast).
///
/// # Errors
/// More than [`MAX_POOL_LIGHTS`] lights, an invalid light, or a position outside the frame registry.
pub fn extract_lights(
    frames: &FrameRegistry,
    camera: &Camera,
    lights: &[Light],
) -> Result<Vec<ExtractedLight>, RenderError> {
    if lights.len() > MAX_POOL_LIGHTS {
        return Err(RenderError::InvalidLight(
            "more than MAX_POOL_LIGHTS lights",
        ));
    }
    let mut out = Vec::with_capacity(lights.len());
    for l in lights {
        l.validate()?;
        let c = |color: [f32; 3], i: f32| [color[0] * i, color[1] * i, color[2] * i];
        out.push(match *l {
            Light::Directional {
                direction,
                color,
                intensity,
            } => ExtractedLight {
                kind: LightKind::Directional,
                position: Vec3::ZERO,
                direction: direction.normalize(),
                color: c(color, intensity),
                range: 0.0,
                cos_inner: 1.0,
                cos_outer: 1.0,
            },
            Light::Point {
                position,
                color,
                intensity,
                range,
            } => ExtractedLight {
                kind: LightKind::Point,
                position: frames.camera_relative_f32(position, camera.position)?,
                direction: Vec3::NEG_Y,
                color: c(color, intensity),
                range,
                cos_inner: 1.0,
                cos_outer: 1.0,
            },
            Light::Spot {
                position,
                direction,
                color,
                intensity,
                range,
                inner_angle,
                outer_angle,
            } => ExtractedLight {
                kind: LightKind::Spot,
                position: frames.camera_relative_f32(position, camera.position)?,
                direction: direction.normalize(),
                color: c(color, intensity),
                range,
                cos_inner: inner_angle.cos(),
                cos_outer: outer_angle.cos(),
            },
        });
    }
    Ok(out)
}

/// Distance attenuation of a point or spot light: inverse square with a smooth window that is
/// exactly 0 at `range`.
#[must_use]
pub fn attenuation(distance: f32, range: f32) -> f32 {
    let q = distance / range;
    let w = (1.0 - q * q * q * q).clamp(0.0, 1.0);
    w * w / (distance * distance).max(0.01)
}

/// Spot cone factor: 1 inside the inner cone, 0 outside the outer one, smooth between
/// (`cos_*` are cosines of the half angles, `cos_angle` the cosine of the angle to the axis).
#[must_use]
pub fn spot_factor(cos_angle: f32, cos_inner: f32, cos_outer: f32) -> f32 {
    let span = (cos_inner - cos_outer).max(1e-6);
    let t = ((cos_angle - cos_outer) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// CPU reference of the shader's per-light incident radiance (the term multiplied by albedo).
#[must_use]
pub fn light_irradiance(light: &ExtractedLight, rel_pos: Vec3, normal: Vec3) -> [f32; 3] {
    let n = normal.normalize();
    let (to_light, scale) = match light.kind {
        LightKind::Directional => (-light.direction, 1.0),
        LightKind::Point | LightKind::Spot => {
            let d = light.position - rel_pos;
            let dist = d.length();
            if dist <= 1e-6 {
                return [0.0; 3];
            }
            let l = d / dist;
            let mut s = attenuation(dist, light.range);
            if light.kind == LightKind::Spot {
                s *= spot_factor((-l).dot(light.direction), light.cos_inner, light.cos_outer);
            }
            (l, s)
        }
    };
    let k = n.dot(to_light).max(0.0) * scale;
    [light.color[0] * k, light.color[1] * k, light.color[2] * k]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(f: &FrameRegistry, x: f64, y: f64, z: f64) -> WorldPos {
        WorldPos::from_xyz(f.root(), x, y, z).unwrap()
    }

    #[test]
    fn spot_cone_edges() {
        let (ci, co) = (0.2f32.cos(), 0.5f32.cos());
        assert_eq!(spot_factor(1.0, ci, co), 1.0);
        assert_eq!(spot_factor(ci, ci, co), 1.0);
        assert_eq!(spot_factor(co, ci, co), 0.0);
        assert_eq!(spot_factor(-1.0, ci, co), 0.0);
        let mid = spot_factor((ci + co) * 0.5, ci, co);
        assert!((mid - 0.5).abs() < 1e-6, "{mid}");
    }

    #[test]
    fn attenuation_is_zero_at_range_and_decreasing() {
        assert_eq!(attenuation(10.0, 10.0), 0.0);
        assert_eq!(attenuation(12.0, 10.0), 0.0);
        let mut last = f32::MAX;
        for i in 1..100 {
            let a = attenuation(i as f32 * 0.1, 10.0);
            assert!(a <= last, "{i}: {a} > {last}");
            last = a;
        }
        assert!((attenuation(1.0, 1000.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn extraction_is_camera_relative_in_f64() {
        let f = FrameRegistry::new();
        let cam = Camera::new(pos(&f, 1e6, 2e6, 3e6));
        let lights = [
            Light::Point {
                position: pos(&f, 1e6 + 1.5, 2e6, 3e6 - 2.0),
                color: [1.0, 0.5, 0.25],
                intensity: 2.0,
                range: 8.0,
            },
            Light::Directional {
                direction: Vec3::new(0.0, -2.0, 0.0),
                color: [1.0; 3],
                intensity: 1.0,
            },
        ];
        let e = extract_lights(&f, &cam, &lights).unwrap();
        assert_eq!(e[0].kind, LightKind::Point);
        assert_eq!(e[0].position, Vec3::new(1.5, 0.0, -2.0));
        assert_eq!(e[0].color, [2.0, 1.0, 0.5]);
        assert_eq!(e[1].direction, Vec3::NEG_Y);
    }

    #[test]
    fn too_many_and_invalid_lights_are_rejected() {
        let f = FrameRegistry::new();
        let cam = Camera::new(pos(&f, 0.0, 0.0, 0.0));
        let l = Light::Directional {
            direction: Vec3::NEG_Y,
            color: [1.0; 3],
            intensity: 1.0,
        };
        assert!(extract_lights(&f, &cam, &[l; MAX_POOL_LIGHTS]).is_ok());
        assert!(extract_lights(&f, &cam, &[l; MAX_POOL_LIGHTS + 1]).is_err());
        let bad = [
            Light::Point {
                position: pos(&f, 0.0, 0.0, 0.0),
                color: [1.0; 3],
                intensity: 1.0,
                range: 0.0,
            },
            Light::Spot {
                position: pos(&f, 0.0, 0.0, 0.0),
                direction: Vec3::NEG_Y,
                color: [1.0; 3],
                intensity: 1.0,
                range: 5.0,
                inner_angle: 0.6,
                outer_angle: 0.3,
            },
            Light::Directional {
                direction: Vec3::ZERO,
                color: [1.0; 3],
                intensity: 1.0,
            },
            Light::Directional {
                direction: Vec3::NEG_Y,
                color: [1.0; 3],
                intensity: f32::NAN,
            },
        ];
        for b in bad {
            assert!(extract_lights(&f, &cam, &[b]).is_err(), "{b:?}");
        }
    }

    #[test]
    fn irradiance_matches_the_documented_contract() {
        let f = FrameRegistry::new();
        let cam = Camera::new(pos(&f, 0.0, 0.0, 0.0));
        let e = extract_lights(
            &f,
            &cam,
            &[Light::Point {
                position: pos(&f, 0.0, 2.0, 0.0),
                color: [1.0; 3],
                intensity: 4.0,
                range: 50.0,
            }],
        )
        .unwrap();
        // Straight below the light at distance 2: n.l = 1, 4 / 4 (window ~1).
        let w = (1.0f32 - (2.0f32 / 50.0).powi(4)).powi(2);
        let got = light_irradiance(&e[0], Vec3::ZERO, Vec3::Y);
        assert!((got[0] - 4.0 * w / 4.0).abs() < 1e-6, "{got:?}");
        // A surface facing away receives nothing.
        assert_eq!(light_irradiance(&e[0], Vec3::ZERO, Vec3::NEG_Y), [0.0; 3]);
    }
}
