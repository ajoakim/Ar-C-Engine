//! The oriel (02, "stepped corbels, not a cone"): a canted bay of three lights on four tiers of
//! corbels, with a plaster apron, a head panel, corner posts, a small roof and a lit room card on
//! the wall behind it.
//!
//! Local frame: origin on the wall face at the middle of the bay, y = 0 the top of its floor
//! slab, +Z out of the wall.

use std::f32::consts::FRAC_PI_4;

use engine_sdk::{Quat, Vec3};

use crate::kit::{Parts, Surface, hash01};

use super::common::{block, tile_of, v, wood};
use super::window::{FrameKind, WindowStyle, default_panes, window_styled};
use super::{Rect, WindowSpec};

/// Height of the window band above the floor.
pub const SILL: f32 = 0.8;
/// Clear height of the lights.
pub const LIGHT_H: f32 = 1.25;
/// Total height of the bay body, floor slab to roof plate.
pub const HEIGHT: f32 = 2.4;

/// The plan ring of the bay at projection `p`: wall width `w`, 45 degree flanks.
fn plan(w: f32, p: f32) -> [[f32; 2]; 4] {
    let wf = w - 2.0 * p;
    [
        [-wf * 0.5, p],
        [wf * 0.5, p],
        [w * 0.5, 0.0],
        [-w * 0.5, 0.0],
    ]
}

fn ring(pts: &[[f32; 2]; 4], y: f32, grow: f32) -> Vec<Vec3> {
    let c = (
        pts.iter().map(|q| q[0]).sum::<f32>() / 4.0,
        pts.iter().map(|q| q[1]).sum::<f32>() / 4.0,
    );
    pts.iter()
        .map(|q| {
            // The back edge stays on the wall; only the three outer edges grow.
            let (dx, dz) = (q[0] - c.0, q[1] - c.1);
            let l = dx.hypot(dz).max(1e-3);
            let z = if q[1] < 0.01 {
                q[1]
            } else {
                q[1] + grow * dz / l
            };
            v(q[0] + grow * dx / l, y, z)
        })
        .collect()
}

