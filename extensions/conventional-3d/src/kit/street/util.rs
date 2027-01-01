//! Shared helpers of the WP5 builders: grain-aware boxes, convex prisms with their own texture
//! window, lathes with honest UVs (cylinder, developed cone, planar ring) and small noise.
//!
//! Texture rule (R16): every UV is metres over the class tile on both axes, and on wood `u` runs
//! along the grain (the length of the board), so nothing here stretches.

use std::f32::consts::TAU;

use engine_sdk::{Vec3, VertexPosNormalUv};

use super::super::{MeshBuilder, Surface, hash01};
use crate::texgen::street::class_of;

pub(super) fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The tile (metres per texture repeat) of a surface's texture class, 1 m when it has none.
pub(super) fn tile(s: Surface) -> f32 {
    class_of(s).map_or(1.0, |c| c.spec().tile_m)
}

/// Add `(du, dv)` to the UVs of every vertex from `from` on: gives a stone or a board its own
/// window of the texture (R9, R17, R19).
pub(super) fn shift_uv(m: &mut MeshBuilder, from: usize, du: f32, dv: f32) {
    for q in &mut m.vertices[from..] {
        q.uv[0] += du;
        q.uv[1] += dv;
    }
}

/// A box whose grain (texture `u`) runs along its longest axis on every face, with the board's own
/// random window of the tile (`phase` hashes it). Faces are counter-clockwise from outside.
pub(super) fn wood_box(m: &mut MeshBuilder, min: Vec3, max: Vec3, tile: f32, phase: (f32, f32)) {
    let e = max - min;
    let grain = if e.x >= e.y && e.x >= e.z {
        0
    } else if e.y >= e.z {
        1
    } else {
        2
    };
    let (lo, hi) = (min.to_array(), max.to_array());
    for n in 0..3usize {
        let (p, q) = ((n + 1) % 3, (n + 2) % 3);
        // u along the grain axis when the face has it, else along the face's longer axis.
        let (ua, va) = if p == grain || (q != grain && e[p] >= e[q]) {
            (p, q)
        } else {
            (q, p)
        };
        for hi_side in [true, false] {
            let mut pts = [Vec3::ZERO; 4];
            let corners = [
                (lo[p], lo[q]),
                (hi[p], lo[q]),
                (hi[p], hi[q]),
                (lo[p], hi[q]),
            ];
            for (k, c) in corners.iter().enumerate() {
                let mut a = [0.0f32; 3];
                a[n] = if hi_side { hi[n] } else { lo[n] };
                a[p] = c.0;
                a[q] = c.1;
                pts[k] = Vec3::from(a);
            }
            let mut normal = [0.0f32; 3];
            normal[n] = if hi_side { 1.0 } else { -1.0 };
            if !hi_side {
                pts.reverse();
            }
            let uv = pts.map(|pt| {
                let a = pt.to_array();
                [a[ua] / tile + phase.0, a[va] / tile + phase.1]
            });
            m.quad_uv(pts, Vec3::from(normal), uv);
        }
    }
}

/// A prism of the convex counter-clockwise polygon `poly` (x, y) from `z0` to `z1`, with planar
/// UVs in metres over `tile` on every face (the polygon faces and the sides alike).
pub(super) fn prism(m: &mut MeshBuilder, poly: &[[f32; 2]], z0: f32, z1: f32, tile: f32) {
    prism_with(m, poly, z0, z1, tile, false, None);
}

/// Like [`prism`], but the side faces run their texture `u` along the extrusion (z): courses of
/// stone or tile that follow the length of a wall, a coping or a roof.
pub(super) fn prism_along(m: &mut MeshBuilder, poly: &[[f32; 2]], z0: f32, z1: f32, tile: f32) {
    prism_with(m, poly, z0, z1, tile, true, None);
}

/// Added to the `u` of a face whose texture window jumps from panel to panel (a whole number of
/// tiles, so it changes nothing where the mesh is drawn as it is): an application that lays the
/// stone in world space itself recovers the jump with `panel_phase` and keeps it.
const UV_PHASED: f32 = 64.0;

