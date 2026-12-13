//! Sorted sweep-and-prune over the x axis (ADR-0075 records the bench behind the choice).

use crate::narrow::{Pose, axes};
use crate::{Body, BodyId, BodyKind, Shape};
use engine_math::DVec3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: DVec3,
    pub max: DVec3,
}

impl Aabb {
    /// Touching boxes overlap (the narrow phase also reports touching shapes).
    pub fn overlaps(&self, o: &Aabb) -> bool {
        self.min.cmple(o.max).all() && o.min.cmple(self.max).all()
    }

    /// Bounds of a posed shape; a plane is unbounded.
    pub fn of(shape: &Shape, pose: &Pose) -> Aabb {
        let p = pose.position;
        match *shape {
            Shape::Sphere { radius } => Aabb {
                min: p - radius,
                max: p + radius,
            },
            Shape::Box { half_extents } => {
                let m = axes(pose.orientation);
                let e = m[0].abs() * half_extents.x
                    + m[1].abs() * half_extents.y
                    + m[2].abs() * half_extents.z;
                Aabb {
                    min: p - e,
                    max: p + e,
                }
            }
            Shape::Plane => Aabb {
                min: DVec3::splat(f64::NEG_INFINITY),
                max: DVec3::splat(f64::INFINITY),
            },
        }
    }
}

fn candidate(a: &Body, b: &Body, ba: &Aabb, bb: &Aabb) -> Option<(BodyId, BodyId)> {
    if (a.kind == BodyKind::Static && b.kind == BodyKind::Static)
        || a.removed
        || b.removed
        || !ba.overlaps(bb)
    {
        return None;
    }
    Some(if a.id < b.id {
        (a.id, b.id)
    } else {
        (b.id, a.id)
    })
}

fn bounds(bodies: &[Body], margin: f64) -> Vec<Aabb> {
    bodies
        .iter()
        .map(|b| {
            let a = Aabb::of(&b.shape, &Pose::new(b.position, b.orientation));
            Aabb {
                min: a.min - margin,
                max: a.max + margin,
            }
        })
        .collect()
}

/// Pairs of bodies whose bounds overlap, never static-static, each as `(low id, high id)`, sorted
/// ascending. The order depends only on ids and positions.
pub fn broadphase_pairs(bodies: &[Body]) -> Vec<(BodyId, BodyId)> {
    broadphase_pairs_margin(bodies, 0.0)
}

/// `broadphase_pairs` with every bound grown by `margin` (pairs that may be speculative contacts).
pub fn broadphase_pairs_margin(bodies: &[Body], margin: f64) -> Vec<(BodyId, BodyId)> {
    let boxes = bounds(bodies, margin);
    let mut order: Vec<usize> = (0..bodies.len()).collect();
    order.sort_by(|&i, &j| boxes[i].min.x.total_cmp(&boxes[j].min.x).then(i.cmp(&j)));
    let mut active: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for &i in &order {
        active.retain(|&j| boxes[j].max.x >= boxes[i].min.x);
        out.extend(
            active
                .iter()
                .filter_map(|&j| candidate(&bodies[i], &bodies[j], &boxes[i], &boxes[j])),
        );
        active.push(i);
    }
    out.sort_unstable();
    out
}

/// O(n^2) reference with the same predicate, for tests and the bench.
pub fn brute_force_pairs(bodies: &[Body]) -> Vec<(BodyId, BodyId)> {
    let boxes = bounds(bodies, 0.0);
    let mut out = Vec::new();
    for i in 0..bodies.len() {
        for j in i + 1..bodies.len() {
            out.extend(candidate(&bodies[i], &bodies[j], &boxes[i], &boxes[j]));
        }
    }
    out.sort_unstable();
    out
}
