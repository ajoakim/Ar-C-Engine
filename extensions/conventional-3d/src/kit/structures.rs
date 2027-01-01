//! Stone and timber structures of the village (v1.33, ADR-0146): a stone arch over a lane with a
//! balustraded walk on top, the exterior staircase up to it, a pergola of climbing roses, a
//! jetty with a moored rowing boat, and reed clumps for the bank.
//!
//! Local frames: the arch opens along z (its walk runs along x, the staircase attaches at +x); the
//! staircase climbs toward -x with its middle at the origin; the pergola runs along x; the jetty
//! runs along +z from the bank with its water line at y = 0.

use engine_sdk::{Quat, Vec3};

use super::builder::MeshBuilder;
use super::town::arched_wall;
use super::{Parts, Surface, hash01};

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Height of a balustrade (rail top above its base).
pub const BALUSTRADE_H: f32 = 0.95;

/// A balustrade from `a` to `b` (base points; the run may climb): turned balusters every 0.3 m
/// under a handrail, a plinth below, newel posts with caps at both ends.
pub fn balustrade(m: &mut MeshBuilder, a: Vec3, b: Vec3) {
    let h = BALUSTRADE_H;
    let hb = h - 0.17;
    let n = ((b - a).length() / 0.3).round().max(2.0) as u32;
    let profile = [
        [0.0, 0.0],
        [0.06, 0.0],
        [0.06, 0.1 * hb],
        [0.04, 0.16 * hb],
        [0.065, 0.4 * hb],
        [0.04, 0.7 * hb],
        [0.055, 0.9 * hb],
        [0.055, hb],
        [0.0, hb],
    ];
    for i in 1..n {
        let p = a.lerp(b, i as f32 / n as f32);
        m.revolve(p + v(0.0, 0.08, 0.0), &profile, 6, 0.6);
    }
    m.beam(
        a + v(0.0, 0.04, 0.0),
        b + v(0.0, 0.04, 0.0),
        0.17,
        0.08,
        Vec3::Y,
        0.8,
    );
    m.beam(
        a + v(0.0, h - 0.06, 0.0),
        b + v(0.0, h - 0.06, 0.0),
        0.16,
        0.1,
        Vec3::Y,
        0.8,
    );
    for p in [a, b] {
        m.cuboid(p + v(-0.12, 0.0, -0.12), p + v(0.12, h + 0.1, 0.12), 0.8);
        m.cuboid(
            p + v(-0.17, h + 0.1, -0.17),
            p + v(0.17, h + 0.18, 0.17),
            0.8,
        );
    }
}

/// Height of the walk on top of [`lane_arch`] above the lane.
pub const ARCH_DECK: f32 = 3.9;
/// Half the length (x) of [`lane_arch`] with its two wings.
pub const ARCH_HALF: f32 = 3.7;

/// A stone arch over a lane of `span` metres, `depth` metres along the lane, with a solid wing of
/// 0.5 m on each side and a paved walk at [`ARCH_DECK`] with a balustrade on both long edges.
/// The opening is the full height up to the crown; the walk is 1.3 m above it.
#[must_use]
pub fn lane_arch(span: f32, depth: f32) -> Parts {
    let mut out = Parts::new();
    let pier = 1.3;
    let wing = ARCH_HALF - span * 0.5 - pier;
    let w = span + 2.0 * pier;
    let r = span * 0.5;
    let spring = ARCH_DECK - 0.8 - r;
    let mut arch = MeshBuilder::new();
    arched_wall(
        &mut arch,
        w,
        ARCH_DECK,
        depth,
        w * 0.5,
        r,
        spring,
        1.6,
        false,
    );
    out.on(Surface::Ashlar)
        .append_at(&arch, v(-w * 0.5, 0.0, depth * 0.5));
    let a = out.on(Surface::Ashlar);
    for s in [-1.0f32, 1.0] {
        let (x0, x1) = (w * 0.5, w * 0.5 + wing);
        let (lo, hi) = if s < 0.0 { (-x1, -x0) } else { (x0, x1) };
        a.cuboid(
            v(lo, -0.5, -depth * 0.5),
            v(hi, ARCH_DECK, depth * 0.5),
            1.6,
        );
    }
    // A projecting course under the walk and the paved top.
    a.cuboid(
        v(-ARCH_HALF - 0.06, ARCH_DECK - 0.22, -depth * 0.5 - 0.1),
        v(ARCH_HALF + 0.06, ARCH_DECK, depth * 0.5 + 0.1),
        1.6,
    );
    out.on(Surface::Paving).quad(
        [
            v(-ARCH_HALF, ARCH_DECK + 0.01, depth * 0.5 + 0.1),
            v(ARCH_HALF, ARCH_DECK + 0.01, depth * 0.5 + 0.1),
            v(ARCH_HALF, ARCH_DECK + 0.01, -depth * 0.5 - 0.1),
            v(-ARCH_HALF, ARCH_DECK + 0.01, -depth * 0.5 - 0.1),
        ],
        1.6,
    );
    let s = out.on(Surface::Stone);
    for z in [-depth * 0.5 + 0.05, depth * 0.5 - 0.05] {
        balustrade(
            s,
            v(-ARCH_HALF + 0.15, ARCH_DECK, z),
            v(ARCH_HALF - 0.15, ARCH_DECK, z),
        );
    }
    out
}

