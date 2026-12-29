//! The emblem atlas of signs and banners (R29, village redesign WP3). Owner: WP3. The atlas is a
//! row-major grid of `COLUMNS` x `ROWS` cells of `CELL` pixels, one per [`Emblem`] in
//! [`Emblem::ALL`] order; the kit's sign builders map their board front to a cell.
//!
//! Every cell is a painted board drawn from signed distance fields: a ground colour, a border line of
//! 2 cm (9 of the 256 pixels), the glyph in a second paint with hard edges (one pixel of
//! anti-aliasing, never a blur), and chips where the paint has gone and the oak shows, more at the
//! rim and the bottom edge. Text-free, deterministic, CPU only.

use crate::kit::Emblem;

/// Cells across the atlas.
pub const COLUMNS: u32 = 4;
/// Cells down the atlas.
pub const ROWS: u32 = 4;
/// Pixels per cell side (section F: 256 x 256 per sign).
pub const CELL: u32 = 256;

/// The uv rectangle `[u0, v0, u1, v1]` of the cell of `emblem` in the atlas.
#[must_use]
pub fn cell_uv(emblem: Emblem) -> [f32; 4] {
    let i = Emblem::ALL.iter().position(|e| *e == emblem).unwrap_or(0) as u32;
    let (cx, cy) = (i % COLUMNS, i / COLUMNS);
    let (du, dv) = (1.0 / COLUMNS as f32, 1.0 / ROWS as f32);
    [
        cx as f32 * du,
        cy as f32 * dv,
        (cx + 1) as f32 * du,
        (cy + 1) as f32 * dv,
    ]
}

type P = (f32, f32);

fn len(p: P) -> f32 {
    (p.0 * p.0 + p.1 * p.1).sqrt()
}

fn circle(p: P, c: P, r: f32) -> f32 {
    len((p.0 - c.0, p.1 - c.1)) - r
}

fn ring(p: P, c: P, r: f32, w: f32) -> f32 {
    (len((p.0 - c.0, p.1 - c.1)) - r).abs() - w
}

fn bx(p: P, c: P, h: P) -> f32 {
    let d = ((p.0 - c.0).abs() - h.0, (p.1 - c.1).abs() - h.1);
    len((d.0.max(0.0), d.1.max(0.0))) + d.0.max(d.1).min(0.0)
}

fn capsule(p: P, a: P, b: P, r: f32) -> f32 {
    let (pa, ba) = ((p.0 - a.0, p.1 - a.1), (b.0 - a.0, b.1 - a.1));
    let t = ((pa.0 * ba.0 + pa.1 * ba.1) / (ba.0 * ba.0 + ba.1 * ba.1)).clamp(0.0, 1.0);
    len((pa.0 - ba.0 * t, pa.1 - ba.1 * t)) - r
}

/// An ellipse with half axes `ab` (an approximation, exact on the axes and good to a few percent).
fn ellipse(p: P, c: P, ab: P) -> f32 {
    let q = ((p.0 - c.0) / ab.0, (p.1 - c.1) / ab.1);
    (len(q) - 1.0) * ab.0.min(ab.1)
}

