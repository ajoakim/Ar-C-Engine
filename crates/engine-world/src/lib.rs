//! Entities, transforms and coordinate spaces.
//!
//! Tier 2 crate. Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.

mod entity;
mod error;
mod scene;
mod transform;
mod world;

pub use entity::EntityId;
pub use error::WorldError;
pub use scene::{
    EntityMeta, MAX_SCENE_BYTES, Prop, SCENE_VERSION, SceneError, load_scene, load_scene_checked,
    save_scene,
};
pub use transform::{Transform, WorldTransform};
pub use world::World;
