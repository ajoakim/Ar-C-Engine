//! A small mesh builder for procedural buildings and props (Phase 90, ADR-0105): flat quads with
//! world-scale UVs, boxes, beams, extruded convex profiles, solids of revolution, sweeps, tubes,
//! lofts and plates with holes.
//!
//! Every face gets its own vertices so normals are exact and UVs run in metres divided by the tile
//! size (a texture repeats every `tile` metres whatever the size of the face). Winding is
//! counter-clockwise seen from outside, as the lit path culls back faces.

use engine_sdk::{Quat, Vec3, VertexPosNormalUv};

use crate::import::ImportedMesh;

/// Triangles and vertices under construction.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshBuilder {
    /// Vertices.
    pub vertices: Vec<VertexPosNormalUv>,
    /// Triangle-list indices.
    pub indices: Vec<u32>,
}

impl MeshBuilder {
    /// An empty builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether nothing was added.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Triangles so far.
    #[must_use]
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// A planar quad `a b c d` (counter-clockwise from the front: `b` is to the right of `a`, `d`
    /// above it). UV is metres along `a->b` and `a->d` over `tile`.
    pub fn quad(&mut self, p: [Vec3; 4], tile: f32) {
        let (ab, ad) = (p[1] - p[0], p[3] - p[0]);
        let n = ab.cross(ad).normalize_or_zero();
        let (u_axis, v_axis) = (ab.normalize_or_zero(), ad.normalize_or_zero());
        let uv = p.map(|q| {
            let d = q - p[0];
            [d.dot(u_axis) / tile, -d.dot(v_axis) / tile]
        });
        self.quad_uv(p, n, uv);
    }

