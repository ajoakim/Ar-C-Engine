//! Props of the kit: barrels, crates, a well, a market stall, a fence, a lantern post, a hanging
//! sign, tavern furniture, the tavern's inside and the small things on its tables.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_sdk::{Quat, Vec3};

use super::builder::MeshBuilder;
use super::{Parts, Surface, hash01};

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn lathe(
    out: &mut Parts,
    s: Surface,
    origin: Vec3,
    profile: &[[f32; 2]],
    segments: u32,
    tile: f32,
) {
    out.on(s).revolve(origin, profile, segments, tile);
}

/// A barrel of height `h` standing on the origin: bulged staves and three iron hoops.
#[must_use]
pub fn barrel(h: f32, r: f32) -> Parts {
    let mut out = Parts::new();
    let bulge = r * 1.12;
    let prof = |extra: f32| -> Vec<[f32; 2]> {
        let n = 8;
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let rr = r + (bulge - r) * (1.0 - (2.0 * t - 1.0).powi(2));
                [rr + extra, t * h]
            })
            .collect()
    };
    let mut p = prof(0.0);
    p.insert(0, [0.0, 0.0]);
    p.push([0.0, h]);
    lathe(&mut out, Surface::Plank, Vec3::ZERO, &p, 16, 0.5);
    for t in [0.14, 0.5, 0.86] {
        let rr = r + (bulge - r) * (1.0 - (2.0 * t - 1.0f32).powi(2)) + 0.012;
        lathe(
            &mut out,
            Surface::Iron,
            Vec3::ZERO,
            &[
                [rr, h * t - 0.03],
                [rr + 0.012, h * t - 0.03],
                [rr + 0.012, h * t + 0.03],
                [rr, h * t + 0.03],
            ],
            16,
            0.2,
        );
    }
    out
}

/// A wooden crate of side `s`.
#[must_use]
pub fn crate_box(s: f32) -> Parts {
    let mut out = Parts::new();
    out.on(Surface::Plank)
        .cuboid(v(-s * 0.5, 0.0, -s * 0.5), v(s * 0.5, s, s * 0.5), 0.5);
    let t = out.on(Surface::Timber);
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        t.cuboid(
            v(x * s * 0.5 - 0.03, 0.0, z * s * 0.5 - 0.03),
            v(x * s * 0.5 + 0.03, s, z * s * 0.5 + 0.03),
            0.3,
        );
    }
    out
}

/// A round hay bale lying on its side.
#[must_use]
pub fn hay_bale(r: f32, len: f32) -> Parts {
    let mut out = Parts::new();
    let mut m = MeshBuilder::new();
    m.revolve(
        Vec3::ZERO,
        &[
            [0.0, -len * 0.5],
            [r, -len * 0.5],
            [r, len * 0.5],
            [0.0, len * 0.5],
        ],
        14,
        0.4,
    );
    out.on(Surface::Thatch)
        .append(&m, Quat::from_rotation_x(FRAC_PI_2), v(0.0, r, 0.0));
    out
}

/// A wooden bench or plank seat of length `len` and seat height `h`.
#[must_use]
pub fn bench(len: f32, h: f32) -> Parts {
    let mut out = Parts::new();
    out.on(Surface::Plank)
        .cuboid(v(-len * 0.5, h - 0.05, -0.15), v(len * 0.5, h, 0.15), 0.4);
    let t = out.on(Surface::Timber);
    for x in [-len * 0.5 + 0.2, len * 0.5 - 0.2] {
        t.cuboid(v(x - 0.04, 0.0, -0.12), v(x + 0.04, h - 0.05, 0.12), 0.3);
    }
    out
}

/// A table of `w` by `d` and height `h`.
#[must_use]
pub fn table(w: f32, d: f32, h: f32) -> Parts {
    let mut out = Parts::new();
    out.on(Surface::Plank)
        .cuboid(v(-w * 0.5, h - 0.06, -d * 0.5), v(w * 0.5, h, d * 0.5), 0.5);
    let t = out.on(Surface::Timber);
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let (x, z) = (sx * (w * 0.5 - 0.1), sz * (d * 0.5 - 0.1));
        t.cuboid(
            v(x - 0.05, 0.0, z - 0.05),
            v(x + 0.05, h - 0.06, z + 0.05),
            0.3,
        );
    }
    out
}

