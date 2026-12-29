//! Windows (R6 to R8): sill, frame in a reveal, casement leaves, lead cames, glass panes and, when
//! lit, the room behind. Glass is opaque in this pipeline, so a lit pane is simply left open and the
//! room shows through the panes below the fanlight; a dark window is all glass, and one in
//! four mirrors the sky (R8).
//!
//! Local frame: origin at the middle of the bottom edge of the clear opening, +Z out of the wall.

use engine_sdk::{Quat, Vec3};

use crate::kit::{MeshBuilder, Parts, Surface, Terminal, hash01};

use super::common::{block, prism_x, tile_of, v, wood};
use super::interior::interior;
use super::{Rect, WindowSpec};

/// Width of a frame member and of a leaf stile, metres (R6: 4 to 6 cm).
pub const FRAME_W: f32 = 0.05;
/// Width of a lead came (R6: 1.5 to 3.5 cm).
pub const BAR_W: f32 = 0.025;
const STILE: f32 = 0.04;

/// The frame of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    /// Oak frame in the reveal, oak sill board and lintel (timber-frame houses).
    Timber,
    /// A stone surround with a mullion and a transom (merchant houses, church), set in the wall.
    Stone,
}

/// How a window looks, apart from its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowStyle {
    /// Frame material.
    pub frame: FrameKind,
    /// The room is lit (open panes show it); otherwise every pane is glass.
    pub lit: bool,
    /// One leaf stands ajar (R8).
    pub ajar: bool,
    /// A curtain hangs inside (lit windows only).
    pub curtain: bool,
    /// The window carries its own room box behind it (a lit window in a wall); an oriel has a
    /// room card of its own and turns this off.
    pub room: bool,
}

impl WindowStyle {
    /// The style a window of `seed` has: about three in five are lit, one in six has an ajar leaf.
    #[must_use]
    pub fn from_seed(seed: u32) -> Self {
        let lit = hash01(seed, 31) < 0.6;
        Self {
            frame: FrameKind::Timber,
            lit,
            ajar: hash01(seed, 32) < 0.17,
            // A dark cloth against a glowing back wall reads as a black bar across the lit glass
            // (nothing lights the room); only a hand-built style asks for one.
            curtain: false,
            room: true,
        }
    }
}

/// Panes across and up for an opening: timber-bar panes of 0.20 to 0.28 m (R7), or quarries.
#[must_use]
pub fn default_panes(rect: Rect) -> (u32, u32) {
    (
        ((rect.w / 0.24).round() as u32).max(2),
        ((rect.h / 0.26).round() as u32).max(2),
    )
}

/// A window of `spec` in the default style of its seed.
#[must_use]
pub fn window(spec: &WindowSpec) -> Parts {
    window_styled(spec, &WindowStyle::from_seed(spec.seed))
}

