//! Buildings of the kit: walls with openings and timber framing, gabled roofs, the half-timbered
//! house, the church, the mill with its wheel and an arched bridge.

use std::f32::consts::{FRAC_PI_2, PI};

use engine_sdk::{Quat, Vec3};

use super::builder::MeshBuilder;
use super::{Parts, Surface, hash01, structures};

/// Roofing of a house.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoofKind {
    /// Thick straw, soft eaves.
    Thatch,
    /// Clay tiles, thin and steep.
    Tile,
}

impl RoofKind {
    fn surface(self) -> Surface {
        match self {
            Self::Thatch => Surface::Thatch,
            Self::Tile => Surface::Tile,
        }
    }

    fn thickness(self) -> f32 {
        match self {
            Self::Thatch => 0.38,
            Self::Tile => 0.14,
        }
    }
}

/// A rectangular opening in a wall panel, in panel coordinates (x along the wall from its left end
/// seen from outside, y up from the panel's bottom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Opening {
    /// Left edge.
    pub x0: f32,
    /// Right edge.
    pub x1: f32,
    /// Bottom edge.
    pub y0: f32,
    /// Top edge.
    pub y1: f32,
    /// A door (a plank leaf, a step) rather than a window (a lit pane, frame, shutters).
    pub door: bool,
    /// For a door: an open doorway without a leaf.
    pub open: bool,
}

const POST: f32 = 0.15;
const RAIL: f32 = 0.16;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The solid of a wall panel around its openings, as the cells of the grid cut by the openings' edges
/// (not as a full-height piece beside a column of below-and-above pieces, whose edges meet in
/// T-junctions that crack by a pixel as the camera moves, ADR-0160). Cells share whole edges, and the
/// outer face's uv runs on across them (metres along the wall and up it, not restarting per piece),
/// so the course of stones or the plaster stain is not cut at the seams. A side face is emitted only
/// where the neighbour cell is not solid (an opening's reveal, the foot and the top); the panel's
/// own ends are not, because they lie in the outer face of the next panel of the box and would
/// fight it for the pixel.
fn wall_cells(w: &mut MeshBuilder, len: f32, height: f32, thick: f32, ops: &[Opening]) {
    const TILE: f32 = 1.2;
    let cuts = |lo: f32, hi: f32, edges: Vec<f32>| {
        let mut c = vec![lo, hi];
        c.extend(
            edges
                .into_iter()
                .filter(|e| *e > lo + 1.0e-4 && *e < hi - 1.0e-4),
        );
        c.sort_by(f32::total_cmp);
        c.dedup_by(|a, b| (*a - *b).abs() < 1.0e-4);
        c
    };
    let xs = cuts(0.0, len, ops.iter().flat_map(|o| [o.x0, o.x1]).collect());
    let ys = cuts(0.0, height, ops.iter().flat_map(|o| [o.y0, o.y1]).collect());
    let inside = |x: f32, y: f32| {
        ops.iter()
            .any(|o| x > o.x0 && x < o.x1 && y > o.y0 && y < o.y1)
    };
    // Whether the cell `(i, j)` is solid (outside the grid is not).
    let solid = |i: isize, j: isize| {
        i >= 0
            && j >= 0
            && (i as usize) + 1 < xs.len()
            && (j as usize) + 1 < ys.len()
            && !inside(
                0.5 * (xs[i as usize] + xs[i as usize + 1]),
                0.5 * (ys[j as usize] + ys[j as usize + 1]),
            )
    };
    let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    for i in 0..xs.len() - 1 {
        for j in 0..ys.len() - 1 {
            if !solid(i as isize, j as isize) {
                continue;
            }
            let (x0, x1, y0, y1) = (xs[i], xs[i + 1], ys[j], ys[j + 1]);
            let uv = |x: f32, y: f32| [x / TILE, -y / TILE];
            w.quad_uv(
                [
                    v(x0, y0, 0.0),
                    v(x1, y0, 0.0),
                    v(x1, y1, 0.0),
                    v(x0, y1, 0.0),
                ],
                Vec3::Z,
                [uv(x0, y0), uv(x1, y0), uv(x1, y1), uv(x0, y1)],
            );
            w.quad_uv(
                [
                    v(x1, y0, -thick),
                    v(x0, y0, -thick),
                    v(x0, y1, -thick),
                    v(x1, y1, -thick),
                ],
                -Vec3::Z,
                [uv(x1, y0), uv(x0, y0), uv(x0, y1), uv(x1, y1)],
            );
            let (n, e, s, we) = (
                solid(i as isize, j as isize + 1),
                solid(i as isize + 1, j as isize),
                solid(i as isize, j as isize - 1),
                solid(i as isize - 1, j as isize),
            );
            if !n {
                w.quad(
                    [
                        v(x0, y1, 0.0),
                        v(x1, y1, 0.0),
                        v(x1, y1, -thick),
                        v(x0, y1, -thick),
                    ],
                    TILE,
                );
            }
            if !s {
                w.quad(
                    [
                        v(x0, y0, -thick),
                        v(x1, y0, -thick),
                        v(x1, y0, 0.0),
                        v(x0, y0, 0.0),
                    ],
                    TILE,
                );
            }
            if !e && i + 2 < xs.len() {
                w.quad(
                    [
                        v(x1, y0, 0.0),
                        v(x1, y0, -thick),
                        v(x1, y1, -thick),
                        v(x1, y1, 0.0),
                    ],
                    TILE,
                );
            }
            if !we && i > 0 {
                w.quad(
                    [
                        v(x0, y0, -thick),
                        v(x0, y0, 0.0),
                        v(x0, y1, 0.0),
                        v(x0, y1, -thick),
                    ],
                    TILE,
                );
            }
        }
    }
}

