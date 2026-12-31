//! A wall as two layers (R18): a core 0.265 m thick and, in front of it, a plaster layer 3.5 cm
//! thick whose lost patches are real holes with hard edges. What shows in a hole is its own
//! material with relief: laths over daub, bricks in joints, or rubble stones. Openings cut both
//! layers. A masonry wall is one layer of stone.
//!
//! Local frame: x along the wall from its left edge (seen from outside) to `len`, y up from the
//! foot, z = 0 the outer plaster face, the wall behind it (z down to -[`WALL_T`]).

use engine_sdk::Vec3;

use crate::kit::damage::{Patch, Substrate, patches};
use crate::kit::{MeshBuilder, Parts, Surface, hash01};
use crate::texgen::street::{Stain, stain_uv};

use super::common::{PLASTER_T, WALL_T, bbox, block, inside, rect_poly, scan, tile_of, v, wood};

/// A wall to build.
#[derive(Debug, Clone)]
pub struct WallSpec {
    /// Length along x.
    pub len: f32,
    /// Height.
    pub h: f32,
    /// Openings cut through the wall, as counter-clockwise outlines in wall coordinates.
    pub holes: Vec<Vec<[f32; 2]>>,
    /// The outer surface: a plaster of the palette, or `Ashlar`/`Stone`/`CastleStone` for masonry.
    pub outer: Surface,
    /// Lost-plaster patches (ignored for masonry).
    pub damage: bool,
    /// Heights of plaster band courses (`Trim`, 12 cm, 3 cm proud).
    pub bands: Vec<f32>,
    /// Seed.
    pub seed: u32,
    /// How far a patch keeps from an opening, metres (the reach of the rigid box the warp holds
    /// round it, plus a hand).
    pub margin: f32,
    /// The wall stands on the ground (its foot gets rising damp; an upper storey's does not).
    pub foot: bool,
}

fn is_masonry(s: Surface) -> bool {
    matches!(
        s,
        Surface::Ashlar | Surface::Stone | Surface::CastleStone | Surface::Brick
    )
}

/// The patches of `spec` that fit: none touch an opening, an edge or each other.
#[must_use]
pub fn accepted_patches(spec: &WallSpec) -> Vec<Patch> {
    if !spec.damage || is_masonry(spec.outer) {
        return Vec::new();
    }
    let holes: Vec<_> = spec.holes.iter().map(|h| bbox(h)).collect();
    let mut kept: Vec<Patch> = Vec::new();
    for p in patches(spec.seed, spec.len, spec.h) {
        let b = bbox(&p.outline);
        let clear = |o: (f32, f32, f32, f32), m: f32| {
            b.2 + m < o.0 || b.0 - m > o.2 || b.3 + m < o.1 || b.1 - m > o.3
        };
        let inside_wall = b.0 > 0.2 && b.2 < spec.len - 0.2 && b.1 > 0.2 && b.3 < spec.h - 0.2;
        if inside_wall
            && holes.iter().all(|h| clear(*h, spec.margin))
            && kept.iter().all(|k| clear(bbox(&k.outline), 0.15))
        {
            kept.push(p);
        }
    }
    kept
}