/// A window of `spec` in `style`.
#[must_use]
pub fn window_styled(spec: &WindowSpec, style: &WindowStyle) -> Parts {
    let Rect { w, h } = spec.rect;
    let r = spec.reveal.max(0.12);
    let zc = -r;
    let mut p = Parts::new();
    let key = spec.seed.wrapping_mul(7919);
    let hw = w * 0.5;
    match style.frame {
        FrameKind::Timber => {
            // Frame: jambs, head, bottom rail, and the mullion of a pair.
            for s in [-1.0f32, 1.0] {
                let x = s * (hw - FRAME_W * 0.5);
                wood(
                    &mut p,
                    Surface::Timber,
                    v(x, 0.0, zc),
                    v(x, h, zc),
                    FRAME_W,
                    0.07,
                    Vec3::Z,
                    key,
                );
            }
            wood(
                &mut p,
                Surface::Timber,
                v(-hw + FRAME_W, h - FRAME_W * 0.5, zc),
                v(hw - FRAME_W, h - FRAME_W * 0.5, zc),
                0.07,
                FRAME_W,
                Vec3::Y,
                key + 1,
            );
            wood(
                &mut p,
                Surface::Timber,
                v(-hw + FRAME_W, FRAME_W * 0.5, zc),
                v(hw - FRAME_W, FRAME_W * 0.5, zc),
                0.07,
                FRAME_W,
                Vec3::Y,
                key + 2,
            );
            // Oak sill board: 7 cm proud, sloping 10 degrees (R6).
            let m = p.on(Surface::Timber);
            let from = m.vertices.len();
            prism_x(
                m,
                &[
                    [-r - 0.01, -0.07],
                    [0.07, -0.07],
                    [0.07, -0.04],
                    [-r - 0.01, 0.0],
                ],
                -hw - 0.1,
                hw + 0.1,
                tile_of(Surface::Timber),
            );
            super::common::shift_uv(m, from, hash01(key, 5), hash01(key, 6));
            p.end(v(-hw - 0.1, -0.03, 0.0), -Vec3::X, Some(Terminal::Cap));
            p.end(v(hw + 0.1, -0.03, 0.0), Vec3::X, Some(Terminal::Cap));
            // Oak lintel over the opening, set into the wall face.
            wood(
                &mut p,
                Surface::Timber,
                v(-hw - 0.1, h + 0.074, -0.01),
                v(hw + 0.1, h + 0.074, -0.01),
                0.08,
                0.14,
                Vec3::Y,
                key + 3,
            );
        }
        FrameKind::Stone => {
            stone_frame(&mut p, w, h, r, key);
        }
    }
    // Leaves and glazing.
    let pair = w > 0.55 && style.frame == FrameKind::Timber;
    let (cols, rows) = spec.panes;
    // One glass for the whole window (one window in four mirrors the sky darker, R8).
    let glass = if hash01(spec.seed, 34) < 0.25 {
        Surface::GlassDark
    } else {
        Surface::Glass
    };
    // A lit window is open to its room below a fanlight: every pane under 70% of the height of
    // the light it is in is open, the top row (the upper light of a stone window) is glass.
    let open_below = |si: usize| -> f32 {
        match (style.lit, style.frame, si) {
            (false, _, _) => 0.0,
            (true, FrameKind::Stone, 1) => 0.0,
            (true, FrameKind::Stone, _) => 1.1,
            (true, FrameKind::Timber, _) => 0.7,
        }
    };
    let inner_x = hw - FRAME_W;
    let (ix0, ix1, iy0, iy1) = (-inner_x, inner_x, FRAME_W, h - FRAME_W);
    let mut leaves: Vec<(f32, f32)> = Vec::new();
    match (style.frame, pair) {
        (FrameKind::Timber, true) => {
            wood(
                &mut p,
                Surface::Timber,
                v(0.0, iy0, zc),
                v(0.0, iy1, zc),
                FRAME_W,
                0.07,
                Vec3::Z,
                key + 4,
            );
            leaves.push((ix0, -FRAME_W * 0.5));
            leaves.push((FRAME_W * 0.5, ix1));
        }
        (FrameKind::Timber, false) => leaves.push((ix0, ix1)),
        (FrameKind::Stone, _) => {
            // Mullion and transom cut the opening into four lights.
            let ty = h * 0.62;
            let sw = 0.04;
            block(
                &mut p,
                Surface::Quoin,
                v(-sw, 0.0, zc - 0.04),
                v(sw, h, zc + 0.04),
                key + 5,
            );
            // The transom runs between the mullion and the jambs, so no two faces overlap.
            for (xa, xb, k) in [(-hw, -sw, 6), (sw, hw, 8)] {
                block(
                    &mut p,
                    Surface::Quoin,
                    v(xa, ty - 0.035, zc - 0.04),
                    v(xb, ty + 0.035, zc + 0.04),
                    key + k,
                );
            }
            leaves.push((-hw, -sw));
            leaves.push((sw, hw));
        }
    }
    let per_leaf = if leaves.len() == 2 {
        (cols / 2).max(1)
    } else {
        cols
    };
    let ajar_leaf = usize::from(style.ajar && !leaves.is_empty());
    for (i, &(x0, x1)) in leaves.iter().enumerate() {
        let mut leaf = Parts::new();
        let hinge = if i == 0 { x0 } else { x1 };
        let rows_split = if style.frame == FrameKind::Stone {
            Some(h * 0.62)
        } else {
            None
        };
        // Leaf frame (stiles and rails), then glass in the middle.
        let lx = (x0 - hinge, x1 - hinge);
        let (y0, y1) = (
            0.0_f32,
            if style.frame == FrameKind::Stone {
                h
            } else {
                iy1
            },
        );
        let y0 = if style.frame == FrameKind::Stone {
            0.0
        } else {
            y0.max(iy0)
        };
        let sections: Vec<(f32, f32, u32)> = match rows_split {
            Some(ty) => vec![
                (y0, ty - 0.035, (rows * 38 / 100).max(2)),
                (ty + 0.035, y1, (rows * 62 / 100).max(2)),
            ],
            None => vec![(y0, y1, rows)],
        };
        for (si, &(sy0, sy1, srows)) in sections.iter().enumerate() {
            if style.frame == FrameKind::Timber {
                let (a, b) = (lx.0, lx.1);
                for x in [a + STILE * 0.5, b - STILE * 0.5] {
                    wood(
                        &mut leaf,
                        Surface::Timber,
                        v(x, sy0, zc + 0.0),
                        v(x, sy1, zc),
                        STILE,
                        0.045,
                        Vec3::Z,
                        key + 10 + i as u32,
                    );
                }
                for y in [sy0 + STILE * 0.5, sy1 - STILE * 0.5] {
                    wood(
                        &mut leaf,
                        Surface::Timber,
                        v(a + STILE, y, zc),
                        v(b - STILE, y, zc),
                        0.045,
                        STILE,
                        Vec3::Y,
                        key + 12 + i as u32,
                    );
                }
                glaze(
                    &mut leaf,
                    (a + STILE, sy0 + STILE, b - STILE, sy1 - STILE),
                    zc,
                    (per_leaf, srows),
                    spec.quarries,
                    key + 20 + i as u32 * 3 + si as u32,
                    (glass, open_below(si)),
                );
            } else {
                glaze(
                    &mut leaf,
                    (lx.0, sy0, lx.1, sy1),
                    zc,
                    (per_leaf, srows),
                    spec.quarries,
                    key + 20 + i as u32 * 3 + si as u32,
                    (glass, open_below(si)),
                );
            }
        }
        if i == ajar_leaf && style.ajar {
            let ang = 0.28 + 0.4 * hash01(key, 40);
            let rot = if hinge < 0.0 {
                Quat::from_rotation_y(ang)
            } else {
                Quat::from_rotation_y(-ang)
            };
            // Hinge on the jamb, leaf swung into the room.
            p.place(&leaf, rot, v(hinge, 0.0, 0.0));
        } else {
            p.place(&leaf, Quat::IDENTITY, v(hinge, 0.0, 0.0));
        }
    }
    if style.lit && style.room {
        let room = interior(w, h, spec.seed, style.curtain);
        p.place_at(&room, Vec3::ZERO);
    }
    p
}

