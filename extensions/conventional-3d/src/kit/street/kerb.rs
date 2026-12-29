//! Road edges and paving joins (R35): kerbstones with their own joints and a paved gutter channel
//! along a street, and paving strips whose UVs live in world space so a street runs into a plaza
//! without a seam: same lift, the last row on the plaza's boundary at the same height, the
//! texture continuing, and a skirt below the join against cracks.

use engine_sdk::Vec3;

use super::super::{MeshBuilder, Parts, Surface, hash01};
use super::util::{shift_uv, tile, v};

/// A point and unit direction at arc length `s` along a polyline (x, z).
fn at(points: &[[f32; 2]], s: f32) -> ([f32; 2], [f32; 2]) {
    let mut left = s;
    for w in points.windows(2) {
        let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let l = dx.hypot(dz);
        if l < 1e-6 {
            continue;
        }
        if left <= l {
            let t = left / l;
            return ([w[0][0] + dx * t, w[0][1] + dz * t], [dx / l, dz / l]);
        }
        left -= l;
    }
    let n = points.len();
    let (a, b) = (points[n - 2], points[n - 1]);
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-6);
    (b, [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
}

fn length(points: &[[f32; 2]]) -> f32 {
    points
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// A six-sided block from the eight corners `c` (near face 0..4, far face 4..8, both counter-
/// clockwise seen from outside the block at that end), every face wound outward.
fn block(m: &mut MeshBuilder, c: [Vec3; 8], tile: f32) {
    let centre = c.iter().fold(Vec3::ZERO, |a, p| a + *p) / 8.0;
    let faces = [
        [0, 1, 2, 3],
        [7, 6, 5, 4],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    for f in faces {
        let q = f.map(|i| c[i]);
        let n = (q[1] - q[0]).cross(q[3] - q[0]);
        let mid = (q[0] + q[1] + q[2] + q[3]) * 0.25;
        if n.dot(mid - centre) >= 0.0 {
            m.quad(q, tile);
        } else {
            m.quad([q[0], q[3], q[2], q[1]], tile);
        }
    }
}

/// Kerbs and gutters along both sides of a street: `half_width` is the paved half width between
/// the kerbs' inner faces. Kerbstones are 0.55 to 1.0 m long, 0.16 wide, 0.14 above the paving
/// and sunk 0.2 below it, each with a 4 mm joint and its own window of the stone texture; the
/// gutter channel is 0.22 m of setts dished 2 cm, in world-space UVs.
#[must_use]
pub fn road_edge(
    points: &[[f32; 2]],
    half_width: f32,
    seed: u32,
    lift: f32,
    height: &dyn Fn(f32, f32) -> f32,
) -> Parts {
    road_edge_clear(points, half_width, seed, lift, height, &|_, _| false)
}

/// [`road_edge`] without the kerbstones and gutters that would lie on another street's
/// carriageway: `covered(x, z)` says whether a point is on one (a junction's kerb is then the
/// major street's alone, with no stones across the minor street's mouth or floating in it).
#[must_use]
pub fn road_edge_clear(
    points: &[[f32; 2]],
    half_width: f32,
    seed: u32,
    lift: f32,
    height: &dyn Fn(f32, f32) -> f32,
    covered: &dyn Fn(f32, f32) -> bool,
) -> Parts {
    let mut out = Parts::new();
    let total = length(points);
    let tk = tile(Surface::Kerb);
    let tg = tile(Surface::Gutter);
    for (si, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let norm = |d: [f32; 2]| Vec3::new(-d[1], 0.0, d[0]) * side;
        let ground = |p: [f32; 2], off: f32, d: [f32; 2]| {
            let n = norm(d);
            let (x, z) = (p[0] + n.x * off, p[1] + n.z * off);
            v(x, height(x, z) + lift, z)
        };
        // Kerbstones.
        {
            let m = out.on(Surface::Kerb);
            let (mut s, mut i) = (0.0f32, 0u32);
            while s < total - 0.05 {
                let l = (0.55 + 0.45 * hash01(seed + si as u32, i)).min(total - s);
                let (pa, da) = at(points, s + 0.002);
                let (pb, db) = at(points, s + l - 0.002);
                let (ia, oa) = (half_width, half_width + 0.16);
                let corner = |p: [f32; 2], d: [f32; 2], off: f32, y: f32| {
                    let g = ground(p, off, d);
                    v(g.x, g.y + y, g.z)
                };
                let near = [
                    corner(pa, da, ia, -0.2),
                    corner(pa, da, oa, -0.2),
                    corner(pa, da, oa, 0.14),
                    corner(pa, da, ia, 0.14),
                ];
                let far = [
                    corner(pb, db, ia, -0.2),
                    corner(pb, db, oa, -0.2),
                    corner(pb, db, oa, 0.14),
                    corner(pb, db, ia, 0.14),
                ];
                let mid = ground(
                    at(points, s + l * 0.5).0,
                    half_width + 0.08,
                    at(points, s + l * 0.5).1,
                );
                if covered(mid.x, mid.z) {
                    s += l;
                    i += 1;
                    continue;
                }
                let from = m.vertices.len();
                block(
                    m,
                    [
                        near[0], near[1], near[2], near[3], far[0], far[1], far[2], far[3],
                    ],
                    tk,
                );
                shift_uv(
                    m,
                    from,
                    hash01(seed + 9, i * 2 + si as u32),
                    hash01(seed + 10, i),
                );
                s += l;
                i += 1;
            }
        }
        // The gutter: two sloping strips meeting in a 2 cm channel, every 0.8 m.
        {
            let m = out.on(Surface::Gutter);
            let n = (total / 0.8).ceil().max(1.0) as u32;
            let w = 0.22;
            for k in 0..n {
                let (s0, s1) = (
                    total * k as f32 / n as f32,
                    total * (k + 1) as f32 / n as f32,
                );
                let (pa, da) = at(points, s0 + 0.001);
                let (pb, db) = at(points, s1 - 0.001);
                let (pm, dm) = at(points, (s0 + s1) * 0.5);
                let mid = ground(pm, half_width - 0.1, dm);
                if covered(mid.x, mid.z) {
                    continue;
                }
                let row = |p: [f32; 2], d: [f32; 2]| {
                    let a = ground(p, half_width - w, d);
                    let b = ground(p, half_width - w * 0.5, d);
                    let c = ground(p, half_width, d);
                    [a, v(b.x, b.y - 0.02, b.z), c]
                };
                let (r0, r1) = (row(pa, da), row(pb, db));
                for j in 0..2 {
                    let q = [r0[j], r0[j + 1], r1[j + 1], r1[j]];
                    let mut nrm = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
                    if nrm.y < 0.0 {
                        nrm = -nrm;
                    }
                    let uv = q.map(|p| [p.x / tg, p.z / tg]);
                    super::util::facing_quad(m, q, nrm, uv);
                }
            }
        }
    }
    out
}

/// Where the polyline `points` first enters the rectangle `rect` (min x, min z, max x, max z):
/// the index of the first segment that crosses, the crossing and the boundary it lies on (axis 0
/// is a line x = const, axis 1 a line z = const, with its value).
fn enters(points: &[[f32; 2]], rect: [f32; 4]) -> Option<(usize, [f32; 2], usize, f32)> {
    let inside = |p: [f32; 2]| p[0] > rect[0] && p[0] < rect[2] && p[1] > rect[1] && p[1] < rect[3];
    for (i, w) in points.windows(2).enumerate() {
        if inside(w[0]) {
            return None;
        }
        if inside(w[1]) {
            // The boundary crossed: the first t at which the segment is on or in the rectangle.
            let mut best: Option<(f32, usize, f32)> = None;
            for (axis, val) in [(0, rect[0]), (0, rect[2]), (1, rect[1]), (1, rect[3])] {
                let d = w[1][axis] - w[0][axis];
                if d.abs() < 1e-9 {
                    continue;
                }
                let t = (val - w[0][axis]) / d;
                let other = 1 - axis;
                let o = w[0][other] + (w[1][other] - w[0][other]) * t;
                let (lo, hi) = if other == 0 {
                    (rect[0], rect[2])
                } else {
                    (rect[1], rect[3])
                };
                if (0.0..=1.0).contains(&t)
                    && o >= lo - 1e-4
                    && o <= hi + 1e-4
                    && best.is_none_or(|b| t < b.0)
                {
                    best = Some((t, axis, val));
                }
            }
            let (t, axis, val) = best?;
            let p = [
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
            ];
            return Some((i, p, axis, val));
        }
    }
    None
}

/// A paving strip `width` wide along `points`, draped on `height` plus `lift`, UVs in world metres
/// over `tile` (so it matches any other world-UV paving beside it). If the path runs into the
/// rectangle `plaza` (min x, min z, max x, max z), the strip ends exactly on its boundary: the last
/// row's two corners lie on the boundary line at `height + lift`, as the plaza's own vertices do,
/// and a 12 cm skirt hangs under that edge, both ways round.
#[must_use]
pub fn paving(
    points: &[[f32; 2]],
    width: f32,
    tile: f32,
    lift: f32,
    height: &dyn Fn(f32, f32) -> f32,
    plaza: Option<[f32; 4]>,
) -> MeshBuilder {
    let mut pts = points.to_vec();
    let mut snap: Option<(usize, f32)> = None;
    if let Some((i, p, axis, val)) = plaza.and_then(|r| enters(&pts, r)) {
        pts.truncate(i + 1);
        pts.push(p);
        snap = Some((axis, val));
    }
    let n = pts.len();
    let mut rows: Vec<(Vec3, Vec3)> = Vec::new();
    for (k, p) in pts.iter().enumerate() {
        let (a, b) = (pts[k.saturating_sub(1)], pts[(k + 1).min(n - 1)]);
        let d = Vec3::new(b[0] - a[0], 0.0, b[1] - a[1]).normalize_or_zero();
        let side = Vec3::new(-d.z, 0.0, d.x) * (width * 0.5);
        let corner = |s: f32| {
            let mut c = [p[0] + side.x * s, p[1] + side.z * s];
            if let (true, Some((axis, val))) = (k == n - 1, snap) {
                // Slide along the path direction onto the boundary line.
                let dir = [d.x, d.z];
                if dir[axis].abs() > 1e-4 {
                    let t = (val - c[axis]) / dir[axis];
                    c = [c[0] + dir[0] * t, c[1] + dir[1] * t];
                }
            }
            Vec3::new(c[0], height(c[0], c[1]) + lift, c[1])
        };
        rows.push((corner(-1.0), corner(1.0)));
    }
    let mut m = MeshBuilder::new();
    let uv = |p: Vec3| [p.x / tile, p.z / tile];
    // A strip of two vertices a row is straight across, so over a crowned or hollow slope the ground
    // came up through its middle (a grass patch on the cobbles): sample it every metre across and
    // along instead.
    let col = |(l, r): (Vec3, Vec3), j: usize, nc: usize| {
        let t = j as f32 / nc as f32;
        let (x, z) = (l.x + (r.x - l.x) * t, l.z + (r.z - l.z) * t);
        Vec3::new(x, height(x, z) + lift, z)
    };
    let mut skirt: Vec<Vec3> = Vec::new();
    for w in rows.windows(2) {
        let ((l0, r0), (l1, r1)) = (w[0], w[1]);
        let nc = ((l0.distance(r0).max(l1.distance(r1))) / 1.0)
            .ceil()
            .max(1.0) as usize;
        let na = (((l0 + r0) * 0.5).distance((l1 + r1) * 0.5) / 1.0)
            .ceil()
            .max(1.0) as usize;
        let at = |i: usize, j: usize| {
            let t = i as f32 / na as f32;
            let (a, b) = (l0 + (l1 - l0) * t, r0 + (r1 - r0) * t);
            let mut p = col((a, b), j, nc);
            if i == 0 || i == na {
                // The rows themselves stay on the corners the caller (and the plaza) expects.
                let (e0, e1) = if i == 0 { (l0, r0) } else { (l1, r1) };
                let q = e0 + (e1 - e0) * (j as f32 / nc as f32);
                p.x = q.x;
                p.z = q.z;
                p.y = height(q.x, q.z) + lift;
            }
            p
        };
        for i in 0..na {
            for j in 0..nc {
                let q = [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)];
                super::util::facing_quad(&mut m, q, Vec3::Y, q.map(uv));
            }
        }
        if snap.is_some() && std::ptr::eq(w, &rows[rows.len() - 2..]) {
            skirt = (0..=nc).map(|j| at(na, j)).collect();
        }
    }
    let into = {
        let (a, b) = (rows[rows.len() - 2], rows[rows.len() - 1]);
        let d = (b.0 + b.1) * 0.5 - (a.0 + a.1) * 0.5;
        Vec3::new(d.x, 0.0, d.z).normalize_or_zero() * 0.12
    };
    for pair in skirt.windows(2) {
        let (l, r) = (pair[0], pair[1]);
        // The skirt leans into the plaza, under its paving: the row on the boundary stays the only
        // vertices there, and a crack between the two surfaces shows the skirt, not the ground.
        let (l2, r2) = (l - Vec3::Y * 0.12 + into, r - Vec3::Y * 0.12 + into);
        for flip in [false, true] {
            let q = if flip { [r, l, l2, r2] } else { [l, r, r2, l2] };
            let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
            m.quad_uv(q, n, q.map(uv));
        }
    }
    m
}

/// A plaza rectangle (min x, min z, max x, max z) paved in cells of about `cell` metres, draped on
/// `height` plus `lift` with world-space UVs over `tile`: the partner of [`paving`].
#[must_use]
pub fn plaza_paving(
    rect: [f32; 4],
    cell: f32,
    tile: f32,
    lift: f32,
    height: &dyn Fn(f32, f32) -> f32,
) -> MeshBuilder {
    let nx = ((rect[2] - rect[0]) / cell).ceil().max(1.0) as u32;
    let nz = ((rect[3] - rect[1]) / cell).ceil().max(1.0) as u32;
    let p = |i: u32, j: u32| {
        let x = rect[0] + (rect[2] - rect[0]) * i as f32 / nx as f32;
        let z = rect[1] + (rect[3] - rect[1]) * j as f32 / nz as f32;
        Vec3::new(x, height(x, z) + lift, z)
    };
    let mut m = MeshBuilder::new();
    for j in 0..nz {
        for i in 0..nx {
            let q = [p(i, j), p(i, j + 1), p(i + 1, j + 1), p(i + 1, j)];
            super::util::facing_quad(&mut m, q, Vec3::Y, q.map(|p| [p.x / tile, p.z / tile]));
        }
    }
    m
}