/// One wall panel in wall coordinates: `x` from 0 to `len` along the wall, `y` from 0 to `height`,
/// the outer face at `z = 0` and the inner face at `z = -thick`. Plaster (or `wall`) around the
/// openings, optional timber framing with braces on the outer face, and the contents of the
/// openings (frames, mullions, shutters, a lit pane, a door leaf).
#[allow(clippy::too_many_arguments)]
pub fn panel(
    out: &mut Parts,
    wall: Surface,
    len: f32,
    height: f32,
    thick: f32,
    openings: &[Opening],
    framed: bool,
    seed: u32,
    base: bool,
) {
    let mut ops = openings.to_vec();
    ops.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    wall_cells(out.on(wall), len, height, thick, &ops);
    if base {
        // A stone skirt along the foot of the wall, broken at doors.
        let mut x = 0.0;
        let s = out.on(Surface::Stone);
        for o in ops.iter().filter(|o| o.door && o.y0 <= 0.01) {
            if o.x0 > x {
                s.cuboid(v(x, 0.0, 0.0), v(o.x0, 0.45, 0.07), 0.9);
            }
            x = o.x1;
        }
        if x < len {
            s.cuboid(v(x, 0.0, 0.0), v(len, 0.45, 0.07), 0.9);
        }
    }
    let hits = |a: f32, b: f32, pad: f32| ops.iter().any(|o| o.x0 - pad < b && o.x1 + pad > a);
    if framed {
        let t = out.on(Surface::Timber);
        // Posts: the corners and one about every 1.5 m between, none beside an opening.
        let n = (len / 1.5).round().max(1.0) as u32;
        let mut posts = vec![0.0f32];
        for i in 1..n {
            let x = len * i as f32 / n as f32 - POST * 0.5;
            if !hits(x, x + POST, 0.12) {
                posts.push(x);
            }
        }
        posts.push(len - POST);
        for &x in &posts {
            t.cuboid(v(x, 0.0, -0.03), v(x + POST, height, 0.07), 0.8);
        }
        // Rails along the bottom (not across a door) and the top.
        t.cuboid(v(0.0, height - RAIL, -0.03), v(len, height, 0.07), 0.8);
        let mut x = 0.0;
        for o in ops.iter().filter(|o| o.door && o.y0 <= 0.01) {
            if o.x0 > x {
                t.cuboid(v(x, 0.0, -0.03), v(o.x0, RAIL, 0.06), 0.8);
            }
            x = o.x1;
        }
        if x < len {
            t.cuboid(v(x, 0.0, -0.03), v(len, RAIL, 0.06), 0.8);
        }
        // Braces in the bays that have no opening.
        for (i, pair) in posts.windows(2).enumerate() {
            let (a, b) = (pair[0] + POST, pair[1]);
            if b - a < 0.55 || hits(a, b, 0.0) {
                continue;
            }
            let flip = hash01(seed, i as u32) > 0.5;
            let (lo, hi) = (RAIL, height - RAIL);
            let (p, q) = if flip {
                (v(a, lo, 0.02), v(b, hi, 0.02))
            } else {
                (v(b, lo, 0.02), v(a, hi, 0.02))
            };
            t.beam(p, q, 0.12, 0.1, Vec3::Z, 0.8);
            if b - a > 1.5 {
                let (p, q) = if flip {
                    (v(b, lo, 0.02), v((a + b) * 0.5, (lo + hi) * 0.5, 0.02))
                } else {
                    (v(a, lo, 0.02), v((a + b) * 0.5, (lo + hi) * 0.5, 0.02))
                };
                t.beam(p, q, 0.1, 0.09, Vec3::Z, 0.8);
            }
        }
    }
    for (k, o) in ops.iter().enumerate() {
        if o.door {
            let t = out.on(Surface::Timber);
            t.cuboid(v(o.x0 - 0.1, 0.0, -0.03), v(o.x0, o.y1 + 0.1, 0.08), 0.8);
            t.cuboid(v(o.x1, 0.0, -0.03), v(o.x1 + 0.1, o.y1 + 0.1, 0.08), 0.8);
            t.cuboid(
                v(o.x0 - 0.1, o.y1, -0.03),
                v(o.x1 + 0.1, o.y1 + 0.12, 0.08),
                0.8,
            );
            if o.open {
                out.on(Surface::Stone).cuboid(
                    v(o.x0 - 0.15, -0.1, 0.0),
                    v(o.x1 + 0.15, 0.1, 0.55),
                    0.8,
                );
                continue;
            }
            out.on(Surface::Plank).cuboid(
                v(o.x0, 0.0, -thick * 0.7),
                v(o.x1, o.y1, -thick * 0.7 + 0.07),
                0.5,
            );
            out.on(Surface::Iron).cuboid(
                v(o.x1 - 0.22, 1.0, -thick * 0.7 + 0.07),
                v(o.x1 - 0.12, 1.1, -thick * 0.7 + 0.13),
                0.2,
            );
            out.on(Surface::Stone).cuboid(
                v(o.x0 - 0.15, -0.1, 0.0),
                v(o.x1 + 0.15, 0.1, 0.55),
                0.8,
            );
        } else {
            let (w, h) = (o.x1 - o.x0, o.y1 - o.y0);
            let t = out.on(Surface::Timber);
            t.cuboid(
                v(o.x0 - 0.06, o.y1, -0.03),
                v(o.x1 + 0.06, o.y1 + 0.1, 0.07),
                0.8,
            );
            t.cuboid(
                v(o.x0 - 0.08, o.y0 - 0.07, -0.03),
                v(o.x1 + 0.08, o.y0, 0.14),
                0.8,
            );
            t.cuboid(v(o.x0 - 0.06, o.y0, -0.03), v(o.x0, o.y1, 0.05), 0.8);
            t.cuboid(v(o.x1, o.y0, -0.03), v(o.x1 + 0.06, o.y1, 0.05), 0.8);
            let (cx, cy) = ((o.x0 + o.x1) * 0.5, (o.y0 + o.y1) * 0.5);
            t.cuboid(
                v(cx - 0.02, o.y0, -thick * 0.6 - 0.02),
                v(cx + 0.02, o.y1, -thick * 0.6 + 0.03),
                0.8,
            );
            t.cuboid(
                v(o.x0, cy - 0.02, -thick * 0.6 - 0.02),
                v(o.x1, cy + 0.02, -thick * 0.6 + 0.03),
                0.8,
            );
            // Shutters, open against the wall, on most windows.
            if hash01(seed, 100 + k as u32) > 0.25 && w < 1.3 {
                let sw = w * 0.5;
                t.cuboid(
                    v(o.x0 - sw - 0.1, o.y0, 0.0),
                    v(o.x0 - 0.1, o.y1, 0.05),
                    0.5,
                );
                t.cuboid(
                    v(o.x1 + 0.1, o.y0, 0.0),
                    v(o.x1 + 0.1 + sw, o.y1, 0.05),
                    0.5,
                );
            }
            let zp = -thick * 0.6;
            out.on(Surface::Window).quad(
                [
                    v(o.x0, o.y0, zp),
                    v(o.x1, o.y0, zp),
                    v(o.x1, o.y1, zp),
                    v(o.x0, o.y1, zp),
                ],
                1.0,
            );
            let _ = h;
        }
    }
}

