//! Anti-tiling of repeating textures (v1.37, ADR-0150): the CPU twins of `anti_tile.wgsl`, which
//! the lit shader embeds verbatim. A texture that repeats every few metres shows its period on
//! paving, roofs and ground; hex tiling gives every patch of the surface its own random offset into
//! the tile, and a large-scale mask varies the albedo over tens of metres.
//!
//! Integer hashing plus `+ - * /` and `floor` in `f32`, no `powi` or transcendental, so the shader
//! and these functions differ only by float rounding.

/// The three corners of the hex-grid triangle holding a point: the offset each owns and the
/// weight of its read (the weights sum to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexTile {
    /// Offsets into the tile (uv units), one per corner.
    pub offsets: [[f32; 2]; 3],
    /// Blend weights, the seventh power of the barycentric coordinates, normalised.
    pub weights: [f32; 3],
}

fn pcg(v: u32) -> u32 {
    let s = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277_803_737);
    (w >> 22) ^ w
}

const UNIT: f32 = 1.0 / 16_777_216.0;

/// CPU twin of `hex_offset`: a random offset in `[0, 1)` squared for a grid corner.
#[must_use]
pub fn hex_offset(v: [i32; 2]) -> [f32; 2] {
    let h =
        pcg((v[0] as u32).wrapping_mul(0x9E37_79B1) ^ pcg((v[1] as u32).wrapping_add(0x85EB_CA6B)));
    let g = pcg(h.wrapping_add(0x68E3_1DA4));
    [(h >> 8) as f32 * UNIT, (g >> 8) as f32 * UNIT]
}

/// CPU twin of `hex_tile`: the corners, their offsets and blend weights at `uv` (texture repeats).
#[must_use]
pub fn hex_tile(uv: [f32; 2]) -> HexTile {
    let st = [uv[0] * 3.464_101_6, uv[1] * 3.464_101_6];
    let sk = [st[0], 1.154_700_5 * st[1] - 0.577_350_27 * st[0]];
    let base = [sk[0].floor(), sk[1].floor()];
    let fr = [sk[0] - base[0], sk[1] - base[1]];
    let z = 1.0 - fr[0] - fr[1];
    let s = if z <= 0.0 { 1.0 } else { 0.0 };
    let s2 = 2.0 * s - 1.0;
    let w = [-z * s2, s - fr[1] * s2, s - fr[0] * s2];
    let b = [base[0] as i32, base[1] as i32];
    let si = s as i32;
    let offsets = [
        hex_offset([b[0] + si, b[1] + si]),
        hex_offset([b[0] + si, b[1] + 1 - si]),
        hex_offset([b[0] + 1 - si, b[1] + si]),
    ];
    let p = w.map(|x| {
        let a = x * x;
        a * a * a * x
    });
    let sum = p[0] + p[1] + p[2];
    HexTile {
        offsets,
        weights: p.map(|x| x / sum),
    }
}

fn cell(c: [i32; 2], salt: u32) -> f32 {
    let h = pcg((c[0] as u32).wrapping_mul(0x9E37_79B1) ^ pcg((c[1] as u32).wrapping_add(salt)));
    (h >> 8) as f32 * UNIT
}

pub(crate) fn noise(p: [f32; 2], salt: u32) -> f32 {
    let i = [p[0].floor(), p[1].floor()];
    let f = [p[0] - i[0], p[1] - i[1]];
    let u = f.map(|x| x * x * (3.0 - 2.0 * x));
    let c = [i[0] as i32, i[1] as i32];
    let a = cell(c, salt);
    let b = cell([c[0] + 1, c[1]], salt);
    let d = cell([c[0], c[1] + 1], salt);
    let e = cell([c[0] + 1, c[1] + 1], salt);
    let mix = |x: f32, y: f32, t: f32| x + (y - x) * t;
    mix(mix(a, b, u[0]), mix(d, e, u[0]), u[1])
}

/// CPU twin of `macro_mask`: smooth variation in `[0, 1]` over `uv`, wavelengths of about 11 and 4
/// texture repeats.
#[must_use]
pub fn macro_mask(uv: [f32; 2]) -> f32 {
    0.65 * noise([uv[0] * 0.09, uv[1] * 0.09], 0x1234)
        + 0.35 * noise([uv[0] * 0.25, uv[1] * 0.25], 0x5678)
}

/// CPU twin of `macro_gain`: the albedo factor of mask value `m` at strength `k`.
#[must_use]
pub fn macro_gain(m: f32, k: f32) -> f32 {
    1.0 + 0.2 * k * (2.0 * m - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weights_sum_to_one_and_one_patch_dominates_most_of_the_plane() {
        let (mut dominant, mut n) = (0, 0);
        for i in 0..200 {
            for j in 0..200 {
                let t = hex_tile([i as f32 * 0.0731 - 3.0, j as f32 * 0.0517 - 2.0]);
                let s: f32 = t.weights.iter().sum();
                assert!((s - 1.0).abs() < 1e-5, "{s}");
                dominant += usize::from(t.weights.iter().any(|w| *w > 0.9));
                n += 1;
            }
        }
        assert!(dominant * 10 > n * 6, "{dominant} of {n}");
    }

    #[test]
    fn the_offsets_differ_between_patches_and_stay_in_the_tile() {
        let mut seen = std::collections::HashSet::new();
        for x in -5..5 {
            for y in -5..5 {
                let o = hex_offset([x, y]);
                assert!((0.0..1.0).contains(&o[0]) && (0.0..1.0).contains(&o[1]));
                seen.insert((o[0].to_bits(), o[1].to_bits()));
            }
        }
        assert_eq!(seen.len(), 100);
    }

    #[test]
    fn the_mask_is_smooth_and_spread() {
        let (mut lo, mut hi) = (1.0f32, 0.0f32);
        for i in 0..400 {
            let m = macro_mask([i as f32 * 0.37, i as f32 * 0.11]);
            assert!((0.0..=1.0).contains(&m));
            lo = lo.min(m);
            hi = hi.max(m);
            let n = macro_mask([i as f32 * 0.37 + 0.01, i as f32 * 0.11]);
            assert!((m - n).abs() < 0.01, "not smooth");
        }
        assert!(hi - lo > 0.3, "{lo} {hi}");
        assert_eq!(macro_gain(0.5, 1.0), 1.0);
    }
}
