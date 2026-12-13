//! Mip chains for the lab's maps (Phase 55, ADR-0070).
//!
//! Each map gets the levels below its base, built with a 2x2 box filter on 8-bit texels. The
//! albedo (sRGB) is averaged in linear light and re-encoded, so a minified checker stays mid grey
//! instead of darkening; the other maps are linear. The chains are built on the CPU only: the GPU
//! pass receives the same bytes, so generation cannot differ between the two renderers.

use std::sync::{Arc, OnceLock};

use crate::import::ImportedTexture;
use crate::lab::{encode_srgb, srgb_table};

/// One level of a chain (RGBA8, like the base).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// Tightly packed RGBA8.
    pub rgba8: Vec<u8>,
}

/// The levels below a base map, from half size down to 1 x 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapMips {
    /// Level 1, 2, ... (level 0 is the base texture itself).
    pub levels: Vec<Level>,
}

/// Mip chains of the six maps of a material in the order albedo, normal, roughness, metallic, ao,
/// height; `None` where the map is absent.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MaterialMips {
    /// One entry per map slot.
    pub maps: [Option<MapMips>; 6],
}

/// Lazily built [`MaterialMips`] of a [`crate::MaterialData`]; a clone shares the built chains.
/// Replacing a map after the first trilinear render leaves the old chain in place (build a fresh
/// `MaterialData` instead).
#[derive(Debug, Clone, Default)]
pub struct MipCache(OnceLock<Arc<MaterialMips>>);

impl MipCache {
    /// The chains of `m`, built on first use.
    pub fn get(&self, m: &crate::MaterialData) -> &MaterialMips {
        self.0.get_or_init(|| {
            let maps = [
                &m.albedo,
                &m.normal,
                &m.roughness,
                &m.metallic,
                &m.ao,
                &m.height,
            ];
            let mut out = MaterialMips::default();
            for (k, tex) in maps.into_iter().enumerate() {
                out.maps[k] = tex.as_ref().map(|t| build_chain(t, k == 0));
            }
            Arc::new(out)
        })
    }
}

/// Mip levels below the base of a `w` x `h` map (each halves, never below 1).
pub fn level_count(w: u32, h: u32) -> u32 {
    32 - w.max(h).leading_zeros() - 1
}

/// Build the chain of `base`; `srgb` averages in linear light.
pub fn build_chain(base: &ImportedTexture, srgb: bool) -> MapMips {
    let mut levels: Vec<Level> = Vec::new();
    let (mut w, mut h) = (base.width, base.height);
    let mut src: &[u8] = &base.rgba8;
    for _ in 0..level_count(w, h) {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut out = Vec::with_capacity((nw * nh * 4) as usize);
        for y in 0..nh {
            for x in 0..nw {
                let (x0, x1) = ((2 * x).min(w - 1), (2 * x + 1).min(w - 1));
                let (y0, y1) = ((2 * y).min(h - 1), (2 * y + 1).min(h - 1));
                let taps = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)];
                for c in 0..4 {
                    let at = |(tx, ty): (u32, u32)| src[((ty * w + tx) * 4) as usize + c];
                    let v = if srgb && c < 3 {
                        let t = srgb_table();
                        let sum: f32 = taps.iter().map(|&p| t[at(p) as usize]).sum();
                        encode_srgb(sum * 0.25)
                    } else {
                        let sum: u32 = taps.iter().map(|&p| u32::from(at(p))).sum();
                        ((sum + 2) / 4) as u8
                    };
                    out.push(v);
                }
            }
        }
        levels.push(Level {
            width: nw,
            height: nh,
            rgba8: out,
        });
        (w, h) = (nw, nh);
        src = &levels[levels.len() - 1].rgba8;
    }
    MapMips { levels }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tex(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> ImportedTexture {
        let mut rgba8 = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = f(x, y);
                rgba8.extend_from_slice(&[v, v, v, 255]);
            }
        }
        ImportedTexture {
            width: w,
            height: h,
            rgba8,
        }
    }

    #[test]
    fn chain_halves_down_to_one_texel_and_handles_odd_sizes() {
        assert_eq!(level_count(512, 512), 9);
        assert_eq!(level_count(8, 2), 3);
        assert_eq!(level_count(1, 1), 0);
        let c = build_chain(&tex(8, 2, |x, _| x as u8 * 30), false);
        let dims: Vec<_> = c.levels.iter().map(|l| (l.width, l.height)).collect();
        assert_eq!(dims, [(4, 1), (2, 1), (1, 1)]);
        let c = build_chain(&tex(5, 3, |_, _| 100), false);
        assert!(
            c.levels
                .iter()
                .all(|l| l.rgba8.iter().step_by(4).all(|v| *v == 100))
        );
    }

    #[test]
    fn srgb_chain_averages_in_linear_light() {
        // A black and white checker: linear mean 0.5 is sRGB 188, not the naive 128.
        let c = build_chain(
            &tex(2, 2, |x, y| if (x + y) % 2 == 0 { 0 } else { 255 }),
            true,
        );
        assert_eq!(c.levels[0].rgba8[0], 188);
        let lin = build_chain(
            &tex(2, 2, |x, y| if (x + y) % 2 == 0 { 0 } else { 255 }),
            false,
        );
        assert_eq!(lin.levels[0].rgba8[0], 128);
    }
}
