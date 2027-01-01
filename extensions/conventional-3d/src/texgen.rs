//! Procedural PBR material maps (v1.18): tileable albedo, tangent-space normal and
//! occlusion/roughness/metal maps generated from a height field, so a surface has real relief
//! without a texture file. Every generator is deterministic (integer hashes, no random state).
//!
//! The normal map is derived from the same height field as the albedo and the occlusion, so the
//! cracks, joints and furrows that are dark in the colour are also deep in the normal.

use crate::import::ImportedTexture;

pub mod emblems;
pub mod leaf_atlas;
mod more;
pub mod street;
pub use more::*;

/// The three maps of one material.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialMaps {
    /// Albedo (sRGB).
    pub albedo: ImportedTexture,
    /// Tangent-space normal (linear).
    pub normal: ImportedTexture,
    /// Occlusion (R), roughness (G), metal (B).
    pub orm: ImportedTexture,
}

/// Run `f(y, row)` for every row `y` of `buf` (rows of `row_len` items), the rows split over the
/// cores. A bake is a pure function of the texel, so the result is the same on any number of
/// threads.
fn par_rows<T: Send>(buf: &mut [T], row_len: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let rows = buf.len() / row_len;
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let per = rows.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (k, part) in buf.chunks_mut(per * row_len).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, row) in part.chunks_mut(row_len).enumerate() {
                    f(k * per + i, row);
                }
            });
        }
    });
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Tileable value noise: `px`, `py` are the lattice periods across the texture.
fn vnoise(u: f32, v: f32, px: i32, py: i32, seed: u32) -> f32 {
    let (x, y) = (u * px as f32, v * py as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - x0), smooth(y - y0));
    let (xi, yi) = (x0 as i32, y0 as i32);
    let at = |i: i32, j: i32| hash((xi + i).rem_euclid(px), (yi + j).rem_euclid(py), seed);
    let a = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    let b = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    a + (b - a) * fy
}

fn fbm(u: f32, v: f32, px: i32, py: i32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut norm) = (0.0, 1.0, 0.0);
    for o in 0..octaves {
        let k = 1 << o;
        sum += amp * vnoise(u, v, px * k, py * k, seed.wrapping_add(o * 31));
        norm += amp;
        amp *= 0.5;
    }
    sum / norm
}

/// Per-texel fields while a material is being drawn.
struct Field {
    n: usize,
    height: Vec<f32>,
    color: Vec<[f32; 3]>,
    rough: Vec<f32>,
    ao: Vec<f32>,
    /// Metallic (0 for every generator that does not set it).
    metal: Vec<f32>,
}

impl Field {
    fn new(n: usize) -> Self {
        Self {
            n,
            height: vec![0.0; n * n],
            color: vec![[0.5; 3]; n * n],
            rough: vec![0.9; n * n],
            ao: vec![1.0; n * n],
            metal: vec![0.0; n * n],
        }
    }

    fn each(&mut self, mut f: impl FnMut(f32, f32, &mut f32, &mut [f32; 3], &mut f32, &mut f32)) {
        self.each_metal(|u, v, h, c, r, ao, _| f(u, v, h, c, r, ao));
    }

    /// [`Field::each`] with the metallic value of the texel as a last argument.
    #[allow(clippy::type_complexity)]
    fn each_metal(
        &mut self,
        mut f: impl FnMut(f32, f32, &mut f32, &mut [f32; 3], &mut f32, &mut f32, &mut f32),
    ) {
        let n = self.n;
        for y in 0..n {
            for x in 0..n {
                let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
                let i = y * n + x;
                f(
                    u,
                    v,
                    &mut self.height[i],
                    &mut self.color[i],
                    &mut self.rough[i],
                    &mut self.ao[i],
                    &mut self.metal[i],
                );
            }
        }
    }