/// The texture-window jump (0.05 to 0.95 of a tile) carried by the `u` of a vertex of a face made
/// by [`prism_along_varied`] at local `x` along a wall of `tile` metres per texture, or 0 for any
/// other vertex.
#[must_use]
pub fn panel_phase(u: f32, x: f32, tile: f32) -> f32 {
    if u < UV_PHASED * 0.5 {
        0.0
    } else {
        (u - UV_PHASED - x / tile).rem_euclid(1.0)
    }
}

/// Like [`prism_along`] (a wall along local `z`), but the tall side faces do not repeat the
/// texture: each is cut into bands one tile high at the whole tiles of world height `y0 + y` (where
/// a course of stone ends when the application lays the tile from the world height) and, within a
/// band, into panels of 1.8 to 3 m (never longer than the tile) whose `u` starts at a hashed
/// offset of `seed`. Courses stay level and every UV stays metres over the tile; only the stagger
/// of the stones changes from panel to panel, so no tile and no column of identical stones shows.
pub(super) fn prism_along_varied(
    m: &mut MeshBuilder,
    poly: &[[f32; 2]],
    z0: f32,
    z1: f32,
    tile: f32,
    seed: u32,
    y0: f32,
) {
    prism_with(m, poly, z0, z1, tile, true, Some((seed, y0)));
}

/// One tall side `q` (a at `z0` and `z1`, then b; `e` metres from a to b) as a grid of quads whose
/// texture window jumps at the seams of the bands and panels of [`prism_along_varied`]. The
/// geometry is one grid for all bands, so the seams leave no crack.
fn varied_side(m: &mut MeshBuilder, q: [Vec3; 4], n: Vec3, e: f32, tile: f32, vary: (u32, f32)) {
    let (seed, y0) = vary;
    let (z0, z1) = (q[0].z, q[3].z);
    let (ya, yb) = (q[0].y, q[1].y);
    let band_of = |y: f32| ((y + y0) / tile).floor();
    // The panels of the band `b`: where each starts along z and its window offset.
    let panels = |b: f32| {
        let h = |i: u32| hash01(seed ^ (b as i32 as u32).wrapping_mul(0x9E37_79B1), i);
        let mut out = vec![(z0, 0.05 + 0.9 * h(0))];
        let mut z = z0 + 0.6 + 1.2 * h(1);
        let mut i = 2;
        while z < z1 - 0.9 {
            out.push((z, 0.05 + 0.9 * h(i)));
            z += 1.8 + 1.2 * h(i + 1);
            i += 2;
        }
        out
    };
    // Breaks along the edge (0 at a, 1 at b): every whole tile of world height in between.
    let (lo, hi) = (ya.min(yb), ya.max(yb));
    let mut ts = vec![0.0, 1.0];
    let mut y = (band_of(lo) + 1.0) * tile - y0;
    while y < hi - 1e-3 {
        ts.push((y - ya) / (yb - ya));
        y += tile;
    }
    ts.sort_by(f32::total_cmp);
    let bands: Vec<(f32, Vec<(f32, f32)>)> = ts
        .windows(2)
        .map(|w| {
            let b = band_of(ya + (yb - ya) * 0.5 * (w[0] + w[1]));
            (b, panels(b))
        })
        .collect();
    let mut zs: Vec<f32> = bands.iter().flat_map(|b| b.1.iter().map(|p| p.0)).collect();
    zs.push(z1);
    zs.sort_by(f32::total_cmp);
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let at = |z: f32, t: f32| q[0].lerp(q[1], t) + (q[3] - q[0]) * ((z - z0) / (z1 - z0));
    for (w, (_, panels)) in ts.windows(2).zip(&bands) {
        for c in zs.windows(2) {
            let mid = 0.5 * (c[0] + c[1]);
            let off = panels
                .iter()
                .rev()
                .find(|p| p.0 <= mid)
                .map_or(0.0, |p| p.1);
            let uv = |z: f32, t: f32| [UV_PHASED + z / tile + off, t * e / tile];
            m.quad_uv(
                [
                    at(c[0], w[0]),
                    at(c[0], w[1]),
                    at(c[1], w[1]),
                    at(c[1], w[0]),
                ],
                n,
                [
                    uv(c[0], w[0]),
                    uv(c[0], w[1]),
                    uv(c[1], w[1]),
                    uv(c[1], w[0]),
                ],
            );
        }
    }
}

