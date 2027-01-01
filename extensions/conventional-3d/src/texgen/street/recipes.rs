//! The street-level material recipes of the village redesign (WP1, docs/village-redesign/03).
//!
//! Rules every recipe follows:
//! - **Id first.** Each stone, sett, plank or tile is a cell with an integer id; its colour is a
//!   palette entry drawn from `hash(id)`, never a threshold of a photograph. Edges come from the
//!   cell geometry (a signed distance in metres), so the edge of a colour is exactly the joint.
//! - **Hard edges.** [`edge`] ramps over two texels at most; no mask that crosses a material
//!   boundary is wider.
//! - **Metres.** Every recipe knows the metres one tile covers; heights are written in metres and
//!   the normal map is the slope of that height field, so a 2 cm joint is 2 cm deep at any size.
//! - Deterministic: integer hashes only, the same bits on every machine and thread count.
//!
//! Wood grain runs along `u` (the kit's beam quads run `u` along the beam); boards are stacked
//! along `v`.

use super::super::{MaterialMaps, fbm, hash, mix, par_rows, scale, smooth, vnoise, voronoi};
use crate::import::ImportedTexture;

/// Metres one cobble tile covers (400 px/m at 1024).
pub const COBBLE_TILE_M: f32 = 2.56;
/// Metres one ashlar tile covers (1024 px).
pub const ASHLAR_TILE_M: f32 = 3.0;
/// Metres one rubble tile covers (1280 px, 256 px/m: the village's wall UVs repeat at this period).
pub const RUBBLE_TILE_M: f32 = 5.0;
/// Metres one plaster wall tile covers (1280 px, so 256 px/m); the village's wall UVs repeat at
/// this period (`texgen::WALL_PERIOD_M`).
pub const PLASTER_TILE_M: f32 = 5.0;
/// Metres of the beam and plank tiles (512 px).
pub const WOOD_TILE_M: f32 = 1.0;
/// Metres of the quoin tile.
pub const QUOIN_TILE_M: f32 = 1.0;
/// Metres of the lath and daub tiles.
pub const DAUB_TILE_M: f32 = 1.28;
/// Metres of the iron tile.
pub const IRON_TILE_M: f32 = 0.5;
/// Metres of the cloth tile.
pub const CLOTH_TILE_M: f32 = 0.25;
/// Metres of the sign board tile.
pub const SIGN_TILE_M: f32 = 0.6;
/// Metres of the glass tile.
pub const GLASS_TILE_M: f32 = 0.5;
/// Boards across one plank tile.
pub const PLANK_BOARDS: i32 = 5;
/// Mean linear luminance of the neutral plaster wall albedo: the paint is a colour factor over it
/// (`look.rs` divides the wanted paint by this).
pub const PLASTER_MEAN_LUM: f32 = 0.72;

/// sRGB bytes as a colour in 0..1 (the maps' albedo is sRGB encoded).
fn rgb(r: f32, g: f32, b: f32) -> [f32; 3] {
    [r / 255.0, g / 255.0, b / 255.0]
}

/// Linear value of an sRGB-encoded channel.
#[must_use]
pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear luminance of an sRGB-encoded colour in 0..1.
#[must_use]
pub fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * srgb_to_linear(c[0]) + 0.7152 * srgb_to_linear(c[1]) + 0.0722 * srgb_to_linear(c[2])
}

/// Coverage of a region whose signed inside distance is `d` metres, for a texel `texel` metres
/// wide: a ramp over two texels centred on the boundary, never wider.
#[must_use]
pub fn edge(d: f32, texel: f32) -> f32 {
    smooth((d / (2.0 * texel) + 0.5).clamp(0.0, 1.0))
}

/// Value noise on the infinite lattice (not periodic): for noise local to one stone or one plank.
fn lnoise(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - x0), smooth(y - y0));
    let (xi, yi) = (x0 as i32, y0 as i32);
    let at = |i: i32, j: i32| hash(xi + i, yi + j, seed);
    let a = at(0, 0) + (at(1, 0) - at(0, 0)) * fx;
    let b = at(0, 1) + (at(1, 1) - at(0, 1)) * fx;
    a + (b - a) * fy
}

/// One texel of a material while it is being drawn.
#[derive(Clone, Copy)]
struct Tx {
    /// Height in metres.
    h: f32,
    /// sRGB colour.
    c: [f32; 3],
    r: f32,
    ao: f32,
    m: f32,
    a: f32,
}

impl Tx {
    fn new(c: [f32; 3]) -> Self {
        Self {
            h: 0.0,
            c,
            r: 0.9,
            ao: 1.0,
            m: 0.0,
            a: 1.0,
        }
    }
}

/// How a map's height field is stored in the alpha of its orm map for parallax: 1 at `top`
/// metres, 0 at `top - depth`, linear (no `depth`: no height, alpha 1). The depth in uv units of
/// a tile is `depth / tile_m` (see the `*_DEPTH_M` constants).
#[derive(Clone, Copy)]
struct Relief {
    top: f32,
    depth: f32,
}

const FLAT: Relief = Relief {
    top: 0.0,
    depth: 0.0,
};
/// Parallax depths in metres of the maps (the old photographs gave 6 cm to the cobbles, 2 to 4
/// cm to stone).
pub const COBBLE_DEPTH_M: f32 = 0.06;
/// Parallax depth of the ashlar map, metres.
pub const ASHLAR_DEPTH_M: f32 = 0.045;
/// Parallax depth of the rubble map, metres.
pub const RUBBLE_DEPTH_M: f32 = 0.05;
/// Parallax depth of the quoin map, metres.
pub const QUOIN_DEPTH_M: f32 = 0.03;
/// Parallax depth of the plaster map, metres.
pub const PLASTER_DEPTH_M: f32 = 0.03;
/// Parallax depth of the beam and plank maps, metres.
pub const WOOD_DEPTH_M: f32 = 0.012;
/// Parallax depth of the lath map, metres.
pub const LATH_DEPTH_M: f32 = 0.03;
/// Parallax depth of the daub map, metres.
pub const DAUB_DEPTH_M: f32 = 0.015;
/// Parallax depth of the roof tile map, metres.
pub const ROOF_TILE_DEPTH_M: f32 = 0.034;
/// Metres one roof tile map covers.
pub const ROOF_TILE_M: f32 = 1.0;
const COBBLE_RELIEF: Relief = Relief {
    top: 0.045,
    depth: COBBLE_DEPTH_M,
};
const ASHLAR_RELIEF: Relief = Relief {
    top: 0.040,
    depth: ASHLAR_DEPTH_M,
};
const RUBBLE_RELIEF: Relief = Relief {
    top: 0.055,
    depth: RUBBLE_DEPTH_M,
};
const QUOIN_RELIEF: Relief = Relief {
    top: 0.026,
    depth: QUOIN_DEPTH_M,
};
const PLASTER_RELIEF: Relief = Relief {
    top: 0.004,
    depth: PLASTER_DEPTH_M,
};
const WOOD_RELIEF: Relief = Relief {
    top: 0.003,
    depth: WOOD_DEPTH_M,
};
const LATH_RELIEF: Relief = Relief {
    top: 0.004,
    depth: LATH_DEPTH_M,
};
const DAUB_RELIEF: Relief = Relief {
    top: 0.006,
    depth: DAUB_DEPTH_M,
};

