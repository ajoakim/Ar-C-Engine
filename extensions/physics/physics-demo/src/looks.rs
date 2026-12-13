//! Surface maps of the pool scene for the live window (Phase 65, ADR-0081): felt with fibre
//! detail, a walnut scan for the rails, glossy phenolic balls with printed numbers, matte rubber.
//! Everything here is plain data (RGBA8 maps) made by deterministic CPU code; the window hands the
//! maps to `Resources::create_pbr_material` and the engine's PBR shader does the shading.
//!
//! Colour maps are sRGB; normal and occlusion-roughness-metallic maps are linear (R = occlusion,
//! G = roughness, B = metallic). A normal map's +Y points towards decreasing `v` (glTF).

use crate::pool::BALL_COLORS;
use crate::pool_render::{DIGITS, DISC_COS, DOT_COS, srgb};
use physics_core::DVec3;

/// One RGBA8 image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Map {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![255; (width * height * 4) as usize],
        }
    }

    fn put(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba[i..i + 4].copy_from_slice(&rgba);
    }

    /// Texel at `(x, y)`.
    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
}

/// The maps of one surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceMaps {
    pub base: Map,
    pub normal: Option<Map>,
    pub orm: Option<Map>,
}

fn byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Hash of a lattice point to `[0, 1)` (a splitmix-style integer mix; the same on every platform).
fn hash(x: i32, y: i32, seed: u32) -> f64 {
    let mut h = u64::from(x as u32) | (u64::from(y as u32) << 32);
    h ^= u64::from(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h >> 11) as f64 / (1_u64 << 53) as f64
}

/// Value noise on a lattice of `cells x cells` that wraps, so the image tiles.
fn tile_noise(u: f64, v: f64, cells: i32, seed: u32) -> f64 {
    let (x, y) = (u * f64::from(cells), v * f64::from(cells));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let at = |dx: i32, dy: i32| {
        hash(
            (x0 as i32 + dx).rem_euclid(cells),
            (y0 as i32 + dy).rem_euclid(cells),
            seed,
        )
    };
    let a = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
    let b = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
    a + (b - a) * sy
}

/// Tangent-space normal map of a height field (wrapping at the edges): `strength` is the slope
/// per unit of height difference between neighbouring texels.
fn normal_from_height(h: &[f64], w: u32, hgt: u32, strength: f64) -> Map {
    let mut m = Map::new(w, hgt);
    let at = |x: i64, y: i64| {
        h[(y.rem_euclid(i64::from(hgt)) as usize) * w as usize
            + x.rem_euclid(i64::from(w)) as usize]
    };
    for y in 0..hgt {
        for x in 0..w {
            let (xi, yi) = (i64::from(x), i64::from(y));
            let dx = (at(xi + 1, yi) - at(xi - 1, yi)) * 0.5 * strength;
            let dy = (at(xi, yi + 1) - at(xi, yi - 1)) * 0.5 * strength;
            let l = (dx * dx + dy * dy + 1.0).sqrt();
            // Height rising with u tilts the normal towards -u; rising with v (down the image)
            // tilts it towards +up (= -v), so the green channel carries +dy.
            m.put(
                x,
                y,
                [
                    byte(0.5 - 0.5 * dx / l),
                    byte(0.5 + 0.5 * dy / l),
                    byte(0.5 + 0.5 / l),
                    255,
                ],
            );
        }
    }
    m
}

fn orm_constant(w: u32, h: u32, roughness: f64) -> Map {
    let mut m = Map::new(w, h);
    for y in 0..h {
        for x in 0..w {
            m.put(x, y, [255, byte(roughness), 0, 255]);
        }
    }
    m
}

