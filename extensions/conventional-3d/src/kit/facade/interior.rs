//! The room behind a lit window (R6, R8): a back wall that glows, dark side walls, floor and ceiling
//! so the glow has depth, a ceiling beam, a shelf with two jugs and, for some windows, a curtain.
//! The material of [`Surface::Interior`] is emissive, so only the back wall uses it; the rest is
//! dark wood that reads as depth against it.

use crate::kit::{Parts, Surface, hash01};

use super::common::{WALL_T, block, v, wood};

/// How far behind the wall's inner face the back wall stands (R6: 0.9 m behind the window).
pub const DEPTH: f32 = 0.9;

/// A room for an opening `w` by `h` metres (local frame of the window: origin at the middle of the
/// bottom edge, +Z out). The box lies behind the wall, from z = -[`WALL_T`] to z = -[`WALL_T`] -
/// [`DEPTH`]. It is a little wider than the opening, never taller than 0.3 m beyond it, so a
/// rigid box around the window holds it.
pub(crate) fn interior(w: f32, h: f32, seed: u32, curtain: bool) -> Parts {
    let mut p = Parts::new();
    let (hw, z0) = (w * 0.5 + 0.2, -WALL_T);
    let z1 = z0 - DEPTH;
    let (y0, y1) = (-0.3, h + 0.3);
    // Back wall, facing the window.
    p.on(Surface::Interior).quad(
        [v(-hw, y0, z1), v(hw, y0, z1), v(hw, y1, z1), v(-hw, y1, z1)],
        1.0,
    );
    // Side walls, floor and ceiling (dark boards).
    let t = p.on(Surface::Timber);
    t.quad(
        [
            v(-hw, y0, z0),
            v(-hw, y0, z1),
            v(-hw, y1, z1),
            v(-hw, y1, z0),
        ],
        1.0,
    );
    t.quad(
        [v(hw, y0, z1), v(hw, y0, z0), v(hw, y1, z0), v(hw, y1, z1)],
        1.0,
    );
    t.quad(
        [v(-hw, y1, z1), v(hw, y1, z1), v(hw, y1, z0), v(-hw, y1, z0)],
        1.0,
    );
    p.on(Surface::Plank).quad(
        [v(-hw, y0, z0), v(hw, y0, z0), v(hw, y0, z1), v(-hw, y0, z1)],
        1.0,
    );
    // A ceiling beam across the room, 0.4 m behind the wall.
    wood(
        &mut p,
        Surface::Timber,
        v(-hw, y1 - 0.09, z0 - 0.4),
        v(hw, y1 - 0.09, z0 - 0.4),
        0.16,
        0.18,
        v(0.0, 1.0, 0.0),
        seed,
    );
    // A shelf on the back wall with two jugs: something to read as a silhouette.
    let sy = h * (0.35 + 0.2 * hash01(seed, 7));
    let sx = (hash01(seed, 8) - 0.5) * w * 0.4;
    block(
        &mut p,
        Surface::Timber,
        v(sx - 0.3, sy, z1 + 0.0),
        v(sx + 0.3, sy + 0.025, z1 + 0.16),
        seed,
    );
    for (k, dx) in [-0.15f32, 0.1].into_iter().enumerate() {
        let hh = 0.12 + 0.05 * hash01(seed, 9 + k as u32);
        block(
            &mut p,
            Surface::Ceramic,
            v(sx + dx - 0.04, sy + 0.025, z1 + 0.04),
            v(sx + dx + 0.04, sy + 0.025 + hh, z1 + 0.12),
            seed + k as u32,
        );
    }
    if curtain {
        // A curtain tied back to the left: pleats of cloth in front of the back wall.
        let (cx0, cx1) = (-w * 0.5 + 0.02, -w * 0.5 + 0.02 + w * 0.34);
        let zc = z0 - 0.12;
        let n = 7;
        let c = p.on(Surface::CanvasWhite);
        for i in 0..n {
            let (a, b) = (
                cx0 + (cx1 - cx0) * i as f32 / n as f32,
                cx0 + (cx1 - cx0) * (i + 1) as f32 / n as f32,
            );
            let (za, zb) = (
                zc + if i % 2 == 0 { 0.0 } else { 0.035 },
                zc + if i % 2 == 0 { 0.035 } else { 0.0 },
            );
            c.quad(
                [
                    v(a, h * 0.1, za),
                    v(b, h * 0.1, zb),
                    v(b, h + 0.1, zb),
                    v(a, h + 0.1, za),
                ],
                0.25,
            );
        }
    }
    p
}