/// A simple polygon (concave allowed).
fn poly(p: P, v: &[P]) -> f32 {
    let n = v.len();
    let mut d = (p.0 - v[0].0).powi(2) + (p.1 - v[0].1).powi(2);
    let mut s = 1.0;
    let mut j = n - 1;
    for i in 0..n {
        let e = (v[j].0 - v[i].0, v[j].1 - v[i].1);
        let w = (p.0 - v[i].0, p.1 - v[i].1);
        let t = ((w.0 * e.0 + w.1 * e.1) / (e.0 * e.0 + e.1 * e.1)).clamp(0.0, 1.0);
        let b = (w.0 - e.0 * t, w.1 - e.1 * t);
        d = d.min(b.0 * b.0 + b.1 * b.1);
        let c = [p.1 >= v[i].1, p.1 < v[j].1, e.0 * w.1 > e.1 * w.0];
        if c.iter().all(|x| *x) || c.iter().all(|x| !*x) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

fn add(a: f32, b: f32) -> f32 {
    a.min(b)
}

/// The glyph of `e` at `p` in [-1, 1]^2 (y up): the signed distance of the painted shape and of
/// the cut-outs inside it that show the ground again.
fn glyph(e: Emblem, p: P) -> (f32, f32) {
    let none = 1.0;
    match e {
        Emblem::Key => {
            let bow = ring(p, (0.0, 0.42), 0.21, 0.08);
            let shaft = capsule(p, (0.0, 0.2), (0.0, -0.62), 0.058);
            let teeth = add(
                bx(p, (0.14, -0.5), (0.13, 0.055)),
                bx(p, (0.12, -0.3), (0.1, 0.05)),
            );
            (add(add(bow, shaft), teeth), none)
        }
        Emblem::Pretzel => {
            let belly = ring(p, (0.0, -0.14), 0.46, 0.07).max(p.1 - 0.12);
            let arms = add(
                capsule(p, (-0.43, 0.1), (0.36, 0.5), 0.07),
                capsule(p, (0.43, 0.1), (-0.36, 0.5), 0.07),
            );
            let tips = add(circle(p, (-0.38, 0.5), 0.1), circle(p, (0.38, 0.5), 0.1));
            let salt = add(circle(p, (0.0, -0.6), 0.025), circle(p, (0.0, 0.3), 0.025));
            (add(add(belly, arms), tips), salt)
        }
        Emblem::Bottle => {
            let body = bx(p, (0.0, -0.22), (0.24, 0.4)) - 0.08;
            let neck = bx(p, (0.0, 0.4), (0.085, 0.24));
            let lip = bx(p, (0.0, 0.62), (0.12, 0.045));
            let cork = bx(p, (0.0, 0.72), (0.06, 0.05));
            let label = bx(p, (0.0, -0.22), (0.17, 0.15)) - 0.01;
            (add(add(body, neck), add(lip, cork)), label)
        }
        Emblem::Boot => {
            let boot = poly(
                p,
                &[
                    (-0.32, 0.7),
                    (0.08, 0.7),
                    (0.08, -0.02),
                    (0.5, -0.12),
                    (0.68, -0.34),
                    (0.66, -0.52),
                    (-0.4, -0.52),
                    (-0.4, -0.35),
                    (-0.32, -0.3),
                ],
            );
            let strap = add(
                bx(p, (-0.12, 0.38), (0.22, 0.02)),
                bx(p, (-0.12, 0.1), (0.22, 0.02)),
            );
            (boot, strap)
        }
        Emblem::Scissors => {
            let blades = add(
                capsule(p, (-0.13, 0.74), (0.2, -0.22), 0.05),
                capsule(p, (0.13, 0.74), (-0.2, -0.22), 0.05),
            );
            let handles = add(
                ring(p, (0.27, -0.46), 0.17, 0.06),
                ring(p, (-0.27, -0.46), 0.17, 0.06),
            );
            (add(blades, handles), circle(p, (0.0, 0.26), 0.028))
        }
        Emblem::Loaf => {
            let loaf = ellipse(p, (0.0, -0.02), (0.68, 0.38));
            let slashes = add(
                capsule(p, (-0.34, 0.16), (-0.2, -0.14), 0.034),
                add(
                    capsule(p, (-0.07, 0.2), (0.07, -0.18), 0.034),
                    capsule(p, (0.2, 0.16), (0.34, -0.14), 0.034),
                ),
            );
            (loaf, slashes)
        }
        Emblem::Barrel => {
            let body = bx(p, (0.0, 0.0), (0.7, 0.58)).max(ellipse(p, (0.0, 0.0), (0.78, 1.0)));
            let hoops = add(
                bx(p, (0.0, 0.3), (0.7, 0.03)),
                add(
                    bx(p, (0.0, -0.3), (0.7, 0.03)),
                    bx(p, (0.0, 0.0), (0.7, 0.012)),
                ),
            );
            (body, hoops)
        }
        Emblem::Crown => {
            let crown = poly(
                p,
                &[
                    (-0.56, -0.4),
                    (0.56, -0.4),
                    (0.56, 0.28),
                    (0.28, -0.02),
                    (0.0, 0.42),
                    (-0.28, -0.02),
                    (-0.56, 0.28),
                ],
            );
            let tips = add(
                circle(p, (-0.56, 0.34), 0.07),
                add(circle(p, (0.56, 0.34), 0.07), circle(p, (0.0, 0.5), 0.08)),
            );
            let band = bx(p, (0.0, -0.28), (0.56, 0.03));
            (add(crown, tips), band)
        }
        Emblem::Fish => {
            let body = ellipse(p, (-0.1, 0.0), (0.5, 0.3));
            let tail = poly(p, &[(0.3, 0.0), (0.72, 0.32), (0.64, 0.0), (0.72, -0.32)]);
            let fin = poly(p, &[(-0.2, 0.22), (0.1, 0.22), (0.0, 0.46)]);
            let eye = circle(p, (-0.36, 0.06), 0.05);
            let gill = ring(p, (-0.2, 0.0), 0.22, 0.014).max(-(p.0 + 0.2) + 0.0);
            (add(add(body, tail), fin), add(eye, gill))
        }
        Emblem::Anvil => {
            let anvil = poly(
                p,
                &[
                    (-0.56, 0.34),
                    (0.44, 0.34),
                    (0.74, 0.2),
                    (0.3, 0.14),
                    (0.2, -0.08),
                    (0.3, -0.3),
                    (0.5, -0.3),
                    (0.5, -0.52),
                    (-0.5, -0.52),
                    (-0.5, -0.3),
                    (-0.3, -0.3),
                    (-0.2, -0.08),
                    (-0.26, 0.14),
                    (-0.56, 0.2),
                ],
            );
            (anvil, circle(p, (-0.2, 0.26), 0.03))
        }
    }
}

/// Ground and ink colours (sRGB) of an emblem's board.
fn paint(e: Emblem) -> ([f32; 3], [f32; 3]) {
    let c = |r: u8, g: u8, b: u8| [r, g, b].map(|v| v as f32 / 255.0);
    match e {
        Emblem::Key => (c(34, 56, 94), c(214, 172, 70)),
        Emblem::Pretzel => (c(120, 38, 34), c(222, 178, 110)),
        Emblem::Bottle => (c(40, 84, 58), c(226, 214, 176)),
        Emblem::Boot => (c(214, 190, 138), c(48, 32, 24)),
        Emblem::Scissors => (c(66, 72, 84), c(206, 208, 206)),
        Emblem::Loaf => (c(44, 76, 120), c(226, 180, 96)),
        Emblem::Barrel => (c(36, 70, 52), c(178, 112, 52)),
        Emblem::Crown => (c(128, 30, 40), c(228, 184, 64)),
        Emblem::Fish => (c(40, 98, 104), c(204, 214, 216)),
        Emblem::Anvil => (c(190, 140, 56), c(40, 40, 44)),
    }
}

/// The bare oak under chipped paint.
const WOOD: [f32; 3] = [0.43, 0.29, 0.16];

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

/// Value noise with cells of `cell` pixels.
fn vnoise(x: f32, y: f32, cell: f32, seed: u32) -> f32 {
    let (fx, fy) = (x / cell, y / cell);
    let (ix, iy) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - ix, fy - iy);
    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let h = |dx: i32, dy: i32| hash(ix as i32 + dx, iy as i32 + dy, seed);
    let top = h(0, 0) * (1.0 - sx) + h(1, 0) * sx;
    let bottom = h(0, 1) * (1.0 - sx) + h(1, 1) * sx;
    top * (1.0 - sy) + bottom * sy
}

fn cover(d: f32) -> f32 {
    // One pixel of anti-aliasing: 1/128 of the field per pixel.
    (0.5 - d * (CELL as f32 * 0.5)).clamp(0.0, 1.0)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

/// The 256 x 256 RGBA8 (sRGB, opaque) painting of `emblem`.
#[must_use]
pub fn render_cell(emblem: Emblem) -> Vec<u8> {
    let (ground, ink) = paint(emblem);
    let seed = Emblem::ALL.iter().position(|e| *e == emblem).unwrap_or(0) as u32 + 1;
    let mut out = Vec::with_capacity((CELL * CELL * 4) as usize);
    for y in 0..CELL {
        for x in 0..CELL {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let p = (fx / CELL as f32 * 2.0 - 1.0, 1.0 - fy / CELL as f32 * 2.0);
            let (shape, cut) = glyph(emblem, p);
            // The glyph is inked where inside its shape and outside its cut-outs.
            let inked = cover(shape) * (1.0 - cover(cut));
            // The border line: 2 cm of the board (9 px), 4 percent in from the edge.
            let b = (p.0.abs().max(p.1.abs()) - 0.86).abs() - 0.035;
            let border = cover(b);
            let mut col = mix(ground, ink, inked.max(border));
            // Brush marks: a few percent of value along the strokes.
            col = col.map(|v| v * (0.97 + 0.06 * vnoise(fx, fy * 0.2, 14.0, seed)));
            // Chips: paint lost at the rim and the foot, with hard edges.
            let rim = p.0.abs().max(p.1.abs());
            let foot = (-p.1).max(0.0);
            let edge = ((rim - 0.55) / 0.45).clamp(0.0, 1.0);
            let n = 0.6 * vnoise(fx, fy, 11.0, seed + 40) + 0.4 * vnoise(fx, fy, 4.0, seed + 90);
            let threshold = 0.80 - 0.12 * edge - 0.05 * foot;
            let chip = ((n - threshold) / 0.03 + 0.5).clamp(0.0, 1.0);
            col = mix(col, WOOD, chip);
            for v in col {
                out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            out.push(255);
        }
    }
    out
}

/// The whole atlas, `COLUMNS * CELL` by `ROWS * CELL` RGBA8; unused cells are bare oak.
#[must_use]
pub fn render_atlas() -> Vec<u8> {
    let w = (COLUMNS * CELL) as usize;
    let mut out = vec![0u8; w * (ROWS * CELL) as usize * 4];
    for k in 0..(COLUMNS * ROWS) as usize {
        let (cx, cy) = (k % COLUMNS as usize, k / COLUMNS as usize);
        let cell = Emblem::ALL.get(k).map(|e| render_cell(*e));
        for y in 0..CELL as usize {
            for x in 0..CELL as usize {
                let dst = ((cy * CELL as usize + y) * w + cx * CELL as usize + x) * 4;
                let px = match &cell {
                    Some(c) => [0, 1, 2, 3].map(|i| c[(y * CELL as usize + x) * 4 + i]),
                    None => [
                        (WOOD[0] * 255.0) as u8,
                        (WOOD[1] * 255.0) as u8,
                        (WOOD[2] * 255.0) as u8,
                        255,
                    ],
                };
                out[dst..dst + 4].copy_from_slice(&px);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_emblem_has_its_own_cell_inside_the_atlas() {
        let mut seen = std::collections::HashSet::new();
        for e in Emblem::ALL {
            let r = cell_uv(e);
            assert!(r[0] >= 0.0 && r[2] <= 1.0 && r[1] >= 0.0 && r[3] <= 1.0);
            assert!(seen.insert(r.map(f32::to_bits)));
        }
    }

    fn near(px: &[u8], c: [f32; 3], tol: f32) -> bool {
        (0..3).all(|k| (px[k] as f32 / 255.0 - c[k]).abs() < tol)
    }

    #[test]
    fn no_board_is_blank_and_the_edges_are_hard() {
        for e in Emblem::ALL {
            let img = render_cell(e);
            assert_eq!(img.len(), (CELL * CELL * 4) as usize);
            let (ground, ink) = paint(e);
            let (mut g, mut i, mut w, mut other) = (0, 0, 0, 0);
            for px in img.chunks(4) {
                if near(px, ink, 0.08) {
                    i += 1;
                } else if near(px, ground, 0.08) {
                    g += 1;
                } else if near(px, WOOD, 0.08) {
                    w += 1;
                } else {
                    other += 1;
                }
            }
            let n = (CELL * CELL) as f32;
            // A glyph and border of 6 to 45 percent in ink, ground in the rest, some wood showing.
            assert!(
                i as f32 / n > 0.06 && (i as f32 / n) < 0.45,
                "{e:?} ink {i}"
            );
            assert!(g as f32 / n > 0.3, "{e:?} ground {g}");
            assert!(w > 0 && (w as f32 / n) < 0.3, "{e:?} wood {w}");
            // Anti-aliased pixels (neither paint nor wood) stay a thin line: under 6 percent.
            assert!((other as f32 / n) < 0.06, "{e:?} soft pixels {other}");
        }
    }

    #[test]
    fn the_cells_differ_and_are_reproducible() {
        let a = render_cell(Emblem::Key);
        assert_eq!(a, render_cell(Emblem::Key));
        for (x, y) in Emblem::ALL.iter().zip(Emblem::ALL.iter().skip(1)) {
            assert_ne!(render_cell(*x), render_cell(*y));
        }
    }

    #[test]
    fn the_atlas_places_each_cell_where_cell_uv_says() {
        let atlas = render_atlas();
        let w = (COLUMNS * CELL) as usize;
        for e in [Emblem::Key, Emblem::Anvil] {
            let r = cell_uv(e);
            let (x0, y0) = (
                (r[0] * w as f32) as usize,
                (r[1] * (ROWS * CELL) as f32) as usize,
            );
            let cell = render_cell(e);
            let off = ((y0 + 100) * w + x0 + 100) * 4;
            assert_eq!(
                atlas[off..off + 4],
                cell[(100 * CELL as usize + 100) * 4..][..4]
            );
        }
    }
}
