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

/// Draw a square material of `n` texels covering `tile_m` metres: `f(u, v, x, y)` is called for
/// every texel (rows in parallel, a pure function of the texel), the normal is the slope of the
/// height in metres over the wrapped field.
fn bake(n: u32, tile_m: f32, f: impl Fn(f32, f32, i32, i32) -> Tx + Sync) -> MaterialMaps {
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
            orm.extend_from_slice(&[byte(t.ao), byte(t.r), byte(t.m), 255]);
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
    /// Distance inside the stone's rounded outline in metres (negative in the joint).
    d: f32,
    /// Position from the stone's centre in metres.
    lx: f32,
    ly: f32,
    /// Two hashes of the stone in 0..1.
    hv: f32,
    hv2: f32,
    /// Half extents of the stone's outline in metres.
    hw: f32,
    hh: f32,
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

    fn cell(&self, u: f32, v: f32, inset: f32, radius: f32) -> Cell {
        let last = self.courses.len() - 1;
        let ci = self.courses.partition_point(|c| c.y1 <= v).min(last);
        let c = &self.courses[ci];
        let x = (u - c.off).rem_euclid(1.0);
        let k = c.cuts.partition_point(|&q| q <= x).saturating_sub(1);
        let x0 = c.cuts[k];
        let x1 = c.cuts.get(k + 1).copied().unwrap_or(1.0);
        let hv = hash(k as i32, ci as i32, self.seed ^ 0xABCD);
        let hv2 = hash(ci as i32, k as i32, self.seed ^ 0x1234);
        let t = self.tile;
        let (lx, ly) = ((x - (x0 + x1) * 0.5) * t, (v - (c.y0 + c.y1) * 0.5) * t);
        let ins = inset * (0.7 + 0.6 * hv2);
        let a = (x1 - x0) * t * 0.5 - ins;
        let b = (c.y1 - c.y0) * t * 0.5 - ins;
        let r = radius.min(a.min(b) * 0.9);
        let q = (lx.abs() - (a - r), ly.abs() - (b - r));
        let sd = q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - r;
        Cell {
            id: 1 + ci as u32 * 64 + k as u32,
            d: -sd,
            lx,
            ly,
            hv,
            hv2,
            hw: a,
            hh: b,
        }
    }
}

fn cobble_layout(seed: u32) -> Layout {
    Layout::new(seed, COBBLE_TILE_M, (0.11, 0.14), (0.10, 0.20), 0.05, 0.03)
}

