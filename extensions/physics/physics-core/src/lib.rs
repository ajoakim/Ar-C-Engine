//! Deterministic fixed-step rigid-body world (ADR-0073).
//!
//! Render-free and independent of the engine core: the world is advanced by the engine
//! `Timeline` (`World::advance`), and draws itself only as data (`DebugDraw`). Scalars are
//! `f64`. The step uses only `+ - * /` and `sqrt` (correctly rounded IEEE operations), a fixed
//! body order, no hash-map iteration, no threads and no clock, so the same input sequence gives
//! the same bits (`World::state_hash`).

mod body;
mod debug;
mod error;
mod shape;
mod world;

pub use body::{Body, BodyDesc, BodyId, BodyKind};
pub use debug::{DebugBox, DebugDraw, DebugLine, DebugPlane, DebugPoint, DebugSphere};
pub use engine_math::{DQuat, DVec3};
pub use error::PhysicsError;
pub use shape::Shape;
pub use world::{World, WorldConfig};