/// Draw a square material of `n` texels covering `tile_m` metres: `f(u, v, x, y)` is called for
/// every texel (rows in parallel, a pure function of the texel), the normal is the slope of the
/// height in metres over the wrapped field.
fn bake(
    n: u32,
    tile_m: f32,
    relief: Relief,
    f: impl Fn(f32, f32, i32, i32) -> Tx + Sync,
) -> MaterialMaps {
    let n = n as usize;
    let mut tx = vec![Tx::new([0.5; 3]); n * n];
    par_rows(&mut tx, n, |y, row| {
        for (x, t) in row.iter_mut().enumerate() {
            *t = f(
                (x as f32 + 0.5) / n as f32,
                (y as f32 + 0.5) / n as f32,
                x as i32,
                y as i32,
            );
        }
    });
    let k = n as f32 / tile_m;
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut albedo = Vec::with_capacity(n * n * 4);
    let mut normal = Vec::with_capacity(n * n * 4);
    let mut orm = Vec::with_capacity(n * n * 4);
    for y in 0..n {
        for x in 0..n {
            let h = |dx: usize, dy: usize| tx[((y + dy) % n) * n + (x + dx) % n].h;
            let gx = (h(1, 0) - h(n - 1, 0)) * 0.5 * k;
            let gy = (h(0, 1) - h(0, n - 1)) * 0.5 * k;
            let len = (gx * gx + gy * gy + 1.0).sqrt();
            let e = |c: f32| ((c * 0.5 + 0.5) * 255.0).round() as u8;
            normal.extend_from_slice(&[e(-gx / len), e(-gy / len), e(1.0 / len), 255]);
            let t = tx[y * n + x];
            albedo.extend_from_slice(&[byte(t.c[0]), byte(t.c[1]), byte(t.c[2]), byte(t.a)]);
            // The height the parallax march reads (1 = high): `relief.depth` metres below `top`.
            let hgt = if relief.depth > 0.0 {
                byte(1.0 + (t.h - relief.top) / relief.depth)
            } else {
                255
            };
            orm.extend_from_slice(&[byte(t.ao), byte(t.r), byte(t.m), hgt]);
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

/// The two maps a surface without relief or roughness variation does not need: a flat normal and
/// an open (matt, unoccluded, non-metal) orm map, one texel each.
fn flat_pair() -> (ImportedTexture, ImportedTexture) {
    let t = |rgba8: Vec<u8>| ImportedTexture {
        width: 1,
        height: 1,
        rgba8,
    };
    (t(vec![128, 128, 255, 255]), t(vec![255, 255, 0, 255]))
}

// ---------------------------------------------------------------------------------------------
// Courses of stones: cobbles and ashlar share one layout.
// ---------------------------------------------------------------------------------------------

struct Course {
    y0: f32,
    y1: f32,
    off: f32,
    /// Start of each stone along the course, `0 = cuts[0] < cuts[1] ..`, in 0..1 (the course's own
    /// frame, shifted by `off`).
    cuts: Vec<f32>,
}

/// Rows of stones, each row cut into stones of its own lengths and shifted by its own offset, over
/// a periodic tile.
struct Layout {
    tile: f32,
    courses: Vec<Course>,
    seed: u32,
}

/// What a texel lies in.
struct Cell {
    /// 1 + course * 64 + index along the course.
    id: u32,
    /// Distance inside the stone's outline in metres (negative in the joint), chips taken out.
    d: f32,
    /// The same before the chipped corners were cut (a chip is inside `d0`, outside `d`).
    d0: f32,
    /// Position from the stone's centre in metres.
    lx: f32,
    ly: f32,
    /// Three hashes of the stone in 0..1.
    hv: f32,
    hv2: f32,
    hv3: f32,
    /// Half extents of the stone's outline in metres.
    hw: f32,
    hh: f32,
    /// Centre of the stone in the tile (0..1): one value per stone, for per-stone regions.
    cu: f32,
    cv: f32,
}

/// How a map cuts its stones out of a layout, in metres.
struct Style {
    /// Joint half width, varied 0.5 to 2 times per stone.
    inset: f32,
    /// Corner radius, varied 0.4 to 2 times per stone.
    radius: f32,
    /// Amplitude of the wander of a course's line along its length.
    wander: f32,
    /// Largest skew of a stone against its course (slope).
    tilt: f32,
    /// Share of stones with a chipped corner (a second chip at half that share).
    chip_p: f32,
    /// Largest leg of a chipped corner.
    chip_m: f32,
    /// Raggedness of the outline.
    rough: f32,
}

fn circ_far(a: &[f32], b: &[f32], min: f32) -> bool {
    a.iter().all(|x| {
        b.iter().all(|y| {
            let d = (x - y).abs();
            d.min(1.0 - d) >= min
        })
    })
}

impl Layout {
    fn new(
        seed: u32,
        tile: f32,
        rows: (f32, f32),
        lens: (f32, f32),
        double_p: f32,
        min_perp: f32,
    ) -> Self {
        let n_rows = ((tile / ((rows.0 + rows.1) * 0.5)).round() as usize).max(1);
        let hs: Vec<f32> = (0..n_rows)
            .map(|i| rows.0 + (rows.1 - rows.0) * hash(i as i32, 11, seed))
            .collect();
        let total: f32 = hs.iter().sum();
        let n_cut = ((tile / ((lens.0 + lens.1) * 0.5)).round() as usize).max(2);
        let mut courses = Vec::with_capacity(n_rows);
        let mut absolute: Vec<Vec<f32>> = Vec::new();
        let mut y = 0.0;
        for (i, hh) in hs.iter().enumerate() {
            let (y0, y1) = (y, y + hh / total);
            y = y1;
            let mut pick = None;
            for attempt in 0..32u32 {
                let s = seed ^ attempt.wrapping_mul(0x9E37);
                let mut cum = vec![0.0f32];
                for k in 0..n_cut {
                    let mut l = lens.0 + (lens.1 - lens.0) * hash(k as i32, 100 + i as i32, s);
                    if hash(k as i32, 300 + i as i32, s) < double_p {
                        l *= 2.0;
                    }
                    cum.push(cum[k] + l);
                }
                let t = cum[n_cut];
                for c in &mut cum {
                    *c /= t;
                }
                cum.pop();
                let off = hash(i as i32, 7, s);
                let abs: Vec<f32> = cum.iter().map(|c| (c + off).rem_euclid(1.0)).collect();
                let m = min_perp / tile;
                let ok = absolute.last().is_none_or(|p| circ_far(&abs, p, m))
                    && (i + 1 < n_rows || absolute.first().is_none_or(|p| circ_far(&abs, p, m)));
                pick = Some((cum, off, abs));
                if ok {
                    break;
                }
            }
            let (cuts, off, abs) = pick.expect("one attempt at least");
            absolute.push(abs);
            courses.push(Course { y0, y1, off, cuts });
        }
        Self {
            tile,
            courses,
            seed,
        }
    }

    /// The stone a texel lies in. Courses wander, every stone is skewed a little and may lose a
    /// corner; the courses above and below are tried as well, so a wandering course never crops
    /// its neighbour.
    fn cell(&self, u: f32, v: f32, st: &Style) -> Cell {
        let n = self.courses.len() as i32;
        let t = self.tile;
        let ci0 = self
            .courses
            .partition_point(|c| c.y1 <= v)
            .min(n as usize - 1) as i32;
        let wob_cells = ((t / 0.9).round() as i32).max(2);
        let rough_cells = ((t / 0.07).round() as i32).max(2);
        let mut best: Option<Cell> = None;
        for k in ci0 - 1..=ci0 + 1 {
            let ci = k.rem_euclid(n) as usize;
            let c = &self.courses[ci];
            let vv = v - k.div_euclid(n) as f32;
            let wob = st.wander
                * (vnoise(
                    u,
                    0.0,
                    wob_cells,
                    1,
                    self.seed ^ (ci as u32).wrapping_mul(0x51ED),
                ) - 0.5)
                * 2.0;
            let x = (u - c.off).rem_euclid(1.0);
            let kk = c.cuts.partition_point(|&q| q <= x).saturating_sub(1);
            let x0 = c.cuts[kk];
            let x1 = c.cuts.get(kk + 1).copied().unwrap_or(1.0);
            let (ki, cj) = (kk as i32, ci as i32);
            let hv = hash(ki, cj, self.seed ^ 0xABCD);
            let hv2 = hash(cj, ki, self.seed ^ 0x1234);
            let hv3 = hash(ki + 7, cj + 3, self.seed ^ 0x5151);
            let ins = st.inset * (0.5 + 1.5 * hv2);
            let a = (x1 - x0) * t * 0.5 - ins;
            let b = (c.y1 - c.y0) * t * 0.5 - ins;
            let lx = (x - (x0 + x1) * 0.5) * t;
            let tl = st.tilt * (hash(ki, cj, self.seed ^ 0x71) - 0.5) * 2.0;
            let ly = (vv - (c.y0 + c.y1) * 0.5) * t - wob - lx * tl;
            let r = (st.radius * (0.4 + 1.6 * hv3)).min(a.min(b) * 0.9);
            let q = (lx.abs() - (a - r), ly.abs() - (b - r));
            let sd0 = q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - r;
            let mut sd = sd0;
            // Chipped corners: a diagonal cut across the corner.
            for j in 0..2 {
                if hash(ki + 17 * j, cj, self.seed ^ 0xC1) < st.chip_p / (1 + j) as f32 {
                    let sx = if hash(ki, cj + j, self.seed ^ 0xC2) < 0.5 {
                        -1.0
                    } else {
                        1.0
                    };
                    let sy = if hash(ki + j, cj, self.seed ^ 0xC3) < 0.5 {
                        -1.0
                    } else {
                        1.0
                    };
                    let cs = st.chip_m * (0.35 + 0.65 * hash(ki, cj + 5 * j, self.seed ^ 0xC4));
                    sd = sd.max(
                        ((lx * sx - a) + (ly * sy - b) + cs) * std::f32::consts::FRAC_1_SQRT_2,
                    );
                }
            }
            let rag =
                st.rough * (vnoise(u, v, rough_cells, rough_cells, self.seed ^ 0xED) - 0.5) * 2.0;
            sd += rag;
            let cell = Cell {
                id: 1 + ci as u32 * 64 + kk as u32,
                d: -sd,
                d0: -(sd0 + rag),
                lx,
                ly,
                hv,
                hv2,
                hv3,
                hw: a,
                hh: b,
                cu: ((x0 + x1) * 0.5 + c.off).rem_euclid(1.0),
                cv: ((c.y0 + c.y1) * 0.5).rem_euclid(1.0),
            };
            if best.as_ref().is_none_or(|b| cell.d0 > b.d0) {
                best = Some(cell);
            }
        }
        best.expect("three courses tried")
    }
}

fn cobble_layout(seed: u32) -> Layout {
    Layout::new(seed, COBBLE_TILE_M, (0.09, 0.17), (0.07, 0.26), 0.06, 0.03)
}

const COBBLE_STYLE: Style = Style {
    inset: 0.005,
    radius: 0.02,
    wander: 0.010,
    tilt: 0.06,
    chip_p: 0.18,
    chip_m: 0.03,
    rough: 0.002,
};

fn ashlar_layout(seed: u32) -> Layout {
    Layout::new(seed, ASHLAR_TILE_M, (0.13, 0.42), (0.20, 0.95), 0.14, 0.1)
}

const ASHLAR_STYLE: Style = Style {
    inset: 0.004,
    radius: 0.008,
    // Dressed courses are laid level: a wander of 2.5 cm and a skew of 4 per cent per stone read
    // as waves and kinks along every course (fixlist4 item 2).
    wander: 0.006,
    tilt: 0.012,
    chip_p: 0.30,
    chip_m: 0.05,
    rough: 0.003,
};

fn rubble_layout(seed: u32) -> Layout {
    Layout::new(seed, RUBBLE_TILE_M, (0.16, 0.5), (0.15, 0.9), 0.10, 0.08)
}

const RUBBLE_STYLE: Style = Style {
    inset: 0.014,
    radius: 0.04,
    wander: 0.03,
    tilt: 0.10,
    chip_p: 0.45,
    chip_m: 0.09,
    rough: 0.010,
};

/// The rubble stone of a texel: coursed rubble, the coordinates warped 3 cm so no edge is straight.
fn rubble_cell(lay: &Layout, u: f32, v: f32) -> Cell {
    let w = fbm(u, v, 24, 24, 2, lay.seed ^ 0xFE) - 0.5;
    let w2 = fbm(u, v, 24, 24, 2, lay.seed ^ 0xFD) - 0.5;
    lay.cell(
        (u + 0.006 * w).rem_euclid(1.0),
        (v + 0.006 * w2).rem_euclid(1.0),
        &RUBBLE_STYLE,
    )
}

/// Which stone pattern [`stone_ids`] describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoneKind {
    /// Bonded granite setts ([`cobble_setts`]).
    Cobbles,
    /// Courses of dressed stone ([`ashlar_courses`]).
    Ashlar,
    /// Irregular rubble ([`rubble_wall`]).
    Rubble,
}

/// The stone id of every texel of a `size` x `size` map of `kind` (0 in the joints; a chipped
/// corner still belongs to its stone): the ground truth of "which stone is this texel", for tests
/// of per-stone colour and edge sharpness.
#[must_use]
pub fn stone_ids(kind: StoneKind, size: u32, seed: u32) -> Vec<u32> {
    let n = size as usize;
    let mut out = vec![0u32; n * n];
    let (cob, ash, rub) = (
        cobble_layout(seed),
        ashlar_layout(seed),
        rubble_layout(seed),
    );
    par_rows(&mut out, n, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
            let c = match kind {
                StoneKind::Cobbles => cob.cell(u, v, &COBBLE_STYLE),
                StoneKind::Ashlar => ash.cell(u, v, &ASHLAR_STYLE),
                StoneKind::Rubble => rubble_cell(&rub, u, v),
            };
            *o = if c.d0 > 0.0 { c.id } else { 0 };
        }
    });
    out
}

// ---------------------------------------------------------------------------------------------
// Shared pieces of weathered masonry
// ---------------------------------------------------------------------------------------------

/// Pale buff of a stone that was set in a repair, not the wall's own.
const REPAIR: [f32; 3] = [0.60, 0.58, 0.52];
const MOSS: [f32; 3] = [82.0 / 255.0, 102.0 / 255.0, 44.0 / 255.0];

/// How the face of one stone is shaped, in metres.
struct Face {
    /// Largest height of a stone proud of (or sunk behind) its neighbours.
    proud: f32,
    /// Largest slope of the face.
    tilt: f32,
    /// Dish or dome of the face.
    dish: f32,
    /// Roughness of the face (hand dressed, weathered): two scales of noise.
    rough: f32,
    /// Width and depth of the rounded arris.
    bevel: f32,
    bevel_h: f32,
}

/// Height of one stone's face above the base level of the map, in metres.
fn face(c: &Cell, u: f32, v: f32, tile: f32, f: &Face, seed: u32) -> f32 {
    let pillow = (1.0 - (c.lx / c.hw).powi(2)).max(0.0) * (1.0 - (c.ly / c.hh).powi(2)).max(0.0);
    let coarse_n = ((tile / 0.05).round() as i32).max(2);
    let fine_n = ((tile / 0.012).round() as i32).max(2);
    let coarse = vnoise(u, v, coarse_n, coarse_n, seed ^ 0xF1) - 0.5;
    let fine = vnoise(u, v, fine_n, fine_n, seed ^ 0xF2) - 0.5;
    f.proud * (c.hv3 * 2.0 - 1.0)
        + f.tilt * (c.lx * (c.hv * 2.0 - 1.0) + c.ly * (c.hv2 * 2.0 - 1.0))
        + f.dish * (c.hv2 * 2.0 - 1.0) * pillow
        - f.bevel_h * (1.0 - smooth((c.d / f.bevel).clamp(0.0, 1.0)))
        + f.rough * (0.5 + c.hv) * (2.0 * coarse + 0.7 * fine)
}