/// Billiard cloth: a tiling weave of short fibres (height from three noise octaves and per-texel
/// grain), a slow shade variation and a very rough, very low-reflectance response. One tile is
/// 0.2 m wide in the scene (`FELT_TILE_M`). `tint` is the sRGB colour.
pub fn felt(size: u32, tint: [u8; 3], seed: u32) -> SurfaceMaps {
    let mut base = Map::new(size, size);
    let mut height = vec![0.0; (size * size) as usize];
    let c = srgb(tint);
    for y in 0..size {
        for x in 0..size {
            let (u, v) = (
                f64::from(x) / f64::from(size),
                f64::from(y) / f64::from(size),
            );
            let grain = hash(x as i32, y as i32, seed ^ 0x51);
            let fibre = tile_noise(u, v, 64, seed) * 0.5
                + tile_noise(u, v, 128, seed ^ 7) * 0.3
                + grain * 0.2;
            height[(y * size + x) as usize] = fibre;
            // Nap: a soft, stretched brightness drift on top of the grain.
            let drift = tile_noise(u * 1.0, v * 4.0, 4, seed ^ 99) - 0.5;
            let shade = 0.88 + 0.24 * fibre + 0.10 * drift;
            base.put(
                x,
                y,
                [byte(c.x * shade), byte(c.y * shade), byte(c.z * shade), 255],
            );
        }
    }
    SurfaceMaps {
        base,
        normal: Some(normal_from_height(&height, size, size, 3.0)),
        orm: Some(orm_constant(size, size, 0.96)),
    }
}

/// Metres covered by one tile of the felt and the wood maps.
pub const FELT_TILE_M: f64 = 0.2;
pub const WOOD_TILE_M: f64 = 0.35;

/// Decode a PNG into an RGBA8 map.
fn decode_png(bytes: &[u8]) -> Map {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .expect("embedded png header");
    let mut buf = vec![0; reader.output_buffer_size().expect("png size")];
    let info = reader.next_frame(&mut buf).expect("embedded png data");
    let (w, h) = (info.width, info.height);
    let src = &buf[..info.buffer_size()];
    let mut m = Map::new(w, h);
    for i in 0..(w * h) as usize {
        let px = match info.color_type {
            png::ColorType::Rgb => [src[3 * i], src[3 * i + 1], src[3 * i + 2], 255],
            png::ColorType::Rgba => [src[4 * i], src[4 * i + 1], src[4 * i + 2], src[4 * i + 3]],
            png::ColorType::Grayscale => [src[i], src[i], src[i], 255],
            png::ColorType::GrayscaleAlpha => [src[2 * i], src[2 * i], src[2 * i], src[2 * i + 1]],
            png::ColorType::Indexed => unreachable!("expanded by the decoder"),
        };
        m.put((i as u32) % w, (i as u32) / w, px);
    }
    m
}

const WOOD_ALBEDO: &[u8] = include_bytes!("../assets/pool/wood066/albedo.png");
const WOOD_NORMAL: &[u8] = include_bytes!("../assets/pool/wood066/normal.png");
const WOOD_ROUGHNESS: &[u8] = include_bytes!("../assets/pool/wood066/roughness.png");

/// The rail wood: a CC0 walnut scan (ambientCG Wood066, 512 px; `assets/pool/wood066/source.ron`).
pub fn wood() -> SurfaceMaps {
    let base = decode_png(WOOD_ALBEDO);
    let normal = decode_png(WOOD_NORMAL);
    let rough = decode_png(WOOD_ROUGHNESS);
    let mut orm = Map::new(rough.width, rough.height);
    for y in 0..rough.height {
        for x in 0..rough.width {
            orm.put(x, y, [255, rough.at(x, y)[0], 0, 255]);
        }
    }
    SurfaceMaps {
        base,
        normal: Some(normal),
        orm: Some(orm),
    }
}

/// Matte cushion rubber under its cloth: the felt weave, darker and a little coarser.
pub fn cushion(size: u32, tint: [u8; 3]) -> SurfaceMaps {
    felt(size, tint, 0xC5)
}

/// A single colour with a roughness (for lacquered fittings and the room).
pub fn flat(color: [u8; 3], roughness: f64) -> SurfaceMaps {
    let mut base = Map::new(1, 1);
    base.put(0, 0, [color[0], color[1], color[2], 255]);
    SurfaceMaps {
        base,
        normal: None,
        orm: Some(orm_constant(1, 1, roughness)),
    }
}