/// Steps of [`exterior_stair`] and their tread depth.
fn stair_steps(rise: f32) -> (u32, f32) {
    ((rise / 0.2).ceil().max(2.0) as u32, 0.29)
}

/// Length (x) of [`exterior_stair`] for a `rise`.
#[must_use]
pub fn stair_length(rise: f32) -> f32 {
    let (n, tread) = stair_steps(rise);
    n as f32 * tread + 1.3
}

/// A solid stone staircase of two flights with a landing between them, rising `rise` metres toward
/// -x, `width` across (z), centred on the origin in plan: the top step ends at x = -length / 2 and
/// the bottom one begins at x = +length / 2. A balustrade runs along both sides of both flights and
/// round the landing.
#[must_use]
pub fn exterior_stair(rise: f32, width: f32) -> Parts {
    let mut out = Parts::new();
    let (n, tread) = stair_steps(rise);
    let riser = rise / n as f32;
    let len = stair_length(rise);
    let n1 = n / 2;
    let landing = 1.3;
    // x of the near edge (the bottom side) of step k (1-based, k = n1 is the last of flight one).
    let mut x = len * 0.5;
    let mut flights: [(Vec3, Vec3); 2] = [(Vec3::ZERO, Vec3::ZERO); 2];
    {
        let a = out.on(Surface::Ashlar);
        for k in 1..=n {
            if k == n1 + 1 {
                // The landing slab at the height of the last step of the first flight.
                let y = n1 as f32 * riser;
                a.cuboid(
                    v(x - landing, -0.6, -width * 0.5),
                    v(x, y, width * 0.5),
                    1.6,
                );
                flights[0].1 = v(x, y, 0.0);
                x -= landing;
                flights[1].0 = v(x, y, 0.0);
            }
            a.cuboid(
                v(x - tread, -0.6, -width * 0.5),
                v(x, k as f32 * riser, width * 0.5),
                1.6,
            );
            if k == 1 {
                flights[0].0 = v(x, 0.0, 0.0);
            }
            x -= tread;
        }
        flights[1].1 = v(x, rise, 0.0);
    }
    let s = out.on(Surface::Stone);
    for z in [-width * 0.5 + 0.12, width * 0.5 - 0.12] {
        for (p, q) in flights {
            // The rail follows the nosings: step k's nose is at its near edge.
            balustrade(s, p + v(0.0, 0.0, z), q + v(0.0, 0.0, z));
        }
        // Along the landing.
        balustrade(
            s,
            flights[0].1 + v(0.0, 0.0, z),
            flights[1].0 + v(0.0, 0.0, z),
        );
    }
    out
}

/// Lowest centre height of a clump of scale `s` and `squash` whose leaf ball (0.62 s squash tall,
/// plus the 0.09 m jitter) clears a beam top at `floor`, so no beam pokes through the foliage.
fn clump_centre_above(floor: f32, s: f32, squash: f32) -> f32 {
    floor + 0.62 * s * squash + 0.1
}

