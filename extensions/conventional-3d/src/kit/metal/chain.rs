//! Chains: oval links of 25 mm, each turned a quarter turn from the last (R13).

use engine_sdk::Vec3;

use super::wire_ring;
use crate::kit::{Parts, Surface};

/// Half the centre-line length of a link (outer length 2 * (0.0105 + 0.002) = 25 mm).
const HALF_LEN: f32 = 0.0105;
/// Half the centre-line width.
const HALF_WIDTH: f32 = 0.0045;
/// Wire radius.
const WIRE: f32 = 0.002;
/// Distance from link to link along the chain (inner length minus a wire).
pub(crate) const PITCH: f32 = 0.0165;

/// A chain hanging from y = 0 down `len` metres: the first link's top is at y = 0 and the
/// links alternate between the x-y plane and the y-z plane, so the first one (in y-z) threads a
/// ring lying in the x-y plane. Torus links of 8 x 6 segments.
pub fn chain(len: f32) -> Parts {
    links((((len - 2.0 * (HALF_LEN + WIRE)) / PITCH).floor().max(0.0) as u32) + 1)
}

/// `n` links hanging from y = 0 (the first link in the y-z plane, so an odd `n` ends in one too).
pub(crate) fn links(n: u32) -> Parts {
    let mut p = Parts::new();
    let m = p.on(Surface::Iron);
    for k in 0..n {
        let y = -(HALF_LEN + WIRE) - PITCH * k as f32;
        let across = if k % 2 == 0 { Vec3::Z } else { Vec3::X };
        wire_ring(
            m,
            Vec3::new(0.0, y, 0.0),
            (Vec3::Y, across),
            (HALF_LEN, HALF_WIDTH),
            WIRE,
            (8, 6),
        );
    }
    p
}

/// Height of a chain of `n` links from its top to the bottom of its last link.
pub(crate) fn drop_n(n: u32) -> f32 {
    2.0 * (HALF_LEN + WIRE) + PITCH * n.saturating_sub(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_25_mm_and_alternate_and_the_chain_is_as_long_as_asked() {
        let c = chain(0.3);
        let (lo, hi) = c.bounds();
        let n = ((0.3 - 2.0 * (HALF_LEN + WIRE)) / PITCH).floor() as u32 + 1;
        // Alternate links reach 13 mm to one side and the other, so the chain is 13 mm each way.
        assert!((hi.x - lo.x - 2.0 * (HALF_WIDTH + WIRE)).abs() < 2e-3);
        assert!((hi.z - lo.z - 2.0 * (HALF_WIDTH + WIRE)).abs() < 2e-3);
        assert!((hi.y - lo.y - drop_n(n)).abs() < 2e-3, "{}", hi.y - lo.y);
        assert!(drop_n(n) <= 0.3 && drop_n(n) > 0.28);
        // Triangle budget: about a hundred per link.
        assert!(c.triangles() < 20 * 120, "{}", c.triangles());
    }

    #[test]
    fn a_chain_is_never_empty() {
        assert!(chain(0.01).triangles() > 0);
    }
}
