//! Doors (R3, R14, R35): oak boards with ledges behind, strap hinges and a handle from
//! [`metal::door_hardware`], a timber or stone surround with depth, a worn threshold stone and a
//! step. A wide carriage door has two leaves.
//!
//! Local frame: origin at the middle of the bottom edge of the clear opening at threshold level,
//! +Z out of the wall. The wall must cut [`door_hole`] (the opening plus the step below it).

use std::f32::consts::PI;

use engine_sdk::{Quat, Vec3};

use crate::kit::metal::{self, HardwareKind};
use crate::kit::{Parts, Surface, hash01};

use super::common::{arc_circle, arched_poly, block, tile_of, v, wood};
use super::interior::interior;
use super::{DoorSpec, Rect};

/// How far behind the wall face the leaf stands (the reveal, R6 and R14).
pub const LEAF_Z: f32 = -0.14;
/// Height of the step below the threshold: the street is this far below the opening's bottom edge.
pub const STEP: f32 = 0.18;

/// The shape of a door's head.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Head {
    /// A flat lintel.
    Flat,
    /// A segmental arch rising this much over the springing line (the leaf stays rectangular, the
    /// gap above it is a boarded fanlight).
    Segment(f32),
    /// A round arch (semicircle) over the whole width.
    Round,
}

/// How a door looks, apart from its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoorStyle {
    /// Shape of the head.
    pub head: Head,
    /// Stone surround (jamb stones, lintel or voussoirs, date stone) instead of an oak one.
    pub stone: bool,
    /// Hardware set of the leaf.
    pub hardware: HardwareKind,
}

impl DoorStyle {
    /// The style a door of `spec` has by default.
    #[must_use]
    pub fn from_spec(spec: &DoorSpec) -> Self {
        let wide = spec.rect.w > 1.5;
        Self {
            head: if wide { Head::Round } else { Head::Flat },
            stone: wide || hash01(spec.seed, 51) < 0.4,
            hardware: match (hash01(spec.seed, 52) * 3.0) as u32 {
                0 => HardwareKind::Ring,
                1 => HardwareKind::Latch,
                _ => HardwareKind::Knocker,
            },
        }
    }
}

fn rise(rect: Rect, head: Head) -> f32 {
    match head {
        Head::Flat => 0.0,
        Head::Segment(r) => r,
        Head::Round => rect.w * 0.5,
    }
}

/// The outline of the hole the wall must cut for the door, in the door's frame: the opening, its
/// head and the step below it.
#[must_use]
pub fn door_hole(rect: Rect, head: Head) -> Vec<[f32; 2]> {
    let hw = rect.w * 0.5;
    arched_poly(-hw, hw, -STEP, rect.h, rise(rect, head), 16)
}

/// A door of `spec` in its default style.
#[must_use]
pub fn door(spec: &DoorSpec) -> Parts {
    door_styled(spec, &DoorStyle::from_spec(spec))
}

/// The leaf of a single door alone, with its hardware (what R3 measures).
#[must_use]
pub fn door_leaf(spec: &DoorSpec) -> Parts {
    let mut p = Parts::new();
    let style = DoorStyle::from_spec(spec);
    leaf(&mut p, spec, &style, spec.rect.w - 0.01, 0.0, 0.0);
    p
}

/// A door of `spec` in `style`.
#[must_use]
pub fn door_styled(spec: &DoorSpec, style: &DoorStyle) -> Parts {
    let Rect { w, h } = spec.rect;
    let hw = w * 0.5;
    let mut p = Parts::new();
    let key = spec.seed.wrapping_mul(104_729);
    let rise = rise(spec.rect, style.head);
    // The leaf or leaves.
    if w > 1.5 {
        for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
            let mut l = Parts::new();
            leaf(&mut l, spec, style, w * 0.5 - 0.005, s, 0.0);
            let ang = if spec.open { 1.35 * -s } else { 0.0 };
            let (hinge, rot) = (v(s * hw, 0.0, 0.0), Quat::from_rotation_y(ang));
            p.place(&l, rot, hinge + v(0.0, 0.0, 0.0));
            let _ = i;
        }
    } else {
        let mut l = Parts::new();
        leaf(&mut l, spec, style, w - 0.01, -1.0, 0.0);
        if spec.open {
            // Hinged on the left, swung into the house.
            p.place(&l, Quat::from_rotation_y(1.3), v(-hw, 0.0, 0.0));
        } else {
            p.place_at(&l, v(-hw, 0.0, 0.0));
        }
    }
    if spec.open {
        p.place_at(&interior(w, h, spec.seed, false), Vec3::ZERO);
    } else {
        // Dark backing behind the boards, so a gap between two of them shows wood and not sky.
        p.on(Surface::Timber).quad(
            [
                v(-hw, 0.0, LEAF_Z - 0.0215),
                v(hw, 0.0, LEAF_Z - 0.0215),
                v(hw, h, LEAF_Z - 0.0215),
                v(-hw, h, LEAF_Z - 0.0215),
            ],
            1.0,
        );
    }
    // The arched head over a rectangular leaf: boarded fanlight.
    if rise > 0.02 {
        let (cx, cy, r, a0) = arc_circle(-hw, hw, h, rise);
        let n = 16;
        let m = p.on(Surface::Plank);
        let pt = |k: u32| {
            let a = a0 + (PI - 2.0 * a0) * k as f32 / n as f32;
            v(cx + r * a.cos(), cy + r * a.sin(), LEAF_Z)
        };
        if !spec.open {
            for k in 0..n {
                m.tri([pt(0), pt(k), pt(k + 1)], tile_of(Surface::Plank));
            }
            // Re-wind: the fan above runs right to left over the top, which is counter-clockwise.
        }
    }
    surround(&mut p, w, h, rise, style, key);
    threshold(&mut p, w, key);
    p
}