/// Four panels around a rectangle of `w` (x) by `d` (z) starting at height `y0`: openings are
/// given per wall in the order front (+z), right (+x), back (-z), left (-x), each in panel
/// coordinates.
#[allow(clippy::too_many_arguments)]
fn walls_box(
    out: &mut Parts,
    wall: Surface,
    y0: f32,
    w: f32,
    d: f32,
    h: f32,
    thick: f32,
    openings: &[Vec<Opening>; 4],
    framed: bool,
    seed: u32,
) {
    let mut p = Parts::new();
    // (length, yaw, origin) per wall: local x runs along the wall as seen from outside.
    let walls = [
        (w, 0.0, v(-w * 0.5, y0, d * 0.5)),
        (d, FRAC_PI_2, v(w * 0.5, y0, d * 0.5)),
        (w, PI, v(w * 0.5, y0, -d * 0.5)),
        (d, -FRAC_PI_2, v(-w * 0.5, y0, -d * 0.5)),
    ];
    for (i, (len, yaw, at)) in walls.into_iter().enumerate() {
        p.0.clear();
        panel(
            &mut p,
            wall,
            len,
            h,
            thick,
            &openings[i],
            framed,
            seed.wrapping_add(i as u32 * 17),
            y0 <= 0.0,
        );
        out.place(&p, Quat::from_rotation_y(yaw), at);
    }
}