    /// A quad with explicit normal and UVs.
    pub fn quad_uv(&mut self, p: [Vec3; 4], n: Vec3, uv: [[f32; 2]; 4]) {
        if n.length_squared() < 0.5 {
            return; // a collapsed face (zero area) draws nothing
        }
        let base = self.vertices.len() as u32;
        for k in 0..4 {
            self.vertices.push(VertexPosNormalUv {
                position: p[k].to_array(),
                normal: n.to_array(),
                uv: uv[k],
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// A single triangle `a b c` (counter-clockwise from the front).
    pub fn tri(&mut self, p: [Vec3; 3], tile: f32) {
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        let u_axis = (p[1] - p[0]).normalize_or_zero();
        let v_axis = n.cross(u_axis);
        let base = self.vertices.len() as u32;
        for q in p {
            let d = q - p[0];
            self.vertices.push(VertexPosNormalUv {
                position: q.to_array(),
                normal: n.to_array(),
                uv: [d.dot(u_axis) / tile, -d.dot(v_axis) / tile],
            });
        }
        self.indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    /// A box whose UVs are its position over `tile` projected along each face's normal, so boxes that
    /// stand side by side (the steps of a stair) show one unbroken stretch of the texture.
    pub fn cuboid_anchored(&mut self, min: Vec3, max: Vec3, tile: f32) {
        let from = self.vertices.len();
        self.cuboid(min, max, tile);
        for v in &mut self.vertices[from..] {
            let (p, n) = (v.position, v.normal);
            v.uv = if n[0].abs() > 0.5 {
                [-p[2] * n[0].signum() / tile, -p[1] / tile]
            } else if n[2].abs() > 0.5 {
                [p[0] * n[2].signum() / tile, -p[1] / tile]
            } else {
                [p[0] / tile, p[2] / tile]
            };
        }
    }

    /// An axis-aligned box from `min` to `max`.
    pub fn cuboid(&mut self, min: Vec3, max: Vec3, tile: f32) {
        let (a, b) = (min, max);
        let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
        // +Z, -Z, +X, -X, +Y, -Y faces, each counter-clockwise from outside.
        self.quad(
            [
                v(a.x, a.y, b.z),
                v(b.x, a.y, b.z),
                v(b.x, b.y, b.z),
                v(a.x, b.y, b.z),
            ],
            tile,
        );
        self.quad(
            [
                v(b.x, a.y, a.z),
                v(a.x, a.y, a.z),
                v(a.x, b.y, a.z),
                v(b.x, b.y, a.z),
            ],
            tile,
        );
        self.quad(
            [
                v(b.x, a.y, b.z),
                v(b.x, a.y, a.z),
                v(b.x, b.y, a.z),
                v(b.x, b.y, b.z),
            ],
            tile,
        );
        self.quad(
            [
                v(a.x, a.y, a.z),
                v(a.x, a.y, b.z),
                v(a.x, b.y, b.z),
                v(a.x, b.y, a.z),
            ],
            tile,
        );
        self.quad(
            [
                v(a.x, b.y, b.z),
                v(b.x, b.y, b.z),
                v(b.x, b.y, a.z),
                v(a.x, b.y, a.z),
            ],
            tile,
        );
        self.quad(
            [
                v(a.x, a.y, a.z),
                v(b.x, a.y, a.z),
                v(b.x, a.y, b.z),
                v(a.x, a.y, b.z),
            ],
            tile,
        );
    }

    /// A square-section beam of side `w` and `d` from `a` to `b` (`w` is the width across `up`).
    pub fn beam(&mut self, a: Vec3, b: Vec3, w: f32, d: f32, up: Vec3, tile: f32) {
        let axis = (b - a).normalize_or_zero();
        let side = axis.cross(up).normalize_or_zero();
        let up = side.cross(axis).normalize_or_zero();
        let (s, u) = (side * (w * 0.5), up * (d * 0.5));
        let c = |p: Vec3, sx: f32, sy: f32| p + s * sx + u * sy;
        let corners = |p: Vec3| {
            [
                c(p, -1.0, -1.0),
                c(p, 1.0, -1.0),
                c(p, 1.0, 1.0),
                c(p, -1.0, 1.0),
            ]
        };
        let (ca, cb) = (corners(a), corners(b));
        for k in 0..4 {
            let n = (k + 1) % 4;
            self.quad([ca[k], cb[k], cb[n], ca[n]], tile);
        }
        // End caps.
        self.quad([ca[0], ca[1], ca[2], ca[3]], tile);
        self.quad([cb[3], cb[2], cb[1], cb[0]], tile);
    }

    /// Extrude a convex profile in the (x, y) plane, given counter-clockwise, along z from `z0`
    /// to `z1` (`z1 > z0`), with end caps.
    pub fn extrude(&mut self, profile: &[[f32; 2]], z0: f32, z1: f32, tile: f32) {
        let n = profile.len();
        for k in 0..n {
            let (p, q) = (profile[k], profile[(k + 1) % n]);
            self.quad(
                [
                    Vec3::new(p[0], p[1], z0),
                    Vec3::new(q[0], q[1], z0),
                    Vec3::new(q[0], q[1], z1),
                    Vec3::new(p[0], p[1], z1),
                ],
                tile,
            );
        }
        let at = |k: usize, z: f32| Vec3::new(profile[k][0], profile[k][1], z);
        for k in 1..n - 1 {
            for t in [
                [at(0, z1), at(k, z1), at(k + 1, z1)],
                [at(0, z0), at(k + 1, z0), at(k, z0)],
            ] {
                let before = self.vertices.len();
                self.tri(t, tile);
                // Planar over the profile, not over the triangle's first edge, so the caps of
                // neighbouring wedges (voussoirs) keep one texture direction, no bowtie seam.
                for q in &mut self.vertices[before..] {
                    q.uv = [q.position[0] / tile, -q.position[1] / tile];
                }
            }
        }
    }

    /// A solid of revolution about +Y through `origin`: `profile` is `(radius, height)` pairs from
    /// the bottom to the top, `segments` around, smooth normals, UV `u` around and `v` along the
    /// profile in metres over `tile`. A zero radius at an end closes it.
    pub fn revolve(&mut self, origin: Vec3, profile: &[[f32; 2]], segments: u32, tile: f32) {
        let segments = segments.max(3);
        let rows = profile.len();
        let mut along = vec![0.0f32; rows];
        for k in 1..rows {
            let d = [
                profile[k][0] - profile[k - 1][0],
                profile[k][1] - profile[k - 1][1],
            ];
            along[k] = along[k - 1] + (d[0] * d[0] + d[1] * d[1]).sqrt();
        }
        let base = self.vertices.len() as u32;
        for k in 0..rows {
            // Normal of the profile at this row: perpendicular to the neighbouring segment(s).
            let (a, b) = (profile[k.saturating_sub(1)], profile[(k + 1).min(rows - 1)]);
            let (tr, ty) = (b[0] - a[0], b[1] - a[1]);
            let len = (tr * tr + ty * ty).sqrt().max(1e-6);
            let (nr, ny) = (ty / len, -tr / len);
            for s in 0..=segments {
                let ang = std::f32::consts::TAU * s as f32 / segments as f32;
                let (sn, cs) = ang.sin_cos();
                let r = profile[k][0];
                self.vertices.push(VertexPosNormalUv {
                    position: (origin + Vec3::new(r * cs, profile[k][1], r * sn)).to_array(),
                    normal: [nr * cs, ny, nr * sn],
                    uv: [
                        std::f32::consts::TAU * profile[0][0].max(r).max(0.05) * s as f32
                            / segments as f32
                            / tile,
                        -along[k] / tile,
                    ],
                });
            }
        }
        let stride = segments + 1;
        for k in 0..rows as u32 - 1 {
            for s in 0..segments {
                let a = base + k * stride + s;
                let (b, c, d) = (a + 1, a + stride, a + stride + 1);
                self.indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
    }

    /// A flat disc facing +Y (or -Y when `down`) of `radius` at `origin`.
    pub fn disc(&mut self, origin: Vec3, radius: f32, segments: u32, down: bool, tile: f32) {
        let segments = segments.max(3);
        let n = if down { -Vec3::Y } else { Vec3::Y };
        let base = self.vertices.len() as u32;
        self.vertices.push(VertexPosNormalUv {
            position: origin.to_array(),
            normal: n.to_array(),
            uv: [0.0, 0.0],
        });
        for s in 0..segments {
            let a = std::f32::consts::TAU * s as f32 / segments as f32;
            self.vertices.push(VertexPosNormalUv {
                position: (origin + Vec3::new(a.cos(), 0.0, a.sin()) * radius).to_array(),
                normal: n.to_array(),
                uv: [radius * a.cos() / tile, radius * a.sin() / tile],
            });
        }
        for s in 0..segments {
            let (b, c) = (base + 1 + s, base + 1 + (s + 1) % segments);
            if down {
                self.indices.extend_from_slice(&[base, b, c]);
            } else {
                self.indices.extend_from_slice(&[base, c, b]);
            }
        }
    }

    /// Sweep a convex `profile` (pairs `(side, up)`, counter-clockwise seen from the end of the
    /// path) along `path`, with end caps and flat faces: a beam, rail or moulding that follows a
    /// curve. The frame is parallel-transported along the path (no twist); the first `up` is +Y
    /// (or +Z for a vertical start). UVs are metres over `tile` on every face.
    pub fn sweep(&mut self, path: &[Vec3], profile: &[[f32; 2]], tile: f32) {
        let rings: Vec<Vec<Vec3>> = frames(path)
            .iter()
            .zip(path)
            .map(|((side, up, _), p)| {
                profile
                    .iter()
                    .map(|q| *p + *side * q[0] + *up * q[1])
                    .collect()
            })
            .collect();
        self.loft(&rings, true, tile);
    }

    /// Join `rings` (equal point counts, each counter-clockwise seen from the next ring) with flat
    /// quads. With `caps` the first and last ring are closed by a fan, so they must be convex.
    /// Rings may differ in size and shape: a tapered post, a frustum, a morph between two profiles.
    pub fn loft(&mut self, rings: &[Vec<Vec3>], caps: bool, tile: f32) {
        let n = rings.first().map_or(0, Vec::len);
        if n < 3 || rings.len() < 2 || rings.iter().any(|r| r.len() != n) {
            return;
        }
        for pair in rings.windows(2) {
            for k in 0..n {
                let j = (k + 1) % n;
                self.quad([pair[0][k], pair[0][j], pair[1][j], pair[1][k]], tile);
            }
        }
        if caps {
            let (first, last) = (&rings[0], &rings[rings.len() - 1]);
            for k in 1..n - 1 {
                self.tri([last[0], last[k], last[k + 1]], tile);
                self.tri([first[0], first[k + 1], first[k]], tile);
            }
        }
    }

    /// A round tube of radius `r` with `sides` around along `path`, smooth normals and flat end
    /// caps: stems, canes, pipes and chains. UV `u` runs round the tube and `v` along it, in
    /// metres over `tile`.
    pub fn tube(&mut self, path: &[Vec3], r: f32, sides: u32, tile: f32) {
        let sides = sides.max(3);
        let fr = frames(path);
        let base = self.vertices.len() as u32;
        let mut along = 0.0;
        for (i, (side, up, _)) in fr.iter().enumerate() {
            if i > 0 {
                along += (path[i] - path[i - 1]).length();
            }
            for s in 0..=sides {
                let a = std::f32::consts::TAU * s as f32 / sides as f32;
                let n = *side * a.cos() + *up * a.sin();
                self.vertices.push(VertexPosNormalUv {
                    position: (path[i] + n * r).to_array(),
                    normal: n.to_array(),
                    uv: [
                        std::f32::consts::TAU * r * s as f32 / sides as f32 / tile,
                        -along / tile,
                    ],
                });
            }
        }
        let stride = sides + 1;
        for i in 0..fr.len() as u32 - 1 {
            for s in 0..sides {
                let a = base + i * stride + s;
                let (b, c, d) = (a + 1, a + stride, a + stride + 1);
                self.indices.extend_from_slice(&[a, b, d, a, d, c]);
            }
        }
        for (end, sign) in [(0, -1.0), (fr.len() - 1, 1.0)] {
            let (side, up, _) = fr[end];
            let ring = |s: u32| {
                let a = std::f32::consts::TAU * s as f32 / sides as f32;
                path[end] + (side * a.cos() + up * a.sin()) * r
            };
            for s in 0..sides {
                let (p, q) = (ring(s), ring(s + 1));
                if sign > 0.0 {
                    self.tri([path[end], p, q], tile);
                } else {
                    self.tri([path[end], q, p], tile);
                }
            }
        }
    }

    /// A flat plate of `outline` (counter-clockwise in the (x, y) plane) with `holes` cut through
    /// it, from z = 0 to z = `depth`: front and back faces, the outer sides, and the reveals of the
    /// holes facing into them. No boolean operation: the faces are triangulated around the holes.
    /// UVs are the (x, y) position in metres over `tile`. Holes may not touch each other or the
    /// outline; either winding is accepted.
    pub fn extrude_with_holes(
        &mut self,
        outline: &[[f32; 2]],
        holes: &[Vec<[f32; 2]>],
        depth: f32,
        tile: f32,
    ) {
        let outline = oriented(outline, true);
        let holes: Vec<Vec<[f32; 2]>> = holes.iter().map(|h| oriented(h, false)).collect();
        for tri in triangulate(&outline, &holes) {
            self.cap(tri, depth, true, tile);
            self.cap(tri, 0.0, false, tile);
        }
        for ring in std::iter::once(&outline).chain(holes.iter()) {
            for k in 0..ring.len() {
                let (p, q) = (ring[k], ring[(k + 1) % ring.len()]);
                self.quad(
                    [
                        Vec3::new(p[0], p[1], 0.0),
                        Vec3::new(q[0], q[1], 0.0),
                        Vec3::new(q[0], q[1], depth),
                        Vec3::new(p[0], p[1], depth),
                    ],
                    tile,
                );
            }
        }
    }

    /// A pocket in a solid face at z = `z_front`: the reveals of `hole` facing into it from the
    /// front down to z = `z_front - depth`, and a back plate facing +Z (a niche, a recessed panel,
    /// the floor of a lost patch of plaster). Pair it with the layer in front, which has the same
    /// hole through [`MeshBuilder::extrude_with_holes`].
    pub fn recess(&mut self, hole: &[[f32; 2]], z_front: f32, depth: f32, tile: f32) {
        let hole = oriented(hole, true);
        let z0 = z_front - depth;
        for tri in triangulate(&hole, &[]) {
            self.cap(tri, z0, true, tile);
        }
        for k in 0..hole.len() {
            let (p, q) = (hole[k], hole[(k + 1) % hole.len()]);
            self.quad(
                [
                    Vec3::new(q[0], q[1], z0),
                    Vec3::new(p[0], p[1], z0),
                    Vec3::new(p[0], p[1], z_front),
                    Vec3::new(q[0], q[1], z_front),
                ],
                tile,
            );
        }
    }

    /// One triangle of a planar face at height `z`, facing +Z (`front`) or -Z, with planar UVs.
    fn cap(&mut self, tri: [[f32; 2]; 3], z: f32, front: bool, tile: f32) {
        let n = if front { Vec3::Z } else { -Vec3::Z };
        let base = self.vertices.len() as u32;
        for p in tri {
            self.vertices.push(VertexPosNormalUv {
                position: [p[0], p[1], z],
                normal: n.to_array(),
                uv: [p[0] / tile, -p[1] / tile],
            });
        }
        if front {
            self.indices.extend_from_slice(&[base, base + 1, base + 2]);
        } else {
            self.indices.extend_from_slice(&[base, base + 2, base + 1]);
        }
    }
    /// Append `other` rotated by `rotation` and moved by `at`.
    pub fn append(&mut self, other: &MeshBuilder, rotation: Quat, at: Vec3) {
        let base = self.vertices.len() as u32;
        for v in &other.vertices {
            self.vertices.push(VertexPosNormalUv {
                position: (rotation * Vec3::from(v.position) + at).to_array(),
                normal: (rotation * Vec3::from(v.normal)).to_array(),
                uv: v.uv,
            });
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Append `other` moved by `at`.
    pub fn append_at(&mut self, other: &MeshBuilder, at: Vec3) {
        self.append(other, Quat::IDENTITY, at);
    }

    /// Lowest and highest point (`min`, `max`) of the vertices.
    #[must_use]
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for v in &self.vertices {
            lo = lo.min(Vec3::from(v.position));
            hi = hi.max(Vec3::from(v.position));
        }
        (lo, hi)
    }

    /// The finished mesh.
    #[must_use]
    pub fn finish(self) -> ImportedMesh {
        ImportedMesh {
            vertices: self.vertices,
            indices: self.indices,
            material: None,
            tangents: None,
        }
    }
}

/// Parallel-transported frames `(side, up, tangent)` at every point of `path`, right-handed with
/// `side x up = tangent`. Repeated points reuse the previous tangent.
fn frames(path: &[Vec3]) -> Vec<(Vec3, Vec3, Vec3)> {
    let mut out: Vec<(Vec3, Vec3, Vec3)> = Vec::with_capacity(path.len());
    let mut t = Vec3::Z;
    for i in 0..path.len() {
        let (a, b) = (path[i.saturating_sub(1)], path[(i + 1).min(path.len() - 1)]);
        t = (b - a).try_normalize().unwrap_or(t);
        let up = match out.last() {
            Some(prev) => prev.1,
            None if t.y.abs() < 0.99 => Vec3::Y,
            None => Vec3::Z,
        };
        let up = (up - t * up.dot(t)).normalize_or_zero();
        out.push((up.cross(t), up, t));
    }
    out
}

/// `poly` wound counter-clockwise (`ccw`) or clockwise.
fn oriented(poly: &[[f32; 2]], ccw: bool) -> Vec<[f32; 2]> {
    let mut v = poly.to_vec();
    if (signed_area(&v) > 0.0) != ccw {
        v.reverse();
    }
    v
}

fn signed_area(p: &[[f32; 2]]) -> f32 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f32>()
        * 0.5
}

fn cross2(o: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether segments `ab` and `cd` cross properly (not at a shared endpoint).
fn crosses(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> bool {
    if a == c || a == d || b == c || b == d {
        return false;
    }
    let (d1, d2) = (cross2(a, b, c), cross2(a, b, d));
    let (d3, d4) = (cross2(c, d, a), cross2(c, d, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Even-odd point in polygon.
fn inside(poly: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut c = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// Triangles (counter-clockwise) covering `outline` (counter-clockwise) minus `holes`
/// (clockwise): each hole is joined to the outline by a bridge to the nearest vertex it can see,
/// then the weakly simple polygon is ear-clipped. Quadratic, for outlines of a few dozen points.
fn triangulate(outline: &[[f32; 2]], holes: &[Vec<[f32; 2]>]) -> Vec<[[f32; 2]; 3]> {
    let mut ring = outline.to_vec();
    let mut order: Vec<&Vec<[f32; 2]>> = holes.iter().filter(|h| h.len() >= 3).collect();
    let max_x = |h: &Vec<[f32; 2]>| h.iter().fold(f32::MIN, |m, p| m.max(p[0]));
    order.sort_by(|a, b| max_x(b).total_cmp(&max_x(a)));
    for (n, hole) in order.iter().enumerate() {
        let m = (0..hole.len())
            .max_by(|&i, &j| hole[i][0].total_cmp(&hole[j][0]))
            .unwrap_or(0);
        let others = || order[n..].iter().map(|h| h.as_slice());
        let blocked = |p: [f32; 2], q: [f32; 2]| {
            let hit = |poly: &[[f32; 2]]| {
                (0..poly.len()).any(|i| crosses(p, q, poly[i], poly[(i + 1) % poly.len()]))
            };
            hit(&ring) || others().any(hit)
        };
        let mut cand: Vec<usize> = (0..ring.len()).collect();
        let d2 = |i: usize| {
            let (dx, dy) = (ring[i][0] - hole[m][0], ring[i][1] - hole[m][1]);
            dx * dx + dy * dy
        };
        cand.sort_by(|&a, &b| d2(a).total_cmp(&d2(b)));
        let mid = |i: usize| {
            [
                (ring[i][0] + hole[m][0]) * 0.5,
                (ring[i][1] + hole[m][1]) * 0.5,
            ]
        };
        let Some(&pi) = cand
            .iter()
            .find(|&&i| !blocked(ring[i], hole[m]) && inside(&ring, mid(i)))
        else {
            continue; // a hole that sees nothing (it touches the outline) is left out
        };
        let mut merged = ring[..=pi].to_vec();
        merged.extend((0..=hole.len()).map(|k| hole[(m + k) % hole.len()]));
        merged.extend_from_slice(&ring[pi..]);
        ring = merged;
    }
    ear_clip(ring)
}

fn ear_clip(mut ring: Vec<[f32; 2]>) -> Vec<[[f32; 2]; 3]> {
    let mut out = Vec::new();
    while ring.len() > 3 {
        let n = ring.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            if cross2(a, b, c) <= 1e-9 {
                return false;
            }
            // No other vertex inside or on the ear (corners and their duplicates excepted).
            !ring.iter().any(|&p| {
                p != a
                    && p != b
                    && p != c
                    && cross2(a, b, p) >= -1e-7
                    && cross2(b, c, p) >= -1e-7
                    && cross2(c, a, p) >= -1e-7
            })
        });
        let i = match ear {
            Some(i) => i,
            // A vertex on a straight run or a sliver: drop it (it carries no area).
            None => match (0..n)
                .find(|&i| cross2(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]).abs() <= 1e-9)
            {
                Some(i) => {
                    ring.remove(i);
                    continue;
                }
                None => break,
            },
        };
        out.push([ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]]);
        ring.remove(i);
    }
    if ring.len() == 3 && cross2(ring[0], ring[1], ring[2]) > 1e-9 {
        out.push([ring[0], ring[1], ring[2]]);
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;

    fn outward_share(m: &MeshBuilder, centre: Vec3) -> f32 {
        let (mut out, mut all) = (0, 0);
        for t in m.indices.chunks(3) {
            let p: Vec<Vec3> = t
                .iter()
                .map(|&i| Vec3::from(m.vertices[i as usize].position))
                .collect();
            let g = (p[1] - p[0]).cross(p[2] - p[0]);
            if g.length_squared() > 1e-12 {
                all += 1;
                out += i32::from(g.dot(p[0] - centre) > 0.0);
            }
        }
        out as f32 / all as f32
    }

    #[test]
    fn cuboid_faces_outward_with_unit_normals() {
        let mut m = MeshBuilder::new();
        m.cuboid(Vec3::new(-1.0, 0.0, -2.0), Vec3::new(1.0, 3.0, 2.0), 1.0);
        assert_eq!((m.vertices.len(), m.triangles()), (24, 12));
        assert_eq!(outward_share(&m, Vec3::new(0.0, 1.5, 0.0)), 1.0);
        for t in m.indices.chunks(3) {
            let v = &m.vertices[t[0] as usize];
            let p: Vec<Vec3> = t
                .iter()
                .map(|&i| Vec3::from(m.vertices[i as usize].position))
                .collect();
            let g = (p[1] - p[0]).cross(p[2] - p[0]).normalize();
            assert!(g.dot(Vec3::from(v.normal)) > 0.999);
        }
    }

    #[test]
    fn beam_extrusion_and_revolution_face_outward() {
        let mut b = MeshBuilder::new();
        // A cube-shaped beam so that the midpoint is inside every face's half space.
        b.beam(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            1.0,
            1.0,
            Vec3::Z,
            1.0,
        );
        assert_eq!(outward_share(&b, Vec3::new(0.5, 0.5, 0.0)), 1.0);
        let mut e = MeshBuilder::new();
        e.extrude(&[[-1.0, 0.0], [1.0, 0.0], [0.0, 1.0]], -1.0, 1.0, 1.0);
        assert_eq!(outward_share(&e, Vec3::new(0.0, 0.3, 0.0)), 1.0);
        let mut r = MeshBuilder::new();
        r.revolve(
            Vec3::ZERO,
            &[[0.0, 0.0], [0.5, 0.0], [0.6, 0.5], [0.4, 1.0], [0.0, 1.0]],
            12,
            1.0,
        );
        assert_eq!(outward_share(&r, Vec3::new(0.0, 0.5, 0.0)), 1.0);
    }

    #[test]
    fn append_moves_and_turns() {
        let mut a = MeshBuilder::new();
        a.cuboid(Vec3::ZERO, Vec3::ONE, 1.0);
        let mut b = MeshBuilder::new();
        b.append(
            &a,
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::new(10.0, 0.0, 0.0),
        );
        let (lo, hi) = b.bounds();
        assert!(
            (lo.x - 10.0).abs() < 1e-5 && (hi.x - 11.0).abs() < 1e-5 && (lo.z + 1.0).abs() < 1e-5
        );
        assert_eq!(b.indices.len(), a.indices.len());
    }

    fn area_of(m: &MeshBuilder, pick: impl Fn(Vec3, Vec3) -> bool) -> f32 {
        m.indices
            .chunks(3)
            .filter_map(|t| {
                let p: Vec<Vec3> = t
                    .iter()
                    .map(|&i| Vec3::from(m.vertices[i as usize].position))
                    .collect();
                let g = (p[1] - p[0]).cross(p[2] - p[0]);
                pick(p[0], g.normalize_or_zero()).then(|| g.length() * 0.5)
            })
            .sum()
    }

    /// Every undirected edge of the mesh (by position) is shared by exactly two triangles.
    fn watertight(m: &MeshBuilder) -> bool {
        let key = |i: u32| {
            m.vertices[i as usize]
                .position
                .map(|c| (c * 1e4).round() as i64)
        };
        let mut edges = std::collections::HashMap::new();
        for t in m.indices.chunks(3) {
            for k in 0..3 {
                let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        edges.values().all(|&n| n == 2)
    }

    #[test]
    fn a_straight_sweep_is_a_closed_outward_beam() {
        let sq = [[-0.1, -0.1], [0.1, -0.1], [0.1, 0.1], [-0.1, 0.1]];
        let mut m = MeshBuilder::new();
        m.sweep(
            &[
                Vec3::ZERO,
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
            ],
            &sq,
            1.0,
        );
        assert_eq!(m.triangles(), 2 * 4 * 2 + 4);
        assert_eq!(outward_share(&m, Vec3::new(1.0, 0.0, 0.0)), 1.0);
        let (lo, hi) = m.bounds();
        assert!((hi - lo - Vec3::new(2.0, 0.2, 0.2)).abs().max_element() < 1e-5);
        assert!(watertight(&m));
    }

    #[test]
    fn a_bent_sweep_keeps_its_frame_untwisted() {
        // A quarter circle in the horizontal plane: the profile's up stays +Y at every ring.
        let path: Vec<Vec3> = (0..=16)
            .map(|k| {
                let a = std::f32::consts::FRAC_PI_2 * k as f32 / 16.0;
                Vec3::new(a.sin() * 3.0, 0.0, 3.0 - a.cos() * 3.0)
            })
            .collect();
        let mut m = MeshBuilder::new();
        m.sweep(
            &path,
            &[[-0.1, 0.0], [0.1, 0.0], [0.1, 0.3], [-0.1, 0.3]],
            1.0,
        );
        assert!(
            m.vertices
                .iter()
                .all(|v| v.position[1] > -1e-4 && v.position[1] < 0.3 + 1e-4)
        );
        assert!(watertight(&m));
        // A path that starts vertical still gets a frame.
        let mut v = MeshBuilder::new();
        v.sweep(
            &[Vec3::ZERO, Vec3::Y, Vec3::new(0.0, 2.0, 0.5)],
            &[[-0.1, -0.1], [0.1, -0.1], [0.0, 0.1]],
            1.0,
        );
        assert!(
            v.triangles() > 0
                && v.vertices
                    .iter()
                    .all(|x| Vec3::from(x.position).is_finite())
        );
    }

    #[test]
    fn a_tube_keeps_its_radius_and_has_radial_unit_normals() {
        let mut m = MeshBuilder::new();
        m.tube(
            &[
                Vec3::ZERO,
                Vec3::new(0.0, 0.0, 1.0),
                Vec3::new(0.0, 0.0, 2.5),
            ],
            0.03,
            8,
            1.0,
        );
        assert_eq!(m.triangles(), 2 * 8 * 2 + 2 * 8);
        for v in &m.vertices {
            let p = Vec3::from(v.position);
            let n = Vec3::from(v.normal);
            assert!(((p.x * p.x + p.y * p.y).sqrt() - 0.03).abs() < 1e-5 || n.z.abs() == 1.0);
            assert!((n.length() - 1.0).abs() < 1e-5);
        }
        assert_eq!(outward_share(&m, Vec3::new(0.0, 0.0, 1.25)), 1.0);
        // Bent path: every ring vertex stays one radius from its path point.
        let path = [
            Vec3::ZERO,
            Vec3::new(0.0, 0.5, 0.5),
            Vec3::new(0.5, 1.0, 0.5),
        ];
        let mut b = MeshBuilder::new();
        b.tube(&path, 0.05, 12, 1.0);
        for (k, ring) in b.vertices[..3 * 13].chunks(13).enumerate() {
            assert!(
                ring.iter()
                    .all(|v| (Vec3::from(v.position).distance(path[k]) - 0.05).abs() < 1e-5)
            );
        }
    }

    #[test]
    fn a_loft_joins_rings_of_different_size() {
        let ring = |r: f32, y: f32| -> Vec<Vec3> {
            (0..12)
                .map(|k| {
                    let a = std::f32::consts::TAU * k as f32 / 12.0;
                    Vec3::new(r * a.sin(), y, r * a.cos())
                })
                .collect()
        };
        let mut m = MeshBuilder::new();
        m.loft(&[ring(1.0, 0.0), ring(0.5, 1.0)], true, 1.0);
        assert_eq!(m.triangles(), 12 * 2 + 2 * 10);
        assert_eq!(outward_share(&m, Vec3::new(0.0, 0.5, 0.0)), 1.0);
        assert!(watertight(&m));
        let mut bad = MeshBuilder::new();
        bad.loft(&[ring(1.0, 0.0), ring(0.5, 1.0)[..6].to_vec()], false, 1.0);
        assert!(bad.is_empty(), "rings of different length draw nothing");
    }

    #[test]
    fn a_plate_with_holes_is_watertight_and_the_holes_are_empty() {
        let outline = [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]];
        // A window (clockwise on purpose), a door, and a ragged patch of 16 points.
        let window = vec![[1.0, 1.5], [1.0, 2.5], [1.8, 2.5], [1.8, 1.5]];
        let door = vec![[2.5, 0.0 + 0.1], [3.4, 0.1], [3.4, 2.2], [2.5, 2.2]];
        let ragged: Vec<[f32; 2]> = (0..16)
            .map(|k| {
                let a = std::f32::consts::TAU * k as f32 / 16.0;
                let r = 0.3 + 0.08 * ((k * 7) % 5) as f32 / 4.0;
                [1.2 + r * a.cos(), 0.7 + r * a.sin()]
            })
            .collect();
        let holes = [window.clone(), door.clone(), ragged.clone()];
        let mut m = MeshBuilder::new();
        m.extrude_with_holes(&outline, &holes, 0.04, 1.0);
        assert!(watertight(&m), "a closed shell");
        let front = |_p: Vec3, n: Vec3| n.z > 0.99;
        let want = 12.0 - holes.iter().map(|h| signed_area(h).abs()).sum::<f32>();
        assert!(
            (area_of(&m, front) - want).abs() < 1e-3,
            "{} vs {want}",
            area_of(&m, front)
        );
        // Faces of the front cap never cover a point inside a hole.
        let covers = |q: [f32; 2]| {
            m.indices.chunks(3).any(|t| {
                let p: Vec<[f32; 2]> = t
                    .iter()
                    .map(|&i| {
                        let v = m.vertices[i as usize].position;
                        [v[0], v[1]]
                    })
                    .collect();
                m.vertices[t[0] as usize].normal[2] > 0.99
                    && cross2(p[0], p[1], q) > 0.0
                    && cross2(p[1], p[2], q) > 0.0
                    && cross2(p[2], p[0], q) > 0.0
            })
        };
        assert!(!covers([1.4, 2.0]) && !covers([3.0, 1.0]) && !covers([1.2, 0.7]));
        assert!(covers([0.5, 0.5]) && covers([2.2, 2.8]));
        // The reveals face into the holes: the window's left jamb looks along +x.
        let jamb = m.indices.chunks(3).any(|t| {
            let v = &m.vertices[t[0] as usize];
            v.normal[0] > 0.99 && (v.position[0] - 1.0).abs() < 1e-5 && v.position[1] > 1.4
        });
        assert!(jamb);
    }

    #[test]
    fn anchored_boxes_side_by_side_share_one_texture_on_their_common_face() {
        let (mut m, tile) = (MeshBuilder::new(), 1.5);
        m.cuboid_anchored(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.3), tile);
        m.cuboid_anchored(Vec3::new(0.0, 0.0, 0.3), Vec3::new(1.0, 2.0, 0.6), tile);
        // On the +x face, the uv of a position is the same whichever box it belongs to.
        let uv_at = |z: f32, y: f32| -> Vec<[f32; 2]> {
            m.vertices
                .iter()
                .filter(|v| {
                    v.normal[0] > 0.99
                        && (v.position[2] - z).abs() < 1e-6
                        && (v.position[1] - y).abs() < 1e-6
                })
                .map(|v| v.uv)
                .collect()
        };
        let seam = uv_at(0.3, 0.0);
        assert_eq!(seam.len(), 2);
        assert_eq!(seam[0], seam[1]);
    }

    #[test]
    fn a_recess_is_a_pocket_with_a_back_plate() {
        let hole = [[0.0, 0.0], [0.5, 0.0], [0.5, 0.4], [0.0, 0.4]];
        let mut m = MeshBuilder::new();
        m.recess(&hole, 0.0, 0.03, 1.0);
        let back = area_of(&m, |p, n| n.z > 0.99 && (p.z + 0.03).abs() < 1e-6);
        assert!((back - 0.2).abs() < 1e-5);
        // Reveals look into the pocket: from each side face the centre is in front of it.
        let c = Vec3::new(0.25, 0.2, -0.015);
        for t in m.indices.chunks(3) {
            let v = &m.vertices[t[0] as usize];
            if v.normal[2].abs() < 0.5 {
                assert!(Vec3::from(v.normal).dot(c - Vec3::from(v.position)) > 0.0);
            }
        }
    }
}