/// Stone surround, sill and lintel of a stone-framed window, in stones that are each their own
/// block (R9), 0.14 wide, set 3 cm proud of the wall face.
fn stone_frame(p: &mut Parts, w: f32, h: f32, r: f32, key: u32) {
    let hw = w * 0.5;
    let sw = 0.14;
    let nj = ((h / 0.34).round() as u32).max(3);
    for s in [-1.0f32, 1.0] {
        for j in 0..nj {
            let (y0, y1) = (
                h * j as f32 / nj as f32 + 0.004,
                h * (j + 1) as f32 / nj as f32 - 0.004,
            );
            // Alternating long and short stones: the long ones bond into the wall.
            let ext = if j % 2 == 0 { 0.0 } else { 0.1 };
            let (xa, xb) = if s < 0.0 {
                (-hw - sw - ext, -hw - 0.003)
            } else {
                (hw + 0.003, hw + sw + ext)
            };
            block(
                p,
                Surface::Quoin,
                v(xa, y0, -r),
                v(xb, y1, 0.03),
                key + j * 2 + (s > 0.0) as u32,
            );
        }
    }
    // Lintel with a drip, sill 8 cm proud with a drip underneath.
    block(
        p,
        Surface::Quoin,
        v(-hw - sw - 0.1, h + 0.0, -r),
        v(hw + sw + 0.1, h + 0.2, 0.04),
        key + 90,
    );
    let m = p.on(Surface::Quoin);
    let from = m.vertices.len();
    prism_x(
        m,
        &[[-r, -0.09], [0.08, -0.09], [0.08, -0.05], [-r, 0.0]],
        -hw - sw - 0.1,
        hw + sw + 0.1,
        tile_of(Surface::Quoin),
    );
    super::common::shift_uv(m, from, hash01(key, 91), hash01(key, 92));
    p.end(v(-hw - sw - 0.1, -0.04, 0.0), -Vec3::X, Some(Terminal::Cap));
    p.end(v(hw + sw + 0.1, -0.04, 0.0), Vec3::X, Some(Terminal::Cap));
}

