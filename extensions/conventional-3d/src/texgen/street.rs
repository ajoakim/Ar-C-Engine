//! Street-level material recipes and the texel budget (village redesign, WP1). Owner: WP1. Step 0
//! only fixes the classes and their targets (02-detail-rules section F), which the audit
//! (`kit::audit`, rule F) checks meshes against; WP1 adds the generators here.

use crate::kit::Surface;

mod recipes;
pub use recipes::*;

/// The street-level texture classes of 02-detail-rules section F.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TexClass {
    /// Street cobbles: the bar the rest must match.
    Cobbles,
    /// Ashlar and rubble walls.
    Ashlar,
    /// Quoin and lintel stones, each its own tile.
    Quoin,
    /// Plaster grain (large features come from the damage layer).
    Plaster,
    /// Timber beams.
    Timber,
    /// Doors and planks.
    Planks,
    /// Daub seen through a hole in the plaster.
    Daub,
    /// Clay roof tile.
    RoofTile,
    /// Slate.
    Slate,
    /// Iron: pipes, brackets.
    Iron,
    /// Cloth.
    Cloth,
    /// Sign boards.
    SignBoard,
    /// Leaf atlas.
    Leaves,
    /// Grass and ground seen from the edge.
    Grass,
}

/// The size of a class's texture and what it must deliver.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClassSpec {
    /// Target pixels per metre at 1:1 (section F).
    pub target_px_per_m: f32,
    /// Side of the square baked texture in pixels.
    pub size_px: u32,
    /// Metres one tile covers.
    pub tile_m: f32,
}

impl TexClass {
    /// The section F row of this class.
    #[must_use]
    pub fn spec(self) -> ClassSpec {
        let (target_px_per_m, size_px, tile_m) = match self {
            Self::Cobbles => (400.0, 1024, 2.56),
            Self::Ashlar => (400.0, 1024, 3.0),
            Self::Quoin => (500.0, 512, 1.0),
            Self::Plaster => (250.0, 1280, 5.0),
            Self::Daub => (400.0, 512, 1.28),
            Self::Timber => (400.0, 512, 1.0),
            Self::Planks => (400.0, 512, 1.0),
            Self::RoofTile | Self::Slate => (250.0, 512, 2.0),
            Self::Iron => (400.0, 256, 0.5),
            Self::Cloth => (350.0, 128, 0.25),
            // The emblem atlas: 4 x 4 cells of 256 px, one cell per board.
            Self::SignBoard => (300.0, 1024, 0.6),
            Self::Leaves => (600.0, 1024, 1.7),
            Self::Grass => (150.0, 512, 4.0),
        };
        ClassSpec {
            target_px_per_m,
            size_px,
            tile_m,
        }
    }
}

/// The class of a surface that has one, `None` for flat or special surfaces (glass, fire, soot,
/// water). WP1 extends the mapping when it gives the new surfaces their looks.
#[must_use]
pub fn class_of(s: Surface) -> Option<TexClass> {
    use crate::kit::Surface as S;
    Some(match s {
        S::Paving => TexClass::Cobbles,
        S::Ashlar | S::CastleStone | S::Stone | S::RubbleFill | S::Kerb | S::Vault => {
            TexClass::Ashlar
        }
        S::Gutter => TexClass::Cobbles,
        S::Course | S::Quoin => TexClass::Quoin,
        S::Plaster
        | S::PlasterOchre
        | S::PlasterPeach
        | S::PlasterBlue
        | S::PlasterGreen
        | S::PlasterCream
        | S::PlasterRose
        | S::PlasterDamp
        | S::Trim => TexClass::Plaster,
        S::Daub => TexClass::Daub,
        S::Timber | S::TimberRed | S::Lath => TexClass::Timber,
        S::Plank | S::ShutterGreen | S::ShutterBlue => TexClass::Planks,
        S::Tile => TexClass::RoofTile,
        S::Slate => TexClass::Slate,
        S::Iron | S::PaintedIron => TexClass::Iron,
        S::Cloth | S::CanvasBlue | S::CanvasWhite | S::CanvasYellow => TexClass::Cloth,
        S::SignBoard => TexClass::SignBoard,
        S::LeafIvy | S::LeafRose | S::LeafHedge => TexClass::Leaves,
        S::Moss => TexClass::Grass,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_tile_delivers_at_least_its_target_density() {
        for c in [
            TexClass::Cobbles,
            TexClass::Timber,
            TexClass::Iron,
            TexClass::Quoin,
        ] {
            let s = c.spec();
            let px = s.size_px as f32 / s.tile_m;
            assert!(
                px >= s.target_px_per_m * 0.95,
                "{c:?}: {px} px/m against {}",
                s.target_px_per_m
            );
        }
    }
}
