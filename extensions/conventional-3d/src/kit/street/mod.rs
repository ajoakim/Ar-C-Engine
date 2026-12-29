//! Street structures and props (village redesign, WP5). Owner: WP5 (`kit/street/*`,
//! `kit/structures.rs`, `kit/props.rs`, `kit/clutter.rs`, `kit/terrain.rs`, `kit/buildings.rs`).
//! Step 0 gives these today's geometry behind the new names so callers can switch now; WP5 replaces
//! the bodies (new files in this directory) without changing the signatures.

use super::audit::{Check, Subject};
use super::{Parts, props, structures, town};

/// A stone bridge of `spans` arches of `span` metres, `width` wide, deck at `deck` (R16, R32).
#[must_use]
pub fn bridge(spans: u32, span: f32, width: f32, deck: f32) -> Parts {
    town::stone_bridge(spans, span, width, deck)
}

/// A fountain of radius `r`, 48/32/48 segments (ADR-0167).
#[must_use]
pub fn fountain(r: f32) -> Parts {
    town::fountain(r)
}

/// A flight of stone stairs climbing `rise` metres, `width` wide (rise 0.14 to 0.18, tread 0.28 to
/// 0.34).
#[must_use]
pub fn stairs(rise: f32, width: f32) -> Parts {
    structures::exterior_stair(rise, width)
}

/// A lane arch spanning `span` metres through a block `depth` deep.
#[must_use]
pub fn arch(span: f32, depth: f32) -> Parts {
    structures::lane_arch(span, depth)
}

/// A barrel, 24 or more segments around (R32). `seed` is reserved for variation.
#[must_use]
pub fn barrel(_seed: u32) -> Parts {
    props::barrel(0.95, 0.38)
}

/// A crate with slat gaps and corner battens (R33). `seed` is reserved for variation.
#[must_use]
pub fn crate_box(_seed: u32) -> Parts {
    props::crate_box(0.7)
}

/// What kind of prop a placement is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    /// A barrel.
    Barrel,
    /// A crate.
    Crate,
    /// A bench.
    Bench,
    /// A stack of firewood.
    Firewood,
    /// A potted shrub (`plants::shrub`).
    Shrub,
    /// A handcart.
    Cart,
}

/// One placed prop: ground position (x, z), yaw in radians and the seed of its builder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// What it is.
    pub kind: PropKind,
    /// Position on the ground plane (x, z) in street space.
    pub at: [f32; 2],
    /// Rotation about +Y.
    pub yaw: f32,
    /// Seed for its builder.
    pub seed: u32,
}

/// A street as the dressing sees it: the centreline, its width and the two frontage lines.
#[derive(Debug, Clone, PartialEq)]
pub struct StreetSpec {
    /// Centreline points (x, z), at least two.
    pub centreline: Vec<[f32; 2]>,
    /// Width between facades in metres.
    pub width: f32,
}

/// Clustered street dressing (R34): 1 to 3 props per cluster, 3 to 9 m between clusters, against
/// walls and doorsteps, never on the centreline of a street under 7 m wide. WP5 implements it;
/// WP6 consumes it. No dressing yet.
#[must_use]
pub fn dressing(_street: &StreetSpec, _seed: u32) -> Vec<Placed> {
    Vec::new()
}

/// WP5's checks for the audit registry (R16, R32, stairs, watertight bridge).
#[must_use]
pub fn checks() -> Vec<Check> {
    Vec::new()
}

/// WP5's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reexports_build_what_they_built_before() {
        assert_eq!(barrel(1), props::barrel(0.95, 0.38));
        assert!(bridge(3, 6.0, 4.0, 2.0).triangles() > 0);
        assert!(stairs(1.5, 1.2).triangles() > 0);
        assert!(arch(3.0, 4.0).triangles() > 0);
        assert!(fountain(2.0).triangles() > 0 && crate_box(3).triangles() > 0);
    }
}