fn prism_with(
    m: &mut MeshBuilder,
    poly: &[[f32; 2]],
    z0: f32,
    z1: f32,
    tile: f32,
    along: bool,
    vary: Option<(u32, f32)>,
) {
    let n = poly.len();
    // Both caps share one planar frame (x, -y), so a stone's face has one continuous texture.
    let cap = |m: &mut MeshBuilder, k: [usize; 3], z: f32, normal: f32| {
        let base = m.vertices.len() as u32;
        for i in k {
            m.vertices.push(VertexPosNormalUv {
                position: [poly[i][0], poly[i][1], z],
                normal: [0.0, 0.0, normal],
                uv: [poly[i][0] / tile, -poly[i][1] / tile],
            });
        }
        m.indices.extend_from_slice(&[base, base + 1, base + 2]);
    };
    for k in 1..n - 1 {
        cap(m, [0, k, k + 1], z1, 1.0);
        cap(m, [0, k + 1, k], z0, -1.0);
    }
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        let q = [
            v(a[0], a[1], z0),
            v(b[0], b[1], z0),
            v(b[0], b[1], z1),
            v(a[0], a[1], z1),
        ];
        if along {
            // u along the extrusion, v along the polygon edge, both in metres.
            let e = (b[0] - a[0]).hypot(b[1] - a[1]);
            let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
            if let Some((seed, y0)) = vary
                && (b[1] - a[1]).abs() > 0.5
            {
                varied_side(m, q, n, e, tile, (seed.wrapping_add(k as u32), y0));
                continue;
            }
            m.quad_uv(
                q,
                n,
                [
                    [z0 / tile, 0.0],
                    [z0 / tile, e / tile],
                    [z1 / tile, e / tile],
                    [z1 / tile, 0.0],
                ],
            );
        } else {
            m.quad(q, tile);
        }
    }
}

