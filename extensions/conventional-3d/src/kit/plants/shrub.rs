//! A potted shrub (R26): a terracotta pot with a rim and a saucer (24 around) holding dark soil, 3
//! to 5 woody branches that each carry a cluster of 4 to 5.5 cm leaf cards, with the shading
//! normal of every card bent outward, and some shrubs in flower.

use std::f32::consts::TAU;

use engine_sdk::Vec3;

use super::common::{Planes, Rng, bloom, card, stem};
use crate::kit::{Parts, RoundKind, Surface};

/// A potted shrub of radius `r` metres, pot included (R26).
#[must_use]
pub fn shrub(seed: u32, r: f32) -> Parts {
    let mut p = Parts::new();
    let mut rng = Rng::new(seed, 0x54B);
    // The pot: 0.25 to 0.45 across (R26), a flared body, a rolled rim, a saucer.
    let pr = (r * 0.5).clamp(0.125, 0.225);
    let hh = pr * 1.7;
    p.on(Surface::Tile).revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.03],
            [0.6 * pr, 0.03],
            [0.8 * pr, 0.5 * hh],
            [0.93 * pr, hh - 0.05],
            [1.1 * pr, hh - 0.045],
            [1.12 * pr, hh - 0.02],
            [1.06 * pr, hh],
            [0.95 * pr, hh - 0.01],
            [0.93 * pr, hh - 0.04],
        ],
        24,
        0.8,
    );
    p.on(Surface::Tile).revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [1.05 * pr, 0.0],
            [1.3 * pr, 0.03],
            [1.34 * pr, 0.035],
            [1.0 * pr, 0.022],
            [0.0, 0.022],
        ],
        24,
        0.8,
    );
    p.round(RoundKind::Pot, 24);
    let soil = hh - 0.04;
    p.on(Surface::Soot)
        .disc(Vec3::new(0.0, soil, 0.0), 0.93 * pr, 24, false, 0.3);
    // Branches and clusters.
    let n = 3 + (rng.f() * 3.0) as u32;
    let tint = (rng.f() * 8.0) as u32;
    let flowering = rng.f() < 0.45;
    let spin = rng.f() * TAU;
    let mut planes = Planes::default();
    for i in 0..n {
        let a = spin + TAU * (i as f32 + 0.3 * rng.f()) / n as f32;
        let lean = rng.range(0.25, 0.55);
        let len = r * rng.range(0.9, 1.3);
        let dir = Vec3::new(a.cos() * lean.sin(), lean.cos(), a.sin() * lean.sin());
        let root = Vec3::new(0.0, soil, 0.0) + dir * 0.0 + Vec3::new(a.cos(), 0.0, a.sin()) * 0.02;
        let mid = root + dir * (0.5 * len) + Vec3::Y * 0.0;
        let end = root + dir * len;
        stem(&mut p, &[root, mid, end], 0.008 - 0.002 * rng.f());
        let centre = end + Vec3::Y * 0.02;
        let rc = 0.5 * r;
        let cards = (150.0 * (r / 0.35) * (r / 0.35)).clamp(80.0, 240.0) as u32;
        for _ in 0..cards {
            let d = rng.dir();
            let rad = 0.55 + 0.45 * rng.f().sqrt();
            let at = centre + d * Vec3::new(rc, rc * 0.85, rc) * rad;
            let radial = (at - Vec3::new(0.0, soil + 0.5 * r, 0.0)).normalize();
            let out = (radial + Vec3::Y * 0.5 + rng.dir() * 0.45).normalize();
            let side = rng.dir();
            let along = (side - out * side.dot(out)).normalize_or_zero();
            if along == Vec3::ZERO {
                continue;
            }
            let shade = (radial * 0.65 + out * 0.35).normalize();
            let s = rng.range(0.04, 0.055);
            if !planes.clear(at + along * (0.5 * s), out) {
                continue;
            }
            let cell = rng.leaf();
            card(
                p.on(Surface::LeafHedge),
                (at, along, out),
                s,
                cell,
                rng.f() < 0.5,
                shade,
            );
        }
        if flowering {
            for _ in 0..2 {
                let d = (rng.dir() + Vec3::Y * 0.6).normalize();
                let c = centre + d * rc * 1.0;
                // Rose material: the hedge tint would wash the petals flat pink.
                bloom(p.on(Surface::LeafRose), (c, d), 0.04, tint, 5, &mut rng);
            }
        }
    }
    p
}
