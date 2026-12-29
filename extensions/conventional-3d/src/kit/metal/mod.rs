//! Metalwork, drainage, signs and lamps (village redesign, WP3). Owner: WP3 (`kit/metal/*`). Step 0
//! fixes the signatures; the bodies build nothing yet.
//!
//! Local frame: origin where the part meets the wall (the back of the bracket, the top of a
//! downpipe's hopper), +Z out of the wall, +Y up, metres. Parts declare their free ends and hang
//! points through `Parts::end` and `Parts::hang` so the audit (R4, R5) can check them.

use super::audit::{Check, Subject};
use super::{Emblem, Parts};

/// Wall bracket types (R13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BracketKind {
    /// A scrolled bracket for a hanging sign.
    Sign,
    /// A plain bracket for a wall lantern.
    Lantern,
    /// A pipe clip (standoff 3 to 4 cm).
    PipeClip,
    /// A gutter hanger.
    GutterHanger,
}

/// Lamp types (R15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanternKind {
    /// A cage lantern on a wall bracket (2.6 m).
    Wall,
    /// A fluted post lamp for the square edge and the bridges.
    Post,
}

/// Door hardware sets (R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareKind {
    /// Strap hinges, ring handle, keyhole plate.
    Ring,
    /// Strap hinges, latch, keyhole plate.
    Latch,
    /// Strap hinges and a knocker.
    Knocker,
}

/// A half-round gutter `len` metres long with end caps and hangers every 0.9 m (R11).
#[must_use]
pub fn gutter(_len: f32, _seed: u32) -> Parts {
    Parts::new()
}

/// A downpipe `h` metres tall: hopper head, collars, clips every 1.2 to 1.5 m, shoe (R11).
#[must_use]
pub fn downpipe(_h: f32, _seed: u32) -> Parts {
    Parts::new()
}

/// A bracket of `kind`: flat bar, scroll, plates with rivets (R13).
#[must_use]
pub fn bracket(_kind: BracketKind, _seed: u32) -> Parts {
    Parts::new()
}

/// A lantern of `kind`: cage, glass, small glow core (R15).
#[must_use]
pub fn lantern(_kind: LanternKind) -> Parts {
    Parts::new()
}

/// A hanging sign: bracket, two chains, board with the cell of `emblem` (R29).
#[must_use]
pub fn sign(_emblem: Emblem, _seed: u32) -> Parts {
    Parts::new()
}

/// A chain of `len` metres, links 25 mm (R13).
#[must_use]
pub fn chain(_len: f32) -> Parts {
    Parts::new()
}

/// Hinge straps, handle and keyhole plate for a door leaf of 1.0 x 2.1 m (used by `facade::door`).
#[must_use]
pub fn door_hardware(_kind: HardwareKind) -> Parts {
    Parts::new()
}

/// WP3's checks for the audit registry (R4 ends, R11 spacing, R13, R29, R30).
#[must_use]
pub fn checks() -> Vec<Check> {
    Vec::new()
}

/// WP3's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    Vec::new()
}
