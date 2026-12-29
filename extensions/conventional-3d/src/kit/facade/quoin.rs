//! Quoins and plinths (R9, R35): corner stones 0.30 to 0.45 long and 0.22 to 0.30 high, 3 cm
//! proud, alternating long and short in a vertical run, each its own block with its own crop of the
//! stone tile; a stone plinth that stands 4 cm proud with a kerb stone in front of it.

use crate::kit::{Parts, Surface, hash01};

use super::common::{block, v};

/// How far a quoin stands out of the wall: clear of the 4 cm of a timber frame, so their faces never share a plane.
const PROUD: f32 = 0.055;

/// Which corner of a wall the run stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// The left corner seen from outside (the building lies to +x of it).
    Left,
    /// The right corner.
    Right,
}

/// A run of quoins up the corner where the front plane `z = zf` meets the side plane at `x = xc`,
/// from `y0` to `y1`. The courses divide the height evenly (0.22 to 0.30 each), so the run starts
/// and ends flush: no stone floats or stops short of a plinth, a string course or the eave.
pub(crate) fn run(p: &mut Parts, corner: Corner, xc: f32, zf: f32, y0: f32, y1: f32, key: u32) {
    let n = (((y1 - y0) / 0.26).round() as u32).max(1);
    let dy = (y1 - y0) / n as f32;
    let s = if corner == Corner::Left { 1.0 } else { -1.0 };
    for j in 0..n {
        let long = j % 2 == 0;
        let jitter = |k: u32| (hash01(key, j * 5 + k) - 0.5) * 0.04;
        let (a, b) = if long {
            (0.42 + jitter(0), 0.26 + jitter(1))
        } else {
            (0.26 + jitter(2), 0.42 + jitter(3))
        };
        let (ya, yb) = (y0 + dy * j as f32 + 0.004, y0 + dy * (j + 1) as f32 - 0.004);
        // The stone wraps the corner: `a` along the front face, `b` along the side face.
        let (xa, xb) = (xc - s * PROUD, xc + s * a);
        block(
            p,
            Surface::Quoin,
            v(xa.min(xb), ya, zf - b),
            v(xa.max(xb), yb, zf + PROUD),
            key.wrapping_mul(31).wrapping_add(j),
        );
    }
}

/// A stone plinth along the front `x0..x1` at plane `zf`, `h` high, 4 cm proud, with a kerb stone
/// in front. `gap` leaves a door's width free.
pub(crate) fn plinth_front(
    p: &mut Parts,
    x0: f32,
    x1: f32,
    zf: f32,
    h: f32,
    gap: Option<(f32, f32)>,
    key: u32,
) {
    // The ends stand 1 cm in from the corners: no face shares a plane with a side wall.
    let (x0, x1) = (x0 + 0.01, x1 - 0.01);
    let spans: Vec<(f32, f32)> = match gap {
        Some((a, b)) => vec![(x0, a.max(x0)), (b.min(x1), x1)],
        None => vec![(x0, x1)],
    };
    for (i, (a, b)) in spans.into_iter().enumerate() {
        if b - a < 0.05 {
            continue;
        }
        block(
            p,
            Surface::Stone,
            v(a, 0.0, zf - 0.2),
            v(b, h, zf + 0.04),
            key + i as u32,
        );
        // Kerb: 15 cm of stone along the foot, a hand's width proud of the plinth.
        block(
            p,
            Surface::Kerb,
            v(a, 0.0, zf + 0.04),
            v(b, 0.12, zf + 0.2),
            key + 10 + i as u32,
        );
    }
}

/// A plinth along a side face `z0..z1` at plane `xf` (outwards `s` = +1 or -1).
pub(crate) fn plinth_side(p: &mut Parts, z0: f32, z1: f32, xf: f32, s: f32, h: f32, key: u32) {
    let (xa, xb) = (xf - s * 0.2, xf + s * 0.04);
    block(
        p,
        Surface::Stone,
        v(xa.min(xb), 0.0, z0 + 0.01),
        v(xa.max(xb), h, z1 - 0.01),
        key,
    );
}
