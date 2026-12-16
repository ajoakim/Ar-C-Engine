//! Finishing chain settings (Phase 27, GRADE-01): extra tone-mapping operators, a 3D colour
//! look-up table and a vignette, as plain data with CPU references (no GPU types).
//!
//! The grade runs after tone mapping, on the display-encoded (sRGB) colour, in its own pass that
//! only exists when [`GradeSettings::is_active`]. The default settings are inactive, so the frame
//! of an app that does not ask for a grade is unchanged.
//!
//! References: Hable, "Filmic Tonemapping Operators" (GDC 2010, the Uncharted 2 curve);
//! Khronos, "PBR Neutral Tone Mapper" (2024); Adobe, "Cube LUT Specification 1.0".

use crate::error::RenderError;

/// Largest side of a colour LUT cube.
pub const MAX_LUT_SIZE: u32 = 64;
/// Smallest side of a colour LUT cube.
pub const MIN_LUT_SIZE: u32 = 2;

/// Uncharted 2 partial curve.
fn hable_partial(x: f32) -> f32 {
    const A: f32 = 0.15;
    const B: f32 = 0.50;
    const C: f32 = 0.10;
    const D: f32 = 0.20;
    const E: f32 = 0.02;
    const F: f32 = 0.30;
    ((x * (A * x + C * B) + D * E) / (x * (A * x + B) + D * F)) - E / F
}

/// Hable (Uncharted 2) filmic curve for one channel with the exposure bias 2 and white point 11.2,
/// clamped to [0, 1].
pub fn filmic_channel(x: f32) -> f32 {
    let x = x.clamp(0.0, 65_504.0);
    (hable_partial(2.0 * x) / hable_partial(11.2)).clamp(0.0, 1.0)
}

/// Khronos PBR Neutral tone mapper for one colour: a near-identity below 0.76 that keeps hue and
/// saturation, with a smooth shoulder above it.
pub fn neutral_rgb(c: [f32; 3]) -> [f32; 3] {
    const START: f32 = 0.8 - 0.04;
    const DESAT: f32 = 0.15;
    let c = [c[0].max(0.0), c[1].max(0.0), c[2].max(0.0)];
    let x = c[0].min(c[1]).min(c[2]);
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let c = [c[0] - offset, c[1] - offset, c[2] - offset];
    let peak = c[0].max(c[1]).max(c[2]);
    if peak < START {
        return c;
    }
    let d = 1.0 - START;
    let new_peak = 1.0 - d * d / (peak + d - START);
    let s = new_peak / peak;
    let g = 1.0 - 1.0 / (DESAT * (peak - new_peak) + 1.0);
    let mix = |v: f32| (v * s) * (1.0 - g) + new_peak * g;
    [mix(c[0]), mix(c[1]), mix(c[2])]
}

/// sRGB electro-optical transfer: encoded to linear.
pub fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB opto-electronic transfer: linear to encoded.
pub fn linear_to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// A 3D colour look-up table: `size^3` RGB entries in `[0, 1]`, red varying fastest (the layout of
/// the Adobe `.cube` format). It maps display-encoded colour to display-encoded colour.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorLut {
    /// Cube side (2 to 64).
    pub size: u32,
    /// `size^3` entries, index `r + size * (g + size * b)`.
    pub data: Vec<[f32; 3]>,
}

