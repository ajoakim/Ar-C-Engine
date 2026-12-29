//! Cloth: awnings, banners, washing and bunting (village redesign, WP3). Owner: WP3
//! (`kit/cloth/*`). The old `clutter::{banner, laundry_line, pennant_line, ragged_patch}` stay
//! until the final cleanup (they are WP5's file); callers switch to these.

use engine_sdk::Vec3;

use super::audit::{Check, Subject};
use super::{Emblem, Parts};

/// What a garment on a line is (R30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GarmentKind {
    /// A shirt.
    Shirt,
    /// A towel.
    Towel,
    /// A sheet.
    Sheet,
}

/// An awning `w` wide that reaches out `d` metres, sagging 3 to 6 cm between ribs (R30).
#[must_use]
pub fn awning(_w: f32, _d: f32, _seed: u32) -> Parts {
    Parts::new()
}

/// A hanging banner `w` by `h` metres carrying `emblem`.
#[must_use]
pub fn banner(_w: f32, _h: f32, _emblem: Emblem, _seed: u32) -> Parts {
    Parts::new()
}

/// One garment hanging by its shoulders or corners, with a crease.
#[must_use]
pub fn garment(_kind: GarmentKind, _seed: u32) -> Parts {
    Parts::new()
}

/// A bunting string from `a` to `b` with catenary sag of 8 to 12 percent of the span (R31).
#[must_use]
pub fn bunting(_a: Vec3, _b: Vec3, _seed: u32) -> Parts {
    Parts::new()
}

/// WP3's checks for the audit registry.
#[must_use]
pub fn checks() -> Vec<Check> {
    Vec::new()
}

/// WP3's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    Vec::new()
}
