//! A climbing rose (R25): canes that fan up the wall lashed to iron nails every 0.35 m, short
//! flowering shoots with compound leaves of five 4 to 6 cm leaflets, and cup blooms of 10 petals.

use engine_sdk::Vec3;

use super::common::{Layers, Rng, bloom, card, stem};
use crate::kit::{Parts, Surface};

/// A compound leaf of five leaflets at `at` on the wall, its stalk along `dir` (unit, in the wall).
fn compound(
    m: &mut crate::kit::MeshBuilder,
    layers: &mut Layers,
    at: Vec3,
    dir: Vec3,
    rng: &mut Rng,
) {
    let lean = [rng.range(-0.1, 0.1), rng.range(-0.1, 0.1)];
    let flat = Vec3::new(lean[0], lean[1], 1.0).normalize();
    let d = (dir - flat * dir.dot(flat)).normalize();
    for (t, a) in [
        (0.1, 0.95f32),
        (0.1, -0.95),
        (0.5, 0.8),
        (0.5, -0.8),
        (0.95, 0.0),
    ] {
        // Each leaflet leans a little differently from its neighbours.
        let tilt = [
            lean[0] + rng.range(-0.06, 0.06),
            lean[1] + rng.range(-0.06, 0.06),
        ];
        let n = Vec3::new(tilt[0], tilt[1], 1.0).normalize();
        let side = d.cross(n);
        let along = d * a.cos() + side * a.sin();
        let along = (along - n * along.dot(n)).normalize();
        let s = rng.range(0.052, 0.068);
        let base = at + d * (0.09 * t);
        let centre = [base.x + along.x * 0.5 * s, base.y + along.y * 0.5 * s];
        let Some(zc) = layers.z(rng, centre, tilt, (0.026, 0.04)) else {
            continue;
        };
        let base = Vec3::new(base.x, base.y, zc - along.z * 0.5 * s);
        let cell = rng.leaf();
        card(m, (base, along, n), s, cell, rng.f() < 0.5, n);
    }
}

/// A climbing rose on canes over a wall `wall_w` by `wall_h` metres (R25).
#[must_use]
pub fn rose(wall_w: f32, wall_h: f32, seed: u32) -> Parts {
    let mut p = Parts::new();
    let mut rng = Rng::new(seed, 0x205E);
    let mut layers = Layers::default();
    let tint = (rng.f() * 8.0) as u32;
    let canes = 4 + (rng.f() * 3.0) as u32;
    let root = wall_w * rng.range(0.3, 0.7);
    for c in 0..canes {
        let r = rng.range(0.006, 0.009);
        let fan = (c as f32 / (canes - 1) as f32 - 0.5) * 0.9 + 0.1 * (rng.f() - 0.5);
        let len = wall_h * rng.range(0.6, 0.95);
        let (mut pos, mut ang) = ([root + 0.04 * (c as f32 - 2.0), 0.03], fan);
        let mut path = vec![Vec3::new(pos[0], pos[1], r + 0.012)];
        let mut nail = 0.0;
        let mut climbed = 0.0;
        while climbed < len {
            ang += (rng.f() - 0.5) * 0.4 - ang * 0.08;
            let next = [pos[0] + ang.sin() * 0.1, pos[1] + ang.cos() * 0.1];
            if next[0] < 0.17 || next[0] > wall_w - 0.17 || next[1] > wall_h - 0.17 {
                break;
            }
            pos = next;
            climbed += 0.1;
            nail += 0.1;
            let z = r + 0.012;
            path.push(Vec3::new(pos[0], pos[1], z));
            if nail >= 0.35 {
                nail = 0.0;
                // A clout nail through the lashing: shank to the wall, a flat head over the cane.
                let head = z + r + 0.004;
                p.on(Surface::Iron).tube(
                    &[
                        Vec3::new(pos[0], pos[1], 0.0),
                        Vec3::new(pos[0], pos[1], head),
                    ],
                    0.0025,
                    8,
                    0.5,
                );
                p.on(Surface::Iron).cuboid(
                    Vec3::new(pos[0] - 0.007, pos[1] - 0.007, head),
                    Vec3::new(pos[0] + 0.007, pos[1] + 0.007, head + 0.003),
                    0.1,
                );
            }
            // A flowering shoot every 0.2 m: a short twig, a compound leaf, and often a bloom.
            if climbed % 0.2 < 0.1 && rng.f() < 0.8 {
                let side = if rng.f() < 0.5 { -1.0f32 } else { 1.0 };
                let a = ang + side * rng.range(0.7, 1.2);
                let dir = Vec3::new(a.sin(), a.cos() * 0.8 - 0.2, 0.0).normalize();
                let l = rng.range(0.08, 0.2);
                let from = Vec3::new(pos[0], pos[1], z);
                let to = Vec3::new(pos[0] + dir.x * l, pos[1] + dir.y * l, 0.03);
                if to.x > 0.17 && to.x < wall_w - 0.17 && to.y > 0.17 && to.y < wall_h - 0.17 {
                    stem(
                        &mut p,
                        &[from, from.lerp(to, 0.5) + Vec3::Z * 0.004, to],
                        0.0032,
                    );
                    compound(p.on(Surface::LeafRose), &mut layers, to, dir, &mut rng);
                    if rng.f() < 0.45 {
                        let c = to + dir * 0.03 + Vec3::Z * rng.range(0.05, 0.07);
                        let axis =
                            Vec3::new(rng.range(-0.2, 0.2), rng.range(-0.1, 0.3), 1.0).normalize();
                        bloom(p.on(Surface::LeafRose), (c, axis), 0.042, tint, 6, &mut rng);
                    }
                }
            }
            // A leaf on the cane itself.
            if rng.f() < 0.5 {
                compound(
                    p.on(Surface::LeafRose),
                    &mut layers,
                    Vec3::new(pos[0], pos[1], 0.03),
                    Vec3::new(ang.sin(), -0.6, 0.0).normalize(),
                    &mut rng,
                );
            }
        }
        if path.len() >= 2 {
            stem(&mut p, &path, r);
        }
    }
    p
}