/// A gabled roof with its ridge along X over a footprint `w` (x) by `d` (z) whose walls end at
/// height `y`: two slabs, a ridge, the gable walls with a timber truss, and snow.
#[allow(clippy::too_many_arguments)]
fn roof(
    out: &mut Parts,
    kind: RoofKind,
    gable: Surface,
    w: f32,
    d: f32,
    y: f32,
    pitch: f32,
    overhang: f32,
    seed: u32,
) {
    let th = kind.thickness();
    let alpha = pitch.atan();
    let hd = d * 0.5 + overhang;
    let hl = w * 0.5 + 0.28;
    let top_at_wall = y + th / alpha.cos();
    let y_eave = top_at_wall - pitch * overhang;
    let slope = hd / alpha.cos();
    // In the roof's own frame the ridge runs along +Z; it is turned a quarter at the end.
    let mut r = Parts::new();
    let mut half = Parts::new();
    half.on(kind.surface())
        .cuboid(v(0.0, -th, -hl), v(slope, 0.0, hl), 0.6);
    half.on(Surface::Snow)
        .cuboid(v(0.18, 0.0, -hl + 0.06), v(slope, 0.1, hl - 0.06), 1.0);
    let rot = Quat::from_rotation_z(alpha);
    r.place(&half, rot, v(-hd, y_eave, 0.0));
    r.place(&half, Quat::from_rotation_y(PI) * rot, v(hd, y_eave, 0.0));
    let ridge_y = y_eave + pitch * hd;
    r.on(kind.surface()).beam(
        v(0.0, ridge_y, -hl),
        v(0.0, ridge_y, hl),
        th * 1.5,
        th * 1.5,
        v(1.0, 1.0, 0.0).normalize(),
        0.6,
    );
    // Gable walls, set a little inside the roof's end.
    let apex = y + pitch * d * 0.5;
    for s in [-1.0f32, 1.0] {
        let z1 = s * w * 0.5;
        let (za, zb) = if s > 0.0 {
            (z1 - 0.22, z1)
        } else {
            (z1, z1 + 0.22)
        };
        r.on(gable)
            .extrude(&[[-d * 0.5, y], [d * 0.5, y], [0.0, apex]], za, zb, 1.2);
        // Truss on the outer face: tie beam, king post and two struts.
        let zf = z1 + s * 0.03;
        let t = r.on(Surface::Timber);
        let bw = 0.14;
        let tie = [v(-d * 0.5, y + 0.05, zf), v(d * 0.5, y + 0.05, zf)];
        t.beam(tie[0], tie[1], bw, 0.1, Vec3::Z, 0.8);
        t.beam(v(0.0, y, zf), v(0.0, apex, zf), bw, 0.1, Vec3::Z, 0.8);
        let sy = y + (apex - y) * 0.55;
        t.beam(
            v(-d * 0.5 + 0.1, y + 0.1, zf),
            v(-d * 0.25, sy, zf),
            bw * 0.8,
            0.09,
            Vec3::Z,
            0.8,
        );
        t.beam(
            v(d * 0.5 - 0.1, y + 0.1, zf),
            v(d * 0.25, sy, zf),
            bw * 0.8,
            0.09,
            Vec3::Z,
            0.8,
        );
        let _ = seed;
    }
    out.place(&r, Quat::from_rotation_y(FRAC_PI_2), Vec3::ZERO);
}