    /// Turn the field into maps. `relief` 1 is a moderate bump for stones about a 8th of the
    /// texture wide; the normal is computed on the wrapped height field.
    fn finish(self, relief: f32) -> MaterialMaps {
        let n = self.n;
        let k = relief * n as f32 / 32.0;
        let mut albedo = Vec::with_capacity(n * n * 4);
        let mut normal = Vec::with_capacity(n * n * 4);
        let mut orm = Vec::with_capacity(n * n * 4);
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        for y in 0..n {
            for x in 0..n {
                let h = |dx: usize, dy: usize| self.height[((y + dy) % n) * n + (x + dx) % n];
                let gx = (h(1, 0) - h(n - 1, 0)) * 0.5 * k;
                let gy = (h(0, 1) - h(0, n - 1)) * 0.5 * k;
                let len = (gx * gx + gy * gy + 1.0).sqrt();
                // Same convention as the straw maps: the picture's y runs down.
                let e = |c: f32| ((c * 0.5 + 0.5) * 255.0).round() as u8;
                normal.extend_from_slice(&[e(-gx / len), e(-gy / len), e(1.0 / len), 255]);
                let i = y * n + x;
                let c = self.color[i];
                albedo.extend_from_slice(&[byte(c[0]), byte(c[1]), byte(c[2]), 255]);
                orm.extend_from_slice(&[
                    byte(self.ao[i]),
                    byte(self.rough[i]),
                    byte(self.metal[i]),
                    255,
                ]);
            }
        }
        let tex = |rgba8| ImportedTexture {
            width: n as u32,
            height: n as u32,
            rgba8,
        };
        MaterialMaps {
            albedo: tex(albedo),
            normal: tex(normal),
            orm: tex(orm),
        }
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn scale(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// Nearest and second nearest feature point of a jittered periodic grid of `cells` x `cells`,
/// cells stretched by `sx` along u. Returns (d1, d2, id of the nearest cell, local u, local v).
fn voronoi(u: f32, v: f32, cells: i32, sx: f32, seed: u32) -> (f32, f32, (i32, i32), f32, f32) {
    let (x, y) = (u * cells as f32, v * cells as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (mut d1, mut d2, mut id, mut lx, mut ly) = (9.0f32, 9.0f32, (0, 0), 0.0, 0.0);
    for j in -1..=1 {
        for i in -1..=1 {
            let (cx, cy) = (xi + i, yi + j);
            let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(cells));
            let px = cx as f32 + 0.15 + 0.7 * hash(wx, wy, seed);
            let py = cy as f32 + 0.15 + 0.7 * hash(wx, wy, seed ^ 0x55);
            let (dx, dy) = ((x - px) * sx, y - py);
            let d = (dx * dx + dy * dy).sqrt();
            if d < d1 {
                d2 = d1;
                (d1, id, lx, ly) = (d, (wx, wy), dx, dy);
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    (d1, d2, id, lx, ly)
}

/// Irregular stone setts with dirt in the joints. `cells` stones across the tile; with `puddle`
/// the low parts of the paving hold water (flat, dark, mirror-smooth).
#[must_use]
pub fn cobbles(size: u32, cells: i32, seed: u32, puddle: bool) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let dirt = [0.17, 0.13, 0.095];
    let stones = [
        [0.50, 0.47, 0.43],
        [0.43, 0.42, 0.42],
        [0.55, 0.49, 0.40],
        [0.40, 0.40, 0.45],
        [0.47, 0.40, 0.35],
    ];
    f.each(|u, v, h, c, r, ao| {
        let (d1, d2, id, lx, ly) = voronoi(u, v, cells, 1.25, seed);
        let edge = (d2 - d1).max(0.0); // distance from the joint, in cells
        let cell = hash(id.0, id.1, seed ^ 0x77);
        let dome = smooth((edge / 0.34).clamp(0.0, 1.0));
        let grain = fbm(u, v, 64, 64, 3, seed ^ 9);
        // Each stone is a little lower or higher, and its top is a worn dome.
        let top = 0.55 + 0.35 * cell + 0.25 * dome - 0.04 * (lx * lx + ly * ly);
        let joint = 1.0 - smooth((edge / 0.09).clamp(0.0, 1.0));
        *h = (top * (1.0 - joint) + 0.0 * joint + 0.05 * grain).clamp(0.0, 1.0);
        let base = stones[(cell * 4.99) as usize % 5];
        let tone = 0.75 + 0.5 * grain;
        let stone = scale(base, tone * (0.85 + 0.3 * hash(id.0, id.1, seed ^ 3)));
        *c = mix(stone, scale(dirt, 0.7 + 0.6 * grain), joint);
        *r = 0.82 + 0.15 * joint - 0.1 * dome;
        *ao = (1.0 - 0.75 * joint) * (0.8 + 0.2 * dome);
        if puddle {
            let p = fbm(u, v, 3, 3, 3, seed ^ 0x99);
            let w = smooth(((p - 0.5) / 0.1).clamp(0.0, 1.0));
            *h = *h * (1.0 - w) + 0.12 * w;
            *c = mix(*c, scale(*c, 0.45), w);
            *r = *r * (1.0 - w) + 0.04 * w;
        }
    });
    f.finish(1.6)
}

/// Rough lime plaster: fine grain, soft undulation and a few hairline cracks.
#[must_use]
pub fn plaster(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let grain = fbm(u, v, 40, 40, 3, seed);
        let wave = fbm(u, v, 5, 5, 3, seed ^ 5);
        let (d1, d2, _, _, _) = voronoi(u, v, 6, 1.0, seed ^ 0x31);
        let crack_w = 0.004 + 0.007 * fbm(u, v, 9, 9, 2, seed ^ 8);
        let crack = 1.0 - smooth(((d2 - d1) / crack_w).clamp(0.0, 1.0));
        let crack = crack * smooth(((fbm(u, v, 3, 3, 2, seed ^ 13) - 0.68) / 0.08).clamp(0.0, 1.0));
        *h = (0.5 + 0.28 * grain + 0.2 * wave - 0.15 * crack).clamp(0.0, 1.0);
        let k = 0.9 + 0.12 * grain - 0.1 * (1.0 - wave);
        *c = mix(scale([0.95, 0.93, 0.9], k), [0.32, 0.3, 0.27], crack * 0.55);
        *r = 0.92;
        *ao = 1.0 - 0.5 * crack;
    });
    f.finish(3.2)
}

/// Clay roof tiles in staggered rows, each with its own tint and a worn, curved top.
#[must_use]
pub fn clay_tiles(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let (cols, rows) = (8, 10);
    let tints = [
        [0.62, 0.27, 0.16],
        [0.7, 0.33, 0.2],
        [0.55, 0.22, 0.14],
        [0.74, 0.4, 0.26],
        [0.5, 0.25, 0.18],
    ];
    f.each(|u, v, h, c, r, ao| {
        let row = (v * rows as f32).floor() as i32;
        let stagger = if row % 2 == 0 { 0.0 } else { 0.5 };
        let cu = u * cols as f32 + stagger;
        let col = cu.floor() as i32;
        let (fu, fv) = (cu - col as f32, v * rows as f32 - row as f32);
        let id = hash(col.rem_euclid(cols), row, seed);
        let moss = smooth(((fbm(u, v, 4, 4, 3, seed ^ 7) - 0.62) / 0.12).clamp(0.0, 1.0));
        // Curved across the tile, a ledge at the bottom edge where the next row overlaps.
        let cross = (1.0 - (2.0 * fu - 1.0).abs().powi(2)).clamp(0.0, 1.0);
        let slope = fv; // rises towards the lower edge: the exposed part of the tile
        let ledge = smooth(((fv - 0.86) / 0.14).clamp(0.0, 1.0));
        let side = 1.0 - smooth(((0.1 - fu.min(1.0 - fu)) / 0.1).clamp(0.0, 1.0));
        *h = (0.25 + 0.4 * slope + 0.25 * cross - 0.5 * ledge).clamp(0.0, 1.0) * side;
        let grain = fbm(u, v, 80, 80, 2, seed ^ 1);
        let t = tints[(id * 4.99) as usize % 5];
        let mut col_c = scale(t, 0.78 + 0.35 * id + 0.2 * (grain - 0.5));
        col_c = mix(col_c, [0.3, 0.36, 0.2], moss * 0.55);
        *c = mix(col_c, scale(col_c, 0.35), (1.0 - side) * 0.9 + ledge * 0.6);
        *r = 0.78 - 0.12 * cross;
        *ao = (1.0 - 0.55 * ledge) * (0.65 + 0.35 * slope.max(0.4));
    });
    f.finish(1.4)
}

/// Slate shingles: staggered rectangular plates in cool greys with a hard ledge below each row.
#[must_use]
pub fn slate(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let (cols, rows) = (6, 12);
    f.each(|u, v, h, c, r, ao| {
        let row = (v * rows as f32).floor() as i32;
        let stagger = if row % 2 == 0 { 0.0 } else { 0.5 };
        let cu = u * cols as f32 + stagger;
        let col = cu.floor() as i32;
        let (fu, fv) = (cu - col as f32, v * rows as f32 - row as f32);
        let id = hash(col.rem_euclid(cols), row, seed);
        let ledge = smooth(((fv - 0.78) / 0.22).clamp(0.0, 1.0));
        let gap = 1.0 - smooth((((fu.min(1.0 - fu)) - 0.0) / 0.06).clamp(0.0, 1.0));
        let flake = fbm(u, v, 40, 40, 3, seed ^ 5);
        *h =
            (0.35 + 0.3 * fv + 0.18 * flake + 0.1 * id - 0.45 * ledge - 0.35 * gap).clamp(0.0, 1.0);
        let t = 0.7 + 0.5 * id;
        let col_c = [0.2 * t, 0.22 * t, 0.26 * t];
        let col_c = mix(col_c, [0.3, 0.3, 0.3], 0.3 * flake);
        *c = mix(col_c, scale(col_c, 0.3), ledge * 0.7 + gap * 0.8);
        *r = 0.52 + 0.2 * flake;
        *ao = 1.0 - 0.5 * ledge - 0.4 * gap;
    });
    f.finish(0.8)
}

/// Dark oak planks with long grain and a few knots; grain runs along `v`.
#[must_use]
pub fn timber(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let grain = fbm(u, v, 24, 3, 4, seed);
        let fine = fbm(u, v, 96, 6, 2, seed ^ 4);
        let plank = (u * 3.0).floor();
        let pid = hash(plank as i32, 0, seed ^ 2);
        let seam = 1.0
            - smooth((((u * 3.0 - plank).min(1.0 - (u * 3.0 - plank))) / 0.025).clamp(0.0, 1.0));
        // Knots: a few rings with a raised centre.
        let (kx, ky) = (hash(1, 1, seed), hash(2, 2, seed));
        let (dx, dy) = (
            (u - kx + 1.5).rem_euclid(1.0) - 0.5,
            (v - ky + 1.5).rem_euclid(1.0) - 0.5,
        );
        let kd = ((dx * 3.0).powi(2) + (dy * 1.1).powi(2)).sqrt();
        let knot = (1.0 - (kd / 0.2).clamp(0.0, 1.0)).powi(2);
        let rings = (kd * 60.0).sin() * 0.5 + 0.5;
        *h = (0.5 + 0.3 * grain + 0.1 * fine + 0.12 * knot * rings - 0.5 * seam).clamp(0.0, 1.0);
        let base = mix([0.33, 0.21, 0.12], [0.5, 0.33, 0.2], grain);
        *c = mix(
            scale(base, 0.7 + 0.4 * pid + 0.2 * fine),
            [0.1, 0.06, 0.04],
            0.6 * knot * rings + 0.7 * seam,
        );
        *r = 0.7 + 0.2 * fine;
        *ao = 1.0 - 0.7 * seam;
    });
    f.finish(0.9)
}

/// Deeply furrowed bark; the furrows run along `v`.
#[must_use]
pub fn bark(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let warp = 0.05 * (vnoise(u, v, 4, 4, seed) - 0.5);
        let ridge = vnoise(u + warp, v, 10, 3, seed ^ 2);
        let ridge2 = vnoise(u + warp * 2.0, v, 22, 6, seed ^ 3);
        let furrow = 1.0 - (ridge * 2.0 - 1.0).abs();
        let fine = fbm(u, v, 40, 16, 2, seed ^ 4);
        *h = (0.2 + 0.55 * furrow.powi(2) + 0.2 * ridge2 + 0.1 * fine).clamp(0.0, 1.0);
        let moss = smooth(((fbm(u, v, 3, 3, 3, seed ^ 9) - 0.6) / 0.1).clamp(0.0, 1.0));
        // Oak bark is grey-brown, not black: the furrows are the dark part, the ridges 0.3 or more
        // (split logs in a stack read as black with the deeper values).
        let base = mix([0.2, 0.16, 0.12], [0.38, 0.32, 0.26], furrow.powi(2));
        *c = mix(
            scale(base, 0.8 + 0.5 * fine),
            [0.2, 0.28, 0.12],
            0.35 * moss,
        );
        *r = 0.95;
        *ao = 0.5 + 0.5 * furrow;
    });
    f.finish(1.5)
}

