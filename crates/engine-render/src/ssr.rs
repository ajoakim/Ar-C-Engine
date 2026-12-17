//! Screen-space reflections (v1.22): a depth ray march of the lit HDR image, as plain data with a
//! CPU reference (no GPU types).
//!
//! The lit pass already adds the sky probe's specular term (`env * F * occlusion`) to every PBR
//! surface and writes the shading normal and a packed (roughness, Fresnel weight) code into the
//! G-buffer ([`pack_surface`]). The pass here traces the mirror ray of each such pixel through the
//! depth buffer; where it hits a lit pixel it swaps the probe's share for what the ray found:
//!
//! `out = colour + intensity * fade(roughness) * weight * confidence * (hit - probe(R, roughness))`
//!
//! so a miss, a ray that leaves the screen, a sky hit or a rough surface leaves the probe
//! reflection untouched (the fallback), and a hit never adds on top of the probe (no double
//! counting). The march is a fixed number of screen-space steps with the depth tested in
//! reciprocal view depth (linear in screen space under perspective), a Bayer offset per pixel and
//! a short bisection to the first crossing. It runs on the HDR image after the sky and before the
//! water, the fog and the post chain, so reflections are fogged, exposed and bloomed like the
//! rest.

use glam::{Mat4, Vec3, Vec4};

use crate::error::RenderError;
use crate::ibl::Environment;

/// Largest number of march steps.
pub const SSR_MAX_STEPS: usize = 48;
/// Screen-space step in pixels (the step count is the path length over this, up to the maximum).
pub const SSR_STRIDE_PX: f32 = 4.0;
/// Bisection steps after the first crossing.
pub const SSR_REFINE: usize = 5;

/// Screen-space reflection settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenSpaceReflections {
    /// Strength of the reflection in `[0, 1]`; 0 turns the pass off.
    pub intensity: f32,
    /// Longest ray in metres.
    pub max_distance_m: f32,
    /// How far behind a depth sample a ray may be and still count as a hit, in metres at the
    /// camera (it grows with the distance of the sample).
    pub thickness_m: f32,
    /// Perceptual roughness at which the screen-space term has faded out (it starts to fade at
    /// 0.6 of it); above it only the sky probe reflects.
    pub max_roughness: f32,
}

impl Default for ScreenSpaceReflections {
    fn default() -> Self {
        Self {
            intensity: 1.0,
            max_distance_m: 60.0,
            thickness_m: 0.6,
            max_roughness: 0.55,
        }
    }
}

/// What the march needs of the camera: camera-relative matrices and the near plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SsrFrame {
    /// Camera-relative view-projection (reversed-Z, infinite far).
    pub view_proj: Mat4,
    /// Its inverse.
    pub inv_view_proj: Mat4,
    /// Near plane distance (the raw depth of a point at distance `z` along the view axis is
    /// `z_near / z`).
    pub z_near: f32,
}

/// Code of (roughness, Fresnel weight) in the fourth G-buffer channel: negative, so every
/// consumer that tests `w > 0.5` for "surface to light in the composite" ignores it. The
/// magnitude is `1 + code / 1024` with `code = 32 * rough_q + weight_q`, five bits each (the
/// weight on a square-root scale, because dielectrics sit near 0.04), which an f16 holds exactly.
#[must_use]
pub fn pack_surface(roughness: f32, weight: f32) -> f32 {
    let r = (roughness.clamp(0.0, 1.0) * 31.0).round();
    let s = (weight.clamp(0.0, 1.0).sqrt() * 31.0).round();
    -(1.0 + (r * 32.0 + s) / 1024.0)
}