/// A pergola of `len` metres along x and 2.6 m wide: posts every 1.75 m, cross beams, rafters and
/// roses climbing the posts and over the top. Deterministic for the seed.
#[must_use]
pub fn pergola(len: f32, seed: u32) -> Parts {
    let mut out = Parts::new();
    let (w, h) = (2.6f32, 2.6f32);
    const RAFTER_TOP: f32 = 2.6 + 0.29;
    let n = (len / 1.75).round().max(1.0) as u32;
    let xs = |i: u32| -len * 0.5 + len * i as f32 / n as f32;
    let t = out.on(Surface::Timber);
    for i in 0..=n {
        let x = xs(i);
        for z in [-w * 0.5, w * 0.5] {
            t.cuboid(v(x - 0.07, -0.2, z - 0.07), v(x + 0.07, h, z + 0.07), 0.5);
        }
        t.cuboid(
            v(x - 0.06, h, -w * 0.5 - 0.35),
            v(x + 0.06, h + 0.14, w * 0.5 + 0.35),
            0.5,
        );
    }
    for z in [-w * 0.5 - 0.1, w * 0.5 + 0.1] {
        t.cuboid(
            v(-len * 0.5 - 0.2, h + 0.14, z - 0.05),
            v(len * 0.5 + 0.2, h + 0.24, z + 0.05),
            0.5,
        );
    }
    let rafters = (len / 0.5) as u32;
    for i in 0..=rafters {
        let x = -len * 0.5 + i as f32 * len / rafters as f32;
        t.cuboid(
            v(x - 0.025, h + 0.24, -w * 0.5 - 0.3),
            v(x + 0.025, h + 0.29, w * 0.5 + 0.3),
            0.5,
        );
    }
    // Roses: leaf clumps up each post and along the top, with pink blooms among them.
    let mut k = 0u32;
    let mut clump = |out: &mut Parts, c: Vec3, size: f32, floor: f32, ceil: f32| {
        let r = |j: u32| hash01(seed, k * 11 + j);
        let s = size * (0.9 + 0.7 * r(0));
        let mut c = c + v(r(1) - 0.5, r(2) - 0.5, r(3) - 0.5) * 0.18;
        // A smooth, slightly squashed lump of 14 sides under a ball of atlas leaves, with
        // blooms among them opening outward (cups of petals, never a flat dome).
        let mut blob = MeshBuilder::new();
        let squash = 0.8 + 0.4 * r(4);
        // Above `floor` (the rafters) and under `ceil` (the cross beams a post column stops below).
        c.y =
            c.y.max(clump_centre_above(floor, s, squash))
                .min(ceil - 0.62 * s * squash);
        blob.revolve(
            Vec3::ZERO,
            &(0..=8)
                .map(|i| {
                    let a = std::f32::consts::PI * (i as f32 / 8.0 - 0.5);
                    [0.55 * s * a.cos(), 0.55 * s * squash * a.sin()]
                })
                .collect::<Vec<_>>(),
            14,
            0.5,
        );
        out.on(Surface::Leaf).append_at(&blob, c);
        super::plants::foliage_ball(
            out,
            c,
            v(0.62 * s, 0.62 * s * squash, 0.62 * s),
            70,
            seed + k * 3,
        );
        for j in 0..3 {
            let dir = v(r(5 + j) - 0.5, r(7 + j) - 0.4, r(9 - j) - 0.5).normalize_or_zero();
            let f = c + dir * s * 0.62;
            super::plants::rose_bloom(out, f, dir, 0.055, seed + k * 7 + j);
        }
        k += 1;
    };
    for i in 0..=n {
        let x = xs(i);
        for z in [-w * 0.5, w * 0.5] {
            for j in 0..9 {
                clump(
                    &mut out,
                    v(x, 0.15 + j as f32 * 0.26, z),
                    0.3,
                    f32::MIN,
                    h - 0.03,
                );
            }
        }
    }
    for i in 0..=n * 3 {
        let x = -len * 0.5 + len * i as f32 / (n * 3) as f32;
        for z in [-w * 0.5, w * 0.5] {
            clump(&mut out, v(x, h + 0.2, z), 0.32, RAFTER_TOP, f32::MAX);
        }
        if i % 2 == 0 {
            clump(&mut out, v(x, h + 0.3, 0.0), 0.26, RAFTER_TOP, f32::MAX);
        }
    }
    out
}

/// A clinker rowing boat 3.6 m long, bow toward +x, floating with its keel just under y = 0:
/// planked hull (open, inside and outside), three thwarts, a transom and a pair of oars laid in it.
#[must_use]
pub fn rowboat() -> Parts {
    let mut out = Parts::new();
    let (len, beam) = (3.6f32, 0.7f32);
    let stations = 9u32;
    let ring = |i: u32| -> [Vec3; 5] {
        let u = (i as f32 / (stations - 1) as f32) * 2.0 - 1.0;
        let hw = beam * (1.0 - u * u * u * u).max(0.0).powf(0.7) + 0.02;
        let sheer = 0.5 + 0.2 * u * u;
        let keel = -0.12 + 0.12 * u.abs().powi(2);
        let x = u * len * 0.5;
        [
            v(x, sheer, -hw),
            v(x, keel + 0.12, -hw * 0.72),
            v(x, keel, 0.0),
            v(x, keel + 0.12, hw * 0.72),
            v(x, sheer, hw),
        ]
    };
    let m = out.on(Surface::Plank);
    for i in 0..stations - 1 {
        let (r0, r1) = (ring(i), ring(i + 1));
        for k in 0..4 {
            // Both sides: the hull is open, seen from inside and out.
            let q = [r0[k], r1[k], r1[k + 1], r0[k + 1]];
            m.quad(q, 0.6);
            m.quad([q[0], q[3], q[2], q[1]], 0.6);
        }
    }
    // A gunwale along each side, thwarts and a stern board.
    for s in [-1.0f32, 1.0] {
        let pts: Vec<Vec3> = (0..stations)
            .map(|i| ring(i)[if s < 0.0 { 0 } else { 4 }])
            .collect();
        for w in pts.windows(2) {
            m.beam(w[0] + v(0.0, 0.0, 0.0), w[1], 0.06, 0.05, Vec3::Y, 0.5);
        }
    }
    for x in [-0.9f32, 0.0, 0.9] {
        let hw = beam * (1.0 - (x / (len * 0.5)).powi(4)).max(0.0).powf(0.7);
        m.cuboid(
            v(x - 0.14, 0.26, -hw * 0.95),
            v(x + 0.14, 0.31, hw * 0.95),
            0.5,
        );
    }
    let oar = |m: &mut MeshBuilder, z: f32| {
        m.beam(
            v(-0.9, 0.34, z * 0.9),
            v(0.5, 0.36, z * 1.7),
            0.04,
            0.04,
            Vec3::Y,
            0.5,
        );
        m.cuboid(
            v(0.5, 0.34, z * 1.7 - 0.06),
            v(0.85, 0.37, z * 1.7 + 0.06),
            0.5,
        );
    };
    oar(m, -1.0);
    oar(m, 1.0);
    out
}

