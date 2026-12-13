use crate::debug::{DYNAMIC_COLOR, STATIC_COLOR};
use crate::{
    Body, BodyDesc, BodyId, BodyKind, DebugBox, DebugDraw, DebugPlane, DebugSphere, PhysicsError,
    Shape,
};
use engine_core::{DEFAULT_STEP_NS, FrameTime, NANOS_PER_SEC, TimelineConfig};
use engine_math::DVec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorldConfig {
    /// Metres per second squared.
    pub gravity: DVec3,
    /// Fixed step length in nanoseconds; set the engine `Timeline` to the same value
    /// (`World::timeline_config`).
    pub step_ns: u64,
}

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            gravity: DVec3::new(0.0, -9.81, 0.0),
            step_ns: DEFAULT_STEP_NS,
        }
    }
}

/// A set of rigid bodies advanced in fixed steps. Bodies are processed in insertion order.
#[derive(Debug, Clone, PartialEq)]
pub struct World {
    config: WorldConfig,
    bodies: Vec<Body>,
    steps: u64,
}

impl World {
    pub fn new(config: WorldConfig) -> Self {
        Self {
            config,
            bodies: Vec::new(),
            steps: 0,
        }
    }

    pub fn config(&self) -> &WorldConfig {
        &self.config
    }

    pub fn add(&mut self, desc: BodyDesc) -> Result<BodyId, PhysicsError> {
        desc.validate()?;
        let id = BodyId(self.bodies.len() as u32);
        self.bodies.push(Body::new(id, &desc));
        Ok(id)
    }

    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.get(id.0 as usize)
    }

    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// Fixed steps taken so far.
    pub fn step_count(&self) -> u64 {
        self.steps
    }

    /// Simulated time in seconds (`step_count * step`).
    pub fn time(&self) -> f64 {
        self.steps as f64 * self.step_seconds()
    }

    pub fn step_seconds(&self) -> f64 {
        self.config.step_ns as f64 / NANOS_PER_SEC as f64
    }

    /// A `TimelineConfig` whose fixed step equals this world's step; the timeline's
    /// `max_fixed_per_frame` is the step cap (excess game time is dropped and counted there).
    pub fn timeline_config(&self) -> TimelineConfig {
        TimelineConfig {
            fixed_step_ns: Some(self.config.step_ns),
            ..TimelineConfig::default()
        }
    }

    /// One fixed step of `step_seconds()`.
    pub fn step(&mut self) {
        let dt = self.step_seconds();
        let g = self.config.gravity;
        for b in &mut self.bodies {
            b.integrate(g, dt);
        }
        self.steps += 1;
    }

    /// Take the fixed steps the engine `Timeline` says are due this frame; returns how many.
    pub fn advance(&mut self, frame: &FrameTime) -> u32 {
        for _ in 0..frame.fixed_ticks {
            self.step();
        }
        frame.fixed_ticks
    }

    /// FNV-1a over the bit patterns of the step count and every body's state, in body order.
    /// Identical across platforms as long as the step only uses IEEE `+ - * /` and `sqrt`.
    pub fn state_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut put = |x: u64| {
            for byte in x.to_le_bytes() {
                h ^= u64::from(byte);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        put(self.steps);
        for b in &self.bodies {
            put(u64::from(b.id.0));
            for v in [b.position, b.linear_velocity, b.angular_velocity] {
                put(v.x.to_bits());
                put(v.y.to_bits());
                put(v.z.to_bits());
            }
            let q = b.orientation;
            for c in [q.x, q.y, q.z, q.w] {
                put(c.to_bits());
            }
        }
        h
    }

    pub fn debug_draw(&self) -> DebugDraw {
        let mut d = DebugDraw::default();
        for b in &self.bodies {
            let color = match b.kind {
                BodyKind::Dynamic => DYNAMIC_COLOR,
                BodyKind::Static => STATIC_COLOR,
            };
            match b.shape {
                Shape::Sphere { radius } => d.spheres.push(DebugSphere {
                    center: b.position,
                    radius,
                    color,
                }),
                Shape::Box { half_extents } => d.boxes.push(DebugBox {
                    center: b.position,
                    orientation: b.orientation,
                    half_extents,
                    color,
                }),
                Shape::Plane => d.planes.push(DebugPlane {
                    point: b.position,
                    normal: b.orientation * DVec3::Y,
                    color,
                }),
            }
        }
        d
    }
}