/// Ashlar stone: courses of blocks with mortar, each block with its own tone and pitted face.
#[must_use]
pub fn ashlar(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let rows = 8;
    f.each(|u, v, h, c, r, ao| {
        let row = (v * rows as f32).floor() as i32;
        let cols = 3 + (row % 2);
        let cu = u * cols as f32 + 0.37 * (row % 3) as f32;
        let col = cu.floor() as i32;
        let (fu, fv) = (cu - col as f32, v * rows as f32 - row as f32);
        let id = hash(col.rem_euclid(cols), row, seed);
        let edge = fu.min(1.0 - fu).min(fv.min(1.0 - fv) * 1.4);
        let mortar = 1.0 - smooth((edge / 0.05).clamp(0.0, 1.0));
        let pit = fbm(u, v, 48, 48, 3, seed ^ 6);
        *h = (0.6 + 0.2 * pit + 0.1 * id - 0.55 * mortar).clamp(0.0, 1.0);
        let base = mix([0.5, 0.47, 0.43], [0.58, 0.53, 0.46], id);
        *c = mix(scale(base, 0.75 + 0.5 * pit), [0.3, 0.28, 0.25], mortar);
        *r = 0.9;
        *ao = 1.0 - 0.6 * mortar;
    });
    f.finish(1.2)
}

