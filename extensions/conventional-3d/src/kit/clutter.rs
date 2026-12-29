//! Street clutter (v1.24, ADR-0135): the small, ordinary things that make a street look lived in:
//! hand carts, stacks of crates and barrels, sacks, firewood, hay, market stalls with striped
//! awnings, sign posts, banners, pennant lines and washing lines. All generated geometry from the
//! kit's own builders; every function is deterministic in its arguments. Things that stand on the
//! ground have their origin on it, `+x` is their long side.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_sdk::{Quat, Vec3};

use super::builder::MeshBuilder;
use super::props::{barrel, crate_box, hay_bale};
use super::{Parts, Surface, hash01};

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The canvas colours of awnings, pennants and washing.
const CANVAS: [Surface; 5] = [
    Surface::Cloth,
    Surface::CanvasBlue,
    Surface::CanvasWhite,
    Surface::CanvasYellow,
    Surface::CanvasWhite,
];

fn pick(seed: u32, k: u32) -> Surface {
    CANVAS[((hash01(seed, k) * CANVAS.len() as f32) as usize).min(CANVAS.len() - 1)]
}

/// A quad visible from both sides (cloth has no back).
pub(super) fn two_sided(m: &mut MeshBuilder, p: [Vec3; 4], tile: f32) {
    m.quad(p, tile);
    m.quad([p[1], p[0], p[3], p[2]], tile);
}

/// A triangle visible from both sides.
fn two_sided_tri(m: &mut MeshBuilder, p: [Vec3; 3], tile: f32) {
    m.tri(p, tile);
    m.tri([p[1], p[0], p[2]], tile);
}

/// A wheel of radius `r` and thickness `t` with spokes and an iron tyre, axis along `z`, centred
/// on the origin.
fn wheel(out: &mut Parts, r: f32, t: f32) {
    let mut rim = MeshBuilder::new();
    rim.revolve(
        Vec3::ZERO,
        &[
            [r - 0.03, -t * 0.5],
            [r, -t * 0.5],
            [r, t * 0.5],
            [r - 0.03, t * 0.5],
        ],
        24,
        0.3,
    );
    out.on(Surface::Iron)
        .append(&rim, Quat::from_rotation_x(FRAC_PI_2), Vec3::ZERO);
    let w = out.on(Surface::Timber);
    for i in 0..4 {
        let a = i as f32 * FRAC_PI_2 * 0.5;
        let d = v(a.cos(), a.sin(), 0.0) * (r - 0.02);
        w.beam(-d, d, 0.035, t * 0.8, Vec3::Z, 0.3);
    }
    w.cuboid(v(-0.05, -0.05, -t * 0.6), v(0.05, 0.05, t * 0.6), 0.2);
}

/// A sack standing on the origin, `h` tall, slumped and tied at the neck.
fn sack(h: f32, r: f32) -> Parts {
    let mut out = Parts::new();
    let p = [
        [0.0, 0.0],
        [r * 0.85, 0.0],
        [r, h * 0.22],
        [r * 0.92, h * 0.55],
        [r * 0.55, h * 0.82],
        [r * 0.22, h * 0.9],
        [r * 0.3, h],
        [0.0, h * 0.97],
    ];
    // Coarse sacking: the straw weave reads as burlap.
    out.on(Surface::Thatch).revolve(Vec3::ZERO, &p, 10, 0.5);
    out
}

/// A heap of `n` sacks on the origin.
#[must_use]
pub fn sack_pile(seed: u32, n: u32) -> Parts {
    let mut out = Parts::new();
    for i in 0..n.clamp(1, 6) {
        let (h, r) = (
            0.55 + 0.15 * hash01(seed, i),
            0.2 + 0.05 * hash01(seed, 9 + i),
        );
        let (row, col) = (i / 3, i % 3);
        let at = v(
            col as f32 * 0.42 + row as f32 * 0.2 + 0.05 * hash01(seed, 20 + i),
            if row > 0 { 0.42 } else { 0.0 },
            row as f32 * 0.12 + 0.06 * hash01(seed, 30 + i),
        );
        out.place(
            &sack(h, r),
            Quat::from_rotation_y(TAU * hash01(seed, 40 + i)),
            at,
        );
    }
    out
}

