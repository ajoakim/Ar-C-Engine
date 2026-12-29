//! The jetty (D12, R4): a bressumer 0.22 x 0.28 carries the upper storey over joists at 0.5 m
//! centres, with a plank deck above them and a chamfered knee brace every 1.2 m from the wall to
//! the beam. Nothing stops in mid-air: braces start on the wall and end under the bressumer.
//!
//! Built in the frame of the wall below: x along the front, z out of the front plane of the lower
//! wall, y up with the floor of the jettied storey at `y_floor`.

use engine_sdk::Vec3;

use crate::kit::{Parts, Surface};

use super::common::{v, wood};

/// The underside of an overhang of `j` metres across `x0..x1`: bressumer, joists, deck, braces.
#[allow(clippy::too_many_arguments)]
pub(crate) fn jetty(
    p: &mut Parts,
    timber: Surface,
    x0: f32,
    x1: f32,
    zf: f32,
    y_floor: f32,
    j: f32,
    key: u32,
) {
    if j < 0.05 {
        return;
    }
    // Bressumer: its face is 3 cm in front of the plaster of the upper wall.
    let zb = zf + j - 0.07;
    wood(
        p,
        timber,
        v(x0 - 0.04, y_floor - 0.14, zb),
        v(x1 + 0.04, y_floor - 0.14, zb),
        0.22,
        0.28,
        Vec3::Y,
        key,
    );
    // Joists: 0.10 wide, 0.14 high, from the wall to the bressumer, under the deck.
    let n = (((x1 - x0) / 0.5).round() as u32).max(1);
    for i in 0..=n {
        let x = x0 + 0.1 + (x1 - x0 - 0.2) * i as f32 / n as f32;
        wood(
            p,
            timber,
            v(x, y_floor - 0.14, zf),
            v(x, y_floor - 0.14, zb - 0.11),
            0.1,
            0.14,
            Vec3::Y,
            key + 1 + i,
        );
    }
    // Deck: planks between the joists, facing down.
    p.on(Surface::Plank).quad(
        [
            v(x0, y_floor - 0.07, zb - 0.11),
            v(x0, y_floor - 0.07, zf),
            v(x1, y_floor - 0.07, zf),
            v(x1, y_floor - 0.07, zb - 0.11),
        ],
        1.0,
    );
    // Knee braces every 1.2 m: from the wall 0.7 m below the beam to its underside.
    let k = (((x1 - x0) / 1.2).round() as u32).max(2);
    for i in 0..k {
        let x = x0 + (x1 - x0) * (i as f32 + 0.5) / k as f32;
        wood(
            p,
            timber,
            v(x, y_floor - 0.85, zf - 0.02),
            v(x, y_floor - 0.28, zb - 0.04),
            0.11,
            0.13,
            Vec3::X,
            key + 50 + i,
        );
    }
}