impl ColorLut {
    /// The neutral LUT: every colour maps to itself.
    pub fn identity(size: u32) -> Self {
        let size = size.clamp(MIN_LUT_SIZE, MAX_LUT_SIZE);
        let n = size as usize;
        let step = 1.0 / (n - 1) as f32;
        let mut data = Vec::with_capacity(n * n * n);
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    data.push([r as f32 * step, g as f32 * step, b as f32 * step]);
                }
            }
        }
        Self { size, data }
    }

    /// Parse an Adobe `.cube` 3D LUT. Supports `TITLE`, `LUT_3D_SIZE`, the default domain
    /// `0 0 0` to `1 1 1` and comments; 1D tables and other domains are rejected.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] (the engine's "setting out of range" error) when the
    /// text is not a valid 3D cube.
    pub fn from_cube(text: &str) -> Result<Self, RenderError> {
        let bad = |what: &'static str| RenderError::InvalidLight(what);
        let mut size = 0u32;
        let mut data: Vec<[f32; 3]> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("TITLE") {
                continue;
            }
            if let Some(v) = line.strip_prefix("LUT_3D_SIZE") {
                size = v.trim().parse().map_err(|_| bad("cube LUT size"))?;
                if !(MIN_LUT_SIZE..=MAX_LUT_SIZE).contains(&size) {
                    return Err(bad("cube LUT size out of range"));
                }
                continue;
            }
            if line.starts_with("LUT_1D_SIZE") {
                return Err(bad("1D cube LUTs are not supported"));
            }
            if let Some(v) = line.strip_prefix("DOMAIN_MIN") {
                if v.split_whitespace().any(|t| t.parse::<f32>() != Ok(0.0)) {
                    return Err(bad("cube LUT domain must be 0 to 1"));
                }
                continue;
            }
            if let Some(v) = line.strip_prefix("DOMAIN_MAX") {
                if v.split_whitespace().any(|t| t.parse::<f32>() != Ok(1.0)) {
                    return Err(bad("cube LUT domain must be 0 to 1"));
                }
                continue;
            }
            let vals: Vec<f32> = line
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .map_err(|_| bad("cube LUT entry"))?;
            let [r, g, b] = vals[..] else {
                return Err(bad("cube LUT entry"));
            };
            data.push([r, g, b]);
        }
        let lut = Self { size, data };
        lut.validate()?;
        Ok(lut)
    }

    /// Check the size and that every entry is finite and in `[0, 1]`.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] when the table is malformed.
    pub fn validate(&self) -> Result<(), RenderError> {
        let n = self.size as usize;
        if !(MIN_LUT_SIZE..=MAX_LUT_SIZE).contains(&self.size) || self.data.len() != n * n * n {
            return Err(RenderError::InvalidLight("cube LUT size mismatch"));
        }
        if self
            .data
            .iter()
            .any(|e| e.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)))
        {
            return Err(RenderError::InvalidLight("cube LUT entry out of range"));
        }
        Ok(())
    }

    /// Trilinear lookup of an encoded colour (CPU twin of the grade shader's 3D texture sample).
    pub fn sample(&self, c: [f32; 3]) -> [f32; 3] {
        let n = self.size as usize;
        let at = |r: usize, g: usize, b: usize| self.data[r + n * (g + n * b)];
        let f = |v: f32| v.clamp(0.0, 1.0) * (n - 1) as f32;
        let (x, y, z) = (f(c[0]), f(c[1]), f(c[2]));
        let (x0, y0, z0) = (x.floor(), y.floor(), z.floor());
        let (fx, fy, fz) = (x - x0, y - y0, z - z0);
        let (x0, y0, z0) = (x0 as usize, y0 as usize, z0 as usize);
        let (x1, y1, z1) = (
            (x0 + 1).min(n - 1),
            (y0 + 1).min(n - 1),
            (z0 + 1).min(n - 1),
        );
        let mut out = [0.0; 3];
        for (k, o) in out.iter_mut().enumerate() {
            let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
            let c00 = lerp(at(x0, y0, z0)[k], at(x1, y0, z0)[k], fx);
            let c10 = lerp(at(x0, y1, z0)[k], at(x1, y1, z0)[k], fx);
            let c01 = lerp(at(x0, y0, z1)[k], at(x1, y0, z1)[k], fx);
            let c11 = lerp(at(x0, y1, z1)[k], at(x1, y1, z1)[k], fx);
            *o = lerp(lerp(c00, c10, fy), lerp(c01, c11, fy), fz);
        }
        out
    }

    /// A cheap content key (FNV-1a over the size and the bits) for change detection.
    pub fn key(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64 ^ u64::from(self.size);
        for e in &self.data {
            for v in e {
                h = (h ^ u64::from(v.to_bits())).wrapping_mul(0x0100_0000_01b3);
            }
        }
        h
    }
}