/// The wall, with the patches that were cut (the same list `damage::patches` gave, filtered).
#[must_use]
pub fn wall(spec: &WallSpec) -> (Parts, Vec<Patch>) {
    let mut p = Parts::new();
    let outline = rect_poly(0.0, 0.0, spec.len, spec.h);
    let masonry = is_masonry(spec.outer);
    let kept = accepted_patches(spec);
    if masonry {
        let mut m = MeshBuilder::new();
        m.extrude_with_holes(&outline, &spec.holes, WALL_T, tile_of(spec.outer));
        p.on(spec.outer).append_at(&m, v(0.0, 0.0, -WALL_T));
        weather(&mut p, spec, &kept);
        masonry_runs(&mut p, spec);
        return (p, kept);
    }
    // Core: openings only; its front face is hidden behind the plaster.
    let mut core = MeshBuilder::new();
    core.extrude_with_holes(
        &outline,
        &spec.holes,
        WALL_T - PLASTER_T,
        tile_of(spec.outer),
    );
    p.on(spec.outer).append_at(&core, v(0.0, 0.0, -WALL_T));
    // Plaster: openings and patches.
    let mut holes = spec.holes.clone();
    holes.extend(kept.iter().map(|k| k.outline.clone()));
    let mut skin = MeshBuilder::new();
    skin.extrude_with_holes(&outline, &holes, PLASTER_T, tile_of(spec.outer));
    // The skin's back cap faces into the wall and is never seen; left in, it would be the one face
    // `town::warp` does not tessellate, and it would poke through the patches once the wall bulges.
    let back: Vec<u32> = skin
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| skin.vertices[t[0] as usize].normal[2] > -0.9)
        .flatten()
        .copied()
        .collect();
    skin.indices = back;
    p.on(spec.outer).append_at(&skin, v(0.0, 0.0, -PLASTER_T));
    for (i, k) in kept.iter().enumerate() {
        dress_patch(&mut p, k, spec.seed.wrapping_add(i as u32 * 131));
    }
    weather(&mut p, spec, &kept);
    for (i, &y) in spec.bands.iter().enumerate() {
        block(
            &mut p,
            Surface::Trim,
            v(0.0, y, -0.0),
            v(spec.len, y + 0.12, 0.03),
            spec.seed.wrapping_add(900 + i as u32),
        );
    }
    (p, kept)
}

/// What shows in a patch: a plate a few millimetres in front of the core, with relief standing
/// 1 to 2 cm off it so it ends 1 to 2 cm behind the plaster face.
fn dress_patch(p: &mut Parts, patch: &Patch, key: u32) {
    let z_plate = -PLASTER_T + 0.003;
    let (plate, tile) = match patch.substrate {
        Substrate::LathDaub => (Surface::Daub, tile_of(Surface::Daub)),
        Substrate::Brick => (Surface::Brick, 1.0),
        Substrate::Rubble => (Surface::RubbleFill, tile_of(Surface::RubbleFill)),
    };
    p.on(plate)
        .recess(&patch.outline, z_plate + 0.002, 0.002, tile);
    let (x0, y0, x1, y1) = bbox(&patch.outline);
    let inset = 0.012;
    match patch.substrate {
        Substrate::LathDaub => {
            // Horizontal laths 3 cm high, 1.4 cm thick, every 5.5 cm; ends are cut by the outline.
            let mut y = y0 + 0.02;
            let mut row = 0;
            while y < y1 - 0.015 {
                for (a, b) in scan(&patch.outline, y) {
                    let (a, b) = (a + inset, b - inset);
                    if b - a > 0.05 {
                        wood(
                            p,
                            Surface::Lath,
                            v(a, y, z_plate + 0.007),
                            v(b, y, z_plate + 0.007),
                            0.014,
                            0.03,
                            Vec3::Y,
                            key.wrapping_add(row * 17),
                        );
                    }
                }
                y += 0.055;
                row += 1;
            }
        }
        Substrate::Brick => {
            let (bl, bh, j) = (0.215, 0.065, 0.012);
            let mut y = y0 + 0.01;
            let mut row = 0u32;
            while y + bh < y1 {
                let off = if row.is_multiple_of(2) { 0.0 } else { bl * 0.5 };
                let mut x = x0 - off;
                while x < x1 {
                    let (a, b) = (x.max(x0), (x + bl).min(x1));
                    let yc = y + bh * 0.5;
                    if b - a > 0.04
                        && inside(&patch.outline, a + 0.02, yc)
                        && inside(&patch.outline, b - 0.02, yc)
                    {
                        block(
                            p,
                            Surface::Brick,
                            v(a + 0.003, y, z_plate),
                            v(b - 0.003, y + bh, z_plate + 0.02),
                            key.wrapping_add(row * 101 + (x * 100.0) as u32),
                        );
                    }
                    x += bl + j;
                }
                y += bh + j;
                row += 1;
            }
        }
        Substrate::Rubble => {
            let mut y = y0 + 0.01;
            let mut row = 0u32;
            while y < y1 - 0.04 {
                let sh = 0.07 + 0.05 * hash01(key, row);
                let mut x = x0;
                let mut i = 0u32;
                while x < x1 {
                    let sw = 0.09 + 0.1 * hash01(key, row * 50 + i + 500);
                    let (a, b) = (x, (x + sw).min(x1));
                    let yc = y + sh * 0.5;
                    if b - a > 0.04
                        && inside(&patch.outline, a + 0.02, yc)
                        && inside(&patch.outline, b - 0.02, yc)
                    {
                        let proud = 0.012 + 0.012 * hash01(key, row * 50 + i + 900);
                        block(
                            p,
                            Surface::RubbleFill,
                            v(a + 0.004, y, z_plate),
                            v(b - 0.004, y + sh - 0.008, z_plate + proud),
                            key.wrapping_add(row * 77 + i),
                        );
                    }
                    x += sw;
                    i += 1;
                }
                y += sh;
                row += 1;
            }
        }
    }
}