/// A stone well with a roofed frame, a rope beam and a bucket hung over it. The ring is `r` wide.
#[must_use]
pub fn well(r: f32) -> Parts {
    let mut out = Parts::new();
    let h = 0.95;
    // Wall of the ring: outside, top and inside, so the shaft is dark.
    lathe(
        &mut out,
        Surface::Stone,
        Vec3::ZERO,
        &[[r, 0.0], [r, h], [r - 0.35, h], [r - 0.35, -1.5]],
        20,
        0.8,
    );
    let t = out.on(Surface::Timber);
    for s in [-1.0f32, 1.0] {
        t.cuboid(
            v(s * (r - 0.1) - 0.08, h, -0.08),
            v(s * (r - 0.1) + 0.08, h + 2.0, 0.08),
            0.5,
        );
    }
    t.beam(
        v(-r, h + 1.45, 0.0),
        v(r, h + 1.45, 0.0),
        0.12,
        0.12,
        Vec3::Y,
        0.5,
    );
    let roof_y = h + 2.0;
    let mut roof = Parts::new();
    roof.on(Surface::Tile).extrude(
        &[[-1.0, 0.0], [1.0, 0.0], [0.0, 0.7]],
        -r - 0.35,
        r + 0.35,
        0.6,
    );
    out.place(&roof, Quat::from_rotation_y(FRAC_PI_2), v(0.0, roof_y, 0.0));
    out.place_at(&bucket(0.17), v(0.0, h + 0.5, 0.0));
    out.on(Surface::Iron).beam(
        v(0.0, h + 1.4, 0.0),
        v(0.0, h + 0.8, 0.0),
        0.015,
        0.015,
        Vec3::X,
        0.1,
    );
    out
}

/// A bucket of radius `r`.
#[must_use]
pub fn bucket(r: f32) -> Parts {
    let mut out = Parts::new();
    lathe(
        &mut out,
        Surface::Plank,
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [r * 0.8, 0.0],
            [r, r * 1.5],
            [r - 0.02, r * 1.5],
            [r * 0.78, 0.02],
        ],
        12,
        0.3,
    );
    lathe(
        &mut out,
        Surface::Iron,
        Vec3::ZERO,
        &[
            [r * 0.93 + 0.003, r * 0.6],
            [r * 0.93 + 0.015, r * 0.6],
            [r * 0.93 + 0.015, r * 0.7],
            [r * 0.93 + 0.003, r * 0.7],
        ],
        12,
        0.2,
    );
    out
}

/// A market stall of `w` by `d`: a counter, four posts and a sloping cloth awning.
#[must_use]
pub fn stall(w: f32, d: f32, seed: u32) -> Parts {
    let mut out = Parts::new();
    let t = out.on(Surface::Timber);
    for (sx, sz, h) in [
        (-1.0f32, 1.0f32, 2.2f32),
        (1.0, 1.0, 2.2),
        (-1.0, -1.0, 2.7),
        (1.0, -1.0, 2.7),
    ] {
        let (x, z) = (sx * w * 0.5, sz * d * 0.5);
        t.cuboid(v(x - 0.05, 0.0, z - 0.05), v(x + 0.05, h, z + 0.05), 0.4);
    }
    out.place_at(&table(w, d * 0.5, 0.95), v(0.0, 0.0, d * 0.25));
    let c = out.on(Surface::Cloth);
    let (hw, f, b) = (w * 0.5 + 0.2, d * 0.5 + 0.35, d * 0.5 + 0.1);
    c.quad(
        [
            v(-hw, 2.2, f),
            v(hw, 2.2, f),
            v(hw, 2.72, -b),
            v(-hw, 2.72, -b),
        ],
        0.8,
    );
    c.quad(
        [
            v(-hw, 2.72, -b),
            v(hw, 2.72, -b),
            v(hw, 2.2, f),
            v(-hw, 2.2, f),
        ],
        0.8,
    );
    // Goods on the counter: a few crates and hay.
    for i in 0..3 {
        let x = (hash01(seed, i) - 0.5) * (w - 0.6);
        out.place_at(
            &crate_box(0.25 + 0.1 * hash01(seed, 9 + i)),
            v(x, 0.95, d * 0.25),
        );
    }
    out
}