/// A timber jetty `len` metres long and 1.5 m wide running along +z from the bank: planks at 0.6 m
/// above the water line, a pair of piles every 1.8 m reaching 1.6 m under it, a handrail post at
/// the end, a short flight of steps down the side, and a rowing boat moored beside it.
#[must_use]
pub fn jetty(len: f32) -> Parts {
    let mut out = Parts::new();
    let (w, top) = (1.5f32, 0.6f32);
    let t = out.on(Surface::Timber);
    let piles = (len / 1.8).floor() as u32;
    for i in 0..=piles {
        let z = 0.15 + (len - 0.3) * i as f32 / piles as f32;
        for x in [-w * 0.5 + 0.1, w * 0.5 - 0.1] {
            t.cuboid(
                v(x - 0.09, -1.6, z - 0.09),
                v(x + 0.09, top + 0.5 * f32::from(i == piles), z + 0.09),
                0.5,
            );
        }
        t.cuboid(
            v(-w * 0.5, top - 0.2, z - 0.07),
            v(w * 0.5, top - 0.06, z + 0.07),
            0.5,
        );
    }
    for x in [-w * 0.5 + 0.2, 0.0, w * 0.5 - 0.2] {
        t.cuboid(
            v(x - 0.05, top - 0.1, 0.0),
            v(x + 0.05, top - 0.02, len),
            0.5,
        );
    }
    let p = out.on(Surface::Plank);
    let planks = (len / 0.2) as u32;
    for i in 0..planks {
        let z = i as f32 * 0.2;
        p.cuboid(
            v(-w * 0.5, top - 0.02, z + 0.01),
            v(w * 0.5, top + 0.04, z + 0.19),
            0.5,
        );
    }
    // Steps down the +x side near the end, and the boat moored beside them.
    for k in 0..3 {
        let y = top - 0.2 * (k as f32 + 1.0);
        p.cuboid(
            v(w * 0.5, y - 0.05, len - 1.6),
            v(w * 0.5 + 0.35 + 0.3 * k as f32, y, len - 0.6),
            0.5,
        );
    }
    let boat = rowboat();
    out.place(
        &boat,
        Quat::from_rotation_y(-1.57 + 0.12),
        v(w * 0.5 + 0.8, -0.05, len * 0.55),
    );
    out
}

/// A clump of reeds about the origin: tapering light green blades (v1.35: the moss surface, wider
/// and more of them, since the dark leaf map went black at a distance) 1.1 to 2 m tall leaning outward, a few
/// with a brown cattail head. Deterministic for the seed.
#[must_use]
pub fn reeds(seed: u32) -> Parts {
    let mut out = Parts::new();
    let n = 16 + (hash01(seed, 0) * 8.0) as u32;
    for i in 0..n {
        let h = |k: u32| hash01(seed, 1 + i * 6 + k);
        let (a, r) = (h(0) * std::f32::consts::TAU, 0.3 * h(1));
        let base = v(a.cos() * r, -0.2, a.sin() * r);
        let (la, lean) = (h(2) * std::f32::consts::TAU, 0.08 + 0.3 * h(3));
        let tip = base + v(la.cos() * lean, 1.4 + 0.9 * h(4), la.sin() * lean);
        out.on(Surface::Moss)
            .beam(base, tip, 0.07, 0.03, Vec3::Y, 0.4);
        if h(5) > 0.7 {
            out.on(Surface::Timber)
                .beam(tip - (tip - base) * 0.2, tip, 0.07, 0.07, Vec3::Y, 0.4);
        }
    }
    out
}

/// Width (x) of [`stepped_street`], kerbs included.
pub const STEP_STREET_WIDTH: f32 = 3.4;

