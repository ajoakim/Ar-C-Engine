//! A window box (R28): a slatted box of 1.8 cm boards on two iron brackets, dark soil, and three
//! species: upright flowers on stems, clumps of herb, and strands of trailing ivy 20 to 40 cm long
//! that hang over the front edge. The box stands against a wall at z = 0 with its bottom at y = 0
//! and its middle at x = 0; the brackets reach down below it.

use engine_sdk::Vec3;

use super::common::{Planes, Rng, bloom, card, stem};
use crate::kit::{Parts, Surface};

const DEPTH: f32 = 0.2;
const HEIGHT: f32 = 0.17;
const BOARD: f32 = 0.018;
const SOIL: f32 = 0.145;

/// A window box `w` metres wide with a cascade of trailing plants (R28).
#[must_use]
pub fn window_box(w: f32, seed: u32) -> Parts {
    let mut p = Parts::new();
    let mut rng = Rng::new(seed, 0xB0C5);
    let (x0, x1) = (-0.5 * w, 0.5 * w);
    let v = Vec3::new;
    // Boards: two on the front with a joint between, one at the back, two ends, a bottom.
    let (z0, z1) = (0.012, 0.012 + DEPTH);
    {
        let b = p.on(Surface::Plank);
        let half = 0.5 * HEIGHT - 0.002;
        for (y0, y1) in [(0.0, half), (half + 0.004, HEIGHT)] {
            b.cuboid(v(x0, y0, z1 - BOARD), v(x1, y1, z1), 0.6);
        }
        b.cuboid(
            v(x0 + BOARD, 0.0, z0),
            v(x1 - BOARD, HEIGHT, z0 + BOARD),
            0.6,
        );
        b.cuboid(v(x0, 0.0, z0), v(x0 + BOARD, HEIGHT, z1 - BOARD), 0.6);
        b.cuboid(v(x1 - BOARD, 0.0, z0), v(x1, HEIGHT, z1 - BOARD), 0.6);
        b.cuboid(
            v(x0 + BOARD, 0.0, z0 + BOARD),
            v(x1 - BOARD, BOARD, z1 - BOARD),
            0.6,
        );
    }
    p.on(Surface::Soot).quad(
        [
            v(x0 + BOARD, SOIL, z1 - BOARD),
            v(x1 - BOARD, SOIL, z1 - BOARD),
            v(x1 - BOARD, SOIL, z0 + BOARD),
            v(x0 + BOARD, SOIL, z0 + BOARD),
        ],
        0.3,
    );
    // Two brackets: plate on the wall, arm under the box, diagonal brace.
    let bx = (0.5 * w - 0.12).max(0.0);
    for x in if bx > 0.05 { vec![-bx, bx] } else { vec![0.0] } {
        let i = p.on(Surface::Iron);
        i.cuboid(v(x - 0.012, -0.14, 0.0), v(x + 0.012, 0.0, 0.008), 0.3);
        i.cuboid(
            v(x - 0.012, -0.008, 0.008),
            v(x + 0.012, 0.0, z1 - 0.01),
            0.3,
        );
        i.beam(
            v(x, -0.13, 0.012),
            v(x, -0.008, z1 - 0.03),
            0.02,
            0.008,
            Vec3::X,
            0.3,
        );
        p.hang(v(x, 0.0, 0.1), -Vec3::Y);
    }
    let zs = 0.5 * (z0 + z1);
    let mut planes = Planes::default();
    // Upright flowers on the left third, herb in the middle, trailing ivy across the front.
    let tint = (rng.f() * 8.0) as u32;
    let flowers = ((w / 0.09).round() as u32).max(3);
    for k in 0..flowers {
        let x = x0 + 0.06 + (w - 0.12) * (k as f32 + rng.f() * 0.6) / flowers as f32 * 0.55;
        let z = zs + rng.range(-0.05, 0.03);
        let top = v(
            x + rng.range(-0.03, 0.03),
            SOIL + rng.range(0.07, 0.13),
            z + rng.range(-0.03, 0.03),
        );
        stem(&mut p, &[v(x, SOIL, z), top], 0.0028);
        for _ in 0..9 {
            let at = top.lerp(v(x, SOIL + 0.015, z), 0.35 + 0.65 * rng.f()) + rng.dir() * 0.05;
            let out = (rng.dir() + Vec3::Y * 0.5).normalize();
            let s = (out.cross(Vec3::X)).normalize();
            if !planes.clear(at + s * 0.0225, out) {
                continue;
            }
            let cell = rng.leaf();
            card(
                p.on(Surface::LeafHedge),
                (at, s, out),
                0.036,
                cell,
                rng.f() < 0.5,
                out,
            );
        }
        bloom(
            p.on(Surface::LeafHedge),
            (top, Vec3::Y),
            0.04,
            tint,
            5,
            &mut rng,
        );
    }
    let herbs = ((w / 0.15).round() as u32).max(2);
    for k in 0..herbs {
        let x = x0 + w * (0.45 + 0.3 * (k as f32 + rng.f()) / herbs as f32);
        let c = v(x, SOIL + 0.06, zs + rng.range(-0.04, 0.02));
        for _ in 0..34 {
            let d = (rng.dir() * Vec3::new(1.0, 0.7, 1.0) + Vec3::Y * 0.3).normalize();
            let at = c + d * Vec3::new(0.06, 0.05, 0.05) * (0.5 + 0.5 * rng.f());
            let out = (d + rng.dir() * 0.4).normalize();
            let along = (rng.dir() - out * 0.3).normalize();
            let along = (along - out * along.dot(out)).normalize();
            if !planes.clear(at + along * 0.017, out) {
                continue;
            }
            let cell = rng.leaf();
            card(
                p.on(Surface::LeafHedge),
                (at, along, out),
                0.034,
                cell,
                rng.f() < 0.5,
                d,
            );
        }
    }
    let strands = ((w / 0.15).round() as u32).max(2);
    for k in 0..strands {
        let x = x0 + 0.05 + (w - 0.1) * (k as f32 + 0.5 * rng.f()) / strands as f32;
        let len = rng.range(0.2, 0.4);
        // Up from the soil, over the front board's top edge, then hanging against its face.
        let sway = rng.range(-0.03, 0.03);
        let wave = |t: f32| 0.005 * (t * 9.0 + x * 40.0).sin();
        let path = [
            v(x, SOIL, z1 - 0.045),
            v(x, HEIGHT + 0.005, z1 - 0.009),
            v(x + 0.3 * sway, HEIGHT - 0.02, z1 + 0.009),
            v(x + 0.5 * sway + wave(1.0), HEIGHT - 0.3 * len, z1 + 0.014),
            v(x + 0.8 * sway + wave(2.0), HEIGHT - 0.6 * len, z1 + 0.018),
            v(x + 1.2 * sway + wave(3.0), HEIGHT - len, z1 + 0.02),
        ];
        stem(&mut p, &path, 0.0025);
        for pair in path.windows(2) {
            let d = pair[1] - pair[0];
            let l = d.length();
            let n = (l / 0.035) as u32;
            for j in 0..n {
                let at = pair[0] + d * (j as f32 + 0.5) / n as f32;
                let side = if j % 2 == 0 { 1.0 } else { -1.0 };
                let out =
                    (Vec3::Z + Vec3::X * side * 0.4 + Vec3::Y * 0.1 + rng.dir() * 0.25).normalize();
                let a = (d.normalize() * 0.3 + Vec3::X * side - d.normalize().cross(out) * 0.0)
                    .normalize();
                let along = (a - out * a.dot(out)).normalize();
                let s = rng.range(0.06, 0.08);
                if !planes.clear(at + along * (0.5 * s), out) {
                    continue;
                }
                let cell = rng.leaf();
                card(
                    p.on(Surface::LeafIvy),
                    (at, along, out),
                    s,
                    cell,
                    rng.f() < 0.5,
                    out,
                );
            }
        }
    }
    p
}
