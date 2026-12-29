//! Plants and living things (village redesign, WP4). Owner: WP4 (`kit/plants/*`, `kit/trees.rs`,
//! `foliage.rs`). Step 0 fixes the signatures; the bodies build nothing yet. WP6 calls these from
//! `build.rs`; WP4 does not edit `build.rs`.
//!
//! Wall plants: origin at the left foot of the wall, +X along the wall, +Y up, +Z out of it; a leaf
//! stands at most 6 cm out (R24). Leaves use `Surface::LeafIvy`, `LeafRose`, `LeafHedge`; stems use
//! `Surface::Bark`.

use super::Parts;
use super::audit::{Check, Subject};

/// Ivy growing from a root at the foot over a wall `wall_w` by `wall_h` metres (R23, R24).
#[must_use]
pub fn ivy(_wall_w: f32, _wall_h: f32, _seed: u32) -> Parts {
    Parts::new()
}

/// A climbing rose on canes over a wall `wall_w` by `wall_h` metres (R25).
#[must_use]
pub fn rose(_wall_w: f32, _wall_h: f32, _seed: u32) -> Parts {
    Parts::new()
}

/// A potted shrub of radius `r` metres, pot included (R26).
#[must_use]
pub fn shrub(_seed: u32, _r: f32) -> Parts {
    Parts::new()
}

/// A window box `w` metres wide with a cascade of trailing plants (R28).
#[must_use]
pub fn window_box(_w: f32, _seed: u32) -> Parts {
    Parts::new()
}

/// A grass tuft for a crack at a wall foot or kerb: 5 to 12 cm, 12 blades (R27).
#[must_use]
pub fn grass_tuft(_seed: u32) -> Parts {
    Parts::new()
}

/// WP4's checks for the audit registry (R23 to R28).
#[must_use]
pub fn checks() -> Vec<Check> {
    Vec::new()
}

/// WP4's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    Vec::new()
}
