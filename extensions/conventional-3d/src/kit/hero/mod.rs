//! The eight hero building types of the village redesign (01-design-brief section 4). Owner: WP2
//! (`kit/hero/*`); WP6 picks a kind per lot. Until WP2 lands every kind returns today's
//! [`townhouse`], so the plan can be laid out and walked with the old art.

use engine_sdk::Vec3;

use super::audit::Subject;
use super::{Parts, TownSpec, townhouse};

/// The hero types A to H of 01-design-brief section 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeroKind {
    /// A: burgher timber-frame house.
    Burgher,
    /// B: stone-ground merchant house.
    Merchant,
    /// C: narrow plastered house.
    Narrow,
    /// D: the inn.
    Inn,
    /// E: the Rathaus with its arcade.
    Rathaus,
    /// F: the gate tower.
    GateTower,
    /// G: the church.
    Church,
    /// H: the mill and quay house.
    Mill,
}

/// The plot a hero stands on, in metres: width along the street, depth back from it, storeys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lot {
    /// Width along the street.
    pub width: f32,
    /// Depth from the street front.
    pub depth: f32,
    /// Storeys.
    pub floors: u32,
}

/// A hero building of `kind` on `lot`, with its collision points (like [`townhouse`]). Origin in
/// the middle of the footprint at ground level, front facing +Z.
#[must_use]
pub fn hero(_kind: HeroKind, lot: &Lot, seed: u32) -> (Parts, Vec<Vec3>) {
    townhouse(&TownSpec::from_seed(seed, lot.width, lot.depth, lot.floors))
}

/// WP2's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_still_builds_a_townhouse() {
        let lot = Lot {
            width: 7.0,
            depth: 9.0,
            floors: 3,
        };
        let (a, _) = hero(HeroKind::Burgher, &lot, 3);
        let (b, _) = hero(HeroKind::Inn, &lot, 3);
        assert!(a.triangles() > 0 && a == b);
    }
}
