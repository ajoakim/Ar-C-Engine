//! Bounding volume hierarchy over the lab's triangle soup (ADR-0069).
//!
//! Built once per mesh (median split on the longest axis of the triangle centres, leaves of at most
//! four triangles, so at most `2 n` nodes of 32 bytes plus 4 bytes per triangle). The traversal
//! returns exactly the hit of testing every triangle in index order: it uses the same
//! [`tri_hit`], its boxes are padded by [`PAD`] (far above the rounding of the triangle test) so no
//! hit is culled, and on equal distances the lower triangle index wins, as in the brute-force loop.

use engine_sdk::Vec3;

use crate::lab_mesh::LabVertex;

/// Box padding in model units (the mesh is fitted to the unit sphere).
const PAD: f32 = 1e-4;
/// Most triangles in a leaf.
const LEAF: usize = 4;

/// Edge function of the two sheared points, evaluated in a canonical order of the points so the
/// two triangles sharing an edge get exactly opposite values from the same expression on the same
/// operands (a fused multiply-add or not, the same code gives the same bits).
fn edge(p: [f32; 2], q: [f32; 2]) -> f32 {
    if p[0] < q[0] || (p[0] == q[0] && p[1] < q[1]) {
        p[0] * q[1] - p[1] * q[0]
    } else {
        -(q[0] * p[1] - q[1] * p[0])
    }
}

/// Watertight ray/triangle test (Woop, Benthin, Wald 2013, ADR-0164) for one triangle:
/// `(s, bu, bv)` of the hit with `s > 1e-4`. The vertices are moved to the ray origin, the axes
/// permuted so the ray runs along the dominant one and the other two sheared to the ray; the hit
/// is inside when the three edge functions have one sign (zero counts for both). A ray through a
/// shared edge or vertex therefore lands in at least one of the neighbours on every adapter,
/// which Moller-Trumbore, whose edge tests round differently per triangle, did not (the RADV
/// parity failure of the model scene).
pub(crate) fn tri_hit(tri: &[LabVertex; 3], o: Vec3, dir: Vec3) -> Option<(f32, f32, f32)> {
    let ad = dir.abs();
    let kz = if ad.x >= ad.y && ad.x >= ad.z {
        0
    } else if ad.y >= ad.z {
        1
    } else {
        2
    };
    let (kx, ky) = ((kz + 1) % 3, (kz + 2) % 3);
    if dir[kz] == 0.0 {
        return None;
    }
    let (sx, sy, sz) = (dir[kx] / dir[kz], dir[ky] / dir[kz], 1.0 / dir[kz]);
    let shear = |v: [f32; 3]| {
        let a = Vec3::from(v) - o;
        ([a[kx] - sx * a[kz], a[ky] - sy * a[kz]], sz * a[kz])
    };
    let ((a, az), (b, bz), (c, cz)) = (shear(tri[0].p), shear(tri[1].p), shear(tri[2].p));
    let (u, v, w) = (edge(b, c), edge(c, a), edge(a, b));
    if !((u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0)) {
        return None;
    }
    let det = u + v + w;
    if det.abs() < 1e-30 {
        return None;
    }
    let inv = 1.0 / det;
    let s = (u * az + v * bz + w * cz) * inv;
    (s > 1e-4).then_some((s, v * inv, w * inv))
}

/// Texture coordinate where the ray meets the plane of `tri` (barycentrics unchecked, so it also
/// extends past the triangle), `None` for a ray parallel to it.
pub(crate) fn tri_plane_uv(tri: &[LabVertex; 3], o: Vec3, dir: Vec3) -> Option<[f32; 2]> {
    let a = Vec3::from(tri[0].p);
    let e1 = Vec3::from(tri[1].p) - a;
    let e2 = Vec3::from(tri[2].p) - a;
    let pv = dir.cross(e2);
    let det = e1.dot(pv);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = o - a;
    let bu = tv.dot(pv) * inv;
    let bv = dir.dot(tv.cross(e1)) * inv;
    let w0 = 1.0 - bu - bv;
    Some([
        tri[0].uv[0] * w0 + tri[1].uv[0] * bu + tri[2].uv[0] * bv,
        tri[0].uv[1] * w0 + tri[1].uv[1] * bu + tri[2].uv[1] * bv,
    ])
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
    lo: [f32; 3],
    hi: [f32; 3],
    /// Leaf: first entry in `order`. Inner: index of the right child (the left is the next node).
    a: u32,
    /// Leaf: triangle count; inner: 0.
    n: u32,
}

