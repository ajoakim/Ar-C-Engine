//! Small helpers shared by the facade builders: texture tiles from the section F table, wood
//! members whose grain runs along them (R16) and whose texture window is random (R17), stone blocks
//! that carry a crop of their own tile (R9), and polygons of an opening.

use std::f32::consts::PI;

use engine_sdk::Vec3;

use crate::kit::{MeshBuilder, Parts, Surface, hash01};
use crate::texgen::street::class_of;

pub(crate) const fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Thickness of every wall: the plaster layer plus the core behind it.
pub(crate) const WALL_T: f32 = 0.30;
/// Thickness of the plaster layer, the step at the edge of a lost patch (R18: 2 to 4 cm).
pub(crate) const PLASTER_T: f32 = 0.035;

/// Metres one texture tile of `s` covers (section F), 1.0 for a surface without a class.
pub(crate) fn tile_of(s: Surface) -> f32 {
    class_of(s).map_or(1.0, |c| c.spec().tile_m)
}

/// Shift the texture coordinates of every vertex of `m` from vertex `from` on.
pub(crate) fn shift_uv(m: &mut MeshBuilder, from: usize, du: f32, dv: f32) {
    for q in &mut m.vertices[from..] {
        q.uv[0] += du;
        q.uv[1] += dv;
    }
}

/// A square-section member from `a` to `b` of `w` across `up` and `d` deep, with its grain along its
/// length and a random window of the texture (R16, R17).
#[allow(clippy::too_many_arguments)]
pub(crate) fn wood(
    parts: &mut Parts,
    s: Surface,
    a: Vec3,
    b: Vec3,
    w: f32,
    d: f32,
    up: Vec3,
    key: u32,
) {
    let m = parts.on(s);
    let from = m.vertices.len();
    m.beam(a, b, w, d, up, tile_of(s));
    shift_uv(m, from, hash01(key, 1), hash01(key, 2));
}

/// A box of `s` from `lo` to `hi` showing its own crop of the tile (R9, R19).
pub(crate) fn block(parts: &mut Parts, s: Surface, lo: Vec3, hi: Vec3, key: u32) {
    let m = parts.on(s);
    let from = m.vertices.len();
    m.cuboid(lo, hi, tile_of(s));
    shift_uv(m, from, hash01(key, 3), hash01(key, 4));
}

/// A counter-clockwise rectangle outline.
pub(crate) fn rect_poly(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// A counter-clockwise outline of a door or window with a rectangular body and a round (`rise` =
/// half the width), segmental (`rise` lower) or flat (`rise` 0) head: the body is `x0..x1` from
/// `y0`, the head springs at `spring`.
pub(crate) fn arched_poly(
    x0: f32,
    x1: f32,
    y0: f32,
    spring: f32,
    rise: f32,
    n: u32,
) -> Vec<[f32; 2]> {
    let mut p = vec![[x0, y0], [x1, y0], [x1, spring]];
    if rise > 0.01 {
        let half = (x1 - x0) * 0.5;
        // The circle through the two springs and the crown.
        let r = (half * half + rise * rise) / (2.0 * rise);
        let (cx, cy) = ((x0 + x1) * 0.5, spring + rise - r);
        let a0 = ((spring - cy) / r).clamp(-1.0, 1.0).asin();
        for i in 1..n {
            let a = a0 + (PI - 2.0 * a0) * i as f32 / n as f32;
            p.push([cx + r * a.cos(), cy + r * a.sin()]);
        }
    }
    p.push([x0, spring]);
    p
}

/// Centre `(cx, cy)`, radius and the angle of the right spring of the circular arc over `x0..x1`
/// that springs at `spring` and rises `rise` at the crown.
pub(crate) fn arc_circle(x0: f32, x1: f32, spring: f32, rise: f32) -> (f32, f32, f32, f32) {
    let half = (x1 - x0) * 0.5;
    let r = (half * half + rise * rise) / (2.0 * rise);
    let (cx, cy) = ((x0 + x1) * 0.5, spring + rise - r);
    let a0 = ((spring - cy) / r).clamp(-1.0, 1.0).asin();
    (cx, cy, r, a0)
}

/// Whether `(x, y)` lies inside the polygon.
pub(crate) fn inside(poly: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

/// Bounding box `(x0, y0, x1, y1)` of a polygon.
pub(crate) fn bbox(poly: &[[f32; 2]]) -> (f32, f32, f32, f32) {
    poly.iter()
        .fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| {
            (b.0.min(p[0]), b.1.min(p[1]), b.2.max(p[0]), b.3.max(p[1]))
        })
}

/// The x intervals where the horizontal line at `y` is inside the polygon.
pub(crate) fn scan(poly: &[[f32; 2]], y: f32) -> Vec<(f32, f32)> {
    let mut xs = Vec::new();
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > y) != (b[1] > y) {
            xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
        }
    }
    xs.sort_by(f32::total_cmp);
    xs.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).collect()
}

/// The signed area of a polygon (positive counter-clockwise).
pub(crate) fn area(poly: &[[f32; 2]]) -> f32 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f32>()
        * 0.5
}

/// A prism along x from `x0` to `x1` whose cross section is `profile` as `(z, y)` points: the
/// sills, copings and cornices of the facade. Any winding; the section must be convex.
pub(crate) fn prism_x(m: &mut MeshBuilder, profile: &[[f32; 2]], x0: f32, x1: f32, tile: f32) {
    // Seen from +x looking along -x, right is -z and up is +y.
    let seen: Vec<[f32; 2]> = profile.iter().map(|p| [-p[0], p[1]]).collect();
    let pts: Vec<[f32; 2]> = if area(&seen) >= 0.0 {
        profile.to_vec()
    } else {
        profile.iter().rev().copied().collect()
    };
    let ring = |x: f32| -> Vec<Vec3> { pts.iter().map(|p| v(x, p[1], p[0])).collect() };
    m.loft(&[ring(x0), ring(x1)], true, tile);
}