/// A fence of `len` along X with posts every 1.6 m and two rails.
#[must_use]
pub fn fence(len: f32) -> Parts {
    let mut out = Parts::new();
    let t = out.on(Surface::Timber);
    let n = (len / 1.6).ceil().max(1.0) as u32;
    for i in 0..=n {
        let x = len * i as f32 / n as f32;
        t.cuboid(v(x - 0.05, 0.0, -0.05), v(x + 0.05, 1.15, 0.05), 0.4);
    }
    for y in [0.45, 0.9] {
        t.cuboid(v(0.0, y, -0.03), v(len, y + 0.09, 0.03), 0.4);
    }
    out
}

/// A lantern on a post of height `h`: the post, an iron arm and a lit cage. The second value is
/// where the flame is, relative to the foot.
#[must_use]
pub fn lantern_post(h: f32) -> (Parts, Vec3) {
    let mut out = Parts::new();
    out.on(Surface::Timber)
        .cuboid(v(-0.07, 0.0, -0.07), v(0.07, h, 0.07), 0.4);
    let lamp = v(0.55, h - 0.35, 0.0);
    let i = out.on(Surface::Iron);
    i.beam(
        v(0.0, h - 0.15, 0.0),
        lamp + v(0.0, 0.2, 0.0),
        0.04,
        0.04,
        Vec3::Z,
        0.2,
    );
    i.cuboid(lamp - v(0.12, 0.2, 0.12), lamp + v(0.12, -0.17, 0.12), 0.2);
    i.cuboid(lamp + v(-0.12, 0.17, -0.12), lamp + v(0.12, 0.2, 0.12), 0.2);
    out.on(Surface::Window)
        .cuboid(lamp - v(0.09, 0.17, 0.09), lamp + v(0.09, 0.17, 0.09), 0.2);
    (out, lamp)
}

/// The tavern's hanging sign: `(board, bracket)`. The board hangs from its origin (the pivot at
/// the top of the chains) and the bracket reaches from the wall at the origin to `+x`.
#[must_use]
pub fn sign_board() -> (Parts, Parts) {
    let mut board = Parts::new();
    let i = board.on(Surface::Iron);
    for x in [-0.45, 0.45] {
        i.beam(v(x, 0.0, 0.0), v(x, -0.35, 0.0), 0.02, 0.02, Vec3::Z, 0.2);
    }
    let b = board.on(Surface::Plank);
    b.cuboid(v(-0.6, -0.95, -0.03), v(0.6, -0.35, 0.03), 0.5);
    // A painted tankard: a lit-colour disc on the board (both faces).
    let mut m = MeshBuilder::new();
    m.revolve(
        Vec3::ZERO,
        &[[0.0, 0.0], [0.2, 0.0], [0.2, 0.012], [0.0, 0.012]],
        14,
        0.3,
    );
    board
        .on(Surface::Cloth)
        .append(&m, Quat::from_rotation_x(FRAC_PI_2), v(0.0, -0.65, 0.03));
    board
        .on(Surface::Cloth)
        .append(&m, Quat::from_rotation_x(-FRAC_PI_2), v(0.0, -0.65, -0.03));
    let mut bracket = Parts::new();
    let i = bracket.on(Surface::Iron);
    i.beam(v(0.0, 0.0, 0.0), v(1.4, 0.0, 0.0), 0.06, 0.05, Vec3::Z, 0.2);
    i.beam(
        v(0.0, -0.5, 0.0),
        v(1.1, -0.02, 0.0),
        0.04,
        0.04,
        Vec3::Z,
        0.2,
    );
    (board, bracket)
}

