//! Facade parts: windows, doors, shutters and the sizes of their openings (village redesign, WP2).
//! Owner: WP2 (`kit/facade/*`). Windows with reveals and glazing, doors with hardware, shutters, two-layer walls, quoins, jetties, frames, oriels.
//!
//! Local frame of every part: origin at the middle of the bottom edge of the opening, +Z out of the
//! wall (towards the street), +Y up, units metres. The wall is not part of the result.

use engine_sdk::Vec3;

use super::Surface;
use super::audit::{Check, Finding, SizeBand, Subject};

pub(crate) mod bay;
pub(crate) mod common;
mod door;
pub(crate) mod frame;
mod interior;
pub(crate) mod jetty;
pub(crate) mod quoin;
mod shutter;
pub(crate) mod wall;
mod window;

pub use door::{DoorStyle, Head, STEP, door, door_hole, door_leaf, door_styled};
pub use frame::Brace;
pub use shutter::shutter;
pub use wall::{WallSpec, accepted_patches, wall};
pub use window::{FrameKind, WindowStyle, default_panes, window, window_styled};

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

fn finding(rule: &'static str, what: String) -> Finding {
    Finding { rule, what }
}

fn has(s: &Subject, surface: Surface) -> bool {
    s.parts
        .0
        .get(&surface)
        .is_some_and(|m| !m.indices.is_empty())
}

/// R6: a window has a reveal of 12 cm or more, a sill standing 5 cm proud, lead cames, and a room
/// behind the open panes when it is lit.
fn window_rules(s: &Subject) -> Vec<Finding> {
    if !s.name.starts_with("facade window") {
        return Vec::new();
    }
    let (lo, hi) = s.parts.bounds();
    let mut out = Vec::new();
    if lo.z > -0.12 {
        out.push(finding("R6", format!("reveal only {:.2} m deep", -lo.z)));
    }
    if hi.z < 0.05 {
        out.push(finding(
            "R6",
            format!("sill stands only {:.2} m proud", hi.z),
        ));
    }
    if !has(s, Surface::Lead) {
        out.push(finding("R6", "no lead cames".into()));
    }
    if s.name.contains("lit") && !s.name.contains("unlit") && !has(s, Surface::Interior) {
        out.push(finding("R6", "a lit window with no room behind it".into()));
    }
    if !has(s, Surface::Glass) && !has(s, Surface::GlassDark) {
        out.push(finding("R6", "no glazing".into()));
    }
    out
}