/// Coverage (0..1) of the printed digits of `number` at disc coordinates `(u, v)` (each in -1..1,
/// `u` to the right, `v` up): the 3x5 glyph bitmap, bilinearly smoothed and thresholded, so the
/// corners are round and the edge is anti-aliased by a ramp.
fn digit_coverage(number: u8, u: f64, v: f64, texel: f64) -> f64 {
    let digits: Vec<u8> = if number >= 10 {
        vec![number / 10, number % 10]
    } else {
        vec![number]
    };
    let cell = if digits.len() == 2 { 0.2 } else { 0.3 };
    let cols = 4 * digits.len();
    let x = (u + 0.5 * cell * (cols as f64 - 1.0)) / cell - 0.5;
    let y = (0.5 * cell * 5.0 - v) / cell - 0.5;
    let bit = |cx: i64, cy: i64| -> f64 {
        if cx < 0 || !(0..5).contains(&cy) || cx >= cols as i64 - 1 {
            return 0.0;
        }
        let (which, c) = ((cx / 4) as usize, (cx % 4) as usize);
        if c == 3 {
            return 0.0;
        }
        f64::from(DIGITS[usize::from(digits[which])][cy as usize] >> (2 - c) & 1)
    };
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (xi, yi) = (x0 as i64, y0 as i64);
    let top = bit(xi, yi) * (1.0 - fx) + bit(xi + 1, yi) * fx;
    let bottom = bit(xi, yi + 1) * (1.0 - fx) + bit(xi + 1, yi + 1) * fx;
    let value = top * (1.0 - fy) + bottom * fy;
    // Ramp one texel (in glyph cells) wide around the 0.5 contour.
    let ramp = (texel / cell).max(1e-3);
    ((value - 0.5) / ramp + 0.5).clamp(0.0, 1.0)
}

/// Whether direction `q` (ball frame) lies on a printed spot (number disc or cue dot).
pub fn is_printed(number: u8, q: DVec3) -> bool {
    if number == 0 {
        [q.x.abs(), q.y.abs(), q.z.abs()]
            .iter()
            .any(|c| *c > DOT_COS)
    } else {
        q.z.abs() > DISC_COS
    }
}