/// An oriel `w` wide (2.0 to 2.4) that projects `proj` (0.5 to 0.6) from the wall.
#[must_use]
pub fn oriel(w: f32, proj: f32, seed: u32, lit: bool, plaster: Surface, timber: Surface) -> Parts {
    let mut p = Parts::new();
    let pts = plan(w, proj);
    // Four tiers of corbels, each a slab 0.12 thick that reaches further out than the one under it.
    for t in 0..4u32 {
        let pt = plan(w, proj * (t as f32 + 1.0) / 4.0);
        let y1 = -0.14 - 0.12 * (3 - t) as f32 + 0.0;
        let y0 = y1 - 0.12;
        // Each slab is chamfered under its nose (2 cm in, 9 cm up) so the underside catches light
        // as a sloped face, not a flat dark box.
        let rings = [
            ring(&pt, y0, -0.02),
            ring(&pt, y0 + 0.09, 0.0),
            ring(&pt, y1, 0.0),
        ];
        p.on(timber).loft(&rings, true, tile_of(timber));
    }
    // Floor slab, apron, head panel.
    let (slab0, slab1) = (ring(&pts, -0.14, 0.04), ring(&pts, 0.0, 0.04));
    p.on(timber).loft(&[slab0, slab1], true, tile_of(timber));
    p.on(plaster).loft(
        &[ring(&pts, 0.0, 0.0), ring(&pts, SILL, 0.0)],
        true,
        tile_of(plaster),
    );
    let (yh0, yh1) = (SILL + LIGHT_H, HEIGHT);
    p.on(plaster).loft(
        &[ring(&pts, yh0, 0.0), ring(&pts, yh1, 0.0)],
        true,
        tile_of(plaster),
    );
    // Corner posts of the band.
    for q in &pts[..2] {
        wood(
            &mut p,
            timber,
            v(q[0], SILL, q[1]),
            v(q[0], yh0, q[1]),
            0.12,
            0.12,
            Vec3::X,
            seed,
        );
    }
    // Lit room: a glowing card on the wall behind the lights.
    if lit {
        p.on(Surface::Interior).quad(
            [
                v(-w * 0.5 + 0.1, SILL + 0.3, 0.03),
                v(w * 0.5 - 0.1, SILL + 0.3, 0.03),
                v(w * 0.5 - 0.1, yh0 - 0.25, 0.03),
                v(-w * 0.5 + 0.1, yh0 - 0.25, 0.03),
            ],
            1.0,
        );
        // Wainscot below and a frieze above: dark panelling frames the glow.
        for (y0, y1) in [(SILL, SILL + 0.3), (yh0 - 0.25, yh0)] {
            block(
                &mut p,
                Surface::Timber,
                v(-w * 0.5 + 0.12, y0, 0.02),
                v(w * 0.5 - 0.12, y1, 0.05),
                seed.wrapping_add(y0.to_bits()),
            );
        }
        // The room has depth: side boards and a ceiling beam stand out of the card, a shelf with
        // two jugs on it, so the glow reads as a room and not as a flat yellow sheet.
        let x = w * 0.5 - 0.1;
        for sx in [-1.0f32, 1.0] {
            block(
                &mut p,
                Surface::Timber,
                v(sx * x - 0.02 * sx - 0.02, SILL, 0.03),
                v(sx * x - 0.02 * sx + 0.02, yh0, 0.32),
                seed.wrapping_add(sx as i32 as u32),
            );
        }
        wood(
            &mut p,
            Surface::Timber,
            // Its ends lie inside the side boards (their faces never share a plane).
            v(-x + 0.02, yh0 - 0.1, 0.3),
            v(x - 0.02, yh0 - 0.1, 0.3),
            0.14,
            0.16,
            Vec3::Y,
            seed,
        );
        let (sy, sh) = (
            SILL + 0.35 + 0.2 * hash01(seed, 7),
            (hash01(seed, 8) - 0.5) * w * 0.3,
        );
        block(
            &mut p,
            Surface::Timber,
            v(sh - 0.3, sy, 0.03),
            v(sh + 0.3, sy + 0.025, 0.2),
            seed,
        );
        for (k, dx) in [-0.15f32, 0.1].into_iter().enumerate() {
            let hh = 0.12 + 0.05 * hash01(seed, 9 + k as u32);
            block(
                &mut p,
                Surface::Ceramic,
                v(sh + dx - 0.04, sy + 0.025, 0.06),
                v(sh + dx + 0.04, sy + 0.025 + hh, 0.14),
                seed.wrapping_add(k as u32),
            );
        }
    }
    // Three lights: front and two flanks. The window's reveal sits inside the band, so its frame
    // stands at the face of the bay.
    let faces: [(f32, f32, f32, f32); 3] = {
        let wf = w - 2.0 * proj;
        let flank = proj * std::f32::consts::SQRT_2;
        [
            (0.0, proj, 0.0, wf - 0.2),
            (-(wf + w) * 0.25, proj * 0.5, -FRAC_PI_4, flank - 0.2),
            ((wf + w) * 0.25, proj * 0.5, FRAC_PI_4, flank - 0.2),
        ]
    };
    for (i, (cx, cz, yaw, ww)) in faces.into_iter().enumerate() {
        let rect = Rect {
            w: ww.min(0.9),
            h: LIGHT_H,
        };
        let spec = WindowSpec {
            rect,
            reveal: 0.12,
            panes: default_panes(rect),
            quarries: false,
            seed: seed.wrapping_add(i as u32 * 17),
        };
        let style = WindowStyle {
            frame: FrameKind::Timber,
            lit,
            ajar: false,
            curtain: false,
            room: false,
        };
        let wdw = window_styled(&spec, &style);
        let at = v(cx, SILL, cz);
        p.place(
            &wdw,
            Quat::from_rotation_y(yaw),
            at + Quat::from_rotation_y(yaw) * v(0.0, 0.0, 0.0),
        );
    }
    // A small roof: a flat hip that rises 0.5 over the plan, with an overhang.
    let eave = ring(&pts, yh1, 0.1);
    let apex: Vec<Vec3> = pts
        .iter()
        .map(|q| {
            v(
                q[0] * 0.25,
                yh1 + 0.5,
                if q[1] < 0.01 { q[1] } else { q[1] * 0.5 },
            )
        })
        .collect();
    p.on(Surface::Tile)
        .loft(&[eave, apex], true, tile_of(Surface::Tile) * 0.7);
    let _ = hash01(seed, 0);
    p
}