/// R3, R14: a door has boards, ledges and hardware, and stands in a frame of some depth.
fn door_rules(s: &Subject) -> Vec<Finding> {
    if !s.name.starts_with("facade door") {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (surface, what) in [
        (Surface::Plank, "boards"),
        (Surface::Timber, "ledges or frame"),
        (Surface::Iron, "hardware"),
    ] {
        if !has(s, surface) {
            out.push(finding("R14", format!("door has no {what}")));
        }
    }
    let (lo, hi) = s.parts.bounds();
    if hi.z - lo.z < 0.15 {
        out.push(finding(
            "R3",
            format!("door only {:.2} m deep", hi.z - lo.z),
        ));
    }
    out
}

/// R18: a damaged wall shows a substrate in its patches and no soft decal surface.
fn wall_rules(s: &Subject) -> Vec<Finding> {
    if !s.name.starts_with("facade wall damaged") {
        return Vec::new();
    }
    let layers = [
        Surface::Lath,
        Surface::Daub,
        Surface::Brick,
        Surface::RubbleFill,
    ];
    let mut out = Vec::new();
    if !layers.iter().any(|&l| has(s, l)) {
        out.push(finding("R18", "no substrate shows in the patches".into()));
    }
    if has(s, Surface::PlasterDamp) {
        out.push(finding("R18", "plaster loss drawn as a decal".into()));
    }
    out
}

/// R10, R19: nothing of WP2 uses a retired decal or flat window surface.
fn no_retired_surfaces(s: &Subject) -> Vec<Finding> {
    let ours = [
        "window", "door", "wall", "shutter", "oriel", "jetty", "frame", "hero",
    ];
    if !ours.iter().any(|p| s.name.starts_with(p)) {
        return Vec::new();
    }
    [
        Surface::Window,
        Surface::PlasterDamp,
        Surface::VineLeaf,
        Surface::LeafCard,
    ]
    .into_iter()
    .filter(|&r| has(s, r))
    .map(|r| finding("R10", format!("uses retired surface {r:?}")))
    .collect()
}

/// WP2's checks for the audit registry (R3, R6, R10, R14, R18).
#[must_use]
pub fn checks() -> Vec<Check> {
    let c = |rule, name, run| Check { rule, name, run };
    vec![
        c(
            "R6",
            "windows have reveal, sill, cames, glazing",
            window_rules,
        ),
        c(
            "R14",
            "doors have boards, ledges, hardware, depth",
            door_rules,
        ),
        c("R18", "plaster loss exposes a substrate", wall_rules),
        c("R10", "no retired surfaces", no_retired_surfaces),
    ]
}

/// WP2's subjects for the audit registry: its builders at representative arguments.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    let mut v = Vec::new();
    let rect = Rect { w: 0.6, h: 1.05 };
    for (seed, lit, frame) in [
        (1, true, FrameKind::Timber),
        (2, false, FrameKind::Timber),
        (3, true, FrameKind::Stone),
        (4, false, FrameKind::Stone),
    ] {
        let spec = WindowSpec {
            rect,
            reveal: 0.14,
            panes: default_panes(rect),
            quarries: seed % 2 == 1,
            seed,
        };
        let style = WindowStyle {
            frame,
            lit,
            ajar: seed == 1,
            curtain: seed == 3,
            room: true,
        };
        let tag = if lit { "lit" } else { "unlit" };
        v.push(Subject::new(
            format!("facade window {frame:?} {tag} s{seed}"),
            window_styled(&spec, &style),
        ));
    }
    for (i, (w, h, head, stone)) in [
        (1.0, 2.0, Head::Flat, false),
        (1.0, 2.0, Head::Segment(0.22), true),
        (0.95, 2.0, Head::Round, true),
    ]
    .into_iter()
    .enumerate()
    {
        let spec = DoorSpec {
            rect: Rect { w, h },
            boards: 5,
            open: false,
            seed: i as u32,
        };
        let style = DoorStyle {
            head,
            stone,
            hardware: crate::kit::metal::HardwareKind::Ring,
        };
        v.push(Subject::new(
            format!("facade door {head:?} s{i}"),
            door_styled(&spec, &style),
        ));
    }
    let spec = DoorSpec {
        rect: Rect { w: 1.0, h: 2.0 },
        boards: 5,
        open: false,
        seed: 9,
    };
    v.push(Subject {
        size: Some(SizeBand {
            min: Vec3::new(0.95, 1.95, 0.03),
            max: Vec3::new(1.15, 2.15, 0.25),
        }),
        ..Subject::new("facade door leaf with hardware", door_leaf(&spec))
    });
    for open in [false, true] {
        v.push(Subject::new(
            format!("facade shutter open={open}"),
            shutter(&ShutterSpec {
                rect,
                open,
                seed: 4,
            }),
        ));
    }
    let holes = vec![common::rect_poly(1.2, 0.9, 1.8, 1.95)];
    for (outer, name) in [
        (Surface::PlasterCream, "facade wall damaged"),
        (Surface::Ashlar, "facade wall masonry"),
    ] {
        let (p, _) = wall(&WallSpec {
            len: 6.0,
            h: 3.4,
            holes: holes.clone(),
            outer,
            damage: true,
            bands: vec![2.0],
            seed: 11,
            margin: 0.4,
            foot: true,
        });
        v.push(Subject::new(name, p));
    }
    v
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
