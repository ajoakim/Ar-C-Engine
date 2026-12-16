//! A small mesh builder for procedural buildings and props (Phase 90, ADR-0105): flat quads with
//! world-scale UVs, boxes, beams, extruded convex profiles and solids of revolution.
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
            self.tri([at(0, z1), at(k, z1), at(k + 1, z1)], tile);
            self.tri([at(0, z0), at(k + 1, z0), at(k, z0)], tile);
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
}