/// A tankard (about 0.5 litre): a ceramic body with a handle, standing on the origin.
#[must_use]
pub fn tankard() -> Parts {
    let mut out = Parts::new();
    lathe(
        &mut out,
        Surface::Ceramic,
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [0.045, 0.0],
            [0.05, 0.12],
            [0.044, 0.12],
            [0.0, 0.01],
        ],
        14,
        0.2,
    );
    out.on(Surface::Ceramic).beam(
        v(0.05, 0.1, 0.0),
        v(0.085, 0.08, 0.0),
        0.012,
        0.012,
        Vec3::Z,
        0.2,
    );
    out.on(Surface::Ceramic).beam(
        v(0.085, 0.08, 0.0),
        v(0.06, 0.02, 0.0),
        0.012,
        0.012,
        Vec3::Z,
        0.2,
    );
    out
}

/// A bottle (height 0.28) standing on the origin.
#[must_use]
pub fn bottle() -> Parts {
    let mut out = Parts::new();
    lathe(
        &mut out,
        Surface::Ceramic,
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [0.04, 0.0],
            [0.04, 0.16],
            [0.015, 0.22],
            [0.015, 0.27],
            [0.0, 0.27],
        ],
        10,
        0.2,
    );
    out
}

/// A skittle (nine-pin, 0.36 m): a lathe-turned wooden pin standing on the origin.
#[must_use]
pub fn skittle() -> Parts {
    let mut out = Parts::new();
    lathe(
        &mut out,
        Surface::Plank,
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [0.03, 0.0],
            [0.045, 0.08],
            [0.05, 0.14],
            [0.04, 0.22],
            [0.022, 0.28],
            [0.028, 0.32],
            [0.02, 0.36],
            [0.0, 0.365],
        ],
        12,
        0.3,
    );
    out
}

/// Where the fire is in the tavern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hearth {
    /// Flames and embers, relative to the tavern's middle at floor level.
    pub fire: Vec3,
    /// Where a table with tankards stands, for the physics props.
    pub table: Vec3,
    /// Where the lane of the skittle game starts and which way it runs.
    pub lane: Vec3,
    /// Candles and lamps hanging in the room.
    pub lamps: [Vec3; 3],
}