/// Two to four crates stacked with a slight turn between them.
#[must_use]
pub fn crate_stack(seed: u32) -> Parts {
    let mut out = Parts::new();
    let n = 2 + (hash01(seed, 1) * 2.99) as u32;
    let big = 0.5 + 0.12 * hash01(seed, 2);
    for i in 0..n {
        let (x, y) = if i < 2 {
            (i as f32 * (big + 0.04), 0.0)
        } else {
            (big * 0.5 + 0.02, big)
        };
        let s = if i < 2 { big } else { big * 0.85 };
        out.place(
            &crate_box(s),
            Quat::from_rotation_y((hash01(seed, 10 + i) - 0.5) * 0.5)
                * Quat::from_rotation_z((hash01(seed, 20 + i) - 0.5) * 0.05)
                * Quat::from_rotation_x((hash01(seed, 30 + i) - 0.5) * 0.05),
            v(x + (hash01(seed, 40 + i) - 0.5) * 0.05, y, 0.0),
        );
    }
    out
}

/// Two barrels standing and one lying on them.
#[must_use]
pub fn barrel_stack(seed: u32) -> Parts {
    let mut out = Parts::new();
    let (h, r) = (0.85, 0.3);
    let b = barrel(h, r);
    out.place_at(&b, v(0.0, 0.0, 0.0));
    out.place(
        &b,
        Quat::from_rotation_y(hash01(seed, 1) * TAU),
        v(r * 2.1, 0.0, 0.04),
    );
    if hash01(seed, 2) > 0.35 {
        out.place(
            &barrel(0.8, 0.28),
            Quat::from_rotation_z(FRAC_PI_2),
            v(-0.1, h + 0.28 * 1.1, 0.0) + v(0.4 + r, 0.0, 0.0),
        );
    }
    out
}

/// A stack of split logs `len` long (along `x`) and `h` high between two stakes.
#[must_use]
pub fn firewood_stack(len: f32, h: f32, seed: u32) -> Parts {
    let mut out = Parts::new();
    let r = 0.075;
    let mut log = MeshBuilder::new();
    log.revolve(Vec3::ZERO, &[[r, -0.3], [r, 0.3]], 7, 0.3);
    // Pale cut ends (plank grain) instead of dark bark-textured caps.
    let mut ends = MeshBuilder::new();
    ends.revolve(Vec3::ZERO, &[[0.0, -0.301], [r * 0.97, -0.301]], 7, 0.3);
    ends.revolve(Vec3::ZERO, &[[r * 0.97, 0.301], [0.0, 0.301]], 7, 0.3);
    let rows = (h / (r * 1.8)).floor().max(1.0) as u32;
    let cols = (len / (r * 2.1)).floor().max(1.0) as u32;
    for j in 0..rows {
        for i in 0..cols {
            let jitter = hash01(seed, j * 64 + i);
            let rr = 1.0 + 0.25 * (jitter - 0.5);
            let at = v(
                r + i as f32 * r * 2.1 + (j % 2) as f32 * r,
                r * rr + j as f32 * r * 1.85,
                (hash01(seed, 5000 + j * 64 + i) - 0.5) * 0.06,
            );
            // Each log sits a little skewed, not on a grid.
            let q = Quat::from_rotation_y((hash01(seed, 9000 + j * 64 + i) - 0.5) * 0.12)
                * Quat::from_rotation_x(FRAC_PI_2 + (jitter - 0.5) * 0.1);
            out.on(Surface::Bark).append(&log, q, at);
            out.on(Surface::Plank).append(&ends, q, at);
        }
    }
    let t = out.on(Surface::Timber);
    for x in [-0.04, len + 0.04] {
        t.cuboid(v(x - 0.04, 0.0, -0.3), v(x + 0.04, h + 0.1, -0.22), 0.3);
        t.cuboid(v(x - 0.04, 0.0, 0.22), v(x + 0.04, h + 0.1, 0.3), 0.3);
    }
    out
}

