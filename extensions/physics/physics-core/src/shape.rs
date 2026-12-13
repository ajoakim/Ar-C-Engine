use engine_math::DVec3;
use serde::{Deserialize, Serialize};

/// Collision shape in body space. A plane is the half-space `y <= 0` of the body frame (normal
/// `+Y` rotated by the body orientation, passing through the body position) and is static only.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Sphere { radius: f64 },
    Box { half_extents: DVec3 },
    Plane,
}

impl Shape {
    /// Diagonal of the body-space inertia tensor of a solid of the given mass; `None` for a plane.
    pub fn inertia(&self, mass: f64) -> Option<DVec3> {
        match *self {
            Shape::Sphere { radius } => Some(DVec3::splat(0.4 * mass * radius * radius)),
            Shape::Box { half_extents: h } => {
                let k = mass / 3.0;
                Some(DVec3::new(
                    k * (h.y * h.y + h.z * h.z),
                    k * (h.x * h.x + h.z * h.z),
                    k * (h.x * h.x + h.y * h.y),
                ))
            }
            Shape::Plane => None,
        }
    }
}