/// Coverage of a hairline crack through the stone (one stone in ten has one).
fn crack(c: &Cell, seed: u32, texel: f32) -> f32 {
    if c.hv3 > 0.10 || c.d0 <= 0.0 {
        return 0.0;
    }
    let (s, co) = (c.hv * std::f32::consts::PI).sin_cos();
    let wob = lnoise(c.lx * 14.0 + c.hv2 * 50.0, c.ly * 14.0, seed ^ 0xCC) - 0.5;
    let across = (-c.lx * s + c.ly * co + 0.012 * wob).abs();
    let along = (c.lx * co + c.ly * s).abs();
    if along < 0.7 * c.hw.max(c.hh) {
        edge(0.0011 - across, texel)
    } else {
        0.0
    }
}

/// One masonry wall map (ashlar, rubble).
struct Wall {
    tile: f32,
    texel: f32,
    seed: u32,
    tones: Vec<[f32; 3]>,
    mortar: [f32; 3],
    /// Level of an average stone face, metres.
    top: f32,
    /// Depth of the mortar below it: base, spread of the slow variation, extra in eroded pockets.
    recess: (f32, f32, f32),
    face: Face,
    /// Small stones wedged in the wide joints.
    pins: bool,
}

/// One texel of a weathered stone wall: per-stone tone and shape, a slow drift of tone over the
/// wall, repaired patches of another stone (whole stones, so their edges are stone edges), uneven
/// eroded mortar, chipped corners, cracks, pits, soot and rain streaks, damp stains, moss in the
/// joints, lichen discs, efflorescence. Moss and lichen are hard-edged; damp and salt are soft.
fn wall_texel(w: &Wall, c: &Cell, u: f32, v: f32, x: i32, y: i32) -> Tx {
    let (tile, texel, seed) = (w.tile, w.texel, w.seed);
    let e0 = edge(c.d0, texel);
    let e = edge(c.d, texel);
    let chip = (e0 - e).max(0.0);
    let (dr, _) = blobs(c.cu, c.cv, 3, tile, 0.4, (0.28, 0.5), seed ^ 0x3A);
    let rep = if dr > 0.0 { 1.0 } else { 0.0 };
    let drift = fbm(u, v, 2, 2, 3, seed ^ 0x0D) - 0.5;
    let n_tones = w.tones.len();
    let which = ((hash(c.id as i32, 2, seed) * n_tones as f32) as usize).min(n_tones - 1);
    let mut base = mix(w.tones[which], REPAIR, rep * 0.8);
    let warm = 1.0 + 0.12 * drift;
    base = [base[0] * warm, base[1], base[2] / warm];
    let value = (0.84 + 0.32 * c.hv) * (1.0 + 0.18 * drift);
    let pn = ((tile / 0.03).round() as i32).max(2);
    let pit_n = fbm(u, v, pn, pn, 3, seed ^ 6);
    let patch = lnoise(c.lx * 9.0 + c.hv * 90.0, c.ly * 9.0, seed ^ 3) - 0.5;
    // Isotropic mottle (a directional bedding noise read as wood fibre).
    let bed = lnoise(c.lx * 30.0 + c.hv * 531.0, c.ly * 30.0, seed ^ 4) - 0.5;
    let fine = hash(x, y, seed ^ 7) - 0.5;
    let tone = value * (1.0 + 0.14 * patch + 0.10 * (pit_n - 0.5) + 0.05 * fine + 0.08 * bed);
    let mut col = scale(base, tone);
    let mut h_face = w.top + face(c, u, v, tile, &w.face, seed) * (1.0 - 0.5 * rep) + 0.003 * rep;
    let mut rough = 0.92;
    // Pits.
    if pit_n > 0.84 {
        col = scale(col, 0.7);
        h_face -= 0.003;
    }
    // Hairline cracks.
    let cr = crack(c, seed, texel);
    col = scale(col, 1.0 - 0.65 * cr);
    h_face -= 0.003 * cr;
    // Damp: a soft-edged darker stain (a hard mask read as a polygon inside one stone).
    let ragged = fbm(u, v, 40, 40, 2, seed ^ 0xD2) - 0.5;
    let damp =
        smooth(((fbm(u, v, 3, 3, 3, seed ^ 0xD1) + 0.10 * ragged - 0.58) / 0.12).clamp(0.0, 1.0));
    col = scale(col, 1.0 - 0.08 * damp);
    rough -= 0.12 * damp;
    // Efflorescence: a faint salt bloom that fades out from the joints in a slow noise (a hard
    // band along the stone's edges read as pale L-shaped blotches).
    let eff = if c.d0 > 0.0 && rep < 0.5 {
        smooth(((fbm(u, v, 10, 10, 3, seed ^ 0xEF) - 0.58) / 0.16).clamp(0.0, 1.0))
            * (1.0 - smooth((c.d0 / 0.06).clamp(0.0, 1.0)))
    } else {
        0.0
    };
    col = mix(col, [0.78, 0.76, 0.70], 0.14 * eff);
    rough += 0.06 * eff;
    h_face += 0.0005 * eff;
    // Lichen: small hard discs on some stones.
    let lc = ((tile / 0.07).round() as i32).max(2);
    let cm = tile / lc as f32;
    let (d1, _, lid, _, _) = voronoi(u, v, lc, 1.0, seed ^ 0x1C);
    if c.hv3 > 0.45 && hash(lid.0, lid.1, seed ^ 0x1E) < 0.05 {
        let r = 0.005 + 0.009 * hash(lid.0, lid.1, seed ^ 0x1D);
        let k = edge(r - d1 * cm, texel) * e0;
        let lcol = if hash(lid.0, lid.1, seed ^ 0x1F) < 0.5 {
            [0.56, 0.60, 0.40]
        } else {
            [0.66, 0.64, 0.57]
        };
        col = mix(col, scale(lcol, tone.min(1.1)), 0.85 * k);
        rough += 0.05 * k;
    }
    // Moss: where a patch of the wall holds water, hard-edged, thickest in the joints.
    let mn = fbm(u, v, 6, 6, 3, seed ^ 0xB1);
    let crev = 1.0 - smooth((c.d0 / 0.035).clamp(0.0, 1.0));
    let frag = vnoise(u, v, pn * 2, pn * 2, seed ^ 0xB3) - 0.5;
    // Damp clusters: a slow mask (a patch or two per tile) gates the joint moss, so most of the
    // wall stays clean and the moss gathers where the wall holds water.
    let damp_zone = smooth(((fbm(u, v, 2, 2, 3, seed ^ 0xB5) - 0.52) / 0.12).clamp(0.0, 1.0));
    let moss_on = if ((mn - 0.58) * 6.0).clamp(0.0, 1.0) * (0.25 + 0.75 * crev) * damp_zone
        + 0.3 * frag * damp_zone
        > 0.34
        && rep < 0.5
    {
        1.0
    } else {
        0.0
    };
    // Hue per patch: dark green, olive, or a yellow-grey lichen, all muted.
    let hue = fbm(u, v, 5, 5, 2, seed ^ 0xB7);
    let mut mcol = mix(
        [0.27, 0.34, 0.19],
        [0.38, 0.41, 0.22],
        smooth(((hue - 0.4) / 0.2).clamp(0.0, 1.0)),
    );
    mcol = mix(
        mcol,
        [0.52, 0.52, 0.38],
        smooth(((hue - 0.6) / 0.1).clamp(0.0, 1.0)),
    );
    let moss = scale(
        mcol,
        0.65 + 0.7 * (0.6 * frag + 0.4 * hash(x, y, seed ^ 0x2B) + 0.5),
    );
    col = mix(col, moss, moss_on);
    h_face += 0.002 * moss_on;
    // Mortar: recessed unevenly, eroded in pockets, dirty there, lighter where it was renewed.
    let mn_c = ((tile / 0.25).round() as i32).max(2);
    let mero = vnoise(u, v, mn_c, mn_c, seed ^ 0x44);
    let pn2 = ((tile / 0.12).round() as i32).max(2);
    let pocket = if fbm(u, v, pn2, pn2, 2, seed ^ 0x45) > 0.68 {
        1.0
    } else {
        0.0
    };
    let rec = (w.recess.0 + w.recess.1 * mero + w.recess.2 * pocket) * (1.0 - 0.5 * rep);
    let mut mort = scale(
        w.mortar,
        (0.85 + 0.3 * fbm(u, v, 128, 128, 2, seed ^ 0x31))
            * (1.0 + 0.16 * rep)
            * (1.0 - 0.3 * pocket)
            * (1.0 + 0.2 * (hash(x, y, seed ^ 9) - 0.5)),
    );
    mort = scale(mort, 1.0 - 0.18 * damp);
    mort = mix(mort, moss, moss_on);
    let mut h_m = w.top - rec + 0.0015 * (hash(x, y, seed ^ 0x12) - 0.5);
    if w.pins && c.d0 < -0.004 {
        let pl = ((tile / 0.06).round() as i32).max(2);
        let pcm = tile / pl as f32;
        let (pd, _, pid, _, _) = voronoi(u, v, pl, 1.0, seed ^ 0x91);
        let ph = hash(pid.0, pid.1, seed ^ 0x92);
        if ph < 0.55 {
            let k = edge(pcm * (0.16 + 0.34 * ph) - pd * pcm, texel) * edge(-c.d0 - 0.003, texel);
            let tn = w.tones[((ph * 7.0) as usize) % n_tones];
            let pc = scale(tn, 0.7 + 0.5 * hash(pid.0, pid.1, seed ^ 0x93));
            mort = mix(mort, pc, k);
            h_m += 0.010 * k * (0.6 + 0.4 * ph);
        }
    }
    let mut t = Tx::new(mix(mort, col, e0));
    if chip > 0.0 {
        // The scar of a chip: fresh, paler stone a little lower than the face.
        let fresh = scale(mix(col, [0.80, 0.76, 0.70], 0.25), 1.12);
        t.c = mix(t.c, fresh, chip);
    }
    t.h = h_m + (h_face - h_m) * e0 - 0.007 * chip;
    t.r = 0.97 + (rough - 0.97) * e0;
    t.ao = (0.4 + 0.6 * smooth((c.d0 / 0.025 + 0.2).clamp(0.0, 1.0))) * (1.0 - 0.25 * chip);
    t
}

// ---------------------------------------------------------------------------------------------
// Cobbles
// ---------------------------------------------------------------------------------------------

