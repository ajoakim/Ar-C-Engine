//! Facade parts: windows, doors, shutters and the sizes of their openings (village redesign, WP2).
//! Owner: WP2 (`kit/facade/*`). Step 0 fixes the signatures; the bodies below build nothing yet.
//!
//! Local frame of every part: origin at the middle of the bottom edge of the opening, +Z out of the
//! wall (towards the street), +Y up, units metres. The wall is not part of the result.

use super::Parts;
use super::audit::{Check, Subject};

/// The kinds of opening a facade has, for [`opening_rect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningKind {
    /// A casement window of a burgher house (R6, R7).
    Casement,
    /// A dormer window.
    Dormer,
    /// A shop window with a transom line every 0.3 m (R7).
    Shop,
    /// The house door (R3).
    Door,
    /// The wide carriage door of a merchant house.
    CarriageDoor,
}

/// A clear opening in the wall, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Clear width.
    pub w: f32,
    /// Clear height.
    pub h: f32,
}

/// The clear size of an opening of `kind` (01 section 4 and R3, R7): what the wall must cut.
#[must_use]
pub fn opening_rect(kind: OpeningKind) -> Rect {
    let (w, h) = match kind {
        OpeningKind::Casement => (0.7, 1.05),
        OpeningKind::Dormer => (0.6, 0.9),
        OpeningKind::Shop => (1.6, 1.4),
        OpeningKind::Door => (1.0, 2.1),
        OpeningKind::CarriageDoor => (2.2, 2.9),
    };
    Rect { w, h }
}

/// What a window is (R6 to R8).
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSpec {
    /// Clear opening.
    pub rect: Rect,
    /// Reveal depth, at least 0.12 (R6).
    pub reveal: f32,
    /// Panes across and up (4 to 12 in all, R6).
    pub panes: (u32, u32),
    /// Lead quarries instead of rectangles (R7).
    pub quarries: bool,
    /// Seed for per-pane variation (R8).
    pub seed: u32,
}

/// What a door is (R3, R14).
#[derive(Debug, Clone, PartialEq)]
pub struct DoorSpec {
    /// Clear opening.
    pub rect: Rect,
    /// Boards across the leaf, at least 4 (R14).
    pub boards: u32,
    /// Whether the leaf stands open.
    pub open: bool,
    /// Seed for variation.
    pub seed: u32,
}

/// What a shutter pair is (R10).
#[derive(Debug, Clone, PartialEq)]
pub struct ShutterSpec {
    /// Clear opening it covers.
    pub rect: Rect,
    /// Both leaves open against the wall instead of closed.
    pub open: bool,
    /// Seed for variation.
    pub seed: u32,
}

/// A window: sill, frame with reveal, casements, bars, glass and interior box. Empty until WP2.
#[must_use]
pub fn window(_spec: &WindowSpec) -> Parts {
    Parts::new()
}

/// A door: leaf, frame, threshold, hardware via `metal::door_hardware`. Empty until WP2.
#[must_use]
pub fn door(_spec: &DoorSpec) -> Parts {
    Parts::new()
}

/// Both shutter leaves of a window. Empty until WP2.
#[must_use]
pub fn shutter(_spec: &ShutterSpec) -> Parts {
    Parts::new()
}

/// WP2's checks for the audit registry (R3, R6 to R10, R14, R18).
#[must_use]
pub fn checks() -> Vec<Check> {
    Vec::new()
}

/// WP2's subjects for the audit registry: its builders at representative arguments.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openings_fit_the_size_rules() {
        let door = opening_rect(OpeningKind::Door);
        assert!((0.95..=1.15).contains(&door.w) && (1.95..=2.15).contains(&door.h));
        let win = opening_rect(OpeningKind::Casement);
        assert!(win.w <= 0.8 && win.h <= 1.3);
    }
}