/// How a house is built.
#[derive(Debug, Clone, PartialEq)]
pub struct HouseSpec {
    /// Footprint along the front, metres.
    pub width: f32,
    /// Footprint depth, metres.
    pub depth: f32,
    /// Storeys.
    pub floors: u32,
    /// Height of a storey.
    pub storey: f32,
    /// How far an upper storey overhangs the front and the back.
    pub jetty: f32,
    /// Roof rise over run.
    pub pitch: f32,
    /// Roofing.
    pub roof: RoofKind,
    /// Eave overhang.
    pub overhang: f32,
    /// A chimney at this x offset from the middle.
    pub chimney: Option<f32>,
    /// Height the chimney stack starts at (0 for a stack from the ground, higher when a hearth
    /// inside stands below it).
    pub chimney_from: f32,
    /// Door position along the front, from the middle.
    pub door_x: f32,
    /// Whether the front has a door at all.
    pub door: bool,
    /// The door stands open: a doorway without a leaf.
    pub open_door: bool,
    /// Window size (width, height) and sill height.
    pub window: [f32; 3],
    /// Timber framing on the walls.
    pub framed: bool,
    /// Wall material.
    pub wall: Surface,
    /// Variation seed.
    pub seed: u32,
}

impl Default for HouseSpec {
    fn default() -> Self {
        Self {
            width: 8.0,
            depth: 6.0,
            floors: 2,
            storey: 2.6,
            jetty: 0.45,
            pitch: 0.95,
            roof: RoofKind::Thatch,
            overhang: 0.45,
            chimney: Some(2.0),
            chimney_from: 0.0,
            door_x: 0.0,
            door: true,
            open_door: false,
            window: [0.85, 1.05, 0.9],
            framed: true,
            wall: Surface::Plaster,
            seed: 1,
        }
    }
}

/// Windows (and a door) for one wall of length `len`: evenly spaced, none over the door.
fn wall_openings(
    len: f32,
    spec: &HouseSpec,
    storey: u32,
    door: Option<(f32, f32, f32)>,
    max_windows: u32,
) -> Vec<Opening> {
    let [ww, wh, sill] = spec.window;
    let n = ((len / 2.4).floor() as u32).clamp(1, max_windows);
    let mut out = Vec::new();
    if let Some((cx, dw, dh)) = door {
        out.push(Opening {
            x0: cx - dw * 0.5,
            x1: cx + dw * 0.5,
            y0: 0.0,
            y1: dh,
            door: true,
            open: spec.open_door,
        });
    }
    for i in 0..n {
        let cx = len * (i as f32 + 0.5) / n as f32;
        let skip = door.is_some_and(|(dx, dw, _)| (cx - dx).abs() < dw * 0.5 + ww * 0.5 + 0.35);
        let jitter = (hash01(spec.seed, storey * 31 + i) - 0.5) * 0.2;
        if !skip && cx - ww * 0.5 > 0.3 && cx + ww * 0.5 < len - 0.3 {
            out.push(Opening {
                x0: cx - ww * 0.5 + jitter,
                x1: cx + ww * 0.5 + jitter,
                y0: sill,
                y1: sill + wh,
                door: false,
                open: false,
            });
        }
    }
    out
}