/// Granite setts in uneven rows (docs 03 "Cobbles"): rows 0.09 to 0.17 m, setts 0.07 to 0.26 m
/// that wander, skew, sit proud or sunken, lose corners and crack; every sett has its own stone
/// (granite, some pink, some brown, a few rust-brown), its own value and grain. The centres of the
/// setts are worn smooth and pale, two wheel ruts are polished and lower, the low places of the
/// street collect mud in the joints (and, with `puddle`, still water), moss and dirt fill the
/// other joints. 2.56 m per tile.
#[must_use]
pub fn cobble_setts(size: u32, seed: u32, puddle: bool) -> MaterialMaps {
    let lay = cobble_layout(seed);
    let texel = COBBLE_TILE_M / size as f32;
    let granite = rgb(105.0, 103.0, 102.0);
    let pink = rgb(125.0, 105.0, 100.0);
    let brown = rgb(110.0, 98.0, 85.0);
    let rust = rgb(128.0, 100.0, 80.0);
    let dirt = rgb(60.0, 52.0, 42.0);
    let mud = rgb(74.0, 58.0, 40.0);
    let fc = Face {
        proud: 0.004,
        tilt: 0.04,
        dish: 0.006,
        rough: 0.0012,
        bevel: 0.010,
        bevel_h: 0.009,
    };
    bake(size, COBBLE_TILE_M, COBBLE_RELIEF, |u, v, x, y| {
        let c = lay.cell(u, v, &COBBLE_STYLE);
        let e0 = edge(c.d0, texel);
        let chip = (e0 - edge(c.d, texel)).max(0.0);
        let pick = hash(c.id as i32, 5, seed ^ 0x33);
        let base = if pick < 0.70 {
            granite
        } else if pick < 0.85 {
            pink
        } else if pick < 0.95 {
            brown
        } else {
            rust
        };
        let hue = 0.025 * (hash(c.id as i32, 6, seed) - 0.5) * 2.0;
        let value = 0.86 + 0.28 * c.hv;
        let ph = c.hv * 977.0;
        let grain = lnoise(c.lx * 70.0 + ph, c.ly * 70.0, seed) - 0.5;
        let speck = if hash(x, y, seed ^ 0x5) > 0.965 {
            0.10
        } else {
            0.0
        };
        let mut col = scale(
            [base[0] * (1.0 + hue), base[1], base[2] * (1.0 - hue)],
            value * (1.0 + 0.10 * grain + speck),
        );
        // Worn smooth where feet and wheels pass: the centre of every sett, and two wheel ruts.
        let centre = ((1.0 - (c.lx / c.hw).powi(2)).max(0.0)
            * (1.0 - (c.ly / c.hh).powi(2)).max(0.0))
        .sqrt();
        let rut = smooth((1.0 - (v - 0.22).abs() / 0.05).clamp(0.0, 1.0))
            .max(smooth((1.0 - (v - 0.70).abs() / 0.05).clamp(0.0, 1.0)));
        let wear = (centre * (0.35 + 0.5 * c.hv2) + 0.6 * rut).min(1.0);
        col = scale(col, 1.0 + 0.07 * wear);
        // The low places of the street (slow, periodic) and the ruts.
        let dipn = fbm(u, v, 3, 3, 3, seed ^ 0x99);
        let dip = -(dipn - 0.5) * 0.030 - 0.004 * rut;
        let sunk = if c.hv3 < 0.07 { 1.0 } else { 0.0 };
        col = scale(col, 1.0 - 0.07 * sunk);
        let cr = crack(&c, seed, texel);
        col = scale(col, 1.0 - 0.7 * cr);
        let h_stone = 0.034 + face(&c, u, v, COBBLE_TILE_M, &fc, seed) - 0.010 * sunk - 0.0025 * cr
            + dip
            - 0.0010 * wear * (c.hv2 - 0.3);
        // Joints: grit, dirt, moss, and mud in the low places.
        let grit = fbm(u, v, 256, 256, 2, seed ^ 0x77);
        let spk = 0.7 + 0.6 * hash(x, y, seed ^ 0x9);
        let mut joint_col = scale(dirt, spk * (0.85 + 0.3 * grit));
        let moss_on = if fbm(u, v, 7, 7, 3, seed ^ 0xB2) > 0.62 && grit > 0.35 {
            1.0
        } else {
            0.0
        };
        joint_col = mix(joint_col, scale(MOSS, 0.7 + 0.5 * spk), moss_on);
        let mud_on = if dipn > 0.56 { 1.0 } else { 0.0 };
        joint_col = mix(joint_col, scale(mud, spk * (0.9 + 0.2 * grit)), mud_on);
        let h_joint = (0.002 + 0.008 * grit + 0.004 * moss_on).max(0.016 * mud_on) + dip * 0.5;
        let mut t = Tx::new(mix(joint_col, col, e0));
        if chip > 0.0 {
            t.c = mix(t.c, scale(col, 1.12), chip);
        }
        t.h = h_joint + (h_stone - h_joint) * e0 - 0.006 * chip;
        let r_stone = 0.80 - 0.08 * (c.hv2 - 0.5) - 0.34 * wear;
        t.r = 0.95 + (r_stone - 0.95) * e0;
        t.ao = 0.35 + 0.65 * smooth((c.d0 / 0.022 + 0.3).clamp(0.0, 1.0));
        if puddle {
            let w = edge((dipn - 0.54) * 1.2, texel * 0.3);
            t.h = t.h * (1.0 - w) + 0.012 * w;
            t.c = mix(t.c, scale(t.c, 0.6), w);
            t.r = t.r * (1.0 - w) + 0.04 * w;
        }
        t
    })
}

// ---------------------------------------------------------------------------------------------
// Ashlar, rubble, quoin
// ---------------------------------------------------------------------------------------------

/// Weathered courses of dressed sandstone (docs 03 "Ashlar"): courses 0.15 to 0.38 m high that
/// wander, stones 0.22 to 1.9 m long, each its own colour, shape and height (some proud, some
/// recessed, chipped corners, cracks), uneven eroded lime mortar, whole stones of a paler repair
/// stone, rain streaks, damp, moss, lichen and salt. 3 m per tile.
#[must_use]
pub fn ashlar_courses(size: u32, seed: u32) -> MaterialMaps {
    let lay = ashlar_layout(seed);
    let texel = ASHLAR_TILE_M / size as f32;
    let (s0, s1) = (rgb(166.0, 136.0, 110.0), rgb(164.0, 150.0, 128.0));
    let w = Wall {
        tile: ASHLAR_TILE_M,
        texel,
        seed,
        tones: vec![
            s0,
            s1,
            mix(s0, s1, 0.5),
            rgb(150.0, 128.0, 104.0),
            rgb(172.0, 158.0, 136.0),
        ],
        mortar: rgb(165.0, 155.0, 138.0),
        top: 0.034,
        recess: (0.005, 0.012, 0.010),
        face: Face {
            proud: 0.008,
            tilt: 0.09,
            dish: 0.008,
            rough: 0.0040,
            bevel: 0.008,
            bevel_h: 0.005,
        },
        pins: false,
    };
    bake(size, ASHLAR_TILE_M, ASHLAR_RELIEF, |u, v, x, y| {
        let c = lay.cell(u, v, &ASHLAR_STYLE);
        let mut t = wall_texel(&w, &c, u, v, x, y);
        // Chisel marks: diagonal scratches 5 mm apart on a third of the faces.
        if c.hv2 < 0.33 && c.d0 > 0.0 {
            let s = ((c.lx + c.ly) / 0.005 * std::f32::consts::PI).sin();
            t.h += 0.0004 * s;
            t.c = scale(t.c, 1.0 + 0.03 * s);
        }
        t
    })
}

/// Coursed rubble, stones 0.15 to 1.0 m long and 0.16 to 0.5 m high in courses that wander, with
/// ragged, skewed and chipped faces, deep uneven joints with small stones wedged in them, one of
/// five rock colours per stone, repair patches, streaks, damp, moss and lichen. 5 m per tile,
/// which is also the period of the village's wall UVs.
#[must_use]
pub fn rubble_wall(size: u32, seed: u32) -> MaterialMaps {
    let texel = RUBBLE_TILE_M / size as f32;
    let lay = rubble_layout(seed);
    let w = Wall {
        tile: RUBBLE_TILE_M,
        texel,
        seed,
        tones: vec![
            rgb(118.0, 108.0, 96.0),
            rgb(128.0, 114.0, 94.0),
            rgb(108.0, 106.0, 102.0),
            rgb(130.0, 120.0, 102.0),
            rgb(106.0, 100.0, 92.0),
        ],
        mortar: rgb(92.0, 84.0, 74.0),
        top: 0.040,
        recess: (0.012, 0.014, 0.012),
        face: Face {
            proud: 0.012,
            tilt: 0.12,
            dish: 0.015,
            rough: 0.0060,
            bevel: 0.025,
            bevel_h: 0.012,
        },
        pins: true,
    };
    bake(size, RUBBLE_TILE_M, RUBBLE_RELIEF, |u, v, x, y| {
        let c = rubble_cell(&lay, u, v);
        wall_texel(&w, &c, u, v, x, y)
    })
}

/// A dressed corner stone surface (docs 03 "Quoin"): stones 0.5 m a side with a pecked margin of
/// 4 cm, a rounded arris to a recessed joint, a smooth chisel-dressed face inside, per-stone tone,
/// height and dish, chipped corners and rain streaks. 1 m per tile.
#[must_use]
pub fn quoin(size: u32, seed: u32) -> MaterialMaps {
    let texel = QUOIN_TILE_M / size as f32;
    let (s0, s1) = (rgb(162.0, 138.0, 116.0), rgb(164.0, 152.0, 134.0));
    bake(size, QUOIN_TILE_M, QUOIN_RELIEF, |u, v, x, y| {
        let (cx, cy) = ((u * 2.0).floor() as i32, (v * 2.0).floor() as i32);
        let (fu, fv) = ((u * 2.0).fract(), (v * 2.0).fract());
        let id = hash(cx, cy, seed);
        let (lx, ly) = ((fu - 0.5) * 0.5, (fv - 0.5) * 0.5);
        // Distance inside the stone in metres, then with a corner chipped off.
        let d0 = (fu.min(1.0 - fu).min(fv.min(1.0 - fv))) * 0.5 - 0.0015;
        let mut d = d0;
        if hash(cx, cy, seed ^ 0xC1) < 0.55 {
            let sx = if hash(cx, cy, seed ^ 0xC2) < 0.5 {
                -1.0
            } else {
                1.0
            };
            let sy = if hash(cx, cy, seed ^ 0xC3) < 0.5 {
                -1.0
            } else {
                1.0
            };
            let cs = 0.04 + 0.06 * hash(cx, cy, seed ^ 0xC4);
            d = d
                .min(-((lx * sx - 0.25) + (ly * sy - 0.25) + cs) * std::f32::consts::FRAC_1_SQRT_2);
        }
        let e0 = edge(d0, texel);
        let e = edge(d, texel);
        let chip = (e0 - e).max(0.0);
        let face_k = smooth(((d0 - 0.04) / (2.0 * texel) + 0.5).clamp(0.0, 1.0));
        let value = 0.84 + 0.32 * id;
        let peck = hash(x, y, seed ^ 3);
        let chisel = lnoise(u * 60.0, v * 60.0 + id * 40.0, seed ^ 5) - 0.5;
        let mut col = scale(mix(s0, s1, hash(cx, cy, seed ^ 9)), value);
        col = scale(
            col,
            1.0 + 0.10 * (peck - 0.5) * (1.0 - face_k) + 0.06 * chisel * face_k,
        );
        let proud = 0.003 * (hash(cx, cy, seed ^ 0x77) * 2.0 - 1.0);
        let dish = 0.003
            * (hash(cx, cy, seed ^ 0x78) * 2.0 - 1.0)
            * smooth(((d0 - 0.02) / 0.1).clamp(0.0, 1.0));
        let bevel = (1.0 - smooth((d0 / 0.008).clamp(0.0, 1.0))) * 0.006;
        let h_face = 0.020 + proud + dish - bevel
            + 0.0035 * (peck - 0.5) * (1.0 - face_k)
            + 0.0006 * chisel * face_k;
        let mut t = Tx::new(mix(scale(col, 0.45), col, e0));
        if chip > 0.0 {
            t.c = mix(t.c, scale(col, 1.14), chip);
        }
        t.h = 0.008 + (h_face - 0.008) * e0 - 0.006 * chip;
        t.r = 0.9;
        t.ao = 0.5 + 0.5 * e0;
        t
    })
}

// ---------------------------------------------------------------------------------------------
// Plaster
// ---------------------------------------------------------------------------------------------