/// Colour grade applied after tone mapping.
#[derive(Debug, Clone, PartialEq)]
pub struct GradeSettings {
    /// Colour look-up table (`None` = none).
    pub lut: Option<ColorLut>,
    /// Blend of the LUT result over the input, in `[0, 1]` (1 = the LUT).
    pub lut_strength: f32,
    /// Darkening of the frame corners in `[0, 1]` (0 = off).
    pub vignette: f32,
    /// Normalised distance from the centre (0 centre, 1 corner) where the vignette starts.
    pub vignette_radius: f32,
    /// Film grain amplitude in `[0, 0.5]` (0 = off): the colour is multiplied by `1 + grain * n`
    /// with `n` a triangular noise in `[-1, 1]` that depends on the pixel and `grain_seed` only.
    pub grain: f32,
    /// Seed of the grain (below 2^24; change it every frame for moving grain).
    pub grain_seed: u32,
    /// Chromatic aberration in `[0, 0.05]` (0 = off): red is sampled that fraction of the way out
    /// from the frame centre and blue the same fraction in, so edges fringe towards the corners.
    pub chromatic: f32,
}

impl Default for GradeSettings {
    fn default() -> Self {
        Self {
            lut: None,
            lut_strength: 1.0,
            vignette: 0.0,
            vignette_radius: 0.5,
            grain: 0.0,
            grain_seed: 0,
            chromatic: 0.0,
        }
    }
}

/// Integer hash behind the grain (exact on the CPU and in WGSL: wrapping `u32` arithmetic).
pub fn grain_hash(mut v: u32) -> u32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb_352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846c_a68b);
    v ^ (v >> 16)
}

/// Triangular grain noise in `[-1, 1)` for pixel `(x, y)` and `seed`.
pub fn grain_noise(x: u32, y: u32, seed: u32) -> f32 {
    let h1 = grain_hash(
        x.wrapping_add(y.wrapping_mul(0x9e37_79b1))
            .wrapping_add(seed.wrapping_mul(0x85eb_ca6b)),
    );
    let h2 = grain_hash(h1 ^ 0x68e3_1da4);
    (h1 >> 8) as f32 / 16_777_216.0 + (h2 >> 8) as f32 / 16_777_216.0 - 1.0
}

impl GradeSettings {
    /// True when the grade changes the image (the pass only exists then).
    pub fn is_active(&self) -> bool {
        (self.lut.is_some() && self.lut_strength > 0.0)
            || self.vignette > 0.0
            || self.grain > 0.0
            || self.chromatic > 0.0
    }

    /// Check every value is finite and in range.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] when a value is out of range or the LUT is malformed.
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = self.lut_strength.is_finite()
            && (0.0..=1.0).contains(&self.lut_strength)
            && self.vignette.is_finite()
            && (0.0..=1.0).contains(&self.vignette)
            && self.vignette_radius.is_finite()
            && (0.0..=0.95).contains(&self.vignette_radius)
            && (0.0..=0.5).contains(&self.grain)
            && self.grain_seed < (1 << 24)
            && (0.0..=0.05).contains(&self.chromatic);
        if !ok {
            return Err(RenderError::InvalidLight("grade setting out of range"));
        }
        self.lut.as_ref().map_or(Ok(()), ColorLut::validate)
    }

    /// CPU reference of the grade pass for one display-linear colour at screen position `uv`
    /// (`[0, 1]^2`, y down): LUT on the encoded colour, then the vignette in linear light.
    pub fn apply(&self, linear: [f32; 3], uv: [f32; 2]) -> [f32; 3] {
        let mut c = linear;
        if let Some(lut) = self.lut.as_ref().filter(|_| self.lut_strength > 0.0) {
            let enc = [
                linear_to_srgb(c[0]),
                linear_to_srgb(c[1]),
                linear_to_srgb(c[2]),
            ];
            let g = lut.sample(enc);
            for k in 0..3 {
                c[k] = srgb_to_linear(enc[k] + (g[k] - enc[k]) * self.lut_strength);
            }
        }
        let m = vignette_factor(uv, self.vignette, self.vignette_radius);
        [c[0] * m, c[1] * m, c[2] * m]
    }
}