/// Cames and panes inside the rectangle `area = (x0, y0, x1, y1)` at depth `z`: a grid of
/// `panes` or diamond quarries. The panes of a lit window below its fanlight are left open, the room shows through.
fn glaze(
    p: &mut Parts,
    area: (f32, f32, f32, f32),
    z: f32,
    panes: (u32, u32),
    quarries: bool,
    key: u32,
    (glass, open_below): (Surface, f32),
) {
    let (x0, y0, x1, y1) = area;
    // `f` is the height of a pane's middle in the light, 0 to 1: the panes below `open_below` are
    // left open (the room shows through), the others are the window's one glass.
    let pane_surface = |f: f32| (f >= open_below).then_some(glass);
    if quarries {
        quarry_lattice(p, area, z, key, &pane_surface);
        return;
    }
    let (nx, ny) = (panes.0.max(1), panes.1.max(1));
    let (dx, dy) = ((x1 - x0) / nx as f32, (y1 - y0) / ny as f32);
    for i in 1..nx {
        let x = x0 + dx * i as f32;
        p.on(Surface::Lead).cuboid(
            v(x - BAR_W * 0.5, y0, z - 0.008),
            v(x + BAR_W * 0.5, y1, z + 0.008),
            1.0,
        );
    }
    for j in 1..ny {
        let y = y0 + dy * j as f32;
        p.on(Surface::Lead).cuboid(
            v(x0, y - BAR_W * 0.5, z - 0.005),
            v(x1, y + BAR_W * 0.5, z + 0.011),
            1.0,
        );
    }
    for j in 0..ny {
        for i in 0..nx {
            let Some(s) = pane_surface((j as f32 + 0.5) / ny as f32) else {
                continue;
            };
            let (a, b) = (x0 + dx * i as f32, y0 + dy * j as f32);
            let e = BAR_W * 0.5;
            let (lx, hx) = (
                a + if i == 0 { 0.0 } else { e },
                a + dx - if i + 1 == nx { 0.0 } else { e },
            );
            let (ly, hy) = (
                b + if j == 0 { 0.0 } else { e },
                b + dy - if j + 1 == ny { 0.0 } else { e },
            );
            p.on(s).quad(
                [v(lx, ly, z), v(hx, ly, z), v(hx, hy, z), v(lx, hy, z)],
                1.0,
            );
        }
    }
}