/// A street that climbs a slope in broad shallow steps with a stone kerb on both sides. It runs
/// along z, centred on the origin in plan, `cell` metres per sample; `ground[i]` is the terrain
/// height (relative to the origin) at z = (i - n / 2) * cell, n = ground.len() - 1. Each cell is
/// paved at the next multiple of 0.16 m above the higher of its two samples (never below the
/// ground, so the step shows as a stone riser and the paving lies clear of the street ribbon),
/// neighbouring cells of one level merge into one tread, and the block under it reaches 0.6 m below
/// the lowest ground so no gap shows at the foot.
#[must_use]
pub fn stepped_street(ground: &[f32], cell: f32) -> Parts {
    const RISER: f32 = 0.16;
    let mut out = Parts::new();
    let n = ground.len().saturating_sub(1);
    if n == 0 {
        return out;
    }
    let level = |i: usize| ((ground[i].max(ground[i + 1]) / RISER).ceil() * RISER) + 0.06;
    let low = ground.iter().copied().fold(f32::INFINITY, f32::min) - 0.6;
    let (hw, kerb) = (STEP_STREET_WIDTH * 0.5 - 0.3, 0.3);
    let z0 = -(n as f32) * cell * 0.5;
    // Runs of equal level: (first cell, one past the last, level).
    let mut runs: Vec<(usize, usize, f32)> = Vec::new();
    for i in 0..n {
        let l = level(i);
        match runs.last_mut() {
            Some(r) if (r.2 - l).abs() < 1e-4 => r.1 = i + 1,
            _ => runs.push((i, i + 1, l)),
        }
    }
    for (a, b, l) in runs {
        let (za, zb) = (z0 + a as f32 * cell, z0 + b as f32 * cell);
        out.on(Surface::Ashlar)
            .cuboid(v(-hw - kerb, low, za), v(hw + kerb, l - 0.04, zb), 1.6);
        out.on(Surface::Paving)
            .cuboid(v(-hw, l - 0.04, za), v(hw, l, zb), 1.6);
        for s in [-1.0f32, 1.0] {
            let (x0, x1) = if s < 0.0 {
                (-hw - kerb, -hw)
            } else {
                (hw, hw + kerb)
            };
            out.on(Surface::Stone)
                .cuboid(v(x0, l - 0.04, za), v(x1, l + 0.12, zb), 1.2);
        }
    }
    out
}

/// A bed of roses along x, `len` metres long and 1.4 m wide: a low stone kerb round dark earth, and
/// a bush every 0.9 m (leaf mounds with red and pink blooms), different in size. Deterministic for
/// the seed (v1.34).
#[must_use]
pub fn rose_bed(len: f32, seed: u32) -> Parts {
    let mut out = Parts::new();
    let (hw, kerb) = (0.7f32, 0.12f32);
    let s = out.on(Surface::Stone);
    for z in [-hw, hw - kerb] {
        s.cuboid(v(-len * 0.5, -0.1, z), v(len * 0.5, 0.2, z + kerb), 0.8);
    }
    for x in [-len * 0.5, len * 0.5 - kerb] {
        s.cuboid(v(x, -0.1, -hw), v(x + kerb, 0.2, hw), 0.8);
    }
    // The earth, a little above the ground inside the kerb.
    out.on(Surface::Bark).cuboid(
        v(-len * 0.5 + kerb, -0.1, -hw + kerb),
        v(len * 0.5 - kerb, 0.1, hw - kerb),
        0.8,
    );
    let n = (len / 0.9).floor().max(1.0) as u32;
    for i in 0..n {
        let r = |j: u32| hash01(seed, i * 64 + j);
        let c = v(
            -len * 0.5 + (i as f32 + 0.5) * len / n as f32,
            0.0,
            (r(0) - 0.5) * 0.4,
        );
        let size = 0.38 + 0.18 * r(1);
        let mut blob = MeshBuilder::new();
        blob.revolve(
            Vec3::ZERO,
            &[
                [0.0, 0.0],
                [0.5, 0.15],
                [0.62, 0.5],
                [0.4, 0.95],
                [0.0, 1.05],
            ]
            .map(|[a, b]| [a * size * 1.4, b * size * 1.5]),
            7,
            0.5,
        );
        out.on(Surface::Leaf).append_at(&blob, c + v(0.0, 0.1, 0.0));
        leaf_clump(
            out.on(Surface::LeafCard),
            c + v(0.0, 0.1 + size * 0.75, 0.0),
            v(size * 0.75, size * 0.8, size * 0.75),
            140,
            0.07,
            seed + i * 5,
        );
        for j in 0..12 {
            let dir =
                v(r(3 + j) - 0.5, 0.15 + 0.6 * r(10 + j), r(17 + j) - 0.5).normalize_or_zero();
            let f = c + v(0.0, 0.1 + size * 0.7, 0.0) + dir * size * 0.85;
            // A bloom is a cup of petal cards facing out of the bush, not a block.
            bloom(out.on(Surface::Flower), f, dir, 0.06 + 0.03 * r(24 + j));
        }
    }
    out
}

