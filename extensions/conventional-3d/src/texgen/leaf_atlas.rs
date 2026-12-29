//! The leaf atlas of ivy, rose, hedge and shrub cards (R23 to R26, village redesign WP4). Owner:
//! WP4. Leaves are 64 px cells of a 1024 atlas with a leaf-shaped alpha cutout; the plant builders
//! map each card to a cell.
//!
//! Layout (the same for every [`LeafKind`], which only changes the leaf shape and green):
//! cells `0..192` are leaf variants (shape jitter, tint), cells `192..256` are petals, 8 tints of
//! 8 shape variants ([`petal_cell`]). A card is a square the size of its leaf: the leaf stands in
//! the cell with its base at the bottom middle and its tip up, 4 px clear of the cell border on
//! every side, so a mip chain never mixes two cells and the texels outside the leaf carry the
//! leaf's own colour (a filtered edge does not darken). Alpha is 0 or 255 (alpha test, hard edge);
//! veins are in the albedo and in the normal.

/// Pixels per leaf cell side.
pub const CELL: u32 = 64;
/// Cells per atlas side (1024 px).
pub const CELLS: u32 = 16;

/// The uv rectangle `[u0, v0, u1, v1]` of leaf cell `index` (wrapping), row-major.
#[must_use]
pub fn cell_uv(index: u32) -> [f32; 4] {
    let i = index % (CELLS * CELLS);
    let (cx, cy) = (i % CELLS, i / CELLS);
    let d = 1.0 / CELLS as f32;
    [
        cx as f32 * d,
        cy as f32 * d,
        (cx + 1) as f32 * d,
        (cy + 1) as f32 * d,
    ]
}

/// Leaf variant cells (`0..192`); the rest of the atlas is petals.
pub const LEAF_VARIANTS: u32 = 192;
/// First petal cell.
pub const PETAL_FIRST: u32 = 192;
/// Petal tints (see [`PETAL_TINTS_SRGB`]).
pub const PETAL_TINTS: u32 = 8;

/// Petal colours (sRGB): pink, deep red, cream, yellow, coral, lavender, white, orange.
pub const PETAL_TINTS_SRGB: [[u8; 3]; 8] = [
    [205, 110, 130],
    [150, 25, 35],
    [230, 215, 170],
    [225, 185, 50],
    [220, 105, 75],
    [150, 120, 190],
    [232, 230, 225],
    [225, 130, 40],
];

/// The atlas cell of leaf variant `variant` (wrapping).
#[must_use]
pub fn leaf_cell(variant: u32) -> u32 {
    variant % LEAF_VARIANTS
}

/// The atlas cell of a petal of `tint` (wrapping) and shape `variant` (wrapping over 8).
#[must_use]
pub fn petal_cell(tint: u32, variant: u32) -> u32 {
    PETAL_FIRST + (tint % PETAL_TINTS) * 8 + variant % 8
}

/// The plant a leaf atlas is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafKind {
    /// Ivy: three-lobed, dark and glossy.
    Ivy,
    /// Rose leaflet: oval and serrated.
    Rose,
    /// Hedge and shrub leaf: small and oval.
    Hedge,
}

/// One blade of a leaf in cell units: origin, direction angle from up, length, half width.
struct Blade {
    o: [f32; 2],
    ang: f32,
    len: f32,
    w: f32,
    teeth: f32,
}

fn blades(kind: LeafKind, cell: u32, seed: u32) -> Vec<Blade> {
    let j = |k: i32| super::hash(cell as i32, k, seed ^ 0x1EAF) - 0.5;
    match kind {
        LeafKind::Ivy => {
            let side = 0.78 + 0.25 * j(0);
            let lobes = 0.62 + 0.2 * j(1);
            vec![
                Blade {
                    o: [0.0, 0.0],
                    ang: 0.0,
                    len: 0.86,
                    w: 0.2 + 0.05 * j(2),
                    teeth: 0.0,
                },
                Blade {
                    o: [0.0, 0.16],
                    ang: side,
                    len: lobes * 0.8,
                    w: 0.16,
                    teeth: 0.0,
                },
                Blade {
                    o: [0.0, 0.16],
                    ang: -side + 0.1 * j(3),
                    len: lobes * 0.8,
                    w: 0.16,
                    teeth: 0.0,
                },
            ]
        }
        LeafKind::Rose => vec![Blade {
            o: [0.0, 0.0],
            ang: 0.06 * j(0),
            len: 0.86,
            w: 0.28 + 0.06 * j(1),
            teeth: 0.07,
        }],
        LeafKind::Hedge => vec![Blade {
            o: [0.0, 0.0],
            ang: 0.08 * j(0),
            len: 0.86,
            w: 0.26 + 0.08 * j(1),
            teeth: 0.0,
        }],
    }
}