/// A mass of leaves: overlapping leaf shapes with a mid-rib, light on the raised ones, dark
/// between. `hue` is the mean colour.
#[must_use]
pub fn leaves(size: u32, hue: [f32; 3], seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    let cells = 14;
    f.each(|u, v, h, c, r, ao| {
        let (d1, d2, id, lx, ly) = voronoi(u, v, cells, 1.0, seed);
        let a = hash(id.0, id.1, seed ^ 3) * std::f32::consts::TAU;
        // Local leaf axes: along the leaf (len) and across (wid), in cells.
        let (ca, sa) = (a.cos(), a.sin());
        let (len, wid) = (lx * ca + ly * sa, -lx * sa + ly * ca);
        let shape = 1.0 - ((len / 0.62).powi(2) + (wid / 0.3).powi(2)).sqrt();
        let inside = smooth((shape / 0.15).clamp(0.0, 1.0));
        let rib = 1.0 - smooth((wid.abs() / 0.03).clamp(0.0, 1.0));
        let id_h = hash(id.0, id.1, seed ^ 7);
        let veins = ((len * 18.0 + wid.abs() * 14.0).sin() * 0.5 + 0.5) * 0.12;
        *h = (0.3 + 0.55 * id_h * inside + 0.1 * rib * inside + veins * inside + 0.05 * (d2 - d1))
            .clamp(0.0, 1.0);
        let tone = 0.55 + 0.7 * id_h;
        let leaf = mix(scale(hue, tone), scale(hue, tone * 1.5), rib * 0.5);
        *c = mix(scale(hue, 0.28), leaf, inside);
        *r = 0.9 - 0.1 * inside;
        *ao = 0.3 + 0.7 * inside * (0.4 + 0.6 * id_h);
    });
    f.finish(0.9)
}

