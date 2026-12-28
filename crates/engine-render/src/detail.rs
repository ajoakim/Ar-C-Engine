//! Close-range surface detail (v1.44, ADR-0157): the CPU twins of `detail.wgsl`, which the lit
//! shader embeds after `anti_tile.wgsl` (it reads that file's value noise). A baked wall is 18 m
//! of weathering in 768 texels: at half a metre from the lens one texel is a hand's width of blur.
//! Within a few metres a surface with `PbrMaterialDesc::detail` gains a procedural relief (a height
//! field read three times for its slope) and a mottling and speckle of its albedo, in metres of the
//! surface, so they are the same size on every wall whatever its uv.

use crate::anti_tile::noise;

/// Distance step of the slope, in metres.
pub const DETAIL_STEP: f32 = 0.004;
/// Relief of strength 1, in metres.
pub const DETAIL_RELIEF_M: f32 = 0.012;

/// CPU twin of `detail_height`: a height field in `[0, 1]` of the position `p` in metres on the
/// surface, in three octaves with wavelengths of about 11, 3.2 and 0.9 cm.
#[must_use]
pub fn detail_height(p: [f32; 2]) -> f32 {
    0.4 * noise([p[0] * 9.0, p[1] * 9.0], 0xD001)
        + 0.35 * noise([p[0] * 31.0, p[1] * 31.0], 0xD002)
        + 0.25 * noise([p[0] * 113.0, p[1] * 113.0], 0xD003)
}

/// CPU twin of `detail_gain`: the albedo factor of position `p` in metres, 0.78 to 1.22 (mottling
/// of about 40 cm, grain of 8 cm, speckle of 1.6 cm).
#[must_use]
pub fn detail_gain(p: [f32; 2]) -> f32 {
    let m = 0.5 * noise([p[0] * 2.7, p[1] * 2.7], 0xD004)
        + 0.3 * noise([p[0] * 13.0, p[1] * 13.0], 0xD005)
        + 0.2 * noise([p[0] * 61.0, p[1] * 61.0], 0xD006);
    0.78 + 0.44 * m
}

/// CPU twin of `detail_fade`: 1 within 2 m of the eye, 0 from 9 m, smooth between.
#[must_use]
pub fn detail_fade(distance: f32) -> f32 {
    let x = ((distance - 2.0) / 7.0).clamp(0.0, 1.0);
    1.0 - x * x * (3.0 - 2.0 * x)
}

/// CPU twin of `detail_slope`: the tangent-space tilt `(x, y)` the relief adds at `p` (metres),
/// for strength `k` (already multiplied by the fade): the negative height gradient times the
/// relief in metres.
#[must_use]
pub fn detail_slope(p: [f32; 2], k: f32) -> [f32; 2] {
    let h = detail_height(p);
    let hx = detail_height([p[0] + DETAIL_STEP, p[1]]);
    let hy = detail_height([p[0], p[1] + DETAIL_STEP]);
    let s = -k * DETAIL_RELIEF_M / DETAIL_STEP;
    [s * (hx - h), s * (hy - h)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_height_and_the_gain_stay_in_their_ranges_and_vary_at_every_scale() {
        let (mut lo, mut hi) = (1.0_f32, 0.0_f32);
        let (mut glo, mut ghi) = (2.0_f32, 0.0_f32);
        for i in 0..2000 {
            let p = [i as f32 * 0.0137, i as f32 * 0.0071 + 0.3];
            let (h, g) = (detail_height(p), detail_gain(p));
            assert!((0.0..=1.0).contains(&h) && (0.78..=1.22).contains(&g));
            (lo, hi, glo, ghi) = (lo.min(h), hi.max(h), glo.min(g), ghi.max(g));
        }
        assert!(hi - lo > 0.4 && ghi - glo > 0.2, "{lo} {hi} {glo} {ghi}");
        // Two points a wavelength of the finest octave apart differ: there is detail at 1.4 cm.
        let d: f32 = (0..200)
            .map(|i| {
                let p = [i as f32 * 0.0311, 0.7];
                (detail_height(p) - detail_height([p[0] + 0.007, p[1]])).abs()
            })
            .sum();
        assert!(d / 200.0 > 0.002, "{}", d / 200.0);
    }

    #[test]
    fn the_fade_is_one_near_zero_far_and_never_rises() {
        assert_eq!((detail_fade(0.5), detail_fade(2.0)), (1.0, 1.0));
        assert_eq!(detail_fade(9.0), 0.0);
        let mut last = 1.0;
        for i in 0..200 {
            let f = detail_fade(i as f32 * 0.06);
            assert!(f <= last + 1e-6);
            last = f;
        }
    }

    #[test]
    fn the_slope_is_a_few_degrees_at_full_strength() {
        let mut worst = 0.0_f32;
        let mut mean = 0.0_f32;
        for i in 0..1000 {
            let s = detail_slope([i as f32 * 0.0173, i as f32 * 0.0091], 1.0);
            let t = s[0].hypot(s[1]);
            worst = worst.max(t);
            mean += t / 1000.0;
        }
        assert!(mean > 0.05 && worst < 0.8, "mean {mean} worst {worst}");
    }
}