/// What a texel of a cell is: `None` outside the shape, else (height 0..1, vein 0..1).
fn leaf_texel(kind: LeafKind, cell: u32, seed: u32, x: f32, y: f32) -> Option<(f32, f32)> {
    // Cell units: across in -0.5..0.5, up from the base at 0.07 clear of the bottom edge.
    let (px, py) = (x - 0.5, 0.93 - y);
    let mut best: Option<(f32, f32)> = None;
    for b in blades(kind, cell, seed) {
        let (dx, dy) = (px - b.o[0], py - b.o[1]);
        let (s, c) = b.ang.sin_cos();
        let (a, across) = (dx * s + dy * c, dx * c - dy * s);
        let t = a / b.len;
        if !(0.0..1.0).contains(&t) {
            continue;
        }
        let prof = (std::f32::consts::PI * t.powf(0.7))
            .sin()
            .max(0.0)
            .powf(0.8);
        let saw = if b.teeth > 0.0 {
            (t * 11.0 + across.abs() * 3.0).fract() - 0.5
        } else {
            0.0
        };
        let half = b.w * prof * (1.0 + b.teeth * saw * 4.0);
        let d = across.abs();
        if d >= half || half < 0.004 {
            continue;
        }
        let rib = if d < 0.014 * (1.0 - t * 0.6) {
            1.0
        } else {
            0.0
        };
        let lat = ((t * 5.5 - d / b.len * 2.6).fract() - 0.5).abs();
        let side = if lat < 0.06 && d > 0.02 && d < half * 0.8 {
            1.0
        } else {
            0.0
        };
        let vein = f32::max(rib, side * 0.7);
        let dome = 1.0 - (d / half) * (d / half);
        let h = 0.45 + 0.25 * dome - 0.3 * vein;
        if best.is_none_or(|(bh, _)| h > bh) {
            best = Some((h, vein));
        }
    }
    best
}

/// A petal texel: a broad rounded petal widest near the tip, with a shallow notch.
fn petal_texel(cell: u32, seed: u32, x: f32, y: f32) -> Option<(f32, f32)> {
    let j = |k: i32| super::hash(cell as i32, k, seed ^ 0x9E7A) - 0.5;
    let (px, py) = (x - 0.5, 0.93 - y);
    let t = py / 0.86;
    if !(0.0..1.0).contains(&t) {
        return None;
    }
    let round = (1.0 - (2.0 * t - 1.0) * (2.0 * t - 1.0)).max(0.0).sqrt();
    let half = (0.18 + 0.2 * t + 0.04 * j(0)) * round.powf(0.7);
    let notch = if t > 0.85 {
        (px.abs() < 0.03 * (t - 0.85) / 0.15) as u8 as f32 * 0.05
    } else {
        0.0
    };
    if px.abs() >= half || notch > 0.0 {
        return None;
    }
    let vein = if ((px.abs() / half.max(0.01)) * 5.0).fract() < 0.1 {
        0.5
    } else {
        0.0
    };
    Some((0.5 + 0.2 * round - 0.15 * vein, vein))
}

fn base_colour(kind: LeafKind, cell: u32, seed: u32) -> [f32; 3] {
    let k = super::hash(cell as i32, 77, seed ^ 0xC010);
    let (lo, hi): ([f32; 3], [f32; 3]) = match kind {
        LeafKind::Ivy => ([40.0, 70.0, 35.0], [65.0, 95.0, 45.0]),
        LeafKind::Rose => ([46.0, 78.0, 38.0], [74.0, 104.0, 48.0]),
        LeafKind::Hedge => ([42.0, 72.0, 34.0], [70.0, 100.0, 44.0]),
    };
    let m = |i: usize| (lo[i] + (hi[i] - lo[i]) * k) / 255.0;
    [m(0), m(1), m(2)]
}

/// The maps of the atlas of `kind`: albedo with the hard alpha cut, tangent normal with the veins,
/// orm (rough: leaves 0.5, petals 0.7). Deterministic in `seed`.
#[must_use]
pub fn maps(kind: LeafKind, seed: u32) -> super::MaterialMaps {
    let n = (CELL * CELLS) as usize;
    let cell_of = |u: f32, v: f32| {
        let (fx, fy) = (u * CELLS as f32, v * CELLS as f32);
        let (cx, cy) = (fx.floor() as u32, fy.floor() as u32);
        (cy * CELLS + cx, fx.fract(), fy.fract())
    };
    let texel = |cell: u32, x: f32, y: f32| {
        if cell >= PETAL_FIRST {
            petal_texel(cell, seed, x, y)
        } else {
            leaf_texel(kind, cell, seed, x, y)
        }
    };
    let mut f = super::Field::new(n);
    f.each(|u, v, h, c, r, ao| {
        let (cell, x, y) = cell_of(u, v);
        let petal = cell >= PETAL_FIRST;
        let base = if petal {
            let t = PETAL_TINTS_SRGB[((cell - PETAL_FIRST) / 8) as usize % 8];
            t.map(|q| f32::from(q) / 255.0)
        } else {
            base_colour(kind, cell, seed)
        };
        match texel(cell, x, y) {
            Some((height, vein)) => {
                *h = height;
                let tip = ((0.93 - y) / 0.86).clamp(0.0, 1.0);
                let shade = if petal {
                    0.8 + 0.3 * tip
                } else {
                    1.0 - 0.12 * tip + 0.5 * vein * 0.3
                };
                *c = base.map(|q| (q * shade).clamp(0.0, 1.0));
                *r = if petal { 0.7 } else { 0.62 };
                *ao = 0.7 + 0.3 * tip;
            }
            None => {
                *h = 0.15;
                *c = base;
                *r = 0.8;
                *ao = 1.0;
            }
        }
    });
    let mut maps = f.finish(0.8);
    for (i, px) in maps.albedo.rgba8.chunks_mut(4).enumerate() {
        let (u, v) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
        let (cell, x, y) = cell_of(u, v);
        px[3] = if texel(cell, x, y).is_some() { 255 } else { 0 };
    }
    maps
}