/// A half-timbered house.
#[must_use]
pub fn house(spec: &HouseSpec) -> Parts {
    let mut out = Parts::new();
    let thick = 0.3;
    for k in 0..spec.floors {
        let y0 = k as f32 * spec.storey;
        let d = spec.depth + if k > 0 { 2.0 * spec.jetty } else { 0.0 };
        let door = (k == 0 && spec.door).then_some((spec.width * 0.5 + spec.door_x, 1.15, 2.05));
        let ops = [
            wall_openings(spec.width, spec, k, door, 4),
            wall_openings(d, spec, k + 10, None, 2),
            wall_openings(spec.width, spec, k + 20, None, 4),
            wall_openings(d, spec, k + 30, None, 2),
        ];
        walls_box(
            &mut out,
            spec.wall,
            y0,
            spec.width,
            d,
            spec.storey,
            thick,
            &ops,
            spec.framed,
            spec.seed + k,
        );
        if k > 0 {
            // The floor slab and the joist ends under the overhang.
            let t = out.on(Surface::Timber);
            t.cuboid(
                v(-spec.width * 0.5, y0 - 0.22, -d * 0.5),
                v(spec.width * 0.5, y0, d * 0.5),
                0.8,
            );
            let n = (spec.width / 0.9) as u32;
            for i in 0..=n {
                let x = -spec.width * 0.5 + 0.12 + (spec.width - 0.24) * i as f32 / n as f32;
                t.cuboid(
                    v(x - 0.07, y0 - 0.2, spec.depth * 0.5 - 0.1),
                    v(x + 0.07, y0 - 0.02, d * 0.5 + 0.02),
                    0.5,
                );
                t.cuboid(
                    v(x - 0.07, y0 - 0.2, -d * 0.5 - 0.02),
                    v(x + 0.07, y0 - 0.02, -spec.depth * 0.5 + 0.1),
                    0.5,
                );
            }
        }
    }
    // Plinth under the ground floor, running below the ground to hide a slope.
    out.on(Surface::Stone).cuboid(
        v(-spec.width * 0.5 - 0.08, -1.0, -spec.depth * 0.5 - 0.08),
        v(spec.width * 0.5 + 0.08, 0.0, spec.depth * 0.5 + 0.08),
        0.9,
    );
    let top = spec.floors as f32 * spec.storey;
    let d_top = spec.depth
        + if spec.floors > 1 {
            2.0 * spec.jetty
        } else {
            0.0
        };
    roof(
        &mut out,
        spec.roof,
        spec.wall,
        spec.width,
        d_top,
        top,
        spec.pitch,
        spec.overhang,
        spec.seed,
    );
    if let Some(cx) = spec.chimney {
        let y_top = top + spec.pitch * d_top * 0.5 + 1.0;
        let (mut shaft, mut unused) = (MeshBuilder::new(), MeshBuilder::new());
        structures::masonry_shaft(
            &mut shaft,
            &mut unused,
            v(cx, 0.0, 0.0),
            0.42,
            (spec.chimney_from, y_top, f32::MAX),
            0.2,
            spec.seed,
        );
        let s = out.on(Surface::Stone);
        s.append_at(&shaft, Vec3::ZERO);
        s.cuboid(
            v(cx - 0.52, y_top, -0.52),
            v(cx + 0.52, y_top + 0.14, 0.52),
            0.8,
        );
    }
    out
}

/// The church: a plastered nave with a steep tile roof, tall windows and a stone tower with a
/// spire at the back (-z); the door faces +z.
#[must_use]
pub fn church() -> Parts {
    let mut out = Parts::new();
    let spec = HouseSpec {
        width: 7.0,
        depth: 15.0,
        floors: 1,
        storey: 6.0,
        jetty: 0.0,
        pitch: 1.05,
        roof: RoofKind::Tile,
        overhang: 0.5,
        chimney: None,
        window: [0.9, 2.6, 2.2],
        door: false,
        framed: false,
        wall: Surface::PlasterCream,
        seed: 5,
        ..HouseSpec::default()
    };
    // The nave runs along z: build the house along x and turn it.
    let nave = house(&spec);
    out.place(
        &nave,
        Quat::from_rotation_y(-FRAC_PI_2),
        Vec3::new(0.0, 0.0, 0.0),
    );
    // Tower at the +z end, as the front.
    let (tw, th) = (5.0, 21.0);
    let tz = 7.5 + tw * 0.5 - 0.3;
    let belfry = Opening {
        x0: 1.9,
        x1: 3.1,
        y0: th - 4.2,
        y1: th - 2.2,
        door: false,
        open: false,
    };
    let ops: [Vec<Opening>; 4] = [
        vec![
            Opening {
                x0: 1.7,
                x1: 3.3,
                y0: 0.0,
                y1: 2.6,
                door: true,
                open: false,
            },
            belfry,
        ],
        vec![belfry],
        vec![belfry],
        vec![belfry],
    ];
    let mut tower = Parts::new();
    walls_box(
        &mut tower,
        Surface::Ashlar,
        0.0,
        tw,
        tw,
        th,
        0.6,
        &ops,
        false,
        9,
    );
    tower.on(Surface::Ashlar).cuboid(
        v(-tw * 0.5 - 0.1, -1.0, -tw * 0.5 - 0.1),
        v(tw * 0.5 + 0.1, 0.4, tw * 0.5 + 0.1),
        0.9,
    );
    tower.on(Surface::Ashlar).cuboid(
        v(-tw * 0.5 - 0.2, th, -tw * 0.5 - 0.2),
        v(tw * 0.5 + 0.2, th + 0.3, tw * 0.5 + 0.2),
        0.9,
    );
    // An octagonal slate spire, flared at the foot.
    let spire = [
        [tw * 0.5 + 0.35, th + 0.3],
        [tw * 0.5 - 0.1, th + 1.0],
        [tw * 0.32, th + 4.0],
        [tw * 0.16, th + 9.5],
        [0.08, th + 15.0],
        [0.0, th + 16.0],
    ];
    let mut s = MeshBuilder::new();
    s.revolve(Vec3::ZERO, &spire, 8, 0.8);
    let mut sp = Parts::new();
    sp.0.insert(Surface::Slate, s);
    tower.place(&sp, Quat::from_rotation_y(FRAC_PI_2 * 0.5), Vec3::ZERO);
    out.place(&tower, Quat::IDENTITY, v(0.0, 0.0, tz));
    out
}

