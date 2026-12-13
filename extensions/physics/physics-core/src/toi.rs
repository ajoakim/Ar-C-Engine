//! Time of impact for a translating sphere against a shape, by conservative advancement.

use crate::Shape;
use crate::narrow::{Pose, point_gap};
use engine_math::DVec3;

/// First touch of a moving sphere with a shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Toi {
    /// Fraction of the displacement at which the sphere first touches, in `[0, 1]`.
    pub t: f64,
    /// Unit normal from the sphere toward the target at the touch.
    pub normal: DVec3,
    /// Touch point on the target surface.
    pub point: DVec3,
}

/// Distance below which the sphere counts as touching.
const TOUCH: f64 = 1e-9;
const MAX_ITERATIONS: u32 = 128;

/// Earliest `t` in `[0, 1]` at which a sphere of `radius` moving from `from` by `disp` touches
/// `target`, which itself translates by `target_disp` over the same interval (zero for static
/// geometry; sphere-sphere works the same way). `None` when it never does.
///
/// The distance to a convex shape is convex in time, so stepping by `gap / closing speed` never
/// overshoots the first touch (no tunnelling at any speed). Exits with the last safe `t` if the
/// iteration cap is reached on a near-grazing path.
pub fn toi_sphere(
    radius: f64,
    from: DVec3,
    disp: DVec3,
    target: &Shape,
    pose: &Pose,
    target_disp: DVec3,
) -> Option<Toi> {
    let rel = disp - target_disp;
    let mut t = 0.0;
    for _ in 0..MAX_ITERATIONS {
        let c = from + rel * t;
        let (gap, n, point) = point_gap(target, pose, c);
        let g = gap - radius;
        if g <= TOUCH {
            return Some(Toi {
                t,
                normal: n,
                point,
            });
        }
        let closing = rel.dot(n);
        if closing <= 0.0 {
            return None;
        }
        t += g / closing;
        if t > 1.0 {
            return None;
        }
    }
    let (_, normal, point) = point_gap(target, pose, from + rel * t);
    Some(Toi { t, normal, point })
}