/// sRGB colour of ball `number` at `q` (ball frame); `texel` is the angular size of one texel
/// (radians) for the anti-aliased edges.
fn ball_albedo(number: u8, q: DVec3, texel: f64) -> DVec3 {
    let white = srgb(BALL_COLORS[0]);
    let ink = DVec3::splat(0.07);
    if number == 0 {
        // Cue ball: six red dots (soft edge on the cap radius).
        let edge = texel * 1.5;
        let m = [q.x.abs(), q.y.abs(), q.z.abs()]
            .iter()
            .map(|c| ((c - DOT_COS) / (edge * 0.17) + 0.5).clamp(0.0, 1.0))
            .fold(0.0, f64::max);
        return white.lerp(srgb([190, 40, 40]), m);
    }
    let paint = srgb(BALL_COLORS[usize::from(number)]);
    let stripe = number >= 9;
    // Stripe band edge, softened by a texel.
    let band = if stripe {
        ((q.x.abs() - 0.55) / (texel * 1.2) + 0.5).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let base = paint.lerp(white, band);
    if q.z.abs() > DISC_COS - texel {
        let s = (1.0 - DISC_COS * DISC_COS).sqrt();
        let u = q.x / s * q.z.signum();
        let v = q.y / s;
        // Disc edge: one texel ramp in cosine terms; glyph: smoothed bitmap.
        let inside = ((q.z.abs() - DISC_COS) / (texel * 0.45) + 0.5).clamp(0.0, 1.0);
        let print = digit_coverage(number, u, v, texel / s * 1.2);
        let disc = white.lerp(ink, print);
        return base.lerp(disc, inside);
    }
    base
}

/// Maps of ball `number`: a 1024 x 512 colour map on the latitude-longitude layout of the
/// window's sphere mesh and a small occlusion-roughness map (resin 0.2, printed spots 0.35).
pub fn ball(number: u8) -> SurfaceMaps {
    let (w, h) = (1024_u32, 512_u32);
    let texel = std::f64::consts::TAU / f64::from(w);
    let mut base = Map::new(w, h);
    for y in 0..h {
        let lat = std::f64::consts::PI * (0.5 - (f64::from(y) + 0.5) / f64::from(h));
        for x in 0..w {
            let lon = std::f64::consts::TAU * (f64::from(x) + 0.5) / f64::from(w);
            let q = DVec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
            let c = ball_albedo(number, q, texel);
            base.put(x, y, [byte(c.x), byte(c.y), byte(c.z), 255]);
        }
    }
    let (ow, oh) = (256_u32, 128_u32);
    let mut orm = Map::new(ow, oh);
    for y in 0..oh {
        let lat = std::f64::consts::PI * (0.5 - (f64::from(y) + 0.5) / f64::from(oh));
        for x in 0..ow {
            let lon = std::f64::consts::TAU * (f64::from(x) + 0.5) / f64::from(ow);
            let q = DVec3::new(lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
            let r = if is_printed(number, q) { 0.35 } else { 0.2 };
            orm.put(x, y, [255, byte(r), 0, 255]);
        }
    }
    SurfaceMaps {
        base,
        normal: None,
        orm: Some(orm),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode_normal(p: [u8; 4]) -> (f64, f64, f64) {
        let d = |v: u8| f64::from(v) / 255.0 * 2.0 - 1.0;
        (d(p[0]), d(p[1]), d(p[2]))
    }

    #[test]
    fn felt_is_deterministic_tileable_and_unit_normal() {
        let a = felt(128, [18, 105, 70], 3);
        assert_eq!(a, felt(128, [18, 105, 70], 3));
        assert_ne!(a.base, felt(128, [18, 105, 70], 4).base);
        let n = a.normal.as_ref().unwrap();
        for p in [n.at(0, 0), n.at(127, 127), n.at(60, 9)] {
            let (x, y, z) = decode_normal(p);
            assert!(((x * x + y * y + z * z).sqrt() - 1.0).abs() < 0.03);
            assert!(z > 0.8, "a felt normal stays near the surface normal");
        }
        // Tiling: the seam texels are as alike as neighbouring texels (the lattice wraps).
        let b = &a.base;
        let diff = |p: [u8; 4], q: [u8; 4]| (i32::from(p[1]) - i32::from(q[1])).abs();
        let seam: i32 = (0..128).map(|y| diff(b.at(0, y), b.at(127, y))).sum();
        let inner: i32 = (0..128).map(|y| diff(b.at(63, y), b.at(64, y))).sum();
        assert!(seam < inner * 2, "seam {seam} inner {inner}");
    }

    #[test]
    fn the_wood_scan_decodes_with_a_roughness_channel() {
        let w = wood();
        assert_eq!((w.base.width, w.base.height), (512, 512));
        let orm = w.orm.unwrap();
        assert_eq!(orm.at(5, 5)[0], 255);
        assert!(orm.at(5, 5)[1] > 20, "a varnished wood is not a mirror");
        assert_eq!(w.normal.unwrap().width, 512);
    }

    #[test]
    fn ball_maps_carry_the_number_and_a_glossier_resin() {
        let m = ball(8);
        // The +z pole of the latitude-longitude map is not the disc; find the disc centre texel:
        // lon = 90 degrees (z = 1), lat = 0.
        let (cx, cy) = (1024 / 4, 256);
        let dark = (cx - 40..cx + 40)
            .flat_map(|x| (cy - 40..cy + 40).map(move |y| (x, y)))
            .filter(|&(x, y)| m.base.at(x, y)[0] < 60)
            .count();
        assert!(
            dark > 150,
            "digits are printed on the disc: {dark} dark texels"
        );
        let orm = m.orm.unwrap();
        assert!(
            orm.at(64, 64)[1] > orm.at(0, 64)[1],
            "printed spots are rougher than the resin"
        );
        // The black ball is dark away from the disc; a stripe is white at the equator band edge.
        assert!(m.base.at(10, 256)[0] < 80);
        let s = ball(9);
        assert!(
            s.base.at(512, 256)[0] > 200,
            "the stripe ball is white across its x axis"
        );
    }

    #[test]
    fn digits_are_round_cornered_and_two_digit_numbers_fit() {
        for n in 1..=15 {
            let inked = (-20..=20)
                .flat_map(|i| (-20..=20).map(move |j| (i, j)))
                .filter(|&(i, j)| {
                    digit_coverage(n, f64::from(i) / 20.0, f64::from(j) / 20.0, 0.01) > 0.5
                })
                .count();
            assert!(inked > 20, "ball {n} prints {inked} samples");
        }
        assert!(digit_coverage(8, 0.9, 0.9, 0.01) < 0.01);
    }
}