/// One leaf of a door: boards, ledges behind, hardware. `side` is -1 for a leaf hinged on the left
/// (it spans x >= 0 from its hinge), 1 for one hinged on the right; the leaf is built with its
/// hinge edge at x = 0.
fn leaf(p: &mut Parts, spec: &DoorSpec, style: &DoorStyle, width: f32, side: f32, _a: f32) {
    let h = spec.rect.h;
    let dir = if side > 0.0 { -1.0 } else { 1.0 };
    let n = ((width / 0.2).round() as u32)
        .max(spec.boards.max(4) * u32::from(width < 1.5))
        .max(4);
    let n = if width < 1.5 {
        n.max(spec.boards.max(4))
    } else {
        n
    };
    let bw = width / n as f32;
    let (y0, y1) = (0.015, 0.015 + h);
    // Boards: grain along the length, each with its own crop of the plank tile.
    for i in 0..n {
        let x = dir * (bw * (i as f32 + 0.5));
        wood(
            p,
            Surface::Plank,
            v(x, y0, LEAF_Z),
            v(x, y1, LEAF_Z),
            bw - 0.004,
            0.04,
            Vec3::Z,
            spec.seed.wrapping_mul(31).wrapping_add(i),
        );
    }
    // Three ledges across the back (R14), seen at the gap.
    for (k, f) in [0.12, 0.5, 0.88].into_iter().enumerate() {
        let y = y0 + h * f;
        wood(
            p,
            Surface::Timber,
            // 1.2 cm in from both edges: the ends share no plane with the boards' or the straps'.
            v(dir * 0.012, y, LEAF_Z - 0.055),
            v(dir * (width - 0.012), y, LEAF_Z - 0.055),
            0.07,
            0.14,
            Vec3::Y,
            spec.seed.wrapping_add(200 + k as u32),
        );
    }
    if width < 1.5 {
        // Strap hinges, handle and keyhole plate for the 1 x 2.1 m leaf.
        let hw = metal::door_hardware(style.hardware);
        // The hardware leaf spans +x from its hinge edge; mirror by rotating for a right hinge.
        if dir > 0.0 {
            p.place_at(&hw, v(0.0, y0, LEAF_Z + 0.02));
        } else {
            p.place(&hw, Quat::from_rotation_y(PI), v(0.0, y0, LEAF_Z - 0.02));
        }
    } else {
        // A carriage or gate leaf: three iron straps across, studded.
        for f in [0.18, 0.5, 0.82] {
            let y = y0 + h * f;
            let x0 = dir * 0.02;
            let x1 = dir * (width - 0.04);
            p.on(Surface::Iron).cuboid(
                v(x0.min(x1), y - 0.05, LEAF_Z + 0.04),
                v(x0.max(x1), y + 0.05, LEAF_Z + 0.055),
                0.5,
            );
            let k = ((width / 0.22) as u32).max(3);
            for j in 0..k {
                let x = dir * (0.1 + (width - 0.2) * j as f32 / (k - 1) as f32);
                metal::rivet(p.on(Surface::Iron), v(x, y, LEAF_Z + 0.055), Vec3::Z, 0.016);
            }
        }
    }
}

