//! Narrow phase: contact generation for sphere, box and plane pairs.
//!
//! Convention: the manifold normal is a unit vector from shape A toward shape B; moving B along
//! it by `depth` (or A against it) separates the shapes. Touching shapes (depth 0) collide.
//! Points lie on the surface of the shape that is later in the order sphere, box, plane.

use crate::Shape;
use engine_math::{DQuat, DVec3};

/// Position and orientation of a shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: DVec3,
    pub orientation: DQuat,
}

impl Pose {
    pub const fn new(position: DVec3, orientation: DQuat) -> Self {
        Self {
            position,
            orientation,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContactPoint {
    pub point: DVec3,
    /// Penetration along the manifold normal, zero when touching.
    pub depth: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifold {
    pub normal: DVec3,
    /// One point for sphere pairs and box edges, up to eight for boxes, sorted by construction.
    pub points: Vec<ContactPoint>,
}

impl Manifold {
    /// Deepest penetration of the manifold.
    pub fn depth(&self) -> f64 {
        self.points.iter().fold(0.0, |m, p| m.max(p.depth))
    }

    fn one(normal: DVec3, point: DVec3, depth: f64) -> Option<Self> {
        Some(Self {
            normal,
            points: vec![ContactPoint { point, depth }],
        })
    }

    fn flipped(mut self) -> Self {
        self.normal = -self.normal;
        self
    }
}

/// Gap (m) still reported as a contact between curved shapes: what the sphere sweep leaves (it
/// stops within 1e-9 of touching).
const TOUCH_SLACK: f64 = 1e-8;

/// Contacts between two posed shapes, or `None` when they are apart (plane-plane never collide).
pub fn collide(a: &Shape, pa: &Pose, b: &Shape, pb: &Pose) -> Option<Manifold> {
    collide_margin(a, pa, b, pb, 0.0)
}

/// Like `collide`, but shapes closer than `margin` metres also produce contact points, with a
/// negative depth (minus the gap): speculative contacts that keep resting pairs in contact and
/// keep a box on its whole face when it is slightly tilted. Box pairs still need to overlap, and
/// a sphere gets them only against a plane (its normal is constant), not against spheres or boxes.
pub fn collide_margin(a: &Shape, pa: &Pose, b: &Shape, pb: &Pose, margin: f64) -> Option<Manifold> {
    use Shape::{Box as B, Plane as P, Sphere as S};
    match (*a, *b) {
        // No speculative points against a curved partner: the closest-point normal changes before
        // the touch, so a gap constraint would deflect balls that only graze (ghost contacts).
        (S { radius: ra }, S { radius: rb }) => sphere_sphere(ra, pa, rb, pb, TOUCH_SLACK),
        (S { radius }, B { half_extents }) => sphere_box(radius, pa, half_extents, pb, TOUCH_SLACK),
        (B { half_extents }, S { radius }) => {
            sphere_box(radius, pb, half_extents, pa, TOUCH_SLACK).map(Manifold::flipped)
        }
        (S { radius }, P) => sphere_plane(radius, pa, pb, margin),
        (P, S { radius }) => sphere_plane(radius, pb, pa, margin).map(Manifold::flipped),
        (B { half_extents }, P) => box_plane(half_extents, pa, pb, margin),
        (P, B { half_extents }) => box_plane(half_extents, pb, pa, margin).map(Manifold::flipped),
        (B { half_extents: ha }, B { half_extents: hb }) => box_box(ha, pa, hb, pb, margin),
        (P, P) => None,
    }
}

fn sphere_sphere(ra: f64, pa: &Pose, rb: f64, pb: &Pose, margin: f64) -> Option<Manifold> {
    let d = pb.position - pa.position;
    let reach = ra + rb;
    let d2 = d.length_squared();
    if d2 > (reach + margin) * (reach + margin) {
        return None;
    }
    let dist = d2.sqrt();
    let n = if dist > 0.0 { d / dist } else { DVec3::Y };
    Manifold::one(n, pa.position + n * ra, reach - dist)
}

/// Unit normal of a plane body and a point on it.
fn plane_frame(p: &Pose) -> (DVec3, DVec3) {
    (p.orientation * DVec3::Y, p.position)
}

fn sphere_plane(r: f64, ps: &Pose, pp: &Pose, margin: f64) -> Option<Manifold> {
    let (n, o) = plane_frame(pp);
    let d = n.dot(ps.position - o);
    if d > r + margin {
        return None;
    }
    Manifold::one(-n, ps.position - n * d, r - d)
}

/// Closest point of a box to `c` (box-local) and the local normal from `c` toward the box, with
/// the signed gap (negative inside).
fn box_closest(c: DVec3, h: DVec3) -> (f64, DVec3, DVec3) {
    let closest = c.clamp(-h, h);
    let delta = c - closest;
    let d2 = delta.length_squared();
    if d2 > 0.0 {
        let dist = d2.sqrt();
        return (dist, -delta / dist, closest);
    }
    // Inside or on the surface: leave through the nearest face.
    let pen = h - c.abs();
    let i = if pen.x <= pen.y && pen.x <= pen.z {
        0
    } else if pen.y <= pen.z {
        1
    } else {
        2
    };
    let s = if c[i] < 0.0 { -1.0 } else { 1.0 };
    let mut n = DVec3::ZERO;
    n[i] = -s;
    let mut p = c;
    p[i] = s * h[i];
    (-pen[i], n, p)
}

fn sphere_box(r: f64, ps: &Pose, h: DVec3, pb: &Pose, margin: f64) -> Option<Manifold> {
    let c = pb.orientation.inverse() * (ps.position - pb.position);
    let (gap, n, p) = box_closest(c, h);
    if gap > r + margin {
        return None;
    }
    Manifold::one(
        pb.orientation * n,
        pb.position + pb.orientation * p,
        r - gap,
    )
}

fn box_plane(h: DVec3, pbox: &Pose, pp: &Pose, margin: f64) -> Option<Manifold> {
    let (n, o) = plane_frame(pp);
    let mut points = Vec::new();
    for i in 0..8u32 {
        let s = DVec3::new(sign(i & 1), sign(i & 2), sign(i & 4));
        let corner = pbox.position + pbox.orientation * (s * h);
        let d = n.dot(corner - o);
        if d <= margin {
            points.push(ContactPoint {
                point: corner,
                depth: -d,
            });
        }
    }
    (!points.is_empty()).then_some(Manifold { normal: -n, points })
}

fn sign(bit: u32) -> f64 {
    if bit == 0 { -1.0 } else { 1.0 }
}

pub(crate) fn axes(q: DQuat) -> [DVec3; 3] {
    [q * DVec3::X, q * DVec3::Y, q * DVec3::Z]
}

enum Axis {
    Face { on_a: bool, k: usize },
    Edge { i: usize, j: usize },
}

/// Separating-axis test with face clipping (face axes) or edge-edge closest points.
fn box_box(ha: DVec3, pa: &Pose, hb: DVec3, pb: &Pose, margin: f64) -> Option<Manifold> {
    let (aa, ab) = (axes(pa.orientation), axes(pb.orientation));
    let d = pb.position - pa.position;
    let overlap = |l: DVec3| {
        let ra = ha.x * aa[0].dot(l).abs() + ha.y * aa[1].dot(l).abs() + ha.z * aa[2].dot(l).abs();
        let rb = hb.x * ab[0].dot(l).abs() + hb.y * ab[1].dot(l).abs() + hb.z * ab[2].dot(l).abs();
        ra + rb - d.dot(l).abs()
    };
    let mut face = (f64::INFINITY, Axis::Face { on_a: true, k: 0 }, DVec3::X);
    for k in 0..3 {
        for (on_a, l) in [(true, aa[k]), (false, ab[k])] {
            let o = overlap(l);
            if o < -margin {
                return None;
            }
            if o < face.0 {
                face = (o, Axis::Face { on_a, k }, l);
            }
        }
    }
    let mut edge: Option<(f64, Axis, DVec3)> = None;
    for (i, &ai) in aa.iter().enumerate() {
        for (j, &bj) in ab.iter().enumerate() {
            let c = ai.cross(bj);
            let len2 = c.length_squared();
            if len2 < 1e-12 {
                continue;
            }
            let l = c / len2.sqrt();
            let o = overlap(l);
            if o < -margin {
                return None;
            }
            if edge.as_ref().is_none_or(|e| o < e.0) {
                edge = Some((o, Axis::Edge { i, j }, l));
            }
        }
    }
    // Faces win near ties: edge contacts are less stable.
    let (depth, axis, mut l) = match edge {
        Some(e) if e.0 < 0.95 * face.0 => e,
        _ => face,
    };
    if l.dot(d) < 0.0 {
        l = -l;
    }
    match axis {
        Axis::Edge { i, j } => {
            let sgn = |x: f64| if x < 0.0 { -1.0 } else { 1.0 };
            let mut p = pa.position;
            let mut q = pb.position;
            for k in (0..3).filter(|&k| k != i) {
                p += aa[k] * (sgn(l.dot(aa[k])) * ha[k]);
            }
            for k in (0..3).filter(|&k| k != j) {
                q -= ab[k] * (sgn(l.dot(ab[k])) * hb[k]);
            }
            let (u, v) = (aa[i], ab[j]);
            let (r, b) = (p - q, u.dot(v));
            let (c, f) = (u.dot(r), v.dot(r));
            let den = 1.0 - b * b;
            let s = ((b * f - c) / den).clamp(-ha[i], ha[i]);
            let t = ((f - b * c) / den).clamp(-hb[j], hb[j]);
            let mid = ((p + u * s) + (q + v * t)) * 0.5;
            Manifold::one(l, mid, depth)
        }
        Axis::Face { on_a, k } => {
            let (rc, rax, rh, ic, iax, ih, nref) = if on_a {
                (pa.position, aa, ha, pb.position, ab, hb, l)
            } else {
                (pb.position, ab, hb, pa.position, aa, ha, -l)
            };
            let fc = rc + nref * rh[k];
            let m = (0..3)
                .max_by(|&x, &y| iax[x].dot(nref).abs().total_cmp(&iax[y].dot(nref).abs()))
                .unwrap_or(0);
            let s = if iax[m].dot(nref) > 0.0 { -1.0 } else { 1.0 };
            let (p, q) = ((m + 1) % 3, (m + 2) % 3);
            let center = ic + iax[m] * (s * ih[m]);
            let (e1, e2) = (iax[p] * ih[p], iax[q] * ih[q]);
            let mut poly = vec![
                center + e1 + e2,
                center - e1 + e2,
                center - e1 - e2,
                center + e1 - e2,
            ];
            for w in (0..3).filter(|&w| w != k) {
                for sgn in [1.0, -1.0] {
                    poly = clip(&poly, rax[w] * sgn, rax[w].dot(rc) * sgn + rh[w]);
                }
            }
            let points: Vec<ContactPoint> = poly
                .iter()
                .filter_map(|&pt| {
                    let dep = (fc - pt).dot(nref);
                    (dep >= -margin.max(1e-9)).then(|| ContactPoint {
                        point: pt,
                        depth: if margin > 0.0 { dep } else { dep.max(0.0) },
                    })
                })
                .collect();
            (!points.is_empty()).then_some(Manifold { normal: l, points })
        }
    }
}

/// Sutherland-Hodgman: keep the part of the polygon with `n . p <= limit`.
fn clip(poly: &[DVec3], n: DVec3, limit: f64) -> Vec<DVec3> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, &a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let (da, db) = (n.dot(a) - limit, n.dot(b) - limit);
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
    out
}

/// Signed distance from a world point to a posed shape (negative inside), the unit direction from
/// the point toward the shape's closest surface point, and that point (time of impact).
pub(crate) fn point_gap(shape: &Shape, pose: &Pose, c: DVec3) -> (f64, DVec3, DVec3) {
    match *shape {
        Shape::Sphere { radius } => {
            let v = pose.position - c;
            let l = v.length();
            let n = if l > 0.0 { v / l } else { DVec3::Y };
            (l - radius, n, pose.position - n * radius)
        }
        Shape::Plane => {
            let (n, o) = plane_frame(pose);
            let d = n.dot(c - o);
            (d, -n, c - n * d)
        }
        Shape::Box { half_extents } => {
            let (gap, n, p) = box_closest(
                pose.orientation.inverse() * (c - pose.position),
                half_extents,
            );
            (
                gap,
                pose.orientation * n,
                pose.position + pose.orientation * p,
            )
        }
    }
}
