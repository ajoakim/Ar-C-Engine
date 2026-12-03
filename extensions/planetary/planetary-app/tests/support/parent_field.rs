//! Test-only helper (plan 12-01): the parent mesh as a field over directions. Finds the parent
//! grid triangle a direction falls in and gives the barycentric weights, so a normal (or any
//! per-vertex scalar) of the parent *as drawn* can be read at a child vertex, and the shown
//! value of a child triangle can be compared with it. Shared by `appearance_handover.rs` and the
//! dataset crate's `appearance_handover_colour.rs` through `#[path]`.
#![allow(dead_code)]

use engine_sdk::DVec3;
use planetary_core::{CellMesh, IndexVariant};

/// Planet-space position of mesh vertex `i`.
pub fn abs_pos(m: &CellMesh, i: usize) -> DVec3 {
    let p = m.vertices[i].position;
    DVec3::new(
        m.origin.x + f64::from(p[0]),
        m.origin.y + f64::from(p[1]),
        m.origin.z + f64::from(p[2]),
    )
}

pub fn normal_of(m: &CellMesh, i: usize) -> DVec3 {
    let n = m.vertices[i].normal;
    DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2]))
}

/// Angle in degrees between two directions.
pub fn angle_deg(a: DVec3, b: DVec3) -> f64 {
    let (a, b) = (a.normalize(), b.normalize());
    a.cross(b).length().atan2(a.dot(b)).to_degrees()
}

/// Rounds each component to snorm16 exactly as the shipped morph normal will be packed.
pub fn quantise_snorm16(n: DVec3) -> DVec3 {
    let q = |x: f64| (x * 32767.0).round() / 32767.0;
    DVec3::new(q(n.x), q(n.y), q(n.z))
}

/// A parent-grid location: vertex indices, barycentric weights, and the smallest weight (0 or more
/// means inside the triangle; a negative value is the distance outside).
pub struct Loc {
    pub v: [usize; 3],
    pub w: [f64; 3],
    pub score: f64,
}

pub struct ParentField {
    dirs: Vec<DVec3>,
    pos: Vec<DVec3>,
    /// Surface-facing grid triangles (skirt strips are vertical and dropped).
    tris: Vec<[usize; 3]>,
    incident: Vec<Vec<usize>>,
    grid_vertices: Vec<usize>,
}

/// The surface-facing triangles of `mesh` (indices from the variant of its vertex class).
pub fn grid_triangles(mesh: &CellMesh, variants: &[IndexVariant]) -> Vec<[usize; 3]> {
    let v = variants
        .iter()
        .find(|v| v.vertex_class == mesh.vertex_class)
        .expect("variant for vertex class");
    let mut out = Vec::new();
    for t in v.indices.as_chunks::<3>().0 {
        let idx = [t[0] as usize, t[1] as usize, t[2] as usize];
        let (a, b, c) = (
            abs_pos(mesh, idx[0]),
            abs_pos(mesh, idx[1]),
            abs_pos(mesh, idx[2]),
        );
        let n = (b - a).cross(c - a);
        let centroid = (a + b + c) / 3.0;
        if n.length() > 0.0 && n.dot(centroid.normalize()).abs() > 0.5 * n.length() {
            out.push(idx);
        }
    }
    out
}

impl ParentField {
    pub fn new(mesh: &CellMesh, variants: &[IndexVariant]) -> Self {
        let tris = grid_triangles(mesh, variants);
        let pos: Vec<DVec3> = (0..mesh.vertices.len()).map(|i| abs_pos(mesh, i)).collect();
        let dirs: Vec<DVec3> = pos.iter().map(|p| p.normalize()).collect();
        let mut incident = vec![Vec::new(); pos.len()];
        for (k, t) in tris.iter().enumerate() {
            for &v in t {
                incident[v].push(k);
            }
        }
        let grid_vertices = (0..pos.len())
            .filter(|&i| !incident[i].is_empty())
            .collect();
        Self {
            dirs,
            pos,
            tris,
            incident,
            grid_vertices,
        }
    }

    /// The triangle of the parent grid containing direction `d` (best candidate among those
    /// around the nearest grid vertex).
    pub fn locate(&self, d: DVec3) -> Option<Loc> {
        let d = d.normalize();
        let nearest = *self
            .grid_vertices
            .iter()
            .max_by(|&&a, &&b| self.dirs[a].dot(d).total_cmp(&self.dirs[b].dot(d)))?;
        let mut best: Option<Loc> = None;
        for &k in &self.incident[nearest] {
            let t = self.tris[k];
            let (a, b, c) = (self.pos[t[0]], self.pos[t[1]], self.pos[t[2]]);
            let n = (b - a).cross(c - a);
            let den = d.dot(n);
            if den.abs() < 1e-12 {
                continue;
            }
            let p = d * (a.dot(n) / den);
            let area = n.dot(n);
            let w0 = (c - b).cross(p - b).dot(n) / area;
            let w1 = (a - c).cross(p - c).dot(n) / area;
            let w2 = 1.0 - w0 - w1;
            let score = w0.min(w1).min(w2);
            if best.as_ref().is_none_or(|b| score > b.score) {
                best = Some(Loc {
                    v: t,
                    w: [w0, w1, w2],
                    score,
                });
            }
        }
        best
    }

    /// Scalar interpolated with the (clamped, renormalised) weights of `loc`.
    pub fn interp(loc: &Loc, values: [f64; 3]) -> f64 {
        let w = Self::clamped(loc);
        w[0] * values[0] + w[1] * values[1] + w[2] * values[2]
    }

    pub fn normal(&self, loc: &Loc, mesh: &CellMesh) -> DVec3 {
        let w = Self::clamped(loc);
        let mut n = DVec3::ZERO;
        for (&v, wk) in loc.v.iter().zip(w) {
            n += normal_of(mesh, v) * wk;
        }
        n.normalize()
    }

    /// Weights of `loc` clamped to the triangle and renormalised.
    pub fn clamped(loc: &Loc) -> [f64; 3] {
        let w = loc.w.map(|x| x.max(0.0));
        let s = w[0] + w[1] + w[2];
        w.map(|x| x / s)
    }
}

/// Maximum and 99th percentile of a sample set.
pub fn max_p99(v: &mut [f64]) -> (f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0);
    }
    v.sort_by(f64::total_cmp);
    let rank = ((v.len() as f64) * 0.99).ceil() as usize;
    (v[v.len() - 1], v[rank.clamp(1, v.len()) - 1])
}