/// The tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
}

impl Bvh {
    pub(crate) fn build(tris: &[[LabVertex; 3]]) -> Self {
        let boxes: Vec<([f32; 3], [f32; 3])> = tris
            .iter()
            .map(|t| {
                let (mut lo, mut hi) = (Vec3::from(t[0].p), Vec3::from(t[0].p));
                for v in &t[1..] {
                    lo = lo.min(Vec3::from(v.p));
                    hi = hi.max(Vec3::from(v.p));
                }
                (lo.to_array(), hi.to_array())
            })
            .collect();
        let mut bvh = Self {
            nodes: Vec::with_capacity(tris.len()),
            order: (0..tris.len() as u32).collect(),
        };
        if !tris.is_empty() {
            let mut order = std::mem::take(&mut bvh.order);
            bvh.split(&mut order, 0, &boxes);
            bvh.order = order;
        }
        bvh
    }

    /// Build the node over `order[..]` (which starts at `base` in the full list).
    fn split(&mut self, order: &mut [u32], base: usize, boxes: &[([f32; 3], [f32; 3])]) -> usize {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let (mut clo, mut chi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for &i in order.iter() {
            let (l, h) = boxes[i as usize];
            for k in 0..3 {
                lo[k] = lo[k].min(l[k]);
                hi[k] = hi[k].max(h[k]);
                let c = 0.5 * (l[k] + h[k]);
                clo[k] = clo[k].min(c);
                chi[k] = chi[k].max(c);
            }
        }
        let at = self.nodes.len();
        self.nodes.push(Node {
            lo: lo.map(|v| v - PAD),
            hi: hi.map(|v| v + PAD),
            a: base as u32,
            n: order.len() as u32,
        });
        if order.len() <= LEAF {
            return at;
        }
        let axis = (0..3)
            .max_by(|&x, &y| (chi[x] - clo[x]).total_cmp(&(chi[y] - clo[y])))
            .unwrap_or(0);
        let mid = order.len() / 2;
        let centre = |i: u32| boxes[i as usize].0[axis] + boxes[i as usize].1[axis];
        order.select_nth_unstable_by(mid, |&x, &y| {
            centre(x).total_cmp(&centre(y)).then(x.cmp(&y))
        });
        let (left, right) = order.split_at_mut(mid);
        self.split(left, base, boxes);
        let r = self.split(right, base + mid, boxes);
        self.nodes[at].a = r as u32;
        self.nodes[at].n = 0;
        at
    }

    /// Bytes of nodes and triangle order.
    pub(crate) fn bytes(&self) -> usize {
        self.nodes.len() * std::mem::size_of::<Node>() + self.order.len() * 4
    }

    pub(crate) fn closest(
        &self,
        tris: &[[LabVertex; 3]],
        o: Vec3,
        dir: Vec3,
    ) -> Option<(usize, f32, f32)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = Vec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z);
        // Entry distance of the ray into a node's box; NaN (0 * inf on a slab plane) never culls.
        let enter = |n: &Node| {
            let (mut t0, mut t1) = (0.0f32, f32::MAX);
            for k in 0..3 {
                let a = (n.lo[k] - o[k]) * inv[k];
                let b = (n.hi[k] - o[k]) * inv[k];
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
            (t0 <= t1).then_some(t0)
        };
        let mut best = (f32::MAX, usize::MAX);
        let mut hit = None;
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let ni = stack[top] as usize;
            let node = &self.nodes[ni];
            match enter(node) {
                Some(t) if t <= best.0 => {}
                _ => continue,
            }
            if node.n == 0 {
                // Children: the next node (left) and `a` (right); order does not change the result.
                stack[top] = node.a;
                stack[top + 1] = ni as u32 + 1;
                top += 2;
            } else {
                for &i in &self.order[node.a as usize..(node.a + node.n) as usize] {
                    let i = i as usize;
                    if let Some((s, bu, bv)) = tri_hit(&tris[i], o, dir)
                        && (s < best.0 || (s == best.0 && i < best.1))
                    {
                        best = (s, i);
                        hit = Some((i, bu, bv));
                    }
                }
            }
        }
        hit
    }
}