/// The nearest blob (a noise-warped ellipse of radius `r_lo..r_hi` metres in a jittered cell) of
/// a grid of `cells` x `cells` over `tile` metres, kept in `prob` of the cells: the signed
/// distance inside it in metres (negative outside, -1 when no blob is near) and its hash.
fn blobs(u: f32, v: f32, cells: i32, tile: f32, prob: f32, r: (f32, f32), seed: u32) -> (f32, f32) {
    let (x, y) = (u * cells as f32, v * cells as f32);
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let cell_m = tile / cells as f32;
    let (mut best, mut hid) = (-1.0f32, 0.0);
    for j in -1..=1 {
        for i in -1..=1 {
            let (cx, cy) = (xi + i, yi + j);
            let (wx, wy) = (cx.rem_euclid(cells), cy.rem_euclid(cells));
            if hash(wx, wy, seed) >= prob {
                continue;
            }
            let r0 = r.0 + (r.1 - r.0) * hash(wx, wy, seed ^ 0x11);
            let m = (r0 * 1.4 / cell_m).min(0.45);
            let px = cx as f32 + m + (1.0 - 2.0 * m) * hash(wx, wy, seed ^ 0x22);
            let py = cy as f32 + m + (1.0 - 2.0 * m) * hash(wx, wy, seed ^ 0x33);
            let (dx, dy) = ((x - px) * cell_m, (y - py) * cell_m);
            let rho = dx.hypot(dy);
            let ang = dy.atan2(dx);
            // Radius around the outline: 12 hashed bins, interpolated, so the outline has about
            // that many corners and is ragged at two scales.
            let a = (ang / std::f32::consts::TAU + 0.5) * 12.0;
            let (a0, fa) = (a.floor() as i32, smooth(a - a.floor()));
            let rad = |k: i32| {
                1.0 + 0.30 * (hash(wx * 31 + k.rem_euclid(12), wy, seed ^ 0x44) - 0.5) * 2.0
            };
            let fine = 1.0 + 0.08 * (hash((ang * 40.0) as i32, wx * 7 + wy, seed ^ 0x55) - 0.5);
            let rr = r0 * (rad(a0) * (1.0 - fa) + rad(a0 + 1) * fa) * fine;
            let d = rr - rho;
            if d > best {
                best = d;
                hid = hash(wx, wy, seed ^ 0x66);
            }
        }
    }
    (best, hid)
}

/// A neutral limewash plaster wall tile, 5 m on a side at 256 px/m (docs 03 "Plaster and damage"):
/// fine sand grain, trowel sweeps, rain streaks with a hard side edge, hairline cracks, and
/// chips and larger patches where the plaster has fallen: a real height step (1 and 2 cm), a
/// chamfered edge with a chalk lip and a dark undercut line one or two texels wide, the scratch
/// coat showing inside, and a damp halo on the plaster around the larger ones with a hard outer
/// edge. The albedo is neutral so the paint is a colour factor (`PLASTER_MEAN_LUM` is its mean);
/// the large patches of lath, rubble and brick are geometry (WP2), not texture. The texture is
/// periodic and mirror-safe (the walls mirror it above 5 m).
#[must_use]
pub fn plaster_wall(size: u32, seed: u32) -> MaterialMaps {
    let texel = PLASTER_TILE_M / size as f32;
    let base = 0.865;
    let coat = [0.66, 0.62, 0.57];
    bake(size, PLASTER_TILE_M, PLASTER_RELIEF, |u, v, x, y| {
        let grain = hash(x, y, seed) - 0.5;
        let sand = fbm(u, v, 160, 160, 2, seed ^ 2) - 0.5;
        // Isotropic mottling (a float leaves blotches, not planks): lime-wash tone at 60 cm, 25 cm
        // and 1.2 m.
        let trowel = fbm(u, v, 20, 20, 3, seed ^ 3) - 0.5;
        let sweep = fbm(u, v, 8, 8, 2, seed ^ 4) - 0.5;
        let low = fbm(u, v, 4, 4, 3, seed ^ 5) - 0.5;
        let mut tone = 1.0 + 0.05 * grain + 0.06 * sand + 0.09 * trowel + 0.06 * sweep + 0.14 * low;
        // Trowel undulation: waves 40 cm across (8 mm), sweeps of the float (2.5 mm), sand grain.
        let und = fbm(u, v, 10, 10, 3, seed ^ 0x16) - 0.5;
        let h = 0.0012 * sand + 0.0025 * trowel + 0.0010 * sweep + 0.0006 * grain + 0.008 * und;
        // Rain streaks: columns 12.5 cm wide, some active, hard side edges, fading downwards.
        // Each streak has its own width (2 to 9 cm), length (0.3 to 2.4 m) and strength.
        let col = (u * 32.0).floor() as i32;
        if hash(col, 1, seed ^ 0x70) < 0.3 {
            let xc = (col as f32 + 0.3 + 0.4 * hash(col, 2, seed ^ 0x70)) / 32.0;
            let w = 0.02 + 0.07 * hash(col, 3, seed ^ 0x70);
            let across = (w * 0.5 - ((u - xc) * PLASTER_TILE_M).abs()).max(-1.0);
            let start = hash(col, 4, seed ^ 0x70);
            let len = (0.3 + 2.1 * hash(col, 5, seed ^ 0x70).powi(2)) / PLASTER_TILE_M;
            let power = 0.5 + 1.1 * hash(col, 6, seed ^ 0x70);
            let t = (v - start).rem_euclid(1.0) / len;
            if t < 1.0 {
                let head =
                    smooth(((v - start).rem_euclid(1.0) * PLASTER_TILE_M / 0.15).clamp(0.0, 1.0));
                tone *= 1.0 - (0.10 - 0.07 * t) * power * head * edge(across, texel);
            }
        }
        // Broad soft weather stains, 25 to 40 cm wide, feathered (runoff from a sill or a gutter).
        let wcol = (u * 12.0).floor() as i32;
        if hash(wcol, 1, seed ^ 0x71) < 0.2 {
            let xc = (wcol as f32 + 0.5) / 12.0;
            let w = 0.25 + 0.15 * hash(wcol, 3, seed ^ 0x71);
            let across = 1.0 - (((u - xc) * PLASTER_TILE_M).abs() / (w * 0.5)).min(1.0);
            let start = hash(wcol, 4, seed ^ 0x71);
            let len = (0.8 + 1.7 * hash(wcol, 5, seed ^ 0x71)) / PLASTER_TILE_M;
            let t = (v - start).rem_euclid(1.0) / len;
            if t < 1.0 {
                tone *= 1.0 - 0.07 * (1.0 - t) * smooth(across);
            }
        }
        // Grime at the foot (splash and damp): the wall's ground is the bottom of the tile (`v`
        // near 1). The top edge is ragged, 45 cm to 1 m up, and the lowest 20 cm are darkest.
        let above = (1.0 - v) * PLASTER_TILE_M;
        let reach = 0.45 + 0.55 * fbm(u, 0.37, 9, 9, 3, seed ^ 0x90);
        let grime = (1.0 - smooth((above / reach).clamp(0.0, 1.0)))
            * (0.75 + 0.5 * lnoise(u * 400.0, v * 400.0, seed ^ 0x91));
        tone *= 1.0 - 0.26 * grime;
        let mut t = Tx::new(scale([base; 3], tone));
        t.h = h;
        t.r = 0.9 + 0.06 * sand;
        // Chips where the render has come away: small, sparse, angular, a hard step showing the
        // scratch coat. The big patches, cracks and damp are placed geometry (WP2, kit/damage.rs).
        let (dc, hc) = blobs(u, v, 16, PLASTER_TILE_M, 0.025, (0.015, 0.04), seed ^ 0xA0);
        if dc > -0.005 {
            let inside = edge(dc, texel);
            let under = inside * (1.0 - edge(dc - 0.003, texel));
            let grit = lnoise(u * 300.0, v * 300.0, seed ^ 0xB0) - 0.5;
            let sub = scale(coat, 0.9 + 0.25 * hc + 0.18 * grit);
            t.c = mix(t.c, sub, inside);
            t.c = scale(t.c, 1.0 - 0.25 * under);
            t.h = t.h * (1.0 - inside) + (-0.008 + 0.0012 * grit) * inside;
            t.ao = (1.0 - 0.4 * under).min(t.ao);
            t.r = t.r * (1.0 - inside) + 0.95 * inside;
        }
        t
    })
}

/// Wattle and daub seen through a hole in the plaster (docs 03 "Lath/daub"): lime-clay daub with
/// flecks of straw, cracked, 1.28 m per tile.
#[must_use]
pub fn daub(size: u32, seed: u32) -> MaterialMaps {
    let cells = 40;
    let texel = DAUB_TILE_M / size as f32;
    let base = rgb(120.0, 92.0, 60.0);
    bake(size, DAUB_TILE_M, DAUB_RELIEF, |u, v, x, y| {
        let lump = fbm(u, v, 10, 10, 4, seed) - 0.5;
        let grit = hash(x, y, seed ^ 1) - 0.5;
        let (cx, cy) = (
            (u * cells as f32).floor() as i32,
            (v * cells as f32).floor() as i32,
        );
        let (fx, fy) = (
            (u * cells as f32).fract() - 0.5,
            (v * cells as f32).fract() - 0.5,
        );
        // One straw fleck per half of the cells: a segment 2 cm long, 1.2 mm wide.
        let mut straw = 0.0;
        if hash(cx, cy, seed ^ 2) < 0.5 {
            let a = hash(cx, cy, seed ^ 3) * std::f32::consts::PI;
            let (dx, dy) = (
                fx * DAUB_TILE_M / cells as f32,
                fy * DAUB_TILE_M / cells as f32,
            );
            let along = dx * a.cos() + dy * a.sin();
            let across = -dx * a.sin() + dy * a.cos();
            let d = 0.0006 - across.abs();
            if along.abs() < 0.01 {
                straw = edge(d, texel);
            }
        }
        let mut col = scale(base, 1.0 + 0.30 * lump + 0.08 * grit);
        col = mix(col, rgb(190.0, 160.0, 96.0), straw * 0.8);
        let mut t = Tx::new(col);
        t.h = 0.010 * lump + 0.0008 * grit + 0.0008 * straw;
        t.r = 0.95;
        t.ao = 0.75 + 0.25 * smooth((lump + 0.5).clamp(0.0, 1.0));
        t
    })
}

// ---------------------------------------------------------------------------------------------
// Wood
// ---------------------------------------------------------------------------------------------

/// One texel of oak: `boards` boards of the tile stacked along `v`, `gap` metres of groove
/// between them (0 for a solid beam), grain along `u`. Every board has its own noise seed, tone
/// and ring phase, so no two boards share a grain pattern.
/// The boards of one oak map.
struct Oak {
    boards: i32,
    gap: f32,
    seed: u32,
    texel: f32,
    base: [f32; 3],
}

