//! Light shafts (v1.22): a screen-space radial march towards the sun, as plain data with a CPU
//! reference (no GPU types).
//!
//! Each pixel marches a fixed number of samples along the line from itself towards the sun's
//! screen position; a sample that lands on the sky (depth 0 under reverse-Z) lets sunlight
//! through, one that lands on geometry blocks it, and the shaft is the decay-weighted share of
//! open samples (normalised, so a fully open ray is 1). It is added to the HDR image after the fog and the transparent resolve, before the
//! exposure and the bloom, scaled by how close the pixel is to the sun on the screen (squared
//! falloff to three quarters of the diagonal). Where the sun is behind the camera there are no
//! shafts. Gaps between buildings and trees against a low sun therefore stream rays across the
//! picture.

use glam::{Mat4, Vec3, Vec4};

use crate::error::RenderError;

/// Samples per pixel.
pub const SHAFT_SAMPLES: usize = 48;

/// Light shaft settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightShafts {
    /// Strength of the shaft: its radiance is `color * intensity` where every sample is open.
    pub intensity: f32,
    /// Fraction of the distance to the sun that each ray marches, `[0.1, 1]`.
    pub density: f32,
    /// Weight kept from one sample to the next along the ray, `[0.85, 1]`.
    pub decay: f32,
    /// Unit vector towards the sun, in the camera-relative world axes.
    pub sun_dir: [f32; 3],
    /// Linear radiance of the shafts (the sun's colour, scaled by the app).
    pub color: [f32; 3],
}

impl Default for LightShafts {
    fn default() -> Self {
        Self {
            intensity: 0.0,
            density: 0.9,
            decay: 0.96,
            sun_dir: [0.0, 1.0, 0.0],
            color: [1.0; 3],
        }
    }
}

/// The camera: the camera-relative view-projection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShaftFrame {
    /// Camera-relative view-projection (reversed-Z, infinite far).
    pub view_proj: Mat4,
}

fn smooth_falloff(dist: f32, reach: f32) -> f32 {
    let k = 1.0 - (dist / reach).clamp(0.0, 1.0);
    k * k
}

/// The 4x4 Bayer matrix by bit arithmetic, in `[0, 1)` (the shader's twin).
fn bayer(x: u32, y: u32) -> f32 {
    let (xm, ym) = (x & 3, y & 3);
    let v = ((xm ^ ym) & 1) * 8 + (ym & 1) * 4 + (((xm ^ ym) >> 1) & 1) * 2 + ((ym >> 1) & 1);
    v as f32 / 16.0
}

impl LightShafts {
    /// True when the pass changes the image.
    pub fn is_active(&self) -> bool {
        self.intensity > 0.0
    }