/// Broad soft runs of grime hanging from the top of a long masonry wall, at random places, widths
/// and lengths: stone is laid in a tile that repeats every few metres, and the runs break the
/// repeat of a long wall (fixlist4 item 3). None across an opening.
fn masonry_runs(p: &mut Parts, spec: &WallSpec) {
    let hash = |i: u32| hash01(spec.seed.wrapping_add(0x6161), i);
    let holes: Vec<_> = spec.holes.iter().map(|h| bbox(h)).collect();
    let n = (spec.len / 3.0) as u32;
    for i in 0..n {
        let w = 0.5 + 1.6 * hash(i * 5);
        let x0 = 0.3 + (spec.len - w - 0.6).max(0.0) * hash(i * 5 + 1);
        let len = (0.25 + 0.5 * hash(i * 5 + 2)) * spec.h;
        let r = [x0, spec.h - len, x0 + w, spec.h - 0.02];
        let free = holes
            .iter()
            .all(|o| r[2] < o.0 || r[0] > o.2 || r[3] < o.1 || r[1] > o.3);
        if free && x0 + w < spec.len {
            let win = WINDOWS[(hash(i * 5 + 3) * 3.0) as usize % 3];
            stain_window(p, Stain::Streak, r, hash(i * 5 + 4) < 0.5, win);
        }
    }
}

/// One weathering card on the outer face: `[x0, y0, x1, y1]` of the wall, the atlas cell of `kind`
/// (`flip` mirrors it along the wall). A hair proud of the plaster, so it is no hole and no step.
fn stain(p: &mut Parts, kind: Stain, r: [f32; 4], flip: bool) {
    stain_window(p, kind, r, flip, [0.0, 1.0]);
}

/// [`stain`] showing only the part `win` (fractions of the cell's width) of the cell: a streak
/// cell holds one broad run and two thin ones, so the windows give different drips.
fn stain_window(p: &mut Parts, kind: Stain, [x0, y0, x1, y1]: [f32; 4], flip: bool, win: [f32; 2]) {
    let z = stain_plane(kind);
    stain_card(
        p,
        kind,
        [v(x0, y0, z), v(x1, y0, z), v(x1, y1, z), v(x0, y1, z)],
        Vec3::Z,
        flip,
        win,
    );
}

/// How far in front of the wall a card of `kind` lies. Each kind has its own plane (more than the
/// 2 mm of the coplanar audit apart), so the moss over the damp and a streak over either never
/// fight for the depth buffer.
pub(crate) fn stain_plane(kind: Stain) -> f32 {
    match kind {
        Stain::Damp => 0.005,
        Stain::Streak => 0.013,
        Stain::Repair | Stain::Moss => 0.020,
    }
}

/// A card of `kind` on any plane: corners bottom left, bottom right, top right, top left as seen
/// from outside, the outward `normal`, showing the part `win` of the cell.
pub(crate) fn stain_card(
    p: &mut Parts,
    kind: Stain,
    corners: [Vec3; 4],
    normal: Vec3,
    flip: bool,
    win: [f32; 2],
) {
    let [c0, v0, c1, v1] = stain_uv(kind);
    let (u0, u1) = (c0 + (c1 - c0) * win[0], c0 + (c1 - c0) * win[1]);
    let (ul, ur) = if flip { (u1, u0) } else { (u0, u1) };
    p.on(Surface::Stain)
        .quad_uv(corners, normal, [[ul, v1], [ur, v1], [ur, v0], [ul, v0]]);
}

/// Windows of the streak cell, cut where no run reaches: the broad run, the thin left run, the
/// thin right run, the whole cell.
pub(crate) const WINDOWS: [[f32; 2]; 4] = [[0.22, 0.78], [0.0, 0.24], [0.76, 1.0], [0.0, 1.0]];