/// A mill house: a stone-based house of the town kit (v1.40: a hipped roof with a deep eave, a
/// canted bay, a chimney and walls that pillow, as the houses of the town have) with its wheel
/// mount on the +x side. Returns the house and the position of the wheel axle relative to its
/// origin.
#[must_use]
pub fn mill_house() -> (Parts, Vec3) {
    use super::town::{RoofShape, TownSpec, townhouse};
    let mut spec = TownSpec::from_seed(77, 9.0, 7.0, 2);
    spec.roof = RoofShape::Hip;
    spec.gable_front = false;
    spec.stone_ground = true;
    spec.roofing = Surface::Tile;
    spec.pitch = 0.95;
    spec.eave = 0.8;
    spec.jetty = 0.0;
    spec.skew = 0.0;
    spec.wing = None;
    spec.shed = false;
    spec.turret = None;
    spec.balcony = false;
    spec.oriel = None;
    spec.bay = Some(-1.2);
    spec.dormers = 1;
    spec.chimney = Some(-2.5);
    spec.sign = false;
    spec.flower_boxes = false;
    spec.bulge = 0.12 * super::town::CROOKED;
    (townhouse(&spec).0, v(spec.width * 0.5 + 0.9, 1.6, 0.0))
}

/// A water wheel of `radius` and `width` whose axle runs along Z through the origin: two rims of
/// beams, spokes, paddles and a hub. Rotate it about Z to turn it.
#[must_use]
pub fn waterwheel(radius: f32, width: f32, paddles: u32) -> Parts {
    let mut out = Parts::new();
    let n = paddles.max(6);
    let t = out.on(Surface::Timber);
    let hw = width * 0.5;
    for i in 0..n {
        let a0 = std::f32::consts::TAU * i as f32 / n as f32;
        let a1 = std::f32::consts::TAU * (i + 1) as f32 / n as f32;
        let p = |a: f32, r: f32, z: f32| v(r * a.cos(), r * a.sin(), z);
        for z in [-hw, hw] {
            t.beam(p(a0, radius, z), p(a1, radius, z), 0.12, 0.2, Vec3::Z, 0.6);
            t.beam(p(a0, 0.0, z), p(a0, radius, z), 0.1, 0.16, Vec3::Z, 0.6);
        }
        // A paddle between the rims, set on the rim and leaning with the rotation.
        let mid = a0 + (a1 - a0) * 0.5;
        let c = p(mid, radius - 0.05, 0.0);
        let tangent = v(-mid.sin(), mid.cos(), 0.0);
        let radial = v(mid.cos(), mid.sin(), 0.0);
        t.beam(
            c - radial * 0.25 - tangent * 0.02,
            c + radial * 0.12 + tangent * 0.2,
            0.05,
            width,
            Vec3::Z,
            0.6,
        );
    }
    let mut hub = MeshBuilder::new();
    hub.revolve(
        Vec3::ZERO,
        &[
            [0.0, -hw - 0.3],
            [0.18, -hw - 0.3],
            [0.18, hw + 0.3],
            [0.0, hw + 0.3],
        ],
        20,
        0.5,
    );
    out.on(Surface::Iron)
        .append(&hub, Quat::from_rotation_x(FRAC_PI_2), Vec3::ZERO);
    out
}