/// The inside of the tavern for a footprint `w` (x) by `d` (z) and the storey height `h`: a plank
/// floor, ceiling beams, a bar with shelves and bottles, tables and benches, barrels and a stone
/// hearth in the left wall. Returns the parts and where things are.
#[must_use]
pub fn tavern_interior(w: f32, d: f32, h: f32) -> (Parts, Hearth) {
    let mut out = Parts::new();
    let (hx, hz) = (w * 0.5 - 0.3, d * 0.5 - 0.3);
    out.on(Surface::Plank).quad(
        [
            v(-hx, 0.03, hz),
            v(hx, 0.03, hz),
            v(hx, 0.03, -hz),
            v(-hx, 0.03, -hz),
        ],
        1.5,
    );
    // Ceiling beams across the room.
    let t = out.on(Surface::Timber);
    let n = (w / 1.6) as u32;
    for i in 0..=n {
        let x = -hx + 2.0 * hx * i as f32 / n as f32;
        t.cuboid(v(x - 0.11, h - 0.28, -hz), v(x + 0.11, h - 0.02, hz), 0.6);
    }
    t.cuboid(v(-hx, h - 0.3, -0.12), v(hx, h - 0.1, 0.12), 0.6);
    // The hearth in the left wall: pillars, a lintel, a back and a stone hood.
    let fx = -hx;
    let s = out.on(Surface::Stone);
    s.cuboid(v(fx, 0.0, -1.5), v(fx + 1.0, 0.25, 1.5), 0.8);
    s.cuboid(v(fx, 0.0, -1.5), v(fx + 1.0, 2.3, -0.9), 0.8);
    s.cuboid(v(fx, 0.0, 0.9), v(fx + 1.0, 2.3, 1.5), 0.8);
    s.cuboid(v(fx, 1.45, -0.9), v(fx + 1.0, 2.3, 0.9), 0.8);
    s.cuboid(v(fx, 2.3, -1.3), v(fx + 0.8, h, 1.3), 0.8);
    out.on(Surface::Timber)
        .cuboid(v(fx + 0.9, 1.5, -1.0), v(fx + 1.1, 1.65, 1.0), 0.5);
    let fire = v(fx + 0.45, 0.25, 0.0);
    let mut flame = MeshBuilder::new();
    flame.revolve(
        Vec3::ZERO,
        &[[0.0, 0.0], [0.28, 0.0], [0.2, 0.3], [0.1, 0.55], [0.0, 0.7]],
        8,
        0.3,
    );
    out.on(Surface::Fire).append(&flame, Quat::IDENTITY, fire);
    let logs = out.on(Surface::Timber);
    logs.beam(
        fire + v(-0.2, 0.08, -0.5),
        fire + v(0.2, 0.1, 0.5),
        0.14,
        0.14,
        Vec3::Y,
        0.3,
    );
    logs.beam(
        fire + v(0.25, 0.08, -0.5),
        fire + v(-0.1, 0.1, 0.5),
        0.12,
        0.12,
        Vec3::Y,
        0.3,
    );
    // The bar along the back wall, with shelves and bottles.
    let bz = -hz + 0.5;
    let b = out.on(Surface::Plank);
    b.cuboid(v(-1.0, 0.0, bz - 0.4), v(hx - 0.8, 1.05, bz + 0.4), 0.6);
    b.cuboid(v(-1.0, 1.05, bz - 0.5), v(hx - 0.8, 1.1, bz + 0.5), 0.6);
    for y in [1.4, 1.9] {
        out.on(Surface::Timber)
            .cuboid(v(-0.6, y, -hz), v(hx - 1.0, y + 0.05, -hz + 0.35), 0.5);
    }
    let bottle = bottle();
    for i in 0..8 {
        let x = -0.4 + i as f32 * (hx - 1.2 + 0.4) / 8.0;
        out.place_at(&bottle, v(x, 1.45, -hz + 0.2));
        out.place_at(&bottle, v(x + 0.1, 1.95, -hz + 0.2));
    }
    for i in 0..3 {
        out.place_at(
            &barrel(0.9, 0.34),
            v(hx - 0.55, 0.0, -hz + 0.55 + i as f32 * 0.8 - 0.0),
        );
    }
    // Tables and benches.
    let tables = [v(-1.2, 0.0, 1.2), v(2.0, 0.0, 1.4), v(2.4, 0.0, -0.2)];
    for (i, at) in tables.into_iter().enumerate() {
        out.place_at(&table(1.6, 0.8, 0.78), at);
        for s in [-1.0f32, 1.0] {
            out.place_at(&bench(1.5, 0.45), at + v(0.0, 0.0, s * 0.72));
        }
        let _ = i;
    }
    let lamps = [
        v(-1.2, h - 0.7, 1.2),
        v(2.0, h - 0.7, 1.4),
        v(2.4, h - 0.7, -0.2),
    ];
    for l in lamps {
        let i = out.on(Surface::Iron);
        i.beam(
            l + v(0.0, 0.7 - 0.02, 0.0),
            l + v(0.0, 0.4, 0.0),
            0.015,
            0.015,
            Vec3::Z,
            0.2,
        );
        i.cuboid(l - v(0.1, 0.2, 0.1), l + v(0.1, -0.17, 0.1), 0.2);
        out.on(Surface::Window)
            .cuboid(l - v(0.07, 0.17, 0.07), l + v(0.07, 0.1, 0.07), 0.2);
    }
    let _ = TAU;
    (
        out,
        Hearth {
            fire,
            table: tables[0] + v(0.0, 0.78, 0.0),
            lane: v(hx - 1.0, 0.03, hz - 1.2),
            lamps,
        },
    )
}