/// The frame round the opening: oak (jambs and lintel 0.1 x 0.08 proud) or stone (alternate
/// long and short jamb stones and a lintel or voussoirs), standing 3 cm proud of the wall.
fn surround(p: &mut Parts, w: f32, h: f32, rise: f32, style: &DoorStyle, key: u32) {
    let hw = w * 0.5;
    if style.stone {
        let sw = 0.17;
        let n = ((h / 0.33).round() as u32).max(3);
        for s in [-1.0f32, 1.0] {
            for j in 0..n {
                let (y0, y1) = (
                    h * j as f32 / n as f32 + 0.004,
                    h * (j + 1) as f32 / n as f32 - 0.004,
                );
                let ext = if j % 2 == 0 { 0.0 } else { 0.1 };
                let (xa, xb) = if s < 0.0 {
                    (-hw - sw - ext, -hw - 0.003)
                } else {
                    (hw + 0.003, hw + sw + ext)
                };
                block(
                    p,
                    Surface::Quoin,
                    v(xa, y0, -0.14),
                    v(xb, y1, 0.04),
                    key + j * 2 + u32::from(s > 0.0),
                );
            }
        }
        if rise < 0.02 {
            block(
                p,
                Surface::Quoin,
                v(-hw - 0.25, h, -0.14),
                v(hw + 0.25, h + 0.26, 0.04),
                key + 77,
            );
        } else {
            voussoirs(p, w, h, rise, key);
        }
        // A date stone above the head.
        let top = h + rise + 0.3;
        block(
            p,
            Surface::Quoin,
            v(-0.17, top, -0.02),
            v(0.17, top + 0.24, 0.04),
            key + 78,
        );
    } else {
        for s in [-1.0f32, 1.0] {
            let x = s * (hw + 0.053);
            wood(
                p,
                Surface::Timber,
                v(x, 0.0, 0.0),
                v(x, h, 0.0),
                0.1,
                0.1,
                Vec3::Z,
                key + s.to_bits(),
            );
        }
        wood(
            p,
            Surface::Timber,
            v(-hw - 0.1, h + 0.07, 0.0),
            v(hw + 0.1, h + 0.07, 0.0),
            0.1,
            0.14,
            Vec3::Y,
            key + 5,
        );
    }
}

/// A ring of wedge stones (each its own block) round an arched head.
fn voussoirs(p: &mut Parts, w: f32, h: f32, rise: f32, key: u32) {
    let hw = w * 0.5;
    let (cx, cy, r, a0) = arc_circle(-hw, hw, h, rise);
    let n = 9;
    let band = 0.2;
    let at = |a: f32, rr: f32| [cx + rr * a.cos(), cy + rr * a.sin()];
    for k in 0..n {
        let a = |t: u32| PI - a0 - (PI - 2.0 * a0) * t as f32 / n as f32;
        let (u0, u1) = (a(k), a(k + 1));
        // Counter-clockwise: inner at u0, inner at u1 (going right), outer at u1, outer at u0.
        let prof = [at(u0, r), at(u1, r), at(u1, r + band), at(u0, r + band)];
        let m = p.on(Surface::Quoin);
        let from = m.vertices.len();
        m.extrude(&prof, -0.14, 0.04, tile_of(Surface::Quoin));
        super::common::shift_uv(m, from, hash01(key, 600 + k), hash01(key, 700 + k));
    }
}

/// A worn threshold stone dished 2 cm in the middle, with a step in front of it.
fn threshold(p: &mut Parts, w: f32, key: u32) {
    let hw = w * 0.5;
    dished(p, (-hw - 0.05, hw + 0.05), (-0.14, 0.45), STEP, key);
}

/// A stone slab from `-lower` up to y = 0 over `x` by `z`, its top dished by 2 cm.
fn dished(p: &mut Parts, x: (f32, f32), z: (f32, f32), lower: f32, key: u32) {
    let m = p.on(Surface::Quoin);
    let from = m.vertices.len();
    let (xm, zm) = ((x.0 + x.1) * 0.5, (z.0 + z.1) * 0.5);
    let (y0, tile) = (-lower, tile_of(Surface::Quoin));
    // Four sides.
    let q = |a: Vec3, b: Vec3| [Vec3::new(a.x, y0, a.z), Vec3::new(b.x, y0, b.z), b, a];
    for (a, b) in [
        (v(x.0, 0.0, z.1), v(x.1, 0.0, z.1)),
        (v(x.1, 0.0, z.1), v(x.1, 0.0, z.0)),
        (v(x.1, 0.0, z.0), v(x.0, 0.0, z.0)),
        (v(x.0, 0.0, z.0), v(x.0, 0.0, z.1)),
    ] {
        m.quad(q(a, b), tile);
    }
    // Top: 2 x 2 cells, the middle vertex 2 cm lower.
    let ht = |xx: f32, zz: f32| {
        if (xx - xm).abs() < 1e-4 && (zz - zm).abs() < 1e-4 {
            -0.02
        } else {
            0.0
        }
    };
    let xs = [x.0, xm, x.1];
    let zs = [z.0, zm, z.1];
    for i in 0..2 {
        for j in 0..2 {
            let pt = |a: usize, b: usize| v(xs[a], ht(xs[a], zs[b]), zs[b]);
            // Counter-clockwise seen from above: (x0, z1), (x1, z1), (x1, z0), (x0, z0).
            let c = [pt(i, j + 1), pt(i + 1, j + 1), pt(i + 1, j), pt(i, j)];
            let n = (c[1] - c[0]).cross(c[3] - c[0]).normalize_or_zero();
            let uv = c.map(|q| [q.x / tile, -q.z / tile]);
            m.quad_uv(c, if n == Vec3::ZERO { Vec3::Y } else { n }, uv);
        }
    }
    super::common::shift_uv(m, from, hash01(key, 800), hash01(key, 801));
}
