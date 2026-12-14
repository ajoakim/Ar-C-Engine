//! Materials that behave (ADR-0091, ADR-0092): one definition per surface drives the physics
//! contact table and the PBR look, the same per-body state (wetness, wear, heat, char) changes the
//! grip and the appearance through one pair of functions, and breakable surfaces split into
//! shards under an impact threshold.
//!
//! Everything here is CPU truth and uses only `+ - * /` and `sqrt` (the state rules, the shard
//! layout and the sphere picture), so a world with material state replays bit for bit on every
//! platform. Render-free: the picture helper shades with the engine's CPU PBR reference.

mod error;
mod render;
mod state;
mod surface;
mod system;

pub use error::MaterialError;
pub use render::{Swatch, render_spheres};
pub use state::{Environment, Look, SurfaceState};
pub use surface::{
    Appearance, Breakable, Contact, Heat, PairOverride, Surface, SurfaceLibrary, Wear, Wetting,
};
pub use system::{Event, MaterialSystem, Zone};
