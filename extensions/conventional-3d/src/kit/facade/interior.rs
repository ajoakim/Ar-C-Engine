//! The room behind a lit window (R6, R8): a back wall that glows, dark side walls, floor and ceiling
//! so the glow has depth, a ceiling beam, a shelf with two jugs and, for some windows, a curtain.
//! The materials of [`Surface::Interior`] (the bright pool on the back wall) and
//! [`Surface::InteriorDim`] (its falloff on the walls) are emissive; the beam, shelf and jugs are dark
//! wood that read as silhouettes against them.

use engine_sdk::Vec3;

use crate::kit::{Parts, Surface, hash01};

use super::common::{WALL_T, block, v, wood};

/// How far behind the wall's inner face the back wall stands. 0.6 m: deep enough for a shelf and a
/// beam to read as a room, shallow enough that the glowing back wall fills the whole opening from
/// the street at up to about 30 degrees off the normal (it was 0.9 m: a thin strip from the side).
pub const DEPTH: f32 = 0.6;

/// A room for an opening `w` by `h` metres (local frame of the window: origin at the middle of the
/// bottom edge, +Z out). The box lies behind the wall, from z = -[`WALL_T`] to z = -[`WALL_T`] -
/// [`DEPTH`]. It is a little wider than the opening, never taller than 0.3 m beyond it, so a
/// rigid box around the window holds it.
pub(crate) fn interior(w: f32, h: f32, seed: u32, curtain: bool) -> Parts {
    let mut p = Parts::new();
    let (hw, z0) = (w * 0.5 + 0.28, -WALL_T);
    let z1 = z0 - DEPTH;
    let (y0, y1) = (-0.3, h + 0.3);
    // Back wall, facing the window: a dim warm ground with the lamp's bright pool set 4 mm in
    // front of it, inset from the edges so the light falls off towards the corners.
    p.on(Surface::InteriorDim).quad(
        [v(-hw, y0, z1), v(hw, y0, z1), v(hw, y1, z1), v(-hw, y1, z1)],
        1.0,
    );
    let (px, py0, py1, zp) = (hw - 0.3, y0 + 0.3, y1 - 0.25, z1 + 0.004);
    p.on(Surface::Interior).quad(
        [
            v(-px, py0, zp),
            v(px, py0, zp),
            v(px, py1, zp),
            v(-px, py1, zp),
        ],
        1.0,
    );
    // Side walls, floor and ceiling take the glow's falloff, so the room has warm depth.
    let t = p.on(Surface::InteriorDim);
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
    t.quad(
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
        // A curtain tied back to the left, a sixth of the width (a wide one hides the glow): pleats of cloth in front of the back wall.
        let (cx0, cx1) = (-w * 0.5 + 0.02, -w * 0.5 + 0.02 + w * 0.17);
        let zc = z0 - 0.12;
        // Smooth cloth with sine folds (R30), gathered at the tie-back.
        // Folds run down the cloth, so three rows are enough; the columns carry the pleats.
        let (rows, cols) = (3usize, 29usize);
        let grid: Vec<Vec<Vec3>> = (0..rows)
            .map(|i| {
                let y = h * 0.1 + (h + 0.1 - h * 0.1) * i as f32 / (rows - 1) as f32;
                (0..cols)
                    .map(|j| {
                        let t = j as f32 / (cols - 1) as f32;
                        let fold = 0.03 * (t * 7.0 * std::f32::consts::TAU).sin();
                        v(cx0 + (cx1 - cx0) * t, y, zc + fold * (1.0 - 0.3 * y / h))
                    })
                    .collect()
            })
            .collect();
        crate::kit::cloth::skin::cloth(
            p.on(Surface::CanvasWhite),
            &grid,
            super::common::tile_of(Surface::CanvasWhite),
            0.01,
        );
    }
    p
}