/// Diamond quarries of 0.12 x 0.17 m over `area`, clipped to it, with a came on every edge.
fn quarry_lattice(
    p: &mut Parts,
    area: (f32, f32, f32, f32),
    z: f32,
    key: u32,
    pane_surface: &dyn Fn(f32) -> Option<Surface>,
) {
    let (x0, y0, x1, y1) = area;
    let (cw, ch) = (0.12, 0.17);
    let cell = |s: i32, t: i32| -> [(f32, f32); 4] {
        let pt = |s: i32, t: i32| {
            (
                x0 + (s + t) as f32 * 0.5 * cw,
                y0 + (s - t) as f32 * 0.5 * ch,
            )
        };
        [pt(s, t), pt(s + 1, t), pt(s + 1, t + 1), pt(s, t + 1)]
    };
    let range = ((x1 - x0) / cw * 2.0 + (y1 - y0) / ch * 2.0) as i32 + 4;
    for s in 0..range {
        for t in -range..range {
            let poly = cell(s, t);
            let (cx, cy) = (
                poly.iter().map(|q| q.0).sum::<f32>() / 4.0,
                poly.iter().map(|q| q.1).sum::<f32>() / 4.0,
            );
            if poly.iter().all(|q| q.0 < x0 - 1e-4 || q.0 > x1 + 1e-4)
                || poly.iter().all(|q| q.1 < y0 - 1e-4 || q.1 > y1 + 1e-4)
            {
                continue;
            }
            if cx < x0 - cw || cx > x1 + cw || cy < y0 - ch || cy > y1 + ch {
                continue;
            }
            // Shrink to leave room for the cames, then clip to the rectangle.
            let sh = |q: (f32, f32)| {
                (
                    cx + (q.0 - cx) * (1.0 - 0.025 / cw * 2.0),
                    cy + (q.1 - cy) * (1.0 - 0.025 / ch * 2.0),
                )
            };
            let mut rev = poly.map(sh);
            rev.reverse();
            let clipped = clip_rect(&rev, x0, y0, x1, y1);
            if clipped.len() >= 3
                && let Some(surface) = pane_surface(((cy - y0) / (y1 - y0)).clamp(0.0, 1.0))
            {
                let m = p.on(surface);
                for f in 1..clipped.len() - 1 {
                    m.tri(
                        [
                            v(clipped[0].0, clipped[0].1, z),
                            v(clipped[f].0, clipped[f].1, z),
                            v(clipped[f + 1].0, clipped[f + 1].1, z),
                        ],
                        1.0,
                    );
                }
            }
            // The came along the lower-right and upper-right edges (each edge once).
            for (k, (a, b)) in [(poly[1], poly[2]), (poly[2], poly[3])]
                .into_iter()
                .enumerate()
            {
                if let Some((a, b)) = clip_segment(a, b, x0, y0, x1, y1) {
                    // The two directions cross at every node: 3 mm apart in depth.
                    strip(p.on(Surface::Lead), a, b, z + 0.003 * k as f32);
                }
            }
        }
    }
    let _ = key;
}

/// A flat lead came from `a` to `b`: front and the two sides.
fn strip(m: &mut MeshBuilder, a: (f32, f32), b: (f32, f32), z: f32) {
    let (pa, pb) = (v(a.0, a.1, z), v(b.0, b.1, z));
    if (pb - pa).length() < 1e-3 {
        return;
    }
    m.beam(pa, pb, BAR_W, 0.016, Vec3::Z, 1.0);
}

fn clip_rect(poly: &[(f32, f32); 4], x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = poly.to_vec();
    // Each edge of the rectangle: keep the points with `dist >= 0`.
    let planes: [(f32, f32, f32); 4] = [
        (1.0, 0.0, -x0),
        (-1.0, 0.0, x1),
        (0.0, 1.0, -y0),
        (0.0, -1.0, y1),
    ];
    for (nx, ny, c) in planes {
        let input = std::mem::take(&mut out);
        for i in 0..input.len() {
            let (a, b) = (input[i], input[(i + 1) % input.len()]);
            let (da, db) = (nx * a.0 + ny * a.1 + c, nx * b.0 + ny * b.1 + c);
            if da >= 0.0 {
                out.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            }
        }
        if out.is_empty() {
            break;
        }
    }
    out
}

fn clip_segment(
    a: (f32, f32),
    b: (f32, f32),
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
) -> Option<((f32, f32), (f32, f32))> {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    let d = (b.0 - a.0, b.1 - a.1);
    for (p, q) in [
        (-d.0, a.0 - x0),
        (d.0, x1 - a.0),
        (-d.1, a.1 - y0),
        (d.1, y1 - a.1),
    ] {
        if p.abs() < 1e-9 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t0 < t1).then_some((
        (a.0 + d.0 * t0, a.1 + d.1 * t0),
        (a.0 + d.0 * t1, a.1 + d.1 * t1),
    ))
}