/// Weathering that depends on where on the wall it is (a tiling texture cannot): a damp foot with
/// a tide line and some moss (ground storey only) and rain and soot streaks from the sills. Nothing is laid across an opening, a lost patch or another card.
fn weather(p: &mut Parts, spec: &WallSpec, kept: &[Patch]) {
    let hash = |i: u32| hash01(spec.seed.wrapping_add(0x5757), i);
    let holes: Vec<[f32; 4]> = spec
        .holes
        .iter()
        .map(|h| {
            let b = bbox(h);
            [b.0, b.1, b.2, b.3]
        })
        .chain(kept.iter().map(|k| {
            let b = bbox(&k.outline);
            [b.0, b.1, b.2, b.3]
        }))
        .collect();
    let free = |r: [f32; 4], m: f32| {
        holes
            .iter()
            .all(|o| r[2] + m < o[0] || r[0] - m > o[2] || r[3] + m < o[1] || r[1] - m > o[3])
    };
    let mut placed: Vec<[f32; 4]> = Vec::new();
    // The foot: spans between the doors (a hole that reaches the ground), cards 1.2 to 1.8 m wide.
    let mut doors: Vec<(f32, f32)> = spec
        .holes
        .iter()
        .map(|h| bbox(h))
        .filter(|b| b.1 < 0.3)
        .map(|b| (b.0 - 0.1, b.2 + 0.1))
        .collect();
    doors.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut spans = Vec::new();
    let mut x = 0.05;
    for (a, b) in doors.into_iter().chain([(spec.len + 1.0, spec.len + 1.0)]) {
        if a - x > 0.4 {
            spans.push((x, a.min(spec.len - 0.05)));
        }
        x = x.max(b);
    }
    let mut k = 0;
    for (a, b) in spans.into_iter().filter(|_| spec.foot) {
        let n = (((b - a) / 1.5).ceil() as u32).max(1);
        for i in 0..n {
            let w = (b - a) / n as f32;
            let (x0, x1) = (a + w * i as f32, a + w * (i + 1) as f32);
            let hh = 0.4 + 0.45 * hash(10 + k);
            // Cards may not cover a window sill lower than the tide line.
            let r = [x0, 0.0, x1, hh];
            if free(r, 0.0) {
                stain(p, Stain::Damp, r, hash(30 + k) < 0.5);
                placed.push(r);
                if hash(50 + k) < 0.3 {
                    let mw = (0.5 + 0.5 * hash(70 + k)).min(w);
                    let mx = x0 + (w - mw) * hash(90 + k);
                    stain(
                        p,
                        Stain::Moss,
                        [mx, 0.0, mx + mw, 0.3 + 0.2 * hash(110 + k)],
                        hash(120 + k) < 0.5,
                    );
                }
            }
            k += 1;
        }
    }
    // Streaks under every sill, one from each end of it, and from the eaves.
    for (i, h) in spec.holes.iter().enumerate() {
        let b = bbox(h);
        // Ground storey only: grime on an upper wall reads as blocks floating under the eaves.
        if !spec.foot || b.1 < 0.5 || hash(200 + i as u32) < 0.2 {
            continue;
        }
        let ww = b.2 - b.0;
        for (j, cx) in [b.0 + 0.1, b.2 - 0.1].into_iter().enumerate() {
            let key = 220 + 2 * i as u32 + j as u32;
            let drop = 0.35 + 1.3 * hash(key);
            // Each drip has its own width, window of the streak cell and presence: some sills
            // run, some do not, so a facade is not a row of identical stains.
            if hash(key + 400) < 0.25 {
                continue;
            }
            let half = 0.08 + 0.2 * hash(key + 500);
            let win = WINDOWS[(hash(key + 600) * WINDOWS.len() as f32) as usize % WINDOWS.len()];
            let r = [cx - half, (b.1 - drop).max(0.1), cx + half, b.1 + 0.02];
            let blocked = holes.iter().any(|o| {
                (o[0] != b.0 || o[1] != b.1)
                    && r[2] > o[0]
                    && r[0] < o[2]
                    && r[3] > o[1]
                    && r[1] < o[3]
            });
            if ww > 0.3 && !blocked {
                stain_window(p, Stain::Streak, r, hash(key + 700) < 0.5, win);
            }
        }
    }
}