/// Whether texel (`px`, `py`) of the atlas of `kind` is part of a leaf (alpha 255).
#[must_use]
pub fn covered(kind: LeafKind, seed: u32, px: u32, py: u32) -> bool {
    let cell = (py / CELL) * CELLS + px / CELL;
    let (x, y) = (
        ((px % CELL) as f32 + 0.0) / CELL as f32,
        ((py % CELL) as f32 + 0.0) / CELL as f32,
    );
    if cell >= PETAL_FIRST {
        petal_texel(cell, seed, x, y).is_some()
    } else {
        leaf_texel(kind, cell, seed, x, y).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_tile_the_atlas() {
        assert_eq!(cell_uv(0), [0.0, 0.0, 1.0 / 16.0, 1.0 / 16.0]);
        assert_eq!(cell_uv(255)[2..], [1.0, 1.0]);
        assert_eq!(cell_uv(256), cell_uv(0));
    }

    fn cell_texels(kind: LeafKind, cell: u32) -> Vec<(u32, u32, bool)> {
        let (cx, cy) = (cell % CELLS, cell / CELLS);
        (0..CELL * CELL)
            .map(|k| {
                let (x, y) = (cx * CELL + k % CELL, cy * CELL + k / CELL);
                (k % CELL, k / CELL, covered(kind, 7, x, y))
            })
            .collect()
    }

    #[test]
    fn every_leaf_cell_is_a_leaf_that_keeps_off_its_border() {
        for kind in [LeafKind::Ivy, LeafKind::Rose, LeafKind::Hedge] {
            for cell in (0..LEAF_VARIANTS).step_by(7).chain([PETAL_FIRST, 255]) {
                let t = cell_texels(kind, cell);
                let cover = t.iter().filter(|c| c.2).count() as f32 / (CELL * CELL) as f32;
                assert!(
                    (0.12..0.7).contains(&cover),
                    "{kind:?} cell {cell} covers {cover}"
                );
                // 3 px clear of the border: a mip chain down to 8 px never mixes two cells.
                for (x, y, on) in t {
                    let edge = x.min(y).min(CELL - 1 - x).min(CELL - 1 - y);
                    assert!(
                        !on || edge >= 3,
                        "{kind:?} cell {cell} touches the border at {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn alpha_is_a_hard_cut_and_colour_bleeds_outside_it() {
        let m = maps(LeafKind::Ivy, 7);
        assert_eq!(m, maps(LeafKind::Ivy, 7));
        let n = (CELL * CELLS) as usize;
        let cell = 5usize;
        let (x0, y0) = ((cell % 16) * 64, (cell / 16) * 64);
        let (mut inside, mut outside) = (vec![], vec![]);
        for y in y0..y0 + 64 {
            for x in x0..x0 + 64 {
                let p = &m.albedo.rgba8[(y * n + x) * 4..][..4];
                assert!(p[3] == 0 || p[3] == 255);
                if p[3] == 255 {
                    inside.push(p[1])
                } else {
                    outside.push(p)
                }
            }
        }
        assert!(!inside.is_empty() && !outside.is_empty());
        // Every outside texel of the cell has the same colour and it is a green, not black.
        assert!(outside.iter().all(|p| p[..3] == outside[0][..3]));
        assert!(outside[0][1] > outside[0][0] && outside[0][1] > 50);
    }

    #[test]
    fn leaf_albedo_stays_dark_and_veins_are_in_the_normal() {
        let m = maps(LeafKind::Rose, 3);
        let n = (CELL * CELLS) as usize;
        let mut lum_max = 0.0f32;
        let mut tilted = 0;
        for i in 0..n * n {
            let a = &m.albedo.rgba8[i * 4..i * 4 + 4];
            if a[3] == 255 && i / n < 12 * 64 {
                lum_max = lum_max.max(f32::from(a[1]) / 255.0);
                let nx = f32::from(m.normal.rgba8[i * 4]) / 255.0 * 2.0 - 1.0;
                if nx.abs() > 0.1 {
                    tilted += 1;
                }
            }
        }
        // Green leaves reflect 5 to 15 percent: no green byte above sRGB 150.
        assert!(lum_max < 150.0 / 255.0, "{lum_max}");
        assert!(
            tilted > 2000,
            "veins and dome give the normal relief: {tilted}"
        );
    }
}
