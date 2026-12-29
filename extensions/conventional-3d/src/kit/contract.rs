//! Types shared by the street-detail work packages (village redesign, step 0 contract). Frozen:
//! a package that needs another field or variant asks for a tiny integration commit instead of
//! editing this file inside its own branch.

use engine_sdk::Vec3;

/// How a free end of a part is finished (R4): an end without one of these must touch another
/// surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    /// A cap or end plate (gutter end, pipe cap, beam end grain cover).
    Cap,
    /// A boot or shoe (the bottom of a downpipe).
    Shoe,
    /// A finial or knob.
    Finial,
}

/// The free end of a beam, pipe, sill, quoin or shutter, at `at` in the part's own space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FreeEnd {
    /// Position of the end.
    pub at: Vec3,
    /// Unit direction the end faces (out of the part, into the wall it meets): the part's own end
    /// face has this normal, so the audit ignores faces that point this way.
    pub dir: Vec3,
    /// How it is finished; `None` means it must meet another surface within 2 cm.
    pub terminal: Option<Terminal>,
}

/// A point where a hanging or standing part must touch its support (R5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// Position of the contact.
    pub at: Vec3,
    /// Unit direction towards the support (down for a sill, back for a bracket).
    pub dir: Vec3,
}

/// What a round part is, for the minimum segment count of R32.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundKind {
    /// Barrel body.
    Barrel,
    /// Barrel hoop.
    Hoop,
    /// Flower pot.
    Pot,
    /// Lamp column.
    LampColumn,
    /// Turret cone.
    TurretCone,
    /// Fountain basin (48 around).
    Fountain,
    /// Downpipe or gutter section (R11: 12 to 16 sides).
    Pipe,
    /// Stem or cane tube (R23: 8 sides).
    Stem,
}

impl RoundKind {
    /// The least number of segments around that R32 (and R11, R23) allows.
    #[must_use]
    pub fn min_segments(self) -> u32 {
        match self {
            Self::Barrel | Self::Pot => 24,
            Self::Hoop | Self::LampColumn => 16,
            Self::TurretCone => 32,
            Self::Fountain => 48,
            Self::Pipe => 12,
            Self::Stem => 8,
        }
    }
}

/// A round part and the segment count it was built with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Round {
    /// What it is.
    pub kind: RoundKind,
    /// Segments around.
    pub segments: u32,
}

/// Declarations a builder makes about its own geometry so the audit (`kit::audit`) can check rules
/// that cannot be read from triangles alone. Builders that declare nothing audit clean.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    /// Free ends (R4).
    pub ends: Vec<FreeEnd>,
    /// Points of hanging or standing parts that must touch a support (R5).
    pub hangs: Vec<Contact>,
    /// Round parts (R32).
    pub rounds: Vec<Round>,
    /// Where wall fittings (downpipe clips, lantern and sign brackets) are fixed to a wall (R36).
    pub mounts: Vec<Vec3>,
    /// Boxes (low, high) of the openings of a wall with their frames and open shutters: no
    /// mount may stand in one (R36).
    pub keepouts: Vec<(Vec3, Vec3)>,
}

/// The painted emblems of signs and banners (R29): one cell each of the atlas in `texgen::emblems`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Emblem {
    /// Key.
    Key,
    /// Pretzel.
    Pretzel,
    /// Bottle.
    Bottle,
    /// Boot.
    Boot,
    /// Scissors.
    Scissors,
    /// Loaf.
    Loaf,
    /// Barrel.
    Barrel,
    /// Crown.
    Crown,
    /// Fish.
    Fish,
    /// Anvil.
    Anvil,
}

impl Emblem {
    /// Every emblem, in atlas order (the index is the cell).
    pub const ALL: [Self; 10] = [
        Self::Key,
        Self::Pretzel,
        Self::Bottle,
        Self::Boot,
        Self::Scissors,
        Self::Loaf,
        Self::Barrel,
        Self::Crown,
        Self::Fish,
        Self::Anvil,
    ];
}