/// `maps` with the albedo brightened from `lo` at the top row to `hi` at the bottom row (a factor
/// over the colour): foliage cards pick a band of it by their depth in the crown. The ends do not
/// meet, so a card must keep inside the texture (the trees use 0 to 0.76 of it).
#[must_use]
pub fn graded_v(mut maps: MaterialMaps, lo: f32, hi: f32) -> MaterialMaps {
    let (w, h) = (maps.albedo.width as usize, maps.albedo.height as usize);
    for y in 0..h {
        let k = lo + (hi - lo) * y as f32 / (h - 1).max(1) as f32;
        for px in maps.albedo.rgba8[y * w * 4..(y + 1) * w * 4].chunks_mut(4) {
            for c in &mut px[..3] {
                *c = (f32::from(*c) * k).clamp(0.0, 255.0).round() as u8;
            }
        }
    }
    maps
}

/// Needles: fine dark green strands with small twigs, for conifers.
#[must_use]
pub fn needles(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let strand = vnoise(u, v, 70, 20, seed);
        let tuft = fbm(u, v, 10, 10, 3, seed ^ 5);
        *h = (0.3 + 0.5 * strand + 0.3 * tuft).clamp(0.0, 1.0) * 0.9;
        let base = mix([0.07, 0.17, 0.07], [0.2, 0.38, 0.13], strand * tuft);
        *c = scale(base, 0.7 + 0.6 * tuft);
        *r = 0.7;
        *ao = 0.3 + 0.7 * tuft;
    });
    f.finish(0.8)
}

/// A flat sheet of wrought iron: pitted dark metal.
#[must_use]
pub fn iron(size: u32, seed: u32) -> MaterialMaps {
    let mut f = Field::new(size as usize);
    f.each(|u, v, h, c, r, ao| {
        let pit = fbm(u, v, 24, 24, 3, seed);
        let rust = smooth(((fbm(u, v, 6, 6, 3, seed ^ 2) - 0.6) / 0.1).clamp(0.0, 1.0));
        *h = 0.5 + 0.18 * pit;
        *c = mix([0.05, 0.05, 0.055], [0.22, 0.1, 0.05], rust * 0.5);
        *r = 0.38 + 0.4 * rust + 0.15 * pit;
        *ao = 0.6 + 0.4 * pit;
    });
    f.finish(3.0)
}