fn ashlar_layout(seed: u32) -> Layout {
    Layout::new(seed, ASHLAR_TILE_M, (0.18, 0.32), (0.25, 0.7), 0.0, 0.1)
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

/// The stone id of every texel of a `size` x `size` map of `kind` (0 in the joints): the ground
/// truth of "which stone is this texel", for tests of per-stone colour and edge sharpness.
#[must_use]
pub fn stone_ids(kind: StoneKind, size: u32, seed: u32) -> Vec<u32> {
    let n = size as usize;
    let mut out = vec![0u32; n * n];
    match kind {
        StoneKind::Cobbles => {
            let lay = cobble_layout(seed);
            par_rows(&mut out, n, |y, row| {
                for (x, o) in row.iter_mut().enumerate() {
                    let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                    let c = lay.cell(u, v, 0.006, 0.02);
                    *o = if c.d > 0.0 { c.id } else { 0 };
                }
            });
        }
        StoneKind::Ashlar => {
            let lay = ashlar_layout(seed);
            par_rows(&mut out, n, |y, row| {
                for (x, o) in row.iter_mut().enumerate() {
                    let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                    let c = lay.cell(u, v, 0.004, 0.008);
                    *o = if c.d > 0.0 { c.id } else { 0 };
                }
            });
        }
        StoneKind::Rubble => {
            let lay = rubble_layout(seed);
            par_rows(&mut out, n, |y, row| {
                for (x, o) in row.iter_mut().enumerate() {
                    let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
                    let c = rubble_cell(&lay, u, v);
                    *o = if c.d > 0.0 { c.id } else { 0 };
                }
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Cobbles
// ---------------------------------------------------------------------------------------------

/// Granite setts in offset rows (docs 03 "Cobbles"): rows 0.11 to 0.14 m, setts 0.10 to 0.20 m,
/// each row shifted by its own offset, 12 mm joints filled with grit and dirt. Each sett has its
/// own stone (granite, some pink, some brown, a few rust-brown), its own value (+-15 percent) and
/// its own grain; the edge between two colours is the joint. With `puddle` the low places hold
/// still water (flat, dark, mirror-smooth). 2.56 m per tile.
#[must_use]
pub fn cobble_setts(size: u32, seed: u32, puddle: bool) -> MaterialMaps {
    let lay = cobble_layout(seed);
    let texel = COBBLE_TILE_M / size as f32;
    let granite = rgb(105.0, 103.0, 102.0);
    let pink = rgb(125.0, 105.0, 100.0);
    let brown = rgb(110.0, 98.0, 85.0);
    let rust = rgb(128.0, 100.0, 80.0);
    let dirt = rgb(60.0, 52.0, 42.0);
    bake(size, COBBLE_TILE_M, |u, v, x, y| {
        let c = lay.cell(u, v, 0.006, 0.02);
        let e = edge(c.d, texel);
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
        let value = 0.85 + 0.30 * c.hv;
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
        // A polished rim where the stone is worn by feet and wheels.
        if c.d < 0.012 {
            col = scale(col, 1.06);
        }
        let top = 0.030 + 0.004 * (c.hv2 - 0.5) * 2.0;
        let pillow =
            (1.0 - (c.lx / c.hw).powi(2)).max(0.0) * (1.0 - (c.ly / c.hh).powi(2)).max(0.0);
        let dome = 0.007 * pillow + 0.007 * smooth((c.d / 0.011).clamp(0.0, 1.0));
        let h_stone = top + dome + 0.0006 * grain;
        let grit = fbm(u, v, 256, 256, 2, seed ^ 0x77);
        let h_joint = 0.002 + 0.008 * grit;
        let spk = 0.7 + 0.6 * hash(x, y, seed ^ 0x9);
        let joint_col = scale(dirt, spk * (0.85 + 0.3 * grit));
        let mut t = Tx::new(mix(joint_col, col, e));
        t.h = h_joint + (h_stone - h_joint) * e;
        t.r =
            0.95 + (0.70 - 0.08 * (c.hv2 - 0.5) - 0.95 + if c.d < 0.012 { -0.08 } else { 0.0 }) * e;
        t.ao = 0.35 + 0.65 * smooth((c.d / 0.022 + 0.3).clamp(0.0, 1.0));
        if puddle {
            let p = fbm(u, v, 3, 3, 3, seed ^ 0x99);
            let w = edge((p - 0.54) * 1.2, texel * 0.3);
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

/// Courses of dressed sandstone (docs 03 "Ashlar"): courses 0.18 to 0.32 m high, stones 0.25 to
/// 0.7 m long with perpends at least 0.1 m off those of the course below, every stone its own
/// colour (blend of two sandstones, value +-18 percent), bedding lines, chisel marks on a third of
/// the faces, pits, lime mortar recessed 6 mm with a chamfered edge and a little algae in the
/// crevices. 3 m per tile.
#[must_use]
pub fn ashlar_courses(size: u32, seed: u32) -> MaterialMaps {
    let lay = ashlar_layout(seed);
    let texel = ASHLAR_TILE_M / size as f32;
    let (s0, s1) = (rgb(166.0, 136.0, 110.0), rgb(164.0, 150.0, 128.0));
    let mortar = rgb(165.0, 155.0, 138.0);
    let algae = rgb(88.0, 98.0, 78.0);
    bake(size, ASHLAR_TILE_M, |u, v, x, y| {
        let c = lay.cell(u, v, 0.004, 0.008);
        let e = edge(c.d, texel);
        let base = mix(s0, s1, hash(c.id as i32, 3, seed));
        let value = 0.86 + 0.28 * c.hv;
        let ph = c.hv * 531.0;
        // Bedding: a few faint horizontal streaks.
        let bed = lnoise(c.lx * 2.5 + ph, c.ly * 75.0, seed ^ 4) - 0.5;
        let pit = fbm(u, v, 96, 96, 3, seed ^ 6) - 0.5;
        let fine = hash(x, y, seed ^ 8) - 0.5;
        let sand = fbm(u, v, 300, 300, 2, seed ^ 14) - 0.5;
        let mut col = scale(
            base,
            value * (1.0 + 0.10 * bed + 0.10 * pit + 0.05 * fine + 0.06 * sand),
        );
        // Chisel marks: diagonal scratches 5 mm apart on a third of the faces.
        let mut hh = 0.0;
        if c.hv2 < 0.33 {
            let s = ((c.lx + c.ly) / 0.005 * std::f32::consts::PI).sin();
            hh += 0.0004 * s;
            col = scale(col, 1.0 + 0.03 * s);
        }
        // Crevice algae near the joint.
        let crev = smooth((1.0 - c.d / 0.025).clamp(0.0, 1.0));
        let alg = smooth(((lnoise(u * 9.0, v * 9.0, seed ^ 21) - 0.55) / 0.2).clamp(0.0, 1.0));
        col = mix(col, scale(algae, value), crev * alg * 0.45);
        let bevel = 0.004 * (1.0 - smooth((c.d / 0.004).clamp(0.0, 1.0)));
        let h_stone = 0.020 - bevel + 0.0012 * pit + 0.0004 * sand + hh;
        let h_mortar = 0.014 + 0.0008 * pit;
        let mort_col = scale(mortar, 0.85 + 0.3 * fbm(u, v, 128, 128, 2, seed ^ 31));
        let mut t = Tx::new(mix(mort_col, col, e));
        t.h = h_mortar + (h_stone - h_mortar) * e;
        t.r = 0.97 + (0.9 - 0.97) * e;
        t.ao = 0.5 + 0.5 * smooth((c.d / 0.02 + 0.3).clamp(0.0, 1.0));
        t
    })
}

fn rubble_layout(seed: u32) -> Layout {
    Layout::new(seed, RUBBLE_TILE_M, (0.22, 0.42), (0.25, 0.75), 0.0, 0.08)
}

/// The rubble stone of a texel: coursed rubble, the coordinates warped 5 cm so no edge is straight.
fn rubble_cell(lay: &Layout, u: f32, v: f32) -> Cell {
    let w = fbm(u, v, 24, 24, 2, lay.seed ^ 0xFE) - 0.5;
    let w2 = fbm(u, v, 24, 24, 2, lay.seed ^ 0xFD) - 0.5;
    lay.cell(
        (u + 0.012 * w).rem_euclid(1.0),
        (v + 0.012 * w2).rem_euclid(1.0),
        0.011,
        0.04,
    )
}

/// Coursed rubble, stones 0.25 to 0.75 m long and 0.22 to 0.42 m high with ragged edges and proud
/// faces (docs 03 "Rubble"): courses of uneven height, every stone its own tone (+-20 percent) and
/// one of three rock colours, dark mortar between. 5 m per tile, which is also the period of the
/// village's wall UVs.
#[must_use]
pub fn rubble_wall(size: u32, seed: u32) -> MaterialMaps {
    let texel = RUBBLE_TILE_M / size as f32;
    let lay = rubble_layout(seed);
    let tones = [
        rgb(118.0, 108.0, 96.0),
        rgb(128.0, 114.0, 94.0),
        rgb(108.0, 106.0, 102.0),
    ];
    let mortar = rgb(84.0, 78.0, 70.0);
    bake(size, RUBBLE_TILE_M, |u, v, x, y| {
        let c = rubble_cell(&lay, u, v);
        let (d, hv) = (c.d, c.hv);
        let e = edge(d, texel);
        let which = (hash(c.id as i32, 2, seed) * 2.999) as usize;
        let pit = fbm(u, v, 96, 96, 3, seed ^ 6) - 0.5;
        let patch = lnoise(c.lx * 9.0 + hv * 90.0, c.ly * 9.0, seed ^ 3) - 0.5;
        let speck = if hash(x, y, seed ^ 4) > 0.97 {
            0.08
        } else {
            0.0
        };
        let fine = hash(x, y, seed ^ 7) - 0.5;
        let col = scale(
            tones[which],
            (0.86 + 0.28 * hv) * (1.0 + 0.16 * patch + 0.10 * pit + 0.06 * fine + speck),
        );
        let pillow =
            (1.0 - (c.lx / c.hw).powi(2)).max(0.0) * (1.0 - (c.ly / c.hh).powi(2)).max(0.0);
        let face =
            0.014 + 0.012 * pillow + 0.004 * smooth((d / 0.03).clamp(0.0, 1.0)) + 0.002 * pit;
        let mort_h = 0.002 + 0.002 * fbm(u, v, 200, 200, 2, seed ^ 5);
        let mut t = Tx::new(mix(scale(mortar, 0.8 + 0.4 * hash(x, y, seed ^ 9)), col, e));
        t.h = mort_h + (face - mort_h) * e;
        t.r = 0.97 + (0.93 - 0.97) * e;
        t.ao = 0.4 + 0.6 * smooth((d / 0.025 + 0.2).clamp(0.0, 1.0));
        t
    })
}

/// A dressed corner stone surface (docs 03 "Quoin"): stones 0.5 m a side with a pecked margin of
/// 4 cm, a 1.2 cm bevel to a 3 mm joint, a smooth chisel-dressed face inside, per-stone tone.
/// 1 m per tile.
#[must_use]
pub fn quoin(size: u32, seed: u32) -> MaterialMaps {
    let texel = QUOIN_TILE_M / size as f32;
    let (s0, s1) = (rgb(162.0, 138.0, 116.0), rgb(164.0, 152.0, 134.0));
    bake(size, QUOIN_TILE_M, |u, v, x, y| {
        let (cx, cy) = ((u * 2.0).floor() as i32, (v * 2.0).floor() as i32);
        let (fu, fv) = ((u * 2.0).fract(), (v * 2.0).fract());
        let id = hash(cx, cy, seed);
        // Distance inside the stone in metres.
        let d = (fu.min(1.0 - fu).min(fv.min(1.0 - fv))) * 0.5 - 0.0015;
        let e = edge(d, texel);
        let face = smooth(((d - 0.04) / (2.0 * texel) + 0.5).clamp(0.0, 1.0));
        let value = 0.84 + 0.32 * id;
        let peck = hash(x, y, seed ^ 3);
        let chisel = lnoise(u * 160.0, v * 12.0 + id * 40.0, seed ^ 5) - 0.5;
        let mut col = scale(mix(s0, s1, hash(cx, cy, seed ^ 9)), value);
        col = scale(
            col,
            1.0 + 0.10 * (peck - 0.5) * (1.0 - face) + 0.06 * chisel * face,
        );
        let bevel = (1.0 - smooth((d / 0.006).clamp(0.0, 1.0))) * 0.005;
        let mut t = Tx::new(mix(scale(col, 0.45), col, e));
        t.h = 0.02 - bevel + 0.0022 * (peck - 0.5) * (1.0 - face) * e + 0.0004 * chisel * face;
        t.r = 0.9;
        t.ao = 0.5 + 0.5 * e;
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
    bake(size, PLASTER_TILE_M, |u, v, x, y| {
        let grain = hash(x, y, seed) - 0.5;
        let sand = fbm(u, v, 160, 160, 2, seed ^ 2) - 0.5;
        let trowel = vnoise(u, v, 6, 100, seed ^ 3) - 0.5;
        let sweep = vnoise(u, v, 3, 40, seed ^ 4) - 0.5;
        let low = fbm(u, v, 4, 4, 3, seed ^ 5) - 0.5;
        let mut tone = 1.0 + 0.05 * grain + 0.06 * sand + 0.05 * trowel + 0.04 * sweep + 0.10 * low;
        let mut h = 0.0006 * sand + 0.0010 * trowel + 0.0004 * grain;
        // Rain streaks: columns 12.5 cm wide, some active, hard side edges, fading downwards.
        let col = (u * 32.0).floor() as i32;
        if hash(col, 1, seed ^ 0x70) < 0.22 {
            let xc = (col as f32 + 0.3 + 0.4 * hash(col, 2, seed ^ 0x70)) / 32.0;
            let w = 0.03 + 0.05 * hash(col, 3, seed ^ 0x70);
            let across = (w * 0.5 - ((u - xc) * PLASTER_TILE_M).abs()).max(-1.0);
            let start = hash(col, 4, seed ^ 0x70);
            let len = (0.4 + 1.1 * hash(col, 5, seed ^ 0x70)) / PLASTER_TILE_M;
            let t = (v - start).rem_euclid(1.0) / len;
            if t < 1.0 {
                let head =
                    smooth(((v - start).rem_euclid(1.0) * PLASTER_TILE_M / 0.15).clamp(0.0, 1.0));
                tone *= 1.0 - (0.10 - 0.07 * t) * head * edge(across, texel);
            }
        }
        // Hairline cracks in the places a wall moves.
        let cr = fbm(u, v, 5, 5, 3, seed ^ 0x80);
        let zone = vnoise(u, v, 3, 3, seed ^ 0x81);
        let crack = if zone > 0.55 && (cr - 0.5).abs() < 0.0018 {
            1.0
        } else {
            0.0
        };
        tone *= 1.0 - 0.28 * crack;
        h -= 0.0015 * crack;
        let mut t = Tx::new(scale([base; 3], tone));
        t.h = h;
        t.r = 0.9 + 0.06 * sand;
        // Damp halo on the plaster around the large patches, then the patches and chips.
        let (dl, hl) = blobs(u, v, 8, PLASTER_TILE_M, 0.03, (0.09, 0.2), seed ^ 0x90);
        let (dc, hc) = blobs(u, v, 16, PLASTER_TILE_M, 0.05, (0.02, 0.065), seed ^ 0xA0);
        let halo = 0.05 + 0.07 * hl;
        if dl > -halo && dl <= 0.0 {
            // Outer edge is a hard step 9 cm out.
            let k = edge(dl + halo, texel);
            t.c = scale(t.c, 1.0 - 0.08 * k);
        }
        for (d, step, hid) in [(dl, 0.02f32, hl), (dc, 0.008, hc)] {
            if d > -0.005 {
                let inside = edge(d, texel);
                // Chalk lip just outside the edge, dark undercut line just inside.
                let lip = edge(d + 0.004, texel) * (1.0 - inside);
                let under = inside * (1.0 - edge(d - 0.004, texel));
                let grit = lnoise(u * 300.0, v * 300.0, seed ^ 0xB0) - 0.5;
                let sub = scale(coat, 0.85 + 0.3 * hid + 0.18 * grit);
                t.c = mix(t.c, sub, inside);
                t.c = scale(t.c, 1.0 + 0.05 * lip - 0.45 * under);
                t.h = t.h * (1.0 - inside) + (-step + 0.0012 * grit) * inside;
                t.ao = (1.0 - 0.6 * under).min(t.ao);
                t.r = t.r * (1.0 - inside) + 0.95 * inside;
            }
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
    bake(size, DAUB_TILE_M, |u, v, x, y| {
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
        t.h = 0.006 * lump + 0.0008 * grit + 0.0008 * straw;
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
    tx.h = 0.0007 * (fibre - 0.5) + 0.0004 * (fine - 0.5) - 0.0015 * check - 0.0012 * knot_core
        + 0.0005 * (ring - 0.5);
    tx.r = 0.84 + 0.08 * (fine - 0.5);
    tx.ao = 1.0 - 0.5 * check;
    if gap > 0.0 {
        let dm = t.min(1.0 - t) * bw;
        let inside = edge(dm - gap * 0.5, texel);
        tx.c = mix(scale(tx.c, 0.18), tx.c, inside);
        tx.h = tx.h * inside - 0.006 * (1.0 - inside);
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
    bake(size, WOOD_TILE_M, |u, v, _, _| {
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
        let w = lnoise(u * 40.0, v * 3.0, seed ^ 0x61);
        t.h += 0.0004 * ((u * 38.0 + 1.5 * w) * std::f32::consts::TAU).sin();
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
    bake(size, WOOD_TILE_M, |u, v, _, _| {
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
                t.h += 0.0004 * (1.0 - chip) + 0.0002 * brush;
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
    bake(size, WOOD_TILE_M, |u, v, x, y| {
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
    bake(size, IRON_TILE_M, |u, v, x, y| {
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
    bake(size, GLASS_TILE_M, |u, v, x, y| {
        let w = fbm(u, v, 3, 3, 2, seed) - 0.5;
        let ring = ((fbm(u, v, 2, 2, 2, seed ^ 4) * 14.0).sin()) * 0.5;
        let mut t = Tx::new(scale(
            rgb(12.0, 14.0, 18.0),
            1.0 + 0.15 * (hash(x, y, seed) - 0.5),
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
    bake(size, CLOTH_TILE_M, |u, v, x, y| {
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
    bake(size, SIGN_TILE_M, |u, v, _, _| {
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

/// Bytes the maps take on the GPU with their mip chains (a third more than the base level).
#[must_use]
pub fn resident_bytes(m: &MaterialMaps) -> usize {
    [&m.albedo, &m.normal, &m.orm]
        .iter()
        .map(|t| t.rgba8.len() * 4 / 3)
        .sum()
}