/// Hay: a few round bales stacked, and a loose heap.
#[must_use]
pub fn hay_heap(seed: u32) -> Parts {
    let mut out = Parts::new();
    let r = 0.36;
    let bale = hay_bale(r, 0.9);
    out.place_at(&bale, v(0.0, 0.0, 0.0));
    out.place_at(&bale, v(0.0, 0.0, r * 2.05));
    if hash01(seed, 1) > 0.3 {
        out.place_at(&bale, v(0.0, r * 1.8, r * 1.02));
    }
    let mut heap = MeshBuilder::new();
    heap.revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [0.5, 0.0],
            [0.36, 0.14],
            [0.18, 0.3],
            [0.0, 0.36],
        ],
        9,
        0.4,
    );
    out.on(Surface::Thatch)
        .append(&heap, Quat::IDENTITY, v(1.0, 0.0, 0.3));
    out
}

/// A hand cart: a plank bed on two spoked wheels, side boards, two handles reaching to `-x`, and a
/// load of sacks or crates chosen by `seed`.
#[must_use]
pub fn hand_cart(seed: u32) -> Parts {
    let mut out = Parts::new();
    let (l, w, bed) = (1.3, 0.8, 0.62);
    out.on(Surface::Plank)
        .cuboid(v(0.0, bed, -w * 0.5), v(l, bed + 0.06, w * 0.5), 0.5);
    let side = out.on(Surface::Plank);
    for z in [-w * 0.5, w * 0.5 - 0.04] {
        side.cuboid(v(0.0, bed + 0.06, z), v(l, bed + 0.34, z + 0.04), 0.5);
    }
    side.cuboid(
        v(l - 0.04, bed + 0.06, -w * 0.5),
        v(l, bed + 0.34, w * 0.5),
        0.5,
    );
    let t = out.on(Surface::Timber);
    for z in [-w * 0.35, w * 0.35] {
        t.beam(
            v(-0.9, bed - 0.12, z),
            v(l * 0.7, bed - 0.04, z),
            0.05,
            0.06,
            Vec3::Y,
            0.4,
        );
    }
    t.beam(
        v(-0.9, bed - 0.12, -w * 0.35),
        v(-0.9, bed - 0.12, w * 0.35),
        0.05,
        0.05,
        Vec3::Y,
        0.4,
    );
    // The prop leg under the front of the handles.
    t.cuboid(v(-0.8, 0.0, -0.03), v(-0.74, bed - 0.12, 0.03), 0.3);
    for z in [-w * 0.5 - 0.06, w * 0.5 + 0.06] {
        let mut wh = Parts::new();
        wheel(&mut wh, 0.34, 0.05);
        out.place_at(&wh, v(l * 0.45, 0.34, z));
    }
    out.on(Surface::Iron).cuboid(
        v(l * 0.45 - 0.02, 0.32, -w * 0.5 - 0.1),
        v(l * 0.45 + 0.02, 0.36, w * 0.5 + 0.1),
        0.2,
    );
    match (hash01(seed, 1) * 3.0) as u32 {
        0 => out.place_at(&sack_pile(seed, 4), v(0.1, bed + 0.06, -0.2)),
        1 => out.place_at(&crate_box(0.42), v(0.3, bed + 0.06, 0.0)),
        _ => out.place_at(&hay_bale(0.3, 0.7), v(0.55, bed + 0.36, 0.0)),
    }
    out
}