    /// Check every value is finite and in range.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] (the engine's "setting out of range" error).
    pub fn validate(&self) -> Result<(), RenderError> {
        let dir = Vec3::from_array(self.sun_dir);
        let ok = (0.0..=8.0).contains(&self.intensity)
            && (0.1..=1.0).contains(&self.density)
            && (0.85..=1.0).contains(&self.decay)
            && dir.is_finite()
            && (dir.length() - 1.0).abs() < 1.0e-3
            && self.color.iter().all(|c| c.is_finite() && *c >= 0.0);
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("light shafts out of range"))
        }
    }

    /// The sun's position on the screen in pixels, `None` when it is behind the camera.
    pub fn sun_pixel(&self, f: &ShaftFrame, w: usize, h: usize) -> Option<[f32; 2]> {
        let c = f.view_proj * Vec4::new(self.sun_dir[0], self.sun_dir[1], self.sun_dir[2], 0.0);
        if c.w <= 1.0e-4 {
            return None;
        }
        Some([
            (c.x / c.w * 0.5 + 0.5) * w as f32,
            (0.5 - c.y / c.w * 0.5) * h as f32,
        ])
    }

    /// CPU reference of the pass: the image after the shafts. `src` is the HDR image and `depth`
    /// the raw reversed-Z depth, both row-major `w` by `h`.
    pub fn apply_image(
        &self,
        f: &ShaftFrame,
        src: &[[f32; 3]],
        depth: &[f32],
        w: usize,
        h: usize,
    ) -> Vec<[f32; 3]> {
        let Some(sun) = self.sun_pixel(f, w, h) else {
            return src.to_vec();
        };
        let reach = 0.75 * ((w * w + h * h) as f32).sqrt();
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let c = src[y * w + x];
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let d = [sun[0] - p[0], sun[1] - p[1]];
                let fall = smooth_falloff((d[0] * d[0] + d[1] * d[1]).sqrt(), reach);
                if fall <= 0.0 {
                    out.push(c);
                    continue;
                }
                let step = [
                    d[0] * self.density / SHAFT_SAMPLES as f32,
                    d[1] * self.density / SHAFT_SAMPLES as f32,
                ];
                let jitter = bayer(x as u32, y as u32);
                let (mut acc, mut wsum, mut atten) = (0.0_f32, 0.0_f32, 1.0_f32);
                for i in 0..SHAFT_SAMPLES {
                    let k = i as f32 + jitter;
                    let qx = (p[0] + step[0] * k).floor().clamp(0.0, w as f32 - 1.0) as usize;
                    let qy = (p[1] + step[1] * k).floor().clamp(0.0, h as f32 - 1.0) as usize;
                    if depth[qy * w + qx] <= 0.0 {
                        acc += atten;
                    }
                    wsum += atten;
                    atten *= self.decay;
                }
                let s = acc / wsum * fall * self.intensity;
                out.push([
                    c[0] + self.color[0] * s,
                    c[1] + self.color[1] * s,
                    c[2] + self.color[2] * s,
                ]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> ShaftFrame {
        ShaftFrame {
            view_proj: glam::camera::rh::proj::directx::perspective_infinite_reverse(
                std::f32::consts::FRAC_PI_2,
                1.0,
                0.1,
            ),
        }
    }

    fn shafts(sun_dir: Vec3) -> LightShafts {
        LightShafts {
            intensity: 1.0,
            sun_dir: sun_dir.normalize().to_array(),
            ..LightShafts::default()
        }
    }

    #[test]
    fn the_sun_projects_where_it_is_and_vanishes_behind_the_camera() {
        let f = frame();
        let ahead = shafts(Vec3::new(0.0, 0.0, -1.0))
            .sun_pixel(&f, 64, 64)
            .unwrap();
        assert!(
            (ahead[0] - 32.0).abs() < 0.01 && (ahead[1] - 32.0).abs() < 0.01,
            "{ahead:?}"
        );
        let up = shafts(Vec3::new(0.0, 1.0, -1.0))
            .sun_pixel(&f, 64, 64)
            .unwrap();
        assert!(up[1] < 1.0, "45 degrees up is the top edge: {up:?}");
        assert!(
            shafts(Vec3::new(0.0, 0.0, 1.0))
                .sun_pixel(&f, 64, 64)
                .is_none()
        );
    }

    #[test]
    fn open_sky_gives_a_shaft_and_a_wall_gives_none() {
        let (w, h) = (32usize, 32usize);
        let src = vec![[0.1; 3]; w * h];
        let s = shafts(Vec3::new(0.0, 0.0, -1.0));
        // All sky: every pixel within reach of the sun brightens, the sun's own pixel most.
        let open = s.apply_image(&frame(), &src, &vec![0.0; w * h], w, h);
        assert!(open[16 * w + 16][0] > 0.9, "{:?}", open[16 * w + 16]);
        assert!(open[0][0] > 0.1 && open[0][0] < open[16 * w + 16][0]);
        // All geometry: nothing is added.
        assert_eq!(s.apply_image(&frame(), &src, &vec![0.5; w * h], w, h), src);
        // A pillar left of the centre: a pixel behind it (further from the sun, same row) is
        // darker than the same pixel with open sky.
        let mut depth = vec![0.0; w * h];
        for y in 0..h {
            for x in 6..10 {
                depth[y * w + x] = 0.5;
            }
        }
        let blocked = s.apply_image(&frame(), &src, &depth, w, h);
        assert!(blocked[16 * w + 2][0] < open[16 * w + 2][0] - 0.05);
        // No sun in view: the image is returned unchanged.
        assert_eq!(
            shafts(Vec3::new(0.0, 0.0, 1.0)).apply_image(&frame(), &src, &vec![0.0; w * h], w, h),
            src
        );
    }

    #[test]
    fn validation_rejects_nonsense() {
        let ok = shafts(Vec3::Y);
        assert!(ok.validate().is_ok());
        for bad in [
            LightShafts {
                intensity: -1.0,
                ..ok
            },
            LightShafts { density: 0.0, ..ok },
            LightShafts { decay: 0.5, ..ok },
            LightShafts {
                sun_dir: [0.0; 3],
                ..ok
            },
            LightShafts {
                color: [f32::NAN, 0.0, 0.0],
                ..ok
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }
}