/// Inverse of [`pack_surface`]: `(roughness, weight)`, `None` for a channel that is not a code.
#[must_use]
pub fn unpack_surface(w: f32) -> Option<(f32, f32)> {
    if w > -0.999 {
        return None;
    }
    let code = ((-w - 1.0) * 1024.0).round();
    let (r, s) = ((code / 32.0).floor(), code % 32.0);
    Some((r / 31.0, (s / 31.0) * (s / 31.0)))
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The 4x4 Bayer matrix by bit arithmetic, in `[0, 1)` (the shader's twin).
fn bayer(x: u32, y: u32) -> f32 {
    let (xm, ym) = (x & 3, y & 3);
    let v = ((xm ^ ym) & 1) * 8 + (ym & 1) * 4 + (((xm ^ ym) >> 1) & 1) * 2 + ((ym >> 1) & 1);
    v as f32 / 16.0
}

impl ScreenSpaceReflections {
    /// True when the pass changes the image.
    pub fn is_active(&self) -> bool {
        self.intensity > 0.0
    }

    /// Check every value is finite and in range.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] (the engine's "setting out of range" error).
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = (0.0..=1.0).contains(&self.intensity)
            && self.max_distance_m.is_finite()
            && (1.0..=1000.0).contains(&self.max_distance_m)
            && (0.01..=10.0).contains(&self.thickness_m)
            && (0.05..=1.0).contains(&self.max_roughness);
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight(
                "screen-space reflections out of range",
            ))
        }
    }

    /// CPU reference of the pass: the image after reflections. `src` is the lit HDR image,
    /// `depth` the raw reversed-Z depth and `gbuf` the G-buffer (normal, code), all row-major
    /// `w` by `h`; `env` and `ibl_intensity` are the sky probe the lit pass used.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_image(
        &self,
        f: &SsrFrame,
        src: &[[f32; 3]],
        depth: &[f32],
        gbuf: &[[f32; 4]],
        w: usize,
        h: usize,
        env: &Environment,
        ibl_intensity: f32,
    ) -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                out.push(self.pixel(f, src, depth, gbuf, (w, h), (x, y), env, ibl_intensity));
            }
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn pixel(
        &self,
        f: &SsrFrame,
        src: &[[f32; 3]],
        depth: &[f32],
        gbuf: &[[f32; 4]],
        (w, h): (usize, usize),
        (x, y): (usize, usize),
        env: &Environment,
        ibl_intensity: f32,
    ) -> [f32; 3] {
        let i = y * w + x;
        let c = src[i];
        let d = depth[i];
        let g = gbuf[i];
        let Some((rough, weight)) = unpack_surface(g[3]) else {
            return c;
        };
        if d <= 0.0 {
            return c;
        }
        let fade_r = 1.0 - smoothstep(0.6 * self.max_roughness, self.max_roughness, rough);
        if fade_r <= 0.0 {
            return c;
        }
        let (wf, hf) = (w as f32, h as f32);
        let world = |px: usize, py: usize, dd: f32| {
            let ndc_x = (px as f32 + 0.5) / wf * 2.0 - 1.0;
            let ndc_y = 1.0 - (py as f32 + 0.5) / hf * 2.0;
            let p = f.inv_view_proj * Vec4::new(ndc_x, ndc_y, dd, 1.0);
            p.truncate() / p.w
        };
        let p = world(x, y, d);
        let n = Vec3::new(g[0], g[1], g[2]).normalize();
        let v = p.normalize();
        let r = v - n * (2.0 * v.dot(n));
        if r.dot(n) <= 0.01 {
            return c;
        }
        // March from just above the surface.
        let p0 = p + n * (0.01 + 0.002 * p.length());
        let clip0 = f.view_proj * p0.extend(1.0);
        let mut clip1 = f.view_proj * (p0 + r * self.max_distance_m).extend(1.0);
        if clip0.w <= f.z_near {
            return c;
        }
        if clip1.w < f.z_near {
            let t = (clip0.w - f.z_near) / (clip0.w - clip1.w);
            clip1 = clip0 + (clip1 - clip0) * t;
        }
        let (k0, k1) = (1.0 / clip0.w, 1.0 / clip1.w);
        let to_px = |c: Vec4| {
            let ndc = (c.x / c.w, c.y / c.w);
            ((ndc.0 * 0.5 + 0.5) * wf, (0.5 - ndc.1 * 0.5) * hf)
        };
        let (a, b) = (to_px(clip0), to_px(clip1));
        let len_px = ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
        if len_px < 1.0 {
            return c;
        }
        // The first sample is 1.5 pixels along (a grazing ray stays inside its own pixel for
        // less), the rest are evenly spaced to the end of the path, `SSR_MAX_STEPS` at most.
        let stride = SSR_STRIDE_PX.max((len_px - 1.5) / SSR_MAX_STEPS as f32);
        let steps = (((len_px - 1.5) / stride).ceil().max(0.0) as usize).min(SSR_MAX_STEPS);
        let jitter = bayer(x as u32, y as u32);
        // One sample of the march at fraction `t` of the path: the pixel it falls in, and how far
        // behind the depth there the ray is (`None` outside the screen, negative in front, and
        // in front for ever where the depth is the sky).
        let sample = |t: f32| -> Option<((usize, usize), f32, f32)> {
            let (sx, sy) = (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
            if sx < 0.0 || sy < 0.0 || sx >= wf || sy >= hf {
                return None;
            }
            let ip = (sx.floor() as usize, sy.floor() as usize);
            let sd = depth[ip.1 * w + ip.0];
            if sd <= 0.0 {
                return Some((ip, -1.0, 1.0));
            }
            let scene_z = f.z_near / sd;
            let diff = 1.0 / (k0 + t * (k1 - k0)) - scene_z;
            Some((ip, diff, self.thickness_m + 0.02 * scene_z))
        };
        // The ray is in front of the surface until a sample is behind it; the crossing between the
        // last sample in front and the first behind is bisected, and counts as a hit only when it
        // lands within the thickness of the surface (a ray that passes behind a nearer object at a
        // depth jump does not hit it).
        let mut prev = 0.0_f32;
        let mut prev_front = true;
        for s in 1..=steps {
            let t = (1.5 + stride * ((s - 1) as f32 + jitter)) / len_px;
            if t >= 1.0 {
                break;
            }
            let Some((_, diff, _)) = sample(t) else {
                break;
            };
            if diff <= 0.0 {
                (prev, prev_front) = (t, true);
                continue;
            }
            if !prev_front {
                continue;
            }
            prev_front = false;
            let (mut lo, mut hi) = (prev, t);
            for _ in 0..SSR_REFINE {
                let mid = 0.5 * (lo + hi);
                match sample(mid) {
                    Some((_, d, _)) if d > 0.0 => hi = mid,
                    _ => lo = mid,
                }
            }
            let Some((ip, d, th)) = sample(hi) else {
                continue;
            };
            if d >= th {
                continue;
            }
            let t = hi;
            let (sx, sy) = (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
            let edge = ((sx / wf * 2.0 - 1.0).abs()).max((sy / hf * 2.0 - 1.0).abs());
            let conf = (1.0 - smoothstep(0.85, 1.0, edge)) * (1.0 - smoothstep(0.6, 1.0, t));
            let hit_col = src[ip.1 * w + ip.0];
            let probe = env.specular(r, rough) * ibl_intensity;
            let k = self.intensity * fade_r * weight * conf;
            return [
                (c[0] + k * (hit_col[0] - probe.x)).max(0.0),
                (c[1] + k * (hit_col[1] - probe.y)).max(0.0),
                (c[2] + k * (hit_col[2] - probe.z)).max(0.0),
            ];
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at the origin looking down -Z, 90 degrees vertical, reversed-Z infinite far.
    pub(crate) fn frame(w: usize, h: usize) -> SsrFrame {
        let z_near = 0.1;
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(
            std::f32::consts::FRAC_PI_2,
            w as f32 / h as f32,
            z_near,
        );
        SsrFrame {
            view_proj: proj,
            inv_view_proj: proj.inverse(),
            z_near,
        }
    }

    #[test]
    fn the_surface_code_round_trips_and_stays_below_the_composite_threshold() {
        for (r, s) in [(0.0, 0.0), (0.15, 0.04), (0.5, 0.2), (1.0, 1.0)] {
            let w = pack_surface(r, s);
            assert!(w <= -1.0, "{w}");
            let (r2, s2) = unpack_surface(w).expect("code");
            assert!((r2 - r).abs() < 0.02, "roughness {r} -> {r2}");
            assert!((s2 - s).abs() < 0.04 * s.max(0.1), "weight {s} -> {s2}");
        }
        assert_eq!(unpack_surface(0.0), None);
        assert_eq!(unpack_surface(2.5), None);
    }

    #[test]
    fn validation_rejects_nonsense() {
        let ok = ScreenSpaceReflections::default();
        assert!(ok.validate().is_ok());
        for bad in [
            ScreenSpaceReflections {
                intensity: 1.5,
                ..ok
            },
            ScreenSpaceReflections {
                max_distance_m: 0.0,
                ..ok
            },
            ScreenSpaceReflections {
                thickness_m: f32::NAN,
                ..ok
            },
            ScreenSpaceReflections {
                max_roughness: 0.0,
                ..ok
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }

    #[test]
    fn a_floor_mirrors_a_wall_and_a_miss_keeps_the_probe() {
        // A floor at y = -1 and a wall at z = -6 filling the far half; the camera looks along -Z.
        let (w, h) = (64usize, 64usize);
        let f = frame(w, h);
        let env = Environment::from_radiance(&|_| Vec3::new(0.2, 0.3, 0.5)).unwrap();
        let wall = [1.0, 0.2, 0.1];
        let (mut src, mut depth, mut gbuf) = (vec![], vec![], vec![]);
        for y in 0..h {
            for x in 0..w {
                let ndc = (
                    (x as f32 + 0.5) / w as f32 * 2.0 - 1.0,
                    1.0 - (y as f32 + 0.5) / h as f32 * 2.0,
                );
                // Ray through the pixel (view space, looking down -Z, 90 degrees).
                let dir = Vec3::new(ndc.0, ndc.1, -1.0);
                let t_floor = if dir.y < 0.0 { -1.0 / dir.y } else { f32::MAX };
                let t_wall = 6.0;
                let (t, is_floor) = if t_floor < t_wall {
                    (t_floor, true)
                } else {
                    (t_wall, false)
                };
                let z = t; // distance along the view axis equals t for dir.z = -1
                depth.push(f.z_near / z);
                if is_floor {
                    src.push([0.1, 0.1, 0.1]);
                    gbuf.push([0.0, 1.0, 0.0, pack_surface(0.1, 0.1)]);
                } else {
                    src.push(wall);
                    gbuf.push([0.0, 0.0, 1.0, 0.0]);
                }
            }
        }
        let s = ScreenSpaceReflections {
            max_distance_m: 30.0,
            ..Default::default()
        };
        let out = s.apply_image(&f, &src, &depth, &gbuf, w, h, &env, 1.0);
        // Low on the screen the floor mirrors the wall: red replaces the blue probe.
        let low = out[(h * 3 / 4) * w + w / 2];
        let base = src[(h * 3 / 4) * w + w / 2];
        assert!(
            low[0] > base[0] + 0.03 && low[2] < base[2] - 0.02,
            "the wall's red replaces the probe's blue: {low:?} from {base:?}"
        );
        // The wall itself is untouched.
        assert_eq!(out[(h / 4) * w + w / 2], src[(h / 4) * w + w / 2]);
        // A rough floor keeps only the probe: no change at all.
        let rough: Vec<[f32; 4]> = gbuf
            .iter()
            .map(|g| {
                if g[3] < -0.5 {
                    [g[0], g[1], g[2], pack_surface(0.9, 0.1)]
                } else {
                    *g
                }
            })
            .collect();
        assert_eq!(
            s.apply_image(&f, &src, &depth, &rough, w, h, &env, 1.0),
            src
        );
    }
}