impl GradeSettings {
    /// CPU reference of the whole pass on an image of display-linear colours (row-major, `w` by
    /// `h`): chromatic aberration (bilinear taps with clamped edges), then [`GradeSettings::apply`]
    /// (LUT and vignette), then the grain.
    pub fn apply_image(&self, src: &[[f32; 3]], w: usize, h: usize) -> Vec<[f32; 3]> {
        let at = |x: i64, y: i64| {
            src[y.clamp(0, h as i64 - 1) as usize * w + x.clamp(0, w as i64 - 1) as usize]
        };
        let bilinear = |px: f32, py: f32| {
            let (fx, fy) = (px - 0.5, py - 0.5);
            let (x0, y0) = (fx.floor(), fy.floor());
            let (tx, ty) = (fx - x0, fy - y0);
            let (x0, y0) = (x0 as i64, y0 as i64);
            let (a, b, c, d) = (
                at(x0, y0),
                at(x0 + 1, y0),
                at(x0, y0 + 1),
                at(x0 + 1, y0 + 1),
            );
            let mut o = [0.0; 3];
            for k in 0..3 {
                let top = a[k] + (b[k] - a[k]) * tx;
                let bottom = c[k] + (d[k] - c[k]) * tx;
                o[k] = top + (bottom - top) * ty;
            }
            o
        };
        let mut out = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut c = src[y * w + x];
                if self.chromatic > 0.0 {
                    let (ox, oy) = (
                        (px - w as f32 * 0.5) * self.chromatic,
                        (py - h as f32 * 0.5) * self.chromatic,
                    );
                    c = [
                        bilinear(px + ox, py + oy)[0],
                        c[1],
                        bilinear(px - ox, py - oy)[2],
                    ];
                }
                let uv = [px / w as f32, py / h as f32];
                let mut c = self.apply(c, uv);
                if self.grain > 0.0 {
                    let k = (1.0 + self.grain * grain_noise(x as u32, y as u32, self.grain_seed))
                        .max(0.0);
                    c = [c[0] * k, c[1] * k, c[2] * k];
                }
                out.push(c);
            }
        }
        out
    }
}