fn wood(o: &Oak, u: f32, v: f32) -> Tx {
    let Oak {
        boards,
        gap,
        seed,
        texel,
        base,
    } = *o;
    let vb = v * boards as f32;
    let b = vb.floor() as i32;
    let t = vb - b as f32;
    let bw = WOOD_TILE_M / boards as f32;
    let bs = seed ^ (b.rem_euclid(boards) as u32).wrapping_mul(0x9E37_79B1);
    let hb = hash(b.rem_euclid(boards), 9, seed ^ 0x21);
    // Fibres: long and thin, along u.
    let fibre = fbm(u, v, 3, 70 * boards, 3, bs);
    let fine = fbm(u, v, 12, 220 * boards, 2, bs ^ 0x5);
    // Growth rings as a cathedral of lines whose phase wanders along the board.
    let warp = fbm(u, v, 2, 3 * boards, 2, bs ^ 0x9);
    let mut q = t * bw * (26.0 + 20.0 * hb) + 7.0 * warp + hb * 7.0;
    // Knots: a few per tile, rings bend round them and the core is dark.
    let mut knot_core: f32 = 0.0;
    for k in 0..2 {
        let kh = |n: i32| hash(b.rem_euclid(boards) * 5 + k, n, seed ^ 0x31);
        if kh(0) < 0.55 {
            let (ku, kv) = (kh(1), kh(2));
            let du = (u - ku + 1.5).rem_euclid(1.0) - 0.5;
            let dv = ((t - kv) * bw) * 1.0;
            let kd = (du * du + dv * dv).sqrt();
            let rk = 0.014 + 0.016 * kh(3);
            q += 5.0 * (-(kd / (rk * 2.5)).powi(2)).exp();
            knot_core = knot_core.max(1.0 - smooth((kd / rk).clamp(0.0, 1.0)));
        }
    }
    let ring = ((q * std::f32::consts::PI).sin().abs()).powf(0.6);
    let light = scale(base, 1.10);
    let dark = scale(base, 0.74);
    let tone = (0.9 + 0.2 * hb) * (0.92 + 0.16 * fibre) * (1.0 + 0.05 * (fine - 0.5));
    let mut col = scale(mix(light, dark, ring * 0.42 + 0.3 * fibre), tone);
    col = scale(col, 1.0 - 0.55 * knot_core);
    // Checks: long cracks along the grain.
    let ch = vnoise(u, v, 2, 180 * boards, bs ^ 0x41);
    let zone = vnoise(u, v, 2, 5 * boards, bs ^ 0x42);
    let check = if zone > 0.68 && (ch - 0.5).abs() < 0.012 {
        1.0
    } else {
        0.0
    };
    col = scale(col, 1.0 - 0.5 * check);
    let mut tx = Tx::new(col);
    // The fine noise stays out of the height: its lattice is 2 texels across the grain, and a
    // normal map made of it shows as a diamond hatch over the beams (moire, ADR-0172).
    tx.h = 0.0014 * (fibre - 0.5) - 0.003 * check - 0.002 * knot_core + 0.0012 * (ring - 0.5);
    tx.r = 0.84 + 0.08 * (fine - 0.5);
    tx.ao = 1.0 - 0.5 * check;
    if gap > 0.0 {
        let dm = t.min(1.0 - t) * bw;
        let inside = edge(dm - gap * 0.5, texel);
        tx.c = mix(scale(tx.c, 0.18), tx.c, inside);
        // Each board sits a little proud or sunk and is cupped across its width.
        let cup = (2.0 * t - 1.0).powi(2) - 0.33;
        let off = 0.0012 * (hash(b.rem_euclid(boards), 10, seed ^ 0x22) * 2.0 - 1.0)
            + 0.0025 * (hash(b.rem_euclid(boards), 11, seed ^ 0x23) * 2.0 - 1.0) * cup;
        tx.h = (tx.h + off) * inside - 0.006 * (1.0 - inside);
        tx.ao = tx
            .ao
            .min(0.3 + 0.7 * smooth(((dm - gap * 0.5) / 0.012).clamp(0.0, 1.0)));
        // Board edges are rounded off by wear.
        tx.h -= 0.0015 * (1.0 - smooth(((dm - gap * 0.5) / 0.006).clamp(0.0, 1.0)));
    }
    tx
}

/// A solid oak beam, weathered grey-brown (docs 03 "Timber"), grain along `u`, adze ripples across.
/// The village tints it dark for frames. 1 m per tile.
#[must_use]
pub fn beam_timber(size: u32, seed: u32) -> MaterialMaps {
    let texel = WOOD_TILE_M / size as f32;
    let base = rgb(110.0, 92.0, 75.0);
    bake(size, WOOD_TILE_M, WOOD_RELIEF, |u, v, _, _| {
        let mut t = wood(
            &Oak {
                boards: 1,
                gap: 0.0,
                seed,
                texel,
                base,
            },
            u,
            v,
        );
        // Adze marks across the grain: slow and shallow. At 38 ridges to the metre and 1.2 mm
        // (13 texels, a slope of 0.29) they crossed the fibres as a diamond hatch over every beam.
        let w = lnoise(u * 8.0, v * 3.0, seed ^ 0x61);
        t.h += 0.0004 * ((u * 7.0 + 1.5 * w) * std::f32::consts::TAU).sin();
        t
    })
}

/// Boards of oak, five across the 1 m tile (0.2 m boards), each with its own grain, tone, knots
/// and ring phase and a 4 mm groove between them (docs 03 "Doors and shutters"), grain along `u`.
/// With `paint` the boards are painted that sRGB colour (brush streaks, chips with a hard edge
/// down to weathered oak, more near the edges).
#[must_use]
pub fn plank_boards(size: u32, seed: u32, paint: Option<[f32; 3]>) -> MaterialMaps {
    let texel = WOOD_TILE_M / size as f32;
    let base = rgb(110.0, 92.0, 75.0);
    bake(size, WOOD_TILE_M, WOOD_RELIEF, |u, v, _, _| {
        let mut t = wood(
            &Oak {
                boards: PLANK_BOARDS,
                gap: 0.004,
                seed,
                texel,
                base,
            },
            u,
            v,
        );
        if let Some(p) = paint {
            let vb = v * PLANK_BOARDS as f32;
            let b = vb.floor() as i32;
            let tt = vb - b as f32;
            let hb = hash(b.rem_euclid(PLANK_BOARDS), 4, seed ^ 0x77);
            let brush = vnoise(u, v, 4, 220, seed ^ 0x78) - 0.5;
            let paint_col = scale(
                rgb(p[0], p[1], p[2]),
                (0.92 + 0.16 * hb) * (1.0 + 0.10 * brush),
            );
            // Chips: a binary mask, more of them near the board edges.
            let rim = 1.0 - smooth(((tt.min(1.0 - tt) * 0.2) / 0.04).clamp(0.0, 1.0));
            let n = vnoise(u, v, 30, 30 * PLANK_BOARDS, seed ^ 0x79);
            let chip = if n > 0.80 - 0.18 * rim { 1.0 } else { 0.0 };
            let groove = t.c[0] < 0.1;
            if !groove {
                t.c = if chip > 0.5 { t.c } else { paint_col };
                t.h += 0.0006 * (1.0 - chip) + 0.0005 * brush;
                t.r = if chip > 0.5 { 0.85 } else { 0.62 };
            } else {
                t.c = scale(paint_col, 0.2);
            }
        }
        t
    })
}

/// Laths of a wattle and daub wall (docs 03): oak laths 3 cm wide on a 5 cm pitch, grain along
/// `u`, the daub squeezed through between them 3 cm deeper. 1 m per tile.
#[must_use]
pub fn lath(size: u32, seed: u32) -> MaterialMaps {
    let texel = WOOD_TILE_M / size as f32;
    let base = rgb(104.0, 84.0, 58.0);
    let daub_col = rgb(96.0, 74.0, 48.0);
    bake(size, WOOD_TILE_M, LATH_RELIEF, |u, v, x, y| {
        let strip = v * 20.0;
        let s = strip.floor() as i32;
        let f = strip - s as f32;
        // Inside distance of the lath in metres: lath is the middle 60 percent of its 5 cm.
        let d = (f.min(1.0 - f) - 0.2) * 0.05;
        let e = edge(d, texel);
        let mut w = wood(
            &Oak {
                boards: 1,
                gap: 0.0,
                seed: seed ^ (s as u32),
                texel,
                base,
            },
            u,
            v,
        );
        w.c = scale(w.c, 0.85 + 0.3 * hash(s, 1, seed));
        let lump = fbm(u, v, 24, 24, 3, seed ^ 5) - 0.5;
        let grit = hash(x, y, seed ^ 6) - 0.5;
        let mut dt = Tx::new(scale(daub_col, 1.0 + 0.35 * lump + 0.1 * grit));
        dt.h = -0.02 + 0.006 * lump;
        dt.r = 0.95;
        let mut t = Tx::new(mix(dt.c, w.c, e));
        t.h = dt.h + (w.h - dt.h) * e;
        t.r = 0.95 + (w.r - 0.95) * e;
        t.ao = 0.4 + 0.6 * e;
        t
    })
}

/// Clay plain tiles (docs 03 "Roof"): rows 10 cm apart, tiles 12.5 cm wide laid in bond, each a
/// cambered plate that thickens to a free lower edge (1.8 cm) which overlaps the row below with a
/// hard shadow step, 4 mm gaps between neighbours, a colour per tile, a worn lighter lip, chipped
/// corners, cracked tiles, moss in the gaps and under the edges, lichen discs. 1 m per tile.
#[must_use]
pub fn clay_tiles(size: u32, seed: u32) -> MaterialMaps {
    let texel = ROOF_TILE_M / size as f32;
    let (cols, rows) = (8i32, 10i32);
    let (wm, hm) = (ROOF_TILE_M / cols as f32, ROOF_TILE_M / rows as f32);
    let tints = [
        rgb(158.0, 69.0, 41.0),
        rgb(178.0, 84.0, 51.0),
        rgb(140.0, 56.0, 36.0),
        rgb(189.0, 102.0, 66.0),
        rgb(128.0, 64.0, 46.0),
    ];
    let relief = Relief {
        top: 0.034,
        depth: ROOF_TILE_DEPTH_M,
    };
    bake(size, ROOF_TILE_M, relief, |u, v, x, y| {
        let row = (v * rows as f32).floor() as i32;
        let stagger = if row % 2 == 0 { 0.0 } else { 0.5 };
        let cu = u * cols as f32 + stagger;
        let col = cu.floor() as i32;
        let (fu, fv) = (cu - col as f32, v * rows as f32 - row as f32);
        let (cw, rw) = (col.rem_euclid(cols), row);
        let id = hash(cw, rw, seed);
        let id2 = hash(cw, rw + 31, seed ^ 0x7);
        let (lx, ly) = ((fu - 0.5) * wm, (fv - 0.5) * hm);
        let d = fu.min(1.0 - fu) * wm - 0.002;
        let mut chip = 0.0;
        if hash(cw, rw, seed ^ 0xC1) < 0.22 {
            let sx = if hash(cw, rw, seed ^ 0xC2) < 0.5 {
                -1.0
            } else {
                1.0
            };
            let cs = 0.012 + 0.03 * hash(cw, rw, seed ^ 0xC4);
            let e = ((lx * sx - wm * 0.5) + (ly - hm * 0.5) + cs) * std::f32::consts::FRAC_1_SQRT_2;
            chip = edge(e, texel);
        }
        let e_side = edge(d, texel);
        let cross = 1.0 - (2.0 * fu - 1.0).powi(2);
        let drift = fbm(u, v, 3, 3, 3, seed ^ 0x0D) - 0.5;
        let tint = tints[((id * 4.99) as usize) % 5];
        let grain = fbm(u, v, 90, 90, 2, seed ^ 1) - 0.5;
        let mut c = scale(
            tint,
            (0.80 + 0.40 * id2) * (1.0 + 0.2 * drift) * (1.0 + 0.12 * grain),
        );
        // Worn, lighter lip of the free edge; a darker, cleaner band under the overlap above.
        c = scale(c, 1.0 + 0.10 * smooth(((fv - 0.9) / 0.1).clamp(0.0, 1.0)));
        // Cracks: a thin diagonal line across a few tiles.
        if id2 < 0.06 {
            let across =
                (lx * 0.8 - ly * 0.6 + 0.006 * (lnoise(lx * 80.0, ly * 80.0, seed) - 0.5)).abs();
            if across < 0.0012 {
                c = scale(c, 0.35);
            }
        }
        let grime = if fv < 0.18 || d < 0.012 { 1.0 } else { 0.0 };
        let moss_on = if fbm(u, v, 5, 5, 3, seed ^ 0xB1) > 0.68
            && grime > 0.5
            && hash(x >> 2, y >> 2, seed) < 0.6
        {
            1.0
        } else {
            0.0
        };
        c = mix(
            c,
            scale(MOSS, 0.8 + 0.4 * hash(x, y, seed ^ 0x2B)),
            moss_on * e_side,
        );
        let (d1, _, lid, _, _) = voronoi(u, v, 40, 1.0, seed ^ 0x1C);
        if id < 0.3 && hash(lid.0, lid.1, seed ^ 0x1E) < 0.12 {
            let r = 0.004 + 0.007 * hash(lid.0, lid.1, seed ^ 0x1D);
            let k = edge(r - d1 * ROOF_TILE_M / 40.0, texel);
            let lc = if id2 < 0.5 {
                rgb(190.0, 172.0, 96.0)
            } else {
                rgb(170.0, 168.0, 150.0)
            };
            c = mix(c, lc, 0.85 * k * e_side);
        }
        let off = 0.002 * (id2 * 2.0 - 1.0);
        let h = 0.006 + 0.018 * fv.powf(1.5) + 0.003 * cross + off;
        let gap = mix(scale(c, 0.25), c, e_side);
        let mut t = Tx::new(gap);
        t.h = h * e_side - 0.012 * chip;
        if chip > 0.0 {
            t.c = mix(t.c, scale(tint, 1.1), chip);
        }
        t.r = 0.78 - 0.1 * cross + 0.15 * moss_on;
        t.ao = (1.0 - 0.55 * (1.0 - smooth((fv / 0.16).clamp(0.0, 1.0)))) * (0.4 + 0.6 * e_side);
        t
    })
}

