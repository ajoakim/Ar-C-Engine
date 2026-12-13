//! Ray casts and overlap tests over world shapes (a first slice of backlog 999.24).
//!
//! Shapes are solid: a ray that starts inside a shape hits it at `t = 0` with the normal `-dir`.

use crate::narrow::Pose;
use crate::{BodyId, Shape};
use engine_math::DVec3;

/// A ray; `dir` must be a unit vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: DVec3,
    pub dir: DVec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    pub body: BodyId,
    /// Distance along the ray.
    pub t: f64,
    pub point: DVec3,
    /// Outward surface normal at the hit.
    pub normal: DVec3,
}

/// First hit of `ray` on one shape within `max_t`: `(t, outward normal)`.
pub fn ray_shape(shape: &Shape, pose: &Pose, ray: &Ray, max_t: f64) -> Option<(f64, DVec3)> {
    let (o, d) = (ray.origin, ray.dir);
    let (t, n) = match *shape {
        Shape::Sphere { radius } => {
            let m = o - pose.position;
            let (b, c) = (m.dot(d), m.length_squared() - radius * radius);
            if c <= 0.0 {
                (0.0, -d)
            } else {
                let disc = b * b - c;
                if b > 0.0 || disc < 0.0 {
                    return None;
                }
                let t = -b - disc.sqrt();
                (t, (m + d * t) / radius)
            }
        }
        Shape::Plane => {
            let n = pose.orientation * DVec3::Y;
            let dist = n.dot(o - pose.position);
            let denom = n.dot(d);
            if dist < 0.0 {
                (0.0, -d)
            } else if dist == 0.0 {
                (0.0, n)
            } else if denom < 0.0 {
                (-dist / denom, n)
            } else {
                return None;
            }
        }
        Shape::Box { half_extents: h } => {
            let inv = pose.orientation.inverse();
            let (lo, ld) = (inv * (o - pose.position), inv * d);
            let (mut t0, mut t1, mut n0) = (f64::NEG_INFINITY, f64::INFINITY, DVec3::ZERO);
            for i in 0..3 {
                if ld[i] == 0.0 {
                    if lo[i].abs() > h[i] {
                        return None;
                    }
                    continue;
                }
                let (a, b) = ((-h[i] - lo[i]) / ld[i], (h[i] - lo[i]) / ld[i]);
                if a.min(b) > t0 {
                    t0 = a.min(b);
                    n0 = DVec3::ZERO;
                    n0[i] = if a < b { -1.0 } else { 1.0 };
                }
                t1 = t1.min(a.max(b));
            }
            if t0 > t1 || t1 < 0.0 {
                return None;
            }
            if t0 < 0.0 {
                (0.0, -d)
            } else {
                (t0, pose.orientation * n0)
            }
        }
    };
    (t <= max_t).then_some((t, n))
}