/// A market stall `w` by `d` (counter at the back, front open to `+z`): four posts, a counter,
/// a striped canvas awning with a scalloped edge and goods on the counter. The awning's two
/// colours follow `seed`.
#[must_use]
pub fn market_stall(w: f32, d: f32, seed: u32) -> Parts {
    let mut out = Parts::new();
    let t = out.on(Surface::Timber);
    for (sx, sz, h) in [
        (-1.0f32, 1.0f32, 2.1f32),
        (1.0, 1.0, 2.1),
        (-1.0, -1.0, 2.5),
        (1.0, -1.0, 2.5),
    ] {
        t.cuboid(
            v(sx * w * 0.5 - 0.05, 0.0, sz * d * 0.5 - 0.05),
            v(sx * w * 0.5 + 0.05, h, sz * d * 0.5 + 0.05),
            0.4,
        );
    }
    let p = out.on(Surface::Plank);
    p.cuboid(v(-w * 0.5, 0.85, d * 0.1), v(w * 0.5, 0.93, d * 0.5), 0.5);
    p.cuboid(
        v(-w * 0.5, 0.0, d * 0.3),
        v(w * 0.5, 0.85, d * 0.5 - 0.02),
        0.5,
    );
    // The awning: stripes of two colours sloping down to the front, with a scalloped valance.
    let (a, b) = (pick(seed, 3), pick(seed, 4));
    let b = if a == b { Surface::CanvasWhite } else { b };
    let (hw, zf, zb) = (w * 0.5 + 0.25, d * 0.5 + 0.4, -d * 0.5 - 0.1);
    let n = ((hw * 2.0 / 0.35) as u32).max(2);
    for i in 0..n {
        let (x0, x1) = (
            -hw + 2.0 * hw * i as f32 / n as f32,
            -hw + 2.0 * hw * (i + 1) as f32 / n as f32,
        );
        let s = if i % 2 == 0 { a } else { b };
        let m = out.on(s);
        two_sided(
            m,
            [
                v(x0, 2.05, zf),
                v(x1, 2.05, zf),
                v(x1, 2.55, zb),
                v(x0, 2.55, zb),
            ],
            0.8,
        );
        let xm = (x0 + x1) * 0.5;
        two_sided_tri(
            m,
            [v(x0, 2.05, zf), v(xm, 1.88, zf + 0.02), v(x1, 2.05, zf)],
            0.8,
        );
    }
    for z in [zf, zb] {
        out.on(Surface::Timber).beam(
            v(-hw, if z == zf { 2.05 } else { 2.55 }, z),
            v(hw, if z == zf { 2.05 } else { 2.55 }, z),
            0.04,
            0.04,
            Vec3::Y,
            0.4,
        );
    }
    // Goods: crates, sacks, a barrel at the side, a basket of something.
    let gy = 0.93;
    for i in 0..3u32 {
        let x = (hash01(seed, i) - 0.5) * (w - 0.9);
        match (hash01(seed, 10 + i) * 3.0) as u32 {
            0 => out.place_at(
                &crate_box(0.28 + 0.1 * hash01(seed, 20 + i)),
                v(x, gy, d * 0.32),
            ),
            1 => out.place_at(&sack_pile(seed + i, 2), v(x - 0.2, gy, d * 0.3)),
            _ => out.place_at(&hay_bale(0.16, 0.4), v(x, gy + 0.16, d * 0.32)),
        }
    }
    out.place_at(&barrel(0.8, 0.28), v(-w * 0.5 - 0.4, 0.0, d * 0.2));
    out
}

/// A sign post: a post with an iron arm and a hanging painted board (a tradesman's sign).
#[must_use]
pub fn sign_post(seed: u32) -> Parts {
    let mut out = Parts::new();
    out.on(Surface::Timber)
        .cuboid(v(-0.06, 0.0, -0.06), v(0.06, 2.4, 0.06), 0.4);
    out.on(Surface::Iron)
        .beam(v(0.0, 2.3, 0.0), v(0.8, 2.3, 0.0), 0.04, 0.04, Vec3::Z, 0.2);
    out.on(Surface::Iron).beam(
        v(0.0, 2.0, 0.0),
        v(0.5, 2.28, 0.0),
        0.03,
        0.03,
        Vec3::Z,
        0.2,
    );
    for x in [0.45, 0.75] {
        out.on(Surface::Iron)
            .beam(v(x, 2.3, 0.0), v(x, 2.12, 0.0), 0.012, 0.012, Vec3::Z, 0.1);
    }
    out.on(Surface::Plank)
        .cuboid(v(0.4, 1.62, -0.025), v(0.8, 2.12, 0.025), 0.5);
    let m = out.on(pick(seed, 5));
    m.cuboid(v(0.44, 1.7, -0.03), v(0.76, 2.04, 0.03), 0.4);
    out
}