// ---------------------------------------------------------------------------------------------
// Iron, glass, cloth, sign board
// ---------------------------------------------------------------------------------------------

/// Painted wrought iron (docs 03 "Iron"): charcoal paint (22,22,24), hammer facets, pitting, about
/// 8 percent worn through to bare grey metal (metal 1) and a little rust at the worn places, a
/// weld seam across the tile. The paint is a dielectric of roughness 0.5; metal and roughness are
/// in the orm map. 0.5 m per tile at 512 px/m.
#[must_use]
pub fn painted_iron(size: u32, seed: u32) -> MaterialMaps {
    let texel = IRON_TILE_M / size as f32;
    let paint = rgb(22.0, 22.0, 24.0);
    let bare = rgb(110.0, 110.0, 115.0);
    let rust = rgb(125.0, 70.0, 40.0);
    bake(size, IRON_TILE_M, FLAT, |u, v, x, y| {
        let (d1, _d2, id, lx, ly) = voronoi(u, v, 10, 1.0, seed);
        let facet = (hash(id.0, id.1, seed ^ 3) - 0.5) * 2.0;
        let tilt = (lx * facet + ly * (hash(id.0, id.1, seed ^ 4) - 0.5) * 2.0) * 0.0008;
        let pit = fbm(u, v, 48, 48, 3, seed ^ 5);
        let pitted = if pit > 0.72 { 1.0 } else { 0.0 };
        // Wear: a binary mask with a hard edge (paint has chipped off).
        let wear_n = fbm(u, v, 9, 9, 3, seed ^ 6) + 0.12 * (hash(x, y, seed ^ 7) - 0.5);
        let worn = if wear_n > 0.655 { 1.0 } else { 0.0 };
        let rusty = if worn > 0.5 && fbm(u, v, 20, 20, 2, seed ^ 8) > 0.66 {
            1.0
        } else {
            0.0
        };
        let paint_col = scale(
            paint,
            1.0 + 0.25 * (pit - 0.5) + 0.15 * facet * (1.0 - d1.min(1.0)),
        );
        let mut t = Tx::new(paint_col);
        t.h = tilt - 0.0005 * pitted;
        t.r = 0.5 + 0.06 * (pit - 0.5);
        if worn > 0.5 {
            let metal_col = scale(bare, 0.8 + 0.4 * pit);
            t.c = if rusty > 0.5 {
                scale(rust, 0.8 + 0.4 * pit)
            } else {
                metal_col
            };
            t.m = if rusty > 0.5 { 0.1 } else { 1.0 };
            t.r = if rusty > 0.5 { 0.9 } else { 0.42 };
            t.h -= 0.0004;
        }
        // The weld seam: a bead 1.5 mm proud across the tile.
        let sd = (v.min(1.0 - v)) * IRON_TILE_M;
        t.h += 0.0015 * (-(sd / 0.003).powi(2)).exp();
        t.ao = 1.0 - 0.4 * pitted;
        let _ = texel;
        t
    })
}

/// Window glass (docs 03 "Glass"): near-black (12,14,18), roughness 0.08, a wavy crown-glass
/// normal (soft waves 15 cm across, 2 mm high). 0.5 m per tile.
#[must_use]
pub fn glass(size: u32, seed: u32) -> MaterialMaps {
    bake(size, GLASS_TILE_M, FLAT, |u, v, x, y| {
        let w = fbm(u, v, 3, 3, 2, seed) - 0.5;
        let ring = ((fbm(u, v, 2, 2, 2, seed ^ 4) * 14.0).sin()) * 0.5;
        let mut t = Tx::new(scale(
            rgb(22.0, 30.0, 44.0),
            // Wavy sheen: the glass thickens and thins, so the sky shows in broad soft streaks.
            (1.0 + 1.6 * w.max(0.0)) * (1.0 + 0.15 * (hash(x, y, seed) - 0.5)),
        ));
        t.h = 0.004 * w + 0.0006 * ring;
        t.r = 0.08 + 0.02 * (w + 0.5);
        t
    })
}

/// Plain-weave cloth, neutral so the dye is a colour factor (docs 03 "Cloth"): 32 threads across
/// the 0.25 m tile (4 texels each), over and under, slub threads (a few thicker, lighter ones),
/// woven in the same albedo mean (about 0.8 linear). 0.25 m per tile.
#[must_use]
pub fn cloth(size: u32, seed: u32) -> MaterialMaps {
    let threads = 32;
    bake(size, CLOTH_TILE_M, FLAT, |u, v, x, y| {
        let (gx, gy) = (u * threads as f32, v * threads as f32);
        let (ix, iy) = (gx.floor() as i32, gy.floor() as i32);
        let (fx, fy) = (gx - ix as f32, gy - iy as f32);
        let warp_over = (ix + iy) % 2 == 0;
        let (across, along, id) = if warp_over {
            (fx, fy, hash(ix, 0, seed))
        } else {
            (fy, fx, hash(iy, 1, seed))
        };
        let round = (across * std::f32::consts::PI).sin();
        let crimp = (along * std::f32::consts::PI).sin();
        let slub = if hash(if warp_over { ix } else { iy }, 7, seed) > 0.93 {
            1.08
        } else {
            1.0
        };
        let fuzz = hash(x, y, seed ^ 3) - 0.5;
        let tone = (0.94 + 0.08 * id) * slub * (0.88 + 0.14 * round) * (1.0 + 0.04 * fuzz);
        let mut t = Tx::new(scale([0.84; 3], tone));
        t.h = 0.0006 * round * (0.6 + 0.4 * crimp);
        t.r = 0.93;
        t.ao = 0.7 + 0.3 * round * (0.7 + 0.3 * crimp);
        t
    })
}

/// A sign board (docs 03 "Sign boards"): weathered oak planks painted a muted ground, a 2 cm
/// cream border 3 cm in from the edge, paint chips down to the wood (hard edges), darker and
/// worn at the bottom edge. The emblem itself is painted by the emblem atlas (WP3), not here.
/// 0.6 m per tile.
#[must_use]
pub fn sign_board(size: u32, seed: u32) -> MaterialMaps {
    let texel = SIGN_TILE_M / size as f32;
    let oak = rgb(110.0, 92.0, 75.0);
    let ground = rgb(88.0, 76.0, 58.0);
    let border = rgb(196.0, 176.0, 130.0);
    bake(size, SIGN_TILE_M, FLAT, |u, v, _, _| {
        let w = wood(
            &Oak {
                boards: 2,
                gap: 0.003,
                seed,
                texel,
                base: oak,
            },
            u,
            v,
        );
        let (mx, my) = (u.min(1.0 - u) * SIGN_TILE_M, v.min(1.0 - v) * SIGN_TILE_M);
        let m = mx.min(my);
        // Border band from 3 to 5 cm in from the edge.
        let in_band = edge(m - 0.03, texel) * (1.0 - edge(m - 0.05, texel));
        let brush = vnoise(u, v, 4, 160, seed ^ 0x11) - 0.5;
        let paint = mix(
            scale(ground, 1.0 + 0.1 * brush),
            scale(border, 1.0 + 0.08 * brush),
            in_band,
        );
        let weather = smooth(((v - 0.8) / 0.2).clamp(0.0, 1.0));
        let chip_n = vnoise(u, v, 22, 22, seed ^ 0x12);
        let chip = if chip_n > 0.78 - 0.2 * weather {
            1.0
        } else {
            0.0
        };
        let groove = w.c[0] < 0.1;
        let mut t = w;
        if !groove && chip < 0.5 {
            t.c = scale(paint, 1.0 - 0.25 * weather);
            t.r = 0.65;
            t.h += 0.0004;
        } else if groove {
            t.c = scale(paint, 0.2);
        }
        t
    })
}

// ---------------------------------------------------------------------------------------------
// Leaf atlas
// ---------------------------------------------------------------------------------------------

/// Cells of the leaf atlas per side (16, 64 px each at 1024).
pub const LEAF_CELLS: u32 = 16;

/// The kind of leaf of cell `index`: the atlas is four blocks of four rows, ivy (0), rose
/// leaflet (1), hedge (2), broadleaf (3).
#[must_use]
pub fn leaf_kind(index: u32) -> u32 {
    (index % (LEAF_CELLS * LEAF_CELLS)) / (LEAF_CELLS * 4)
}

/// Inside value of a leaf of `kind` at `(x, y)` in the cell (-1..1, y up, base at -0.9, tip at
/// 0.92): positive inside, about the distance to the outline in cell halves.
fn leaf_shape(kind: u32, x: f32, y: f32, hv: f32) -> f32 {
    let t = ((y + 0.9) / 1.82).clamp(0.0, 1.0);
    if kind == 0 {
        // Ivy: a pointed middle lobe and two shorter side lobes, a notched heart at the base.
        let lobe = |cx: f32, cy: f32, a: f32, b: f32, ang: f32| {
            let (s, c) = ang.sin_cos();
            let (dx, dy) = (x - cx, y - cy);
            let (rx, ry) = (dx * c + dy * s, -dx * s + dy * c);
            1.0 - ((rx.abs() / a).powf(1.4) + (ry / b).abs().powf(1.2)).powf(0.8)
        };
        let (wide, lean) = (0.85 + 0.3 * hv, (hv - 0.5) * 0.3);
        let m = lobe(0.0, 0.1, 0.30, 0.80, lean * 0.3);
        let l = lobe(-0.36 * wide, -0.12, 0.28, 0.46, -0.9 + lean);
        let r = lobe(0.36 * wide, -0.12, 0.28, 0.46, 0.9 + lean);
        return m.max(l).max(r) * 0.45;
    }
    let (w0, p) = match kind {
        1 => (0.46, 0.75),
        2 => (0.58, 0.8),
        _ => (0.64, 0.85),
    };
    let mut w = w0 * (std::f32::consts::PI * t.powf(p)).sin().max(0.0).powf(0.8);
    if kind == 1 {
        // Serrated edge of the rose leaflet.
        let tri = ((t * 14.0).fract() - 0.5).abs() * 2.0;
        w *= 1.0 + 0.07 * (tri - 0.5) * 2.0;
    }
    w *= 0.92 + 0.16 * hv;
    (w - x.abs()) * 0.9
}

