//! The public buildings: Rathaus, gate tower, church, mill (01 section 4 E to H).

use engine_sdk::Vec3;

use super::{HeroKind, Lot};
use crate::kit::Parts;

pub(super) fn hero(_kind: HeroKind, _lot: &Lot, _seed: u32) -> (Parts, Vec<Vec3>) {
    (Parts::new(), Vec::new())
}