/// A banner hanging from a pole that leans out of a wall at the origin toward `+z`: the cloth is
/// `w` wide and `h` long.
#[must_use]
pub fn banner(w: f32, h: f32, seed: u32) -> Parts {
    let mut out = Parts::new();
    out.on(Surface::Timber)
        .beam(v(0.0, 0.0, 0.0), v(0.0, 0.1, 1.1), 0.06, 0.06, Vec3::X, 0.3);
    out.on(Surface::Iron).beam(
        v(-w * 0.5, 0.0, 1.0),
        v(w * 0.5, 0.0, 1.0),
        0.03,
        0.03,
        Vec3::Y,
        0.2,
    );
    let s = pick(seed, 1);
    let m = out.on(s);
    // The cloth swallow-tails at the bottom.
    let y = -h;
    two_sided(
        m,
        [
            v(-w * 0.5, y + 0.15, 1.0),
            v(0.0, y + 0.15, 1.0),
            v(0.0, 0.0, 1.0),
            v(-w * 0.5, 0.0, 1.0),
        ],
        0.8,
    );
    two_sided(
        m,
        [
            v(0.0, y + 0.15, 1.0),
            v(w * 0.5, y + 0.15, 1.0),
            v(w * 0.5, 0.0, 1.0),
            v(0.0, 0.0, 1.0),
        ],
        0.8,
    );
    two_sided_tri(
        m,
        [
            v(-w * 0.5, y + 0.15, 1.0),
            v(-w * 0.25, y - 0.1, 1.0),
            v(0.0, y + 0.15, 1.0),
        ],
        0.8,
    );
    two_sided_tri(
        m,
        [
            v(0.0, y + 0.15, 1.0),
            v(w * 0.25, y - 0.1, 1.0),
            v(w * 0.5, y + 0.15, 1.0),
        ],
        0.8,
    );
    out.on(pick(seed, 2)).cuboid(
        v(-w * 0.12, y * 0.55, 1.0 - 0.004),
        v(w * 0.12, y * 0.2, 1.0 + 0.004),
        0.3,
    );
    out
}

/// The point `t` along the rope from `a` to `b`, hanging by `sag` at the middle.
fn rope_at(a: Vec3, b: Vec3, sag: f32, t: f32) -> Vec3 {
    a.lerp(b, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t))
}

/// A washing line from `a` to `b` (world positions; the line is part of the mesh, so place the
/// result at the origin) with shirts, sheets and cloths pinned on it.
#[must_use]
pub fn laundry_line(a: Vec3, b: Vec3, seed: u32) -> Parts {
    let mut out = Parts::new();
    let sag = 0.28;
    let rope = out.on(Surface::Iron);
    for i in 0..8 {
        rope.beam(
            rope_at(a, b, sag, i as f32 / 8.0),
            rope_at(a, b, sag, (i + 1) as f32 / 8.0),
            0.012,
            0.012,
            Vec3::X,
            0.2,
        );
    }
    let len = (b - a).length();
    let dir = (b - a).normalize_or_zero();
    let mut t = 0.1;
    let mut k = 0;
    while t < 0.9 {
        let kind = (hash01(seed, k) * 3.0) as u32;
        let (cw, ch) = match kind {
            0 => (0.5, 0.7),   // a shirt
            1 => (0.9, 1.1),   // a sheet
            _ => (0.35, 0.45), // a cloth
        };
        let tn = t + cw / len;
        if tn > 0.92 {
            break;
        }
        let (p0, p1) = (rope_at(a, b, sag, t), rope_at(a, b, sag, tn));
        let ch = ch * (0.8 + 0.4 * hash01(seed, 100 + k));
        let m = out.on(pick(seed, 50 + k));
        two_sided(m, [p0 - Vec3::Y * ch, p1 - Vec3::Y * ch, p1, p0], 0.7);
        if kind == 0 {
            // Sleeves hang at the sides of a shirt.
            let sl = Vec3::Y * ch * 0.55;
            two_sided(m, [p0 - sl - dir * 0.18, p0 - sl, p0, p0 - dir * 0.18], 0.7);
            two_sided(m, [p1 - sl, p1 - sl + dir * 0.18, p1 + dir * 0.18, p1], 0.7);
        }
        t = tn + 0.03 + 0.1 * hash01(seed, 200 + k);
        k += 1;
    }
    out
}