/// A clump of foliage: `cards` alpha-cut leaf cards (`LeafCard`: one quad each, drawn two-sided) scattered through the
/// ellipsoid of half-extents `half` at `centre`, each tilted by a hash, facing out of the clump
/// with a lean upward, so it reads as many leaves with a ragged edge and light through it, not a
/// block (v1.44, ADR-0157). Deterministic for `seed`; `leaf` is the card half-size.
pub(super) fn leaf_clump(
    m: &mut MeshBuilder,
    centre: Vec3,
    half: Vec3,
    cards: u32,
    leaf: f32,
    seed: u32,
) {
    let row_tone = hash01(seed, 9001);
    for k in 0..cards {
        let r = |j: u32| hash01(seed.wrapping_mul(31).wrapping_add(7), k * 13 + j);
        // A point in the ellipsoid, denser towards the surface (cube root of the radius would be
        // uniform; the square root favours the skin, which is what the eye sees).
        let (a, b) = (r(0) * std::f32::consts::TAU, r(1) * 2.0 - 1.0);
        let ring = (1.0 - b * b).sqrt();
        let dir = v(a.cos() * ring, b, a.sin() * ring);
        let rad = 0.35 + 0.65 * r(2).sqrt();
        let c = centre + dir * half * rad;
        let out = (dir * 0.8 + Vec3::Y * 0.35).normalize();
        let ang = r(3) * std::f32::consts::TAU;
        let tilt = (r(4) - 0.5) * 1.2;
        let along = v(ang.cos(), tilt, ang.sin()).normalize();
        let across = along.cross(out).normalize_or_zero();
        let s = leaf * (0.8 + 0.5 * r(5));
        let nrm = (along.cross(across).normalize_or_zero() * 0.4 + out * 0.9).normalize();
        let v0 = 0.76 * (0.3 + 0.35 * rad + 0.25 * r(6) + 0.35 * row_tone).clamp(0.0, 1.0);
        let u0 = r(7);
        let uv = |p: f32, q: f32| [u0 + p * 0.24, v0 + q * 0.24];
        let q = [
            c - along * s,
            c + across * s * 0.6,
            c + along * s,
            c - across * s * 0.6,
        ];
        let t = [uv(0.0, 0.5), uv(0.5, 0.0), uv(1.0, 0.5), uv(0.5, 1.0)];
        m.quad_uv(q, nrm, t);
    }
}

/// A chimney shaft of half-width `hw` (x and z) round `c`, from `y0` to `y1`, as a recessed core
/// under courses of masonry (v1.45, ADR-0163): each course is `course` metres high, stands proud of
/// the core by 1 cm and more (a hash per course, so the stack is not a ruled stripe) and leaves a
/// 7 mm joint under it. The shaft runs from `y0` to `y1`; courses from `soot_from` up (and the core there) go to `soot`, the flue end.
pub(super) fn masonry_shaft(
    stone: &mut MeshBuilder,
    soot: &mut MeshBuilder,
    c: Vec3,
    hw: f32,
    (y0, y1, soot_from): (f32, f32, f32),
    course: f32,
    seed: u32,
) {
    let core = hw - 0.014;
    let split = soot_from.clamp(y0, y1);
    for (m, lo, hi) in [(&mut *stone, y0, split), (&mut *soot, split, y1)] {
        if hi > lo {
            m.cuboid(
                v(c.x - core, lo, c.z - core),
                v(c.x + core, hi, c.z + core),
                0.8,
            );
        }
    }
    let n = ((y1 - y0) / course).floor().max(1.0) as u32;
    for i in 0..n {
        let (a, b) = (y0 + i as f32 * course + 0.007, y0 + (i + 1) as f32 * course);
        let out = hw - 0.006 + 0.008 * hash01(seed, i);
        let m = if a >= split { &mut *soot } else { &mut *stone };
        let from = m.vertices.len();
        m.cuboid(v(c.x - out, a, c.z - out), v(c.x + out, b, c.z + out), 0.8);
        // Every course starts at another place in the texture: a running bond, not a stack.
        let shift = hash01(seed, i + 500);
        for vtx in &mut m.vertices[from..] {
            vtx.uv[0] += shift;
        }
    }
}

/// Trailing stems over an edge: `n` strings of leaf cards along `a` to `b` (the lip), each hanging
/// down by up to `drop` metres in front (towards `out`), thinning and swaying with a hash.
pub(super) fn trailing_leaves(
    m: &mut MeshBuilder,
    a: Vec3,
    b: Vec3,
    out: Vec3,
    drop: f32,
    n: u32,
    seed: u32,
) {
    for i in 0..n {
        let r = |j: u32| hash01(seed.wrapping_add(555), i * 17 + j);
        let at = a.lerp(b, (i as f32 + 0.5 * r(0)) / n as f32);
        let len = drop * (0.35 + 0.65 * r(1));
        let cards = (len / 0.07).ceil().max(2.0) as u32;
        for c in 0..cards {
            let f = c as f32 / cards as f32;
            let sway = (r(2) - 0.5) * 0.08 * f;
            let p = at + out * (0.015 + 0.03 * f + sway) - Vec3::Y * len * f;
            leaf_clump(
                m,
                p,
                v(0.035, 0.035, 0.035),
                1,
                0.07 * (1.0 - 0.4 * f),
                seed.wrapping_add(i * 101 + c),
            );
        }
    }
}