/// Vignette multiplier at `uv`: 1 inside `radius` (normalised distance, 0 centre to 1 corner),
/// falling smoothly to `1 - strength` at the corners.
pub fn vignette_factor(uv: [f32; 2], strength: f32, radius: f32) -> f32 {
    let dx = (uv[0] - 0.5) * 2.0;
    let dy = (uv[1] - 0.5) * 2.0;
    let d = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
    let t = ((d - radius) / (1.0 - radius).max(1.0e-4)).clamp(0.0, 1.0);
    1.0 - strength * t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filmic_is_monotone_and_bounded() {
        let mut last = -1.0;
        for i in 0..200 {
            let v = filmic_channel(i as f32 * 0.1);
            assert!((0.0..=1.0).contains(&v) && v >= last, "{i}: {v} < {last}");
            last = v;
        }
        assert!(filmic_channel(0.0) < 1e-6);
        assert!(filmic_channel(11.2 / 2.0) > 0.99);
    }

    #[test]
    fn neutral_is_identity_in_the_middle_and_compresses_highlights() {
        let mid = neutral_rgb([0.3, 0.4, 0.5]);
        for (a, b) in mid.iter().zip([0.26, 0.36, 0.46]) {
            // The 0.04 black offset is the only change below the shoulder.
            assert!((a - b).abs() < 1e-6, "{a} {b}");
        }
        let hot = neutral_rgb([8.0, 8.0, 8.0]);
        assert!(hot.iter().all(|v| *v < 1.0 && *v > 0.9), "{hot:?}");
        assert_eq!(neutral_rgb([0.0; 3]), [0.0; 3]);
    }

    #[test]
    fn identity_lut_maps_colours_to_themselves() {
        let lut = ColorLut::identity(17);
        for c in [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.2, 0.55, 0.9],
            [0.31, 0.07, 0.66],
        ] {
            let s = lut.sample(c);
            for k in 0..3 {
                assert!((s[k] - c[k]).abs() < 1e-5, "{c:?} -> {s:?}");
            }
        }
    }

    #[test]
    fn cube_parser_reads_a_two_cube_and_rejects_bad_input() {
        let mut text = String::from(
            "TITLE \"x\"\n# comment\nLUT_3D_SIZE 2\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n",
        );
        for e in &ColorLut::identity(2).data {
            text.push_str(&format!("{} {} {}\n", e[0], e[1], e[2]));
        }
        assert_eq!(ColorLut::from_cube(&text).unwrap(), ColorLut::identity(2));
        assert!(
            ColorLut::from_cube("LUT_3D_SIZE 2\n0 0 0\n").is_err(),
            "too few entries"
        );
        assert!(ColorLut::from_cube("LUT_1D_SIZE 4\n").is_err());
        assert!(ColorLut::from_cube("LUT_3D_SIZE 2\nDOMAIN_MAX 2 2 2\n").is_err());
        assert!(ColorLut::from_cube("LUT_3D_SIZE 99\n").is_err());
        assert!(ColorLut::from_cube("LUT_3D_SIZE 2\na b c\n").is_err());
    }

    #[test]
    fn default_grade_is_inactive_and_the_identity_lut_changes_nothing() {
        let g = GradeSettings::default();
        assert!(!g.is_active());
        assert!(g.validate().is_ok());
        let id = GradeSettings {
            lut: Some(ColorLut::identity(33)),
            ..GradeSettings::default()
        };
        assert!(id.is_active());
        let out = id.apply([0.2, 0.4, 0.6], [0.5, 0.5]);
        for (a, b) in out.iter().zip([0.2, 0.4, 0.6]) {
            assert!((a - b).abs() < 2e-3, "{a} {b}");
        }
    }

    #[test]
    fn grain_is_deterministic_zero_mean_and_bounded() {
        let n: Vec<f32> = (0..4096).map(|i| grain_noise(i % 64, i / 64, 3)).collect();
        assert!(n.iter().all(|v| (-1.0..1.0).contains(v)));
        let mean = n.iter().sum::<f32>() / n.len() as f32;
        assert!(mean.abs() < 0.03, "{mean}");
        assert_eq!(grain_noise(5, 9, 3), grain_noise(5, 9, 3));
        assert_ne!(grain_noise(5, 9, 3), grain_noise(5, 9, 4));
    }

    #[test]
    fn an_image_with_no_effect_is_unchanged_and_aberration_fringes_an_edge() {
        let (w, h) = (16, 16);
        let img: Vec<[f32; 3]> = (0..w * h)
            .map(|i| if i % w < 8 { [0.1; 3] } else { [0.9; 3] })
            .collect();
        assert_eq!(GradeSettings::default().apply_image(&img, w, h), img);
        let g = GradeSettings {
            chromatic: 0.05,
            ..GradeSettings::default()
        };
        let o = g.apply_image(&img, w, h);
        // Right of the centre red is taken from further out (brighter side) and blue from further
        // in: just right of the edge at x = 8 red is already at the bright level but blue is not.
        let p = o[8 * w + 8];
        assert_eq!(p[1], 0.9);
        assert!(p[0] >= p[2], "{p:?}");
        assert!(g.is_active());
    }

    #[test]
    fn vignette_is_one_in_the_centre_and_darkest_in_the_corners() {
        assert_eq!(vignette_factor([0.5, 0.5], 0.8, 0.5), 1.0);
        let corner = vignette_factor([0.0, 0.0], 0.8, 0.5);
        assert!((corner - 0.2).abs() < 1e-5, "{corner}");
        assert_eq!(vignette_factor([0.0, 0.0], 0.0, 0.5), 1.0);
        assert!(vignette_factor([0.9, 0.5], 0.8, 0.5) > vignette_factor([1.0, 0.0], 0.8, 0.5));
    }

    #[test]
    fn validation_rejects_out_of_range_values() {
        for g in [
            GradeSettings {
                lut_strength: 1.5,
                ..Default::default()
            },
            GradeSettings {
                vignette: -0.1,
                ..Default::default()
            },
            GradeSettings {
                vignette_radius: 1.0,
                ..Default::default()
            },
            GradeSettings {
                vignette: f32::NAN,
                ..Default::default()
            },
        ] {
            assert!(g.validate().is_err());
        }
    }

    #[test]
    fn lut_key_changes_with_content() {
        let a = ColorLut::identity(4);
        let mut b = a.clone();
        b.data[5][1] = 0.9;
        assert_ne!(a.key(), b.key());
        assert_eq!(a.key(), a.clone().key());
    }
}
