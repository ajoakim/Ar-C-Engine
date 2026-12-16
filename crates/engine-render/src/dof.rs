//! Depth of field (v1.21): a gather blur sized by each pixel's circle of confusion, as plain data
//! with a CPU reference (no GPU types).
//!
//! It runs on the display-encoded frame after tone mapping and temporal resolve, before the grade,
//! and reads the scene depth (reversed-Z, infinite far plane, so the raw value is `z_near / z`).
//! The circle of confusion of a pixel at distance `z` focused at `F` is `|1 - F / z|` times
//! `radius_px`, at most `radius_px`: the sky (infinitely far) gets the full blur. Each pixel
//! gathers 24 taps of a Vogel disc scaled by its own circle, a tap counting in proportion to how
//! far its own circle reaches back to the pixel (a sharp nearer object does not smear into a
//! blurred pixel behind it, and a blurred one spreads over what is behind it).

use crate::error::RenderError;

/// Number of gather taps.
pub const DOF_TAPS: usize = 24;
/// Largest blur radius in pixels.
pub const DOF_MAX_RADIUS_PX: f32 = 12.0;

/// The tap offsets: a Vogel (golden angle) disc of radius 1, the same table as the shader's.
pub const DOF_DISC: [[f32; 2]; DOF_TAPS] = [
    [0.1443, 0.0],
    [-0.1843, 0.1689],
    [0.0282, -0.3215],
    [0.2324, 0.3031],
    [-0.4264, -0.0754],
    [0.4039, -0.2569],
    [-0.1351, 0.5026],
    [-0.2577, -0.4961],
    [0.559, 0.2041],
    [-0.5816, 0.2401],
    [0.2803, -0.5991],
    [0.2072, 0.6605],
    [-0.6244, -0.3619],
    [0.7325, -0.161],
    [-0.447, 0.6359],
    [-0.1033, -0.797],
    [0.634, 0.5343],
    [-0.8532, 0.0353],
    [0.6223, -0.6193],
    [-0.0416, 0.9004],
    [-0.5922, -0.7096],
    [0.938, 0.1262],
    [-0.7948, 0.553],
    [0.2172, -0.9654],
];

/// Depth of field settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DepthOfField {
    /// Distance in metres that is in focus.
    pub focus_m: f32,
    /// Blur radius in pixels of what is infinitely far (and of what is at half the focus
    /// distance or nearer), 0 to [`DOF_MAX_RADIUS_PX`]. 0 turns the pass off.
    pub radius_px: f32,
}

impl DepthOfField {
    /// True when the pass changes the image.
    pub fn is_active(&self) -> bool {
        self.radius_px >= 0.5
    }

    /// Check every value is finite and in range.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] (the engine's "setting out of range" error).
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = self.focus_m.is_finite()
            && self.focus_m > 0.0
            && (0.0..=DOF_MAX_RADIUS_PX).contains(&self.radius_px);
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("depth of field out of range"))
        }
    }

    /// Circle of confusion radius in pixels for a raw reversed-Z depth `d` (0 is infinitely far).
    pub fn coc(&self, d: f32, z_near: f32) -> f32 {
        if d <= 0.0 {
            return self.radius_px;
        }
        ((1.0 - self.focus_m * d / z_near).abs() * self.radius_px).min(self.radius_px)
    }

    /// CPU reference of the pass on an image of display-linear colours and a depth image of the
    /// same size (row-major, `w` by `h`, raw reversed-Z values).
    pub fn apply_image(
        &self,
        src: &[[f32; 3]],
        depth: &[f32],
        w: usize,
        h: usize,
        z_near: f32,
    ) -> Vec<[f32; 3]> {
        let idx = |x: i64, y: i64| {
            y.clamp(0, h as i64 - 1) as usize * w + x.clamp(0, w as i64 - 1) as usize
        };
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h as i64 {
            for x in 0..w as i64 {
                let c0 = self.coc(depth[idx(x, y)], z_near);
                let mut acc = src[idx(x, y)];
                if c0 < 0.5 {
                    out.push(acc);
                    continue;
                }
                let mut wsum = 1.0_f32;
                for t in DOF_DISC {
                    let (ox, oy) = (t[0] * c0, t[1] * c0);
                    let i = idx(x + (ox + 0.5).floor() as i64, y + (oy + 0.5).floor() as i64);
                    let cs = self.coc(depth[i], z_near);
                    let d = (ox * ox + oy * oy).sqrt();
                    let wt = (cs - d + 1.0).clamp(0.0, 1.0);
                    for k in 0..3 {
                        acc[k] += wt * src[i][k];
                    }
                    wsum += wt;
                }
                out.push([acc[0] / wsum, acc[1] / wsum, acc[2] / wsum]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: DepthOfField = DepthOfField {
        focus_m: 10.0,
        radius_px: 8.0,
    };

    #[test]
    fn the_circle_is_zero_at_focus_and_full_at_infinity() {
        let z_near = 0.1;
        assert!(D.coc(z_near / 10.0, z_near) < 1.0e-5);
        assert_eq!(D.coc(0.0, z_near), 8.0);
        assert_eq!(D.coc(z_near / 1.0e6, z_near).round(), 8.0);
        // Nearer than half the focus distance saturates, in between is monotone.
        assert_eq!(D.coc(z_near / 2.0, z_near), 8.0);
        let a = D.coc(z_near / 8.0, z_near);
        let b = D.coc(z_near / 5.0, z_near);
        assert!(0.0 < a && a < b && b < 8.0, "{a} {b}");
    }

    #[test]
    fn a_pixel_in_focus_is_untouched_and_a_far_one_averages_its_neighbours() {
        let (w, h) = (16usize, 16usize);
        let z_near = 0.1;
        let src: Vec<[f32; 3]> = (0..w * h)
            .map(|i| {
                if (i % w + i / w) % 2 == 0 {
                    [1.0; 3]
                } else {
                    [0.0; 3]
                }
            })
            .collect();
        let focus = vec![z_near / 10.0; w * h];
        assert_eq!(D.apply_image(&src, &focus, w, h, z_near), src);
        let far = vec![0.0; w * h];
        let out = D.apply_image(&src, &far, w, h, z_near);
        let v = out[8 * w + 8][0];
        assert!(
            (0.3..0.7).contains(&v),
            "a chequerboard averages to grey: {v}"
        );
    }

    #[test]
    fn validation_rejects_nonsense() {
        assert!(D.validate().is_ok());
        for bad in [
            DepthOfField { focus_m: 0.0, ..D },
            DepthOfField {
                radius_px: 13.0,
                ..D
            },
            DepthOfField {
                focus_m: f32::NAN,
                ..D
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }
}