/// The leaf atlas (docs 03 "Foliage", `leaf_atlas::cell_uv` layout): 16 x 16 cells, rows 0..3
/// ivy leaves, 4..7 rose leaflets, 8..11 hedge leaves, 12..15 broadleaf, every cell its own leaf
/// (shape, tone, midrib, side veins, darker rim), alpha the leaf's outline with a one texel ramp,
/// the colour of the leaf bled into the transparent texels so mips do not grow a dark fringe.
/// Ivy (50,80,40) upper, (85,110,60) underside on one leaf in four; rose, hedge and broadleaf
/// in their own greens. The maps are the albedo, a flat normal and an open orm (matt), the last
/// two one texel: foliage is matt and a normal map of a 64 px leaf would be noise.
#[must_use]
pub fn leaf_atlas(size: u32, seed: u32) -> MaterialMaps {
    let cell = (size / LEAF_CELLS) as i32;
    let n = size as usize;
    let upper = [
        rgb(50.0, 80.0, 40.0),
        rgb(58.0, 88.0, 44.0),
        rgb(62.0, 86.0, 38.0),
        rgb(72.0, 102.0, 44.0),
    ];
    let lower = [
        rgb(85.0, 110.0, 60.0),
        rgb(96.0, 120.0, 68.0),
        rgb(96.0, 118.0, 58.0),
        rgb(104.0, 128.0, 64.0),
    ];
    let mut rgba8 = vec![0u8; n * n * 4];
    par_rows(&mut rgba8, n * 4, |y, row| {
        for x in 0..n {
            let (cx, cy) = (x as i32 / cell, y as i32 / cell);
            let idx = (cy as u32) * LEAF_CELLS + cx as u32;
            let kind = leaf_kind(idx);
            let hv = hash(cx, cy, seed);
            let (px, py) = (x as i32 % cell, y as i32 % cell);
            let (lx, ly) = (
                (px as f32 + 0.5) / cell as f32 * 2.0 - 1.0,
                1.0 - (py as f32 + 0.5) / cell as f32 * 2.0,
            );
            let k = kind as usize;
            let under = hash(cx, cy, seed ^ 0x5) > 0.75;
            let mean = if under { lower[k] } else { upper[k] };
            let f = leaf_shape(kind, lx, ly, hv);
            let a = (f * cell as f32 * 0.5 + 0.5).clamp(0.0, 1.0);
            let t = ((ly + 0.9) / 1.82).clamp(0.0, 1.0);
            // Midrib, side veins and a rim that is a little darker and lighter in turns.
            let rib = (1.0 - (lx.abs() / (0.035 * (1.2 - t))).clamp(0.0, 1.0)) * 0.30;
            let vein = ((t * 7.0 - lx.abs() * 2.6).fract() - 0.5).abs() < 0.05;
            let rim = 1.0 - smooth((f * 4.0).clamp(0.0, 1.0));
            let tone = (0.88 + 0.24 * hv)
                * (1.0 + rib + if vein && f > 0.05 { 0.08 } else { 0.0 })
                * (1.0 - 0.22 * rim);
            let c = scale(mean, tone);
            let i = x * 4;
            row[i] = (c[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            row[i + 1] = (c[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            row[i + 2] = (c[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            row[i + 3] = (a * 255.0).round() as u8;
        }
    });
    let (normal, orm) = flat_pair();
    MaterialMaps {
        albedo: ImportedTexture {
            width: size,
            height: size,
            rgba8,
        },
        normal,
        orm,
    }
}

/// The emblem atlas (`texgen::emblems`) as the material of the painted signs and banners: each
/// sign maps its own cell (`emblems::cell_uv`).
#[must_use]
pub fn sign_atlas() -> MaterialMaps {
    use crate::texgen::emblems::{CELL, COLUMNS, ROWS};
    let (normal, orm) = flat_pair();
    MaterialMaps {
        albedo: ImportedTexture {
            width: COLUMNS * CELL,
            height: ROWS * CELL,
            rgba8: crate::texgen::emblems::render_atlas(),
        },
        normal,
        orm,
    }
}

/// Cells of the wall-stain atlas: 2 x 2.
pub const STAIN_CELLS: u32 = 2;

/// Cell of the stain atlas: 0 rising damp (ragged tide line on top), 1 a rain or soot streak
/// hanging from the top, 2 a repair of mismatched plaster, 3 moss.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stain {
    /// Rising damp at the wall foot.
    Damp = 0,
    /// A streak running down from a sill, gutter or lamp.
    Streak = 1,
    /// A patch of plaster mended in another lime coat.
    Repair = 2,
    /// Moss on a damp foot.
    Moss = 3,
}

/// `[u0, v0, u1, v1]` of a stain's cell, inset a texel so the mips of the neighbour do not bleed.
#[must_use]
pub fn stain_uv(k: Stain) -> [f32; 4] {
    let (cx, cy) = (
        (k as u32 % STAIN_CELLS) as f32,
        (k as u32 / STAIN_CELLS) as f32,
    );
    let n = STAIN_CELLS as f32;
    [cx / n, cy / n, (cx + 1.0) / n, (cy + 1.0) / n]
}

/// Weathering that depends on where a wall is, as alpha-cut cards laid on it (a tiling plaster
/// cannot know its foot from its eaves): the tide line of rising damp, hanging rain and soot
/// streaks, a repair in a different lime coat, moss. The tide line, repair and moss have ragged
/// outlines; a rain streak has none, it is a feathered run of grime, darkest where the water
/// starts and fading out below. See [`Stain`] for the cells; `v` runs down.
#[must_use]
pub fn wall_stains(size: u32, seed: u32) -> MaterialMaps {
    let cell = (size / STAIN_CELLS) as i32;
    let n = size as usize;
    let mut rgba8 = vec![0u8; n * n * 4];
    par_rows(&mut rgba8, n * 4, |y, row| {
        for x in 0..n {
            let (cx, cy) = (x as i32 / cell, y as i32 / cell);
            let kind = (cy * STAIN_CELLS as i32 + cx) as u32;
            let (lx, ly) = (
                ((x as i32 % cell) as f32 + 0.5) / cell as f32,
                ((y as i32 % cell) as f32 + 0.5) / cell as f32,
            );
            let sd = seed.wrapping_add(kind * 101);
            let px = 1.0 / cell as f32;
            // (colour, signed distance inside the outline in cell units, positive inside); a
            // cell with no outline sets `soft`, its alpha, instead.
            let mut soft: Option<f32> = None;
            let (col, d): ([f32; 3], f32) = match kind {
                0 => {
                    let top =
                        0.34 + 0.08 * lnoise(lx * 6.0, 0.5, sd) + 0.03 * lnoise(lx * 21.0, 1.5, sd);
                    let ends = ((0.06 - lx).max(0.0) + (lx - 0.94).max(0.0)) * 2.5;
                    let d = ly - top - ends;
                    let t = (d / (1.0 - top)).clamp(0.0, 1.0);
                    let mott = lnoise(lx * 18.0, ly * 18.0, sd ^ 7) - 0.5;
                    let c = mix(rgb(100.0, 94.0, 84.0), rgb(68.0, 62.0, 54.0), t);
                    (scale(c, 1.0 + 0.16 * mott), d)
                }
                1 => {
                    // Run-off grime: one broad run and two thin ones, each wobbling as the water
                    // finds its way. There is no outline: the strength is feathered across the
                    // run, eased in at the top and a long fade at the bottom, so no card edge
                    // shows (a rain run has no crisp edge, unlike a tide line).
                    let mut strength = 0.0f32;
                    let mut tone = 0.0;
                    for (i, (c0, w0, l0)) in [
                        (0.5f32, 0.26f32, 0.95f32),
                        (0.14, 0.09, 0.6),
                        (0.86, 0.1, 0.72),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let wob = 0.045 * (lnoise(ly * 5.0, i as f32 * 3.0, sd) - 0.5) * 2.0;
                        let w = w0
                            * (1.0 + 0.5 * (lnoise(ly * 11.0, 9.0 + i as f32, sd) - 0.5))
                            * (1.0 - 0.5 * (ly / l0).min(1.0));
                        let len = l0 - 0.05 * lnoise(lx * 9.0, 20.0 + i as f32, sd);
                        let across = smooth(((w - (lx - c0 - wob).abs()) / w).clamp(0.0, 1.0));
                        let top = smooth((ly / 0.12).clamp(0.0, 1.0));
                        let fade = (1.0 - ly / len).clamp(0.0, 1.0).powf(0.9);
                        // Water leaves vertical rills in the grime.
                        let rill = 0.9 + 0.3 * (lnoise(lx * 40.0, ly * 3.0, sd ^ 11) - 0.5);
                        let s = across * top * fade * rill;
                        if s > strength {
                            strength = s;
                            tone = (ly / len).clamp(0.0, 1.0);
                        }
                    }
                    soft = Some(strength.clamp(0.0, 1.0));
                    let mott = lnoise(lx * 14.0, ly * 30.0, sd ^ 3) - 0.5;
                    (
                        scale(
                            mix(rgb(46.0, 42.0, 36.0), rgb(84.0, 78.0, 70.0), tone),
                            1.0 + 0.2 * mott,
                        ),
                        0.0,
                    )
                }
                2 => {
                    let wob = |t: f32, k: u32| 0.03 * (lnoise(t * 7.0, k as f32, sd) - 0.5);
                    let dx = 0.45 + wob(ly, 1) - (lx - 0.5).abs();
                    let dy = 0.42 + wob(lx, 2) - (ly - 0.5).abs();
                    let d = dx.min(dy);
                    let stroke = lnoise(lx * 4.0, ly * 22.0, sd ^ 5) - 0.5;
                    let grit = hash(x as i32, y as i32, sd) - 0.5;
                    let rim = if d < 0.03 { 0.9 } else { 1.0 };
                    (
                        scale(
                            rgb(226.0, 216.0, 196.0),
                            rim * (1.0 + 0.07 * stroke + 0.05 * grit),
                        ),
                        d,
                    )
                }
                _ => {
                    let dens = 0.55 * lnoise(lx * 16.0, ly * 16.0, sd)
                        + 0.25 * lnoise(lx * 40.0, ly * 40.0, sd ^ 1)
                        + 0.45 * ly;
                    let tone = lnoise(lx * 25.0, ly * 25.0, sd ^ 2);
                    (
                        mix(rgb(52.0, 78.0, 34.0), rgb(98.0, 120.0, 56.0), tone),
                        (dens - 0.68) * 0.5,
                    )
                }
            };
            // A feathered rim (about 5 percent of the cell), so the card melts into the plaster.
            let a = soft.unwrap_or_else(|| (d / (px * 0.5).max(0.05) * 0.5 + 0.5).clamp(0.0, 1.0));
            // The outermost texels of a cell stay clear so a mip never carries the neighbour in.
            let m = 2.0 * px;
            let a = if lx < m || lx > 1.0 - m || ly < m || ly > 1.0 - m {
                0.0
            } else {
                a
            };
            let i = x * 4;
            for k in 0..3 {
                row[i + k] = (col[k].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            row[i + 3] = (a * 255.0).round() as u8;
        }
    });
    let (normal, orm) = flat_pair();
    MaterialMaps {
        albedo: ImportedTexture {
            width: size,
            height: size,
            rgba8,
        },
        normal,
        orm,
    }
}

/// Bytes the maps take on the GPU with their mip chains (a third more than the base level).
#[must_use]
pub fn resident_bytes(m: &MaterialMaps) -> usize {
    [&m.albedo, &m.normal, &m.orm]
        .iter()
        .map(|t| t.rgba8.len() * 4 / 3)
        .sum()
}