/// A surface of revolution about +Y through the origin. `profile` is (radius, height) from the
/// bottom, `segments` around. Every profile segment gets its own strip with the honest mapping of
/// its slope: planar (x, z) for near-horizontal rings, the developed cone for slopes, metres round
/// and along for near-vertical walls, so grain and courses never shear. `smooth` blends the normals
/// of neighbouring segments that meet at less than 40 degrees. `flutes` cuts that many scallops of
/// depth `.1` (metres) into the radius.
pub(super) fn lathe(
    m: &mut MeshBuilder,
    profile: &[[f32; 2]],
    segments: u32,
    tile: f32,
    smooth: bool,
    flutes: Option<(u32, f32)>,
) {
    let seg_normal = |a: [f32; 2], b: [f32; 2]| {
        let (tr, ty) = (b[0] - a[0], b[1] - a[1]);
        let l = (tr * tr + ty * ty).sqrt().max(1e-9);
        [ty / l, -tr / l]
    };
    let rows = profile.len();
    let normals: Vec<[f32; 2]> = (0..rows - 1)
        .map(|k| seg_normal(profile[k], profile[k + 1]))
        .collect();
    let vertex_normal = |k: usize, end: usize| -> [f32; 2] {
        // end 0: at profile[k], end 1: at profile[k + 1].
        let own = normals[k];
        let other = if end == 0 {
            k.checked_sub(1).map(|i| normals[i])
        } else {
            normals.get(k + 1).copied()
        };
        match other {
            Some(o) if smooth && own[0] * o[0] + own[1] * o[1] > 0.766 => {
                let s = [own[0] + o[0], own[1] + o[1]];
                let l = (s[0] * s[0] + s[1] * s[1]).sqrt().max(1e-9);
                [s[0] / l, s[1] / l]
            }
            _ => own,
        }
    };
    let radius = |r: f32, a: f32| -> f32 {
        match flutes {
            Some((n, d)) if r > d * 3.0 => r - d * (0.5 + 0.5 * (a * n as f32).cos()),
            _ => r,
        }
    };
    for k in 0..rows - 1 {
        let (p0, p1) = (profile[k], profile[k + 1]);
        let len = ((p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2)).sqrt();
        if len < 1e-6 {
            continue;
        }
        // sin of the cone half angle: 1 for a flat ring, 0 for a cylinder.
        let sin_a = ((p1[0] - p0[0]).abs() / len).clamp(0.0, 1.0);
        let base = m.vertices.len() as u32;
        for (end, p) in [p0, p1].into_iter().enumerate() {
            let nrm = vertex_normal(k, end);
            for s in 0..=segments {
                let th = TAU * s as f32 / segments as f32;
                let (sn, cs) = th.sin_cos();
                let r = radius(p[0], th);
                let uv = if sin_a > 0.9 {
                    [p[0] * cs / tile, p[0] * sn / tile]
                } else if sin_a > 0.1 {
                    let rho = p[0] / sin_a;
                    let ang = th * sin_a;
                    [rho * ang.cos() / tile, rho * ang.sin() / tile]
                } else {
                    let r_ref = 0.5 * (p0[0] + p1[0]);
                    let along = if end == 0 { 0.0 } else { len };
                    [
                        th * r_ref / tile,
                        -(p0[1] + (p1[1] - p0[1]) * along / len) / tile,
                    ]
                };
                m.vertices.push(VertexPosNormalUv {
                    position: [r * cs, p[1], r * sn],
                    normal: [nrm[0] * cs, nrm[1], nrm[0] * sn],
                    uv,
                });
            }
        }
        let stride = segments + 1;
        for s in 0..segments {
            let a = base + s;
            let (b, c, d) = (a + 1, a + stride, a + stride + 1);
            m.indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
}

/// Smooth 1D value noise in [0, 1): hashed lattice, cosine blend.
pub(super) fn noise1(seed: u32, x: f32) -> f32 {
    let (i, f) = (x.floor(), x - x.floor());
    let h = |k: f32| hash01(seed, k as i32 as u32);
    let t = 0.5 - 0.5 * (f * std::f32::consts::PI).cos();
    h(i) + (h(i + 1.0) - h(i)) * t
}

/// A quad `p` with UVs `uv` wound so that its front faces along `n`.
pub(super) fn facing_quad(m: &mut MeshBuilder, p: [Vec3; 4], n: Vec3, uv: [[f32; 2]; 4]) {
    let c = (p[1] - p[0]).cross(p[3] - p[0]);
    if c.dot(n) >= 0.0 {
        m.quad_uv(p, n, uv);
    } else {
        m.quad_uv([p[0], p[3], p[2], p[1]], n, [uv[0], uv[3], uv[2], uv[1]]);
    }
}

/// A stone balustrade along +x from `a` to `b` (same y, z): plinth, turned balusters every 0.3 m,
/// a handrail and capped newels at both ends. Every UV is metres over `tile`.
pub(super) fn balustrade(m: &mut MeshBuilder, a: Vec3, b: Vec3, tile: f32) {
    let (h, z) = (0.95, a.z);
    m.cuboid(v(a.x, a.y, z - 0.1), v(b.x, a.y + 0.12, z + 0.1), tile);
    m.cuboid(
        v(a.x, a.y + h - 0.12, z - 0.09),
        v(b.x, a.y + h, z + 0.09),
        tile,
    );
    let hb = h - 0.24;
    let profile = [
        [0.0, 0.0],
        [0.05, 0.0],
        [0.05, 0.1 * hb],
        [0.035, 0.16 * hb],
        [0.06, 0.4 * hb],
        [0.035, 0.7 * hb],
        [0.05, 0.9 * hb],
        [0.05, hb],
        [0.0, hb],
    ];
    let n = ((b.x - a.x) / 0.3).round().max(2.0) as u32;
    let mut one = MeshBuilder::new();
    lathe(&mut one, &profile, 12, tile, true, None);
    for i in 1..n {
        let x = a.x + (b.x - a.x) * i as f32 / n as f32;
        m.append_at(&one, v(x, a.y + 0.12, z));
    }
    for x in [a.x, b.x] {
        m.cuboid(
            v(x - 0.12, a.y, z - 0.12),
            v(x + 0.12, a.y + h + 0.06, z + 0.12),
            tile,
        );
        m.cuboid(
            v(x - 0.15, a.y + h + 0.06, z - 0.15),
            v(x + 0.15, a.y + h + 0.14, z + 0.15),
            tile,
        );
    }
}