/// A bloom: five petal cards round `n` at `centre`, each a two-sided quad that leaves the middle
/// narrow and opens outward and up the axis, so it reads as a cup from every side (v1.35).
pub(super) fn bloom(m: &mut MeshBuilder, centre: Vec3, n: Vec3, r: f32) {
    let n = if n == Vec3::ZERO { Vec3::Y } else { n };
    let a = n.any_orthonormal_vector();
    let b = n.cross(a);
    for k in 0..5 {
        let ang = std::f32::consts::TAU * k as f32 / 5.0;
        let t = a * ang.cos() + b * ang.sin();
        let side = n.cross(t);
        let base = centre - n * r * 0.1;
        let tip = centre + t * r * 0.85 + n * r * 0.45;
        super::clutter::two_sided(
            m,
            [
                base - side * r * 0.18,
                base + side * r * 0.18,
                tip + side * r * 0.42,
                tip - side * r * 0.42,
            ],
            0.2,
        );
    }
}

/// Moss at the foot of a stone wall of `len` metres along x, thickness 1.2 (z = -0.6 to 0.6), on
/// both faces: one continuous band, 0.3 m columns whose height (0.1 to 0.5 m on the face) and
/// width (0.15 to 0.45 m on the ground beside it) follow smooth noise, thicker where the damp
/// lingers. Deterministic for the seed (v1.35; v1.34 had separate patches).
#[must_use]
pub fn wall_moss(len: f32, seed: u32) -> Parts {
    let mut out = Parts::new();
    let m = out.on(Surface::Moss);
    let n = (len / 0.3).ceil().max(1.0) as u32;
    // Smooth noise along the wall: a hash per 1.5 m lerped with a smoothstep, plus a little jitter.
    let noise = |k: u32, x: f32| {
        let (c, f) = ((x / 1.5).floor(), (x / 1.5).fract());
        let c = c as i32 as u32;
        let (a, b) = (hash01(k, c), hash01(k, c.wrapping_add(1)));
        a + (b - a) * f * f * (3.0 - 2.0 * f)
    };
    for side in [-1.0f32, 1.0] {
        let k = seed.wrapping_mul(2) + u32::from(side > 0.0);
        let col = |i: u32| {
            let x = len * i as f32 / n as f32;
            let jitter = hash01(k + 77, i);
            let h = 0.1 + 0.4 * (0.75 * noise(k, x) + 0.25 * jitter);
            let w = 0.15 + 0.3 * (0.75 * noise(k + 9, x) + 0.25 * jitter);
            (x, h, w)
        };
        for i in 0..n {
            let ((x0, h0, w0), (x1, h1, w1)) = (col(i), col(i + 1));
            // On the face, up from the ground; on the ground, out from the wall.
            super::clutter::two_sided(
                m,
                [
                    v(x0, 0.0, side * 0.61),
                    v(x1, 0.0, side * 0.61),
                    v(x1, h1, side * 0.61),
                    v(x0, h0, side * 0.61),
                ],
                1.0,
            );
            super::clutter::two_sided(
                m,
                [
                    v(x0, 0.03, side * 0.6),
                    v(x1, 0.03, side * 0.6),
                    v(x1, 0.03, side * (0.6 + w1)),
                    v(x0, 0.03, side * (0.6 + w0)),
                ],
                1.0,
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn well_formed(p: &Parts) {
        assert!(p.triangles() > 0);
        for m in p.0.values() {
            for i in &m.indices {
                assert!((*i as usize) < m.vertices.len());
            }
            for vx in &m.vertices {
                assert!(Vec3::from(vx.position).is_finite());
                assert!((Vec3::from(vx.normal).length() - 1.0).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn the_structures_are_well_formed_and_sized() {
        let arch = lane_arch(4.0, 2.4);
        well_formed(&arch);
        let (lo, hi) = arch.bounds();
        assert!(
            (hi.x - ARCH_HALF).abs() < 0.3 && (lo.x + ARCH_HALF).abs() < 0.3,
            "{lo:?} {hi:?}"
        );
        assert!(hi.y > ARCH_DECK + BALUSTRADE_H, "balustrade on the walk");
        let stair = exterior_stair(ARCH_DECK, 1.6);
        well_formed(&stair);
        let (lo, hi) = stair.bounds();
        assert!(
            (hi.y - ARCH_DECK - BALUSTRADE_H - 0.18).abs() < 0.3,
            "top of the newels {hi:?}"
        );
        let len = stair_length(ARCH_DECK);
        assert!((hi.x - len * 0.5).abs() < 0.3 && (lo.x + len * 0.5).abs() < 0.3);
        well_formed(&pergola(7.0, 3));
        well_formed(&rowboat());
        let j = jetty(5.5);
        well_formed(&j);
        assert!(j.bounds().0.y < -1.5, "piles reach the river bed");
        well_formed(&reeds(5));
        assert_ne!(reeds(5), reeds(6));
    }

    #[test]
    fn pergola_clumps_clear_the_rafters() {
        for (s, sq) in [(0.26, 0.8), (0.51, 1.2)] {
            let c = clump_centre_above(2.89, s, sq);
            assert!(c - 0.62 * s * sq - 0.09 > 2.89, "{s} {sq}");
        }
    }

    #[test]
    fn a_stair_tread_is_walkable_and_the_flights_meet_the_walk() {
        // Total rise over the steps: every riser at most 0.21 m.
        let (n, _) = stair_steps(ARCH_DECK);
        assert!(ARCH_DECK / n as f32 <= 0.21);
        assert!(stair_length(ARCH_DECK) > 6.0 && stair_length(ARCH_DECK) < 8.0);
    }
    #[test]
    fn a_stepped_street_follows_the_slope_without_sinking() {
        // A slope falling 2.1 m over 8 m, sampled every 0.5 m.
        let g: Vec<f32> = (0..=16).map(|i| 1.05 - 2.1 * i as f32 / 16.0).collect();
        let st = stepped_street(&g, 0.5);
        well_formed(&st);
        let (lo, hi) = st.bounds();
        assert!(
            hi.y >= g[0] + 0.1,
            "the top step is above the ground: {hi:?}"
        );
        assert!(lo.y < g[16] - 0.5);
        assert!((hi.z - lo.z - 8.0).abs() < 1e-3 && (hi.x - lo.x - STEP_STREET_WIDTH).abs() < 1e-3);
        assert!(
            stepped_street(&[0.0], 1.0).bounds().0.x > 1e30,
            "no cells, no geometry"
        );
    }

    #[test]
    fn rose_beds_moss_and_worn_paths_are_well_formed() {
        well_formed(&rose_bed(3.6, 2));
        assert_ne!(rose_bed(3.6, 2), rose_bed(3.6, 3));
        let moss = wall_moss(36.0, 5);
        well_formed(&moss);
        let (lo, hi) = moss.bounds();
        assert!(
            lo.x >= -1.0 && hi.x <= 37.0 && hi.y < 1.2,
            "moss stays at the foot: {lo:?} {hi:?}"
        );
        // One continuous band (v1.35): on a face, every column's top is at least 0.1 m up, and the
        // columns are 0.3 m apart along the whole wall.
        let mut xs: Vec<f32> = moss.0[&Surface::Moss]
            .vertices
            .iter()
            .filter(|p| (p.position[2] - 0.61).abs() < 1e-4 && p.position[1] > 0.0)
            .map(|p| {
                assert!(p.position[1] >= 0.1 - 1e-4, "{p:?}");
                p.position[0]
            })
            .collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        assert!(
            xs.windows(2).all(|w| w[1] - w[0] < 0.31),
            "gaps in the band"
        );
        let flat = |_: f32, _: f32| 1.0;
        let p = super::super::worn_path(&[[0.0, 0.0], [10.0, 0.0]], 1.4, 1, 3.0, 0.05, &flat);
        assert!(!p.indices.is_empty());
        // Wanders: the edge is not ruled, but stays within 35 percent of the width of the mean.
        let zs: Vec<f32> = p.vertices.iter().map(|v| v.position[2].abs()).collect();
        let (lo, hi) = zs
            .iter()
            .fold((f32::MAX, 0.0f32), |a, &z| (a.0.min(z), a.1.max(z)));
        assert!(hi - lo > 0.1 && hi < 1.4 * 0.5 * 1.35 + 1e-3, "{lo} {hi}");
    }

    #[test]
    fn a_masonry_shaft_has_proud_courses_and_a_sooty_top() {
        let (mut stone, mut soot) = (MeshBuilder::new(), MeshBuilder::new());
        let (y0, y1) = (1.0, 3.0);
        masonry_shaft(
            &mut stone,
            &mut soot,
            Vec3::ZERO,
            0.34,
            (y0, y1, 2.5),
            0.1,
            7,
        );
        let (lo, hi) = stone.bounds();
        // 20 courses (12 triangles each) over a core: 5 below the soot line, 15 above it.
        assert!(stone.triangles() >= 12 * 15, "{}", stone.triangles());
        assert!(soot.triangles() >= 12 * 4 && soot.bounds().0.y >= 2.5 - 1e-4);
        // The courses stand proud of the core by at least a centimetre and stay inside the width.
        let core = 0.34 - 0.014;
        assert!(hi.x > core + 0.01 && hi.x < 0.34 + 0.003 && lo.x < -core - 0.01);
        // Deterministic.
        let (mut s2, mut k2) = (MeshBuilder::new(), MeshBuilder::new());
        masonry_shaft(&mut s2, &mut k2, Vec3::ZERO, 0.34, (y0, y1, 2.5), 0.1, 7);
        assert_eq!(s2, stone);
    }
}
