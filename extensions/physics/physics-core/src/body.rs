use crate::narrow::Pose;
use crate::{MaterialId, PhysicsError, Shape};
use engine_math::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

/// Index of a body in its world; ids are dense, never reused and ordered by insertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BodyId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyKind {
    Static,
    Dynamic,
}

/// Everything needed to create a body.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BodyDesc {
    pub shape: Shape,
    pub kind: BodyKind,
    /// Kilograms; ignored for static bodies.
    pub mass: f64,
    pub position: DVec3,
    pub orientation: DQuat,
    pub linear_velocity: DVec3,
    /// World-frame angular velocity, radians per second.
    pub angular_velocity: DVec3,
    /// Per second; velocity is divided by `1 + damping * dt` each step.
    pub linear_damping: f64,
    pub angular_damping: f64,
    /// Surface material (index into the world's `MaterialTable`).
    #[serde(default)]
    pub material: MaterialId,
}

impl BodyDesc {
    pub fn fixed(shape: Shape, position: DVec3) -> Self {
        Self {
            kind: BodyKind::Static,
            mass: 0.0,
            ..Self::dynamic(shape, 1.0, position)
        }
    }

    pub fn dynamic(shape: Shape, mass: f64, position: DVec3) -> Self {
        Self {
            shape,
            kind: BodyKind::Dynamic,
            mass,
            position,
            orientation: DQuat::IDENTITY,
            linear_velocity: DVec3::ZERO,
            angular_velocity: DVec3::ZERO,
            linear_damping: 0.0,
            angular_damping: 0.0,
            material: MaterialId(0),
        }
    }

    pub(crate) fn validate(&self) -> Result<(), PhysicsError> {
        let finite = |v: DVec3| v.is_finite();
        if !finite(self.position) || !self.orientation.is_finite() {
            return Err(PhysicsError::NotFinite("position or orientation"));
        }
        if !finite(self.linear_velocity) || !finite(self.angular_velocity) {
            return Err(PhysicsError::NotFinite("velocity"));
        }
        // shortcut: unit check tolerance 1e-9, tighten if callers need exact unit input.
        if (self.orientation.length_squared() - 1.0).abs() > 1e-9 {
            return Err(PhysicsError::NotUnit);
        }
        if !(self.linear_damping >= 0.0 && self.angular_damping >= 0.0) {
            return Err(PhysicsError::NotPositive("damping"));
        }
        match self.shape {
            Shape::Sphere { radius } if !(radius.is_finite() && radius > 0.0) => {
                return Err(PhysicsError::NotPositive("radius"));
            }
            Shape::Box { half_extents: h }
                if !(h.is_finite() && h.x > 0.0 && h.y > 0.0 && h.z > 0.0) =>
            {
                return Err(PhysicsError::NotPositive("half extents"));
            }
            Shape::Plane if self.kind == BodyKind::Dynamic => {
                return Err(PhysicsError::DynamicPlane);
            }
            _ => {}
        }
        if self.kind == BodyKind::Dynamic && !(self.mass.is_finite() && self.mass > 0.0) {
            return Err(PhysicsError::NotPositive("mass"));
        }
        Ok(())
    }
}

/// One rigid body. State is public to read; mutate it through `World`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Body {
    pub id: BodyId,
    pub shape: Shape,
    pub kind: BodyKind,
    pub mass: f64,
    /// Body-space inertia diagonal (zero for static bodies).
    pub inertia: DVec3,
    pub position: DVec3,
    pub orientation: DQuat,
    pub linear_velocity: DVec3,
    pub angular_velocity: DVec3,
    pub linear_damping: f64,
    pub angular_damping: f64,
    pub material: MaterialId,
    /// Friction multiplier of this body's surface (wetness, wear: ADR-0091); 1 is the table value.
    /// It enters the state hash only when it is not 1.
    #[serde(default = "one")]
    pub grip: f64,
    /// A removed body (`World::remove`) no longer collides, is queried or drawn; its id stays.
    #[serde(default)]
    pub removed: bool,
    /// Largest normal impulse (N s) of an impact on this body in the last step; observation only,
    /// not part of the state hash.
    #[serde(skip)]
    pub impact: f64,
    /// Resting bodies fall asleep (velocities zero, skipped by the step) until something awake
    /// touches them or `World::wake` is called.
    pub asleep: bool,
    pub(crate) sleep_steps: u32,
    /// Displacement of the last pose update (the rewind of `World`'s touch fix).
    #[serde(skip)]
    pub(crate) last_disp: DVec3,
}

fn one() -> f64 {
    1.0
}

impl Body {
    pub(crate) fn new(id: BodyId, d: &BodyDesc) -> Self {
        let dynamic = d.kind == BodyKind::Dynamic;
        Self {
            id,
            shape: d.shape,
            kind: d.kind,
            mass: if dynamic { d.mass } else { 0.0 },
            inertia: if dynamic {
                d.shape.inertia(d.mass).unwrap_or(DVec3::ZERO)
            } else {
                DVec3::ZERO
            },
            position: d.position,
            orientation: d.orientation,
            linear_velocity: if dynamic {
                d.linear_velocity
            } else {
                DVec3::ZERO
            },
            angular_velocity: if dynamic {
                d.angular_velocity
            } else {
                DVec3::ZERO
            },
            linear_damping: d.linear_damping,
            angular_damping: d.angular_damping,
            material: d.material,
            grip: 1.0,
            removed: false,
            impact: 0.0,
            asleep: false,
            sleep_steps: 0,
            last_disp: DVec3::ZERO,
        }
    }

    pub fn pose(&self) -> Pose {
        Pose::new(self.position, self.orientation)
    }

    /// Inverse mass (zero for static and sleeping bodies is decided by the caller).
    pub(crate) fn inv_mass(&self) -> f64 {
        if self.kind == BodyKind::Static {
            0.0
        } else {
            1.0 / self.mass
        }
    }

    /// Velocity half of semi-implicit Euler: gravity, gyroscopic term, damping.
    pub(crate) fn integrate_velocity(&mut self, gravity: DVec3, dt: f64) {
        if self.kind == BodyKind::Static || self.asleep {
            return;
        }
        self.linear_velocity += gravity * dt;
        self.linear_velocity /= 1.0 + self.linear_damping * dt;
        // Torque-free rotation: I dw = -(w x I w) dt in the body frame (identity for a sphere).
        let inv = self.orientation.inverse();
        let wl = inv * self.angular_velocity;
        let gyro = -wl.cross(self.inertia * wl);
        let wl = wl
            + DVec3::new(
                gyro.x / self.inertia.x,
                gyro.y / self.inertia.y,
                gyro.z / self.inertia.z,
            ) * dt;
        self.angular_velocity = (self.orientation * wl) / (1.0 + self.angular_damping * dt);
    }

    /// Pose half of semi-implicit Euler, with the velocities the solver left.
    pub(crate) fn integrate_pose(&mut self, dt: f64) {
        if self.kind == BodyKind::Static || self.asleep {
            return;
        }
        self.last_disp = self.linear_velocity * dt;
        self.position += self.last_disp;
        let w = self.angular_velocity;
        let dq = DQuat::from_xyzw(w.x, w.y, w.z, 0.0) * self.orientation;
        let q = self.orientation;
        let h = 0.5 * dt;
        // Normalised with sqrt (division by the length), no trigonometry.
        self.orientation = DQuat::from_xyzw(
            q.x + dq.x * h,
            q.y + dq.y * h,
            q.z + dq.z * h,
            q.w + dq.w * h,
        )
        .normalize();
    }
}