/// A stone bridge over a gap of `span` metres (x) with an arch under it, `width` across (z), the
/// deck at `y = deck` and the abutments reaching down to `y = -depth`.
#[must_use]
pub fn bridge(span: f32, width: f32, deck: f32, depth: f32) -> Parts {
    let mut out = Parts::new();
    let n = 24;
    let (z0, z1) = (-width * 0.5, width * 0.5);
    let ends = 1.2;
    let half = span * 0.5;
    let rise = deck - 0.5;
    let bottom = |x: f32| {
        let t = (x / half).clamp(-1.0, 1.0);
        if t.abs() >= 1.0 {
            -depth
        } else {
            (rise * (1.0 - t * t).sqrt()).max(-depth)
        }
    };
    let total = half + ends;
    let s = out.on(Surface::Stone);
    for i in 0..n {
        let xa = -total + 2.0 * total * i as f32 / n as f32;
        let xb = -total + 2.0 * total * (i + 1) as f32 / n as f32;
        let (ba, bb) = (bottom(xa), bottom(xb));
        s.quad(
            [
                v(xa, ba, z1),
                v(xb, bb, z1),
                v(xb, deck, z1),
                v(xa, deck, z1),
            ],
            1.0,
        );
        s.quad(
            [
                v(xb, bb, z0),
                v(xa, ba, z0),
                v(xa, deck, z0),
                v(xb, deck, z0),
            ],
            1.0,
        );
        s.quad(
            [v(xa, ba, z0), v(xb, bb, z0), v(xb, bb, z1), v(xa, ba, z1)],
            1.0,
        );
    }
    out.on(Surface::Paving).quad(
        [
            v(-total, deck + 0.01, z1),
            v(total, deck + 0.01, z1),
            v(total, deck + 0.01, z0),
            v(-total, deck + 0.01, z0),
        ],
        1.2,
    );
    let s = out.on(Surface::Stone);
    for z in [z0, z1 - 0.35] {
        s.cuboid(v(-total, deck, z), v(total, deck + 0.75, z + 0.35), 0.9);
        s.cuboid(
            v(-total, deck + 0.75, z - 0.04),
            v(total, deck + 0.85, z + 0.39),
            0.9,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(x0: f32, x1: f32, y0: f32, y1: f32) -> Opening {
        Opening {
            x0,
            x1,
            y0,
            y1,
            door: false,
            open: false,
        }
    }

    /// The tower's wall (ADR-0160): cells that share whole edges (a T-junction cracks by a pixel as
    /// the camera moves), a uv that runs on across them, and no face at the panel's ends (it would
    /// fight the next panel's outer face).
    #[test]
    fn wall_cells_share_whole_edges_run_the_uv_on_and_leave_the_ends_open() {
        let mut m = MeshBuilder::new();
        let ops = [open(1.9, 3.1, 16.8, 18.8), open(0.5, 1.2, 3.0, 4.0)];
        wall_cells(&mut m, 5.0, 21.0, 0.6, &ops);
        // The front quads as (x0, x1, y0, y1).
        let mut fronts = Vec::new();
        for q in m.vertices.chunks(4) {
            let n = q[0].normal;
            assert!(
                !(n[0].abs() > 0.9 && (q[0].position[0] < 1e-4 || q[0].position[0] > 5.0 - 1e-4)),
                "a face on the panel's end"
            );
            if n[2] > 0.9 {
                let xs = q.iter().map(|p| p.position[0]);
                let ys = q.iter().map(|p| p.position[1]);
                fronts.push((
                    xs.clone().fold(f32::MAX, f32::min),
                    xs.fold(f32::MIN, f32::max),
                    ys.clone().fold(f32::MAX, f32::min),
                    ys.fold(f32::MIN, f32::max),
                ));
                for p in q {
                    let (u, v) = (p.position[0] / 1.2, -p.position[1] / 1.2);
                    assert!((p.uv[0] - u).abs() < 1e-5 && (p.uv[1] - v).abs() < 1e-5);
                }
            }
        }
        let overlap = |a0: f32, a1: f32, b0: f32, b1: f32| a1.min(b1) - a0.max(b0) > 1e-4;
        for a in &fronts {
            for b in &fronts {
                // A vertical edge shared along a line: the neighbours' spans are the same.
                if (a.1 - b.0).abs() < 1e-4 && overlap(a.2, a.3, b.2, b.3) {
                    assert!(
                        (a.2 - b.2).abs() < 1e-4 && (a.3 - b.3).abs() < 1e-4,
                        "{a:?} {b:?}"
                    );
                }
                if (a.3 - b.2).abs() < 1e-4 && overlap(a.0, a.1, b.0, b.1) {
                    assert!(
                        (a.0 - b.0).abs() < 1e-4 && (a.1 - b.1).abs() < 1e-4,
                        "{a:?} {b:?}"
                    );
                }
            }
        }
        // Nothing is drawn inside an opening.
        for f in &fronts {
            let c = (0.5 * (f.0 + f.1), 0.5 * (f.2 + f.3));
            assert!(
                !ops.iter()
                    .any(|o| c.0 > o.x0 && c.0 < o.x1 && c.1 > o.y0 && c.1 < o.y1)
            );
        }
        assert!(fronts.len() > 8);
    }
}