/// A line of triangular pennants from `a` to `b` (world positions), alternating two canvas colours.
#[must_use]
pub fn pennant_line(a: Vec3, b: Vec3, seed: u32) -> Parts {
    let mut out = Parts::new();
    let sag = 0.4;
    let n = ((b - a).length() / 0.45) as u32;
    // Festive colours only: no white.
    let festive = [Surface::Cloth, Surface::CanvasBlue, Surface::CanvasYellow];
    let c1 = festive[((hash01(seed, 1) * 3.0) as usize).min(2)];
    let c2 = festive[((hash01(seed, 2) * 3.0) as usize).min(2)];
    let c2 = if c1 == c2 { Surface::CanvasBlue } else { c2 };
    let c2 = if c1 == c2 { Surface::Cloth } else { c2 };
    for i in 0..n {
        let (t0, t1) = (i as f32 / n as f32, (i as f32 + 0.8) / n as f32);
        let (p0, p1) = (rope_at(a, b, sag, t0), rope_at(a, b, sag, t1));
        let tip = (p0 + p1) * 0.5 - Vec3::Y * 0.32;
        two_sided_tri(out.on(if i % 2 == 0 { c1 } else { c2 }), [p0, tip, p1], 0.4);
    }
    let rope = out.on(Surface::Iron);
    for i in 0..10 {
        rope.beam(
            rope_at(a, b, sag, i as f32 / 10.0),
            rope_at(a, b, sag, (i + 1) as f32 / 10.0),
            0.012,
            0.012,
            Vec3::X,
            0.2,
        );
    }
    out
}

/// A thin ragged-edged patch lying in the plane facing `n`: `centre` and the two in-plane axes
/// scaled to the patch's radii; the outline wobbles with `seed`. `points` is the number of
/// outline vertices (at least 5). Used for puddles and wall weathering.
#[allow(clippy::too_many_arguments)]
pub fn ragged_patch(
    m: &mut MeshBuilder,
    centre: Vec3,
    u: Vec3,
    w: Vec3,
    ru: f32,
    rw: f32,
    points: u32,
    seed: u32,
    tile: f32,
) {
    let n = u.cross(w).normalize_or_zero();
    let k = points.max(5);
    let ring: Vec<Vec3> = (0..k)
        .map(|i| {
            let a = TAU * i as f32 / k as f32;
            let r = 0.5 + 0.5 * hash01(seed, i);
            centre + u * (a.cos() * ru * r) + w * (a.sin() * rw * r)
        })
        .collect();
    let uv = |p: Vec3| {
        let d = p - centre;
        [
            d.dot(u.normalize_or_zero()) / tile,
            -d.dot(w.normalize_or_zero()) / tile,
        ]
    };
    for i in 0..k as usize {
        let (p, q) = (ring[i], ring[(i + 1) % k as usize]);
        let base = m.vertices.len() as u32;
        for pt in [centre, p, q] {
            m.vertices.push(engine_sdk::VertexPosNormalUv {
                position: pt.to_array(),
                normal: n.to_array(),
                uv: uv(pt),
            });
        }
        m.indices.extend([base, base + 1, base + 2]);
    }
}