fn step(a: f32, b: f32, x: f32) -> f32 {
    smooth(((x - a) / (b - a)).clamp(0.0, 1.0))
}

/// Edge of a wall map in metres of wall (both ways); the village maps a wall to it with `u` along
/// the wall and `v` the height above the ground (mirrored above one period). 5 m, so a 1280
/// texel plaster map has 256 px/m (02-detail-rules section F; the 9.144 m of the photographic
/// bake were 84 px/m).
pub const WALL_PERIOD_M: f32 = 5.0;

/// How many periods wide the wall bake is. One: the procedural plaster is unique over 4 m and
/// each building starts at its own offset along it (5 m: a 1280 texel map is 256 px/m).
pub const WALL_SPAN: u32 = 1;

/// Weathered rock of a crag (v1.30, ADR-0143): `size` x `size` texels covering `period_m` metres,
/// periodic, with horizontal beds (each its own tone and a dark joint along its upper edge, wavy
/// where `fbm` warps it), cracks that outline irregular blocks (dark and deep, with moss in the
/// wide ones), pale crustose lichen with orange speckles, a warm and cool drift between beds and
/// blocks and smooth roughness. The normal map comes from the same height field. The same
/// arguments give the same bits.
#[must_use]
pub fn rock(size: u32, period_m: f32, seed: u32) -> MaterialMaps {
    let n = size as usize;
    let beds = (period_m / 1.2).round().max(2.0) as i32;
    let cells = (period_m / 2.0).round().max(2.0) as i32;
    #[derive(Clone, Copy, Default)]
    struct Texel {
        h: f32,
        colour: [f32; 3],
        crack: f32,
        joint: f32,
        lichen: f32,
        moss: f32,
        rough: f32,
    }
    let mut t = vec![Texel::default(); n * n];
    for y in 0..n {
        let v = (y as f32 + 0.5) / n as f32;
        for x in 0..n {
            let u = (x as f32 + 0.5) / n as f32;
            let warp = fbm(u, v, 3, 3, 3, seed ^ 1) - 0.5;
            let s = (v + 0.2 * warp) * beds as f32;
            let (bed, f) = (s.floor(), s - s.floor());
            let bed_id = (bed as i32).rem_euclid(beds);
            let bed_hash = hash(bed_id, 0, seed ^ 2);
            let joint = 1.0 - step(0.0, 0.1, f);
            // Vertical joints cut each bed into blocks of its own length (some joints stop short),
            // with a few diagonal fractures across them.
            let cb = 1 + (hash(bed_id, 1, seed ^ 3) * 2.0) as i32;
            let p = u * cb as f32 + hash(bed_id, 2, seed ^ 3) * cb as f32 + 0.04 * warp;
            let (blk, fp) = (p.floor(), p - p.floor());
            let block_hash = hash(blk as i32, bed_id, seed ^ 4);
            let dist = (fp.min(1.0 - fp) / cb as f32) * period_m;
            let open = step(0.45, 0.55, hash(blk as i32, bed_id, seed ^ 14));
            let (d1, d2, _, _, _) = voronoi(u + 0.03 * warp, v, cells, 1.0, seed ^ 15);
            let edge = d2 - d1 + 0.05 * (fbm(u, v, 24, 24, 2, seed ^ 5) - 0.5);
            let crack = ((1.0 - step(0.015, 0.07, dist + 0.02 * warp)) * open)
                .max(0.7 * (1.0 - step(0.008, 0.035, edge)));
            let wide = ((1.0 - step(0.05, 0.14, dist)) * open).max(1.0 - step(0.03, 0.08, edge));
            let lump = fbm(u, v, 4, 4, 5, seed ^ 6);
            let fine = fbm(u, v, 48, 48, 3, seed ^ 7);
            let patch = fbm(u, v, 9, 9, 4, seed ^ 8);
            let lichen = step(0.5, 0.64, patch) * (1.0 - crack) * (1.0 - 0.6 * joint);
            let moss = wide * step(0.38, 0.55, fbm(u, v, 14, 14, 3, seed ^ 9));
            let streak = step(0.55, 0.9, vnoise(u, v, 70, 3, seed ^ 10))
                * step(0.35, 0.7, vnoise(u, v, 5, 2, seed ^ 11));
            // Bed and block tones: grey with a warm or cool drift.
            let drift = bed_hash - 0.5 + 0.5 * (block_hash - 0.5);
            let tone = (0.7 + 0.5 * bed_hash)
                * (0.88 + 0.24 * block_hash)
                * (0.65 + 0.7 * lump)
                * (0.92 + 0.16 * fine);
            let mut c = [
                0.43 * (1.0 + 0.22 * drift),
                0.41,
                0.38 * (1.0 - 0.25 * drift),
            ];
            c = scale(c, tone);
            c = scale(c, 1.0 - 0.3 * streak);
            c = mix(c, scale(c, 0.4), (0.75 * crack).max(0.5 * joint));
            c = mix(c, [0.66, 0.66, 0.5], lichen * 0.55);
            let speck = step(0.7, 0.78, vnoise(u, v, 96, 96, seed ^ 12)) * lichen;
            c = mix(c, [0.78, 0.6, 0.22], speck * 0.8);
            c = mix(c, [0.13, 0.2, 0.07], moss * 0.8);
            let w = &mut t[y * n + x];
            // Height: lumps, beds that step down at each joint, blocks at their own level.
            w.h = 0.9 * lump + 0.12 * (bed_hash + 0.5 * f) + 0.05 * fine + 0.1 * block_hash
                - 0.5 * crack
                - 0.25 * joint;
            (w.colour, w.crack, w.joint, w.lichen, w.moss) = (c, crack, joint, lichen, moss);
            w.rough = 0.76 + 0.1 * fbm(u, v, 5, 5, 2, seed ^ 13) + 0.06 * lichen + 0.06 * moss;
        }
    }
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    // Metres of relief that a height of 1 stands for, over metres per texel.
    let k = 0.16 / (period_m / n as f32);
    let mut albedo = Vec::with_capacity(n * n * 4);
    let mut normal = Vec::with_capacity(n * n * 4);
    let mut orm = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let w = t[y * n + x];
            albedo.extend_from_slice(&[
                byte(w.colour[0]),
                byte(w.colour[1]),
                byte(w.colour[2]),
                255,
            ]);
            let h = |dx: usize, dy: usize| t[((y + dy) % n) * n + (x + dx) % n].h;
            let (gx, gy) = (
                (h(1, 0) - h(n - 1, 0)) * 0.5 * k,
                (h(0, 1) - h(0, n - 1)) * 0.5 * k,
            );
            let len = (gx * gx + gy * gy + 1.0).sqrt();
            let e = |c: f32| byte(c * 0.5 + 0.5);
            normal.extend_from_slice(&[e(-gx / len), e(-gy / len), e(1.0 / len), 255]);
            let ao = 1.0 - 0.6 * w.crack - 0.35 * w.joint - 0.2 * w.moss;
            orm.extend_from_slice(&[byte(ao), byte(w.rough), 0, 255]);
        }
    }
    let tex = |rgba8| ImportedTexture {
        width: size,
        height: size,
        rgba8,
    };
    MaterialMaps {
        albedo: tex(albedo),
        normal: tex(normal),
        orm: tex(orm),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(m: &MaterialMaps, n: u32) {
        for t in [&m.albedo, &m.normal, &m.orm] {
            assert_eq!((t.width, t.height), (n, n));
            assert_eq!(t.rgba8.len(), (n * n * 4) as usize);
        }
        // Normals point out of the surface and the map is not flat.
        let bent = m.normal.rgba8.chunks(4).filter(|p| p[2] < 250).count();
        assert!(
            bent > (n * n) as usize / 50,
            "relief present: {bent} of {}",
            n * n
        );
        assert!(m.normal.rgba8.chunks(4).all(|p| p[2] >= 128));
    }

    #[test]
    fn rock_has_beds_cracks_lichen_and_tiles() {
        let n = 128u32;
        let a = rock(n, 6.0, 5);
        check(&a, n);
        assert_eq!(a, rock(n, 6.0, 5), "deterministic");
        assert_ne!(a, rock(n, 6.0, 6), "seeded");
        let luma =
            |p: &[u8]| 0.3 * f32::from(p[0]) + 0.59 * f32::from(p[1]) + 0.11 * f32::from(p[2]);
        let l: Vec<f32> = a.albedo.rgba8.chunks(4).map(luma).collect();
        let mean = l.iter().sum::<f32>() / l.len() as f32;
        let sd = (l.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / l.len() as f32).sqrt();
        assert!(sd / mean > 0.25, "colour varies: sd {sd} of mean {mean}");
        // Dark cracks and green moss are both present.
        assert!(l.iter().any(|x| *x < 0.45 * mean), "cracks");
        assert!(
            a.albedo
                .rgba8
                .chunks(4)
                .any(|p| p[1] > p[0] + 8 && p[1] > p[2] + 8),
            "moss"
        );
        // The edges meet: the step across the wrap is no larger than the worst step inside.
        let row = |y: u32| -> Vec<f32> {
            (0..n)
                .map(|x| luma(&a.albedo.rgba8[((y * n + x) * 4) as usize..]))
                .collect()
        };
        let diff =
            |p: u32, q: u32| -> f32 { row(p).iter().zip(row(q)).map(|(a, b)| (a - b).abs()).sum() };
        let worst = (0..n - 1).map(|y| diff(y, y + 1)).fold(0.0, f32::max);
        assert!(
            diff(n - 1, 0) <= worst,
            "periodic: {} vs {worst}",
            diff(n - 1, 0)
        );
        // Smooth roughness: every texel inside the matt range.
        assert!(a.orm.rgba8.chunks(4).all(|p| (190..=250).contains(&p[1])));
    }

    #[test]
    fn every_generator_makes_maps_with_relief_and_is_deterministic() {
        let n = 128;
        let all = [
            cobbles(n, 6, 1, false),
            cobbles(n, 6, 1, true),
            plaster(n, 2),
            clay_tiles(n, 3),
            slate(n, 4),
            timber(n, 5),
            bark(n, 6),
            ashlar(n, 7),
            leaves(n, [0.2, 0.4, 0.1], 8),
            needles(n, 9),
            iron(n, 10),
            weave(n, [0.5, 0.4, 0.3], 16, 11),
            leather(n, [0.35, 0.19, 0.1], 12),
            hammered_metal(n, [0.9, 0.6, 0.4], 0.3, 14),
            rusted_metal(n, [0.5, 0.5, 0.5], 15),
            snow(n, 16),
            ice(n, 17),
            mud(n, false, 18),
            mud(n, true, 19),
            sand(n, [0.8, 0.7, 0.5], 20),
            moss(n, [0.2, 0.35, 0.1], 21),
            turf(n, 22),
            thatch(n, 23),
            ceramic_tiles(n, [0.2, 0.4, 0.6], 4, 24),
            brick(n, [0.5, 0.2, 0.15], 25),
            concrete(n, 26),
            parquet(n, [0.5, 0.35, 0.2], 27),
            carved_relief(n, 28),
            painted_wood(n, [0.5, 0.1, 0.1], 29),
            dirt_path(n, 30),
        ];
        for (i, m) in all.iter().enumerate() {
            let _ = i;
            check(m, n);
        }
        // Brushed metal is flat to the normal map on purpose: its grooves are finer than a texel.
        let b = brushed_metal(n, [0.8, 0.8, 0.8], 0.35, 13);
        assert_eq!(b.orm.rgba8.len(), (n * n * 4) as usize);
        assert!(b.orm.rgba8.chunks(4).all(|p| p[2] == 255), "full metal");
        assert_eq!(cobbles(n, 6, 1, false), cobbles(n, 6, 1, false));
        assert_ne!(cobbles(n, 6, 1, false), cobbles(n, 6, 2, false));
    }

    #[test]
    fn puddles_are_smoother_and_darker_than_dry_setts() {
        let (dry, wet) = (cobbles(128, 8, 1, false), cobbles(128, 8, 1, true));
        let mean = |t: &ImportedTexture, c: usize| {
            t.rgba8.chunks(4).map(|p| f32::from(p[c])).sum::<f32>() / (t.rgba8.len() / 4) as f32
        };
        assert!(mean(&wet.orm, 1) < mean(&dry.orm, 1), "rougher when dry");
        assert!(
            mean(&wet.albedo, 0) < mean(&dry.albedo, 0),
            "darker when wet"
        );
    }

    fn flat_plaster(n: u32) -> MaterialMaps {
        let tex = |px: [u8; 4]| ImportedTexture {
            width: n,
            height: n,
            rgba8: px.repeat((n * n) as usize),
        };
        MaterialMaps {
            albedo: tex([200, 195, 185, 255]),
            normal: tex([128, 128, 255, 255]),
            orm: tex([255, 230, 0, 255]),
        }
    }

    #[test]
    fn grading_brightens_towards_the_bottom_row_and_keeps_the_other_maps() {
        let src = flat_plaster(8);
        let g = graded_v(src.clone(), 0.5, 1.0);
        assert_eq!(g.normal, src.normal);
        let row = |y: usize| g.albedo.rgba8[y * 8 * 4];
        assert!(row(0) < row(7) && row(7) == 200, "{} {}", row(0), row(7));
    }
}
