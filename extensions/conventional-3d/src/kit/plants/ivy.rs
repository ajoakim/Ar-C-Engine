//! Ivy (R23, R24): shoots that start at the foot and climb the wall by a stochastic L-system (a
//! wandering main shoot that sheds side twigs, which shed smaller ones), all clinging within 2 cm
//! of the wall plane. Stems are 8-sided tubes; every node carries one or two leaf cards of 7 to 11
//! cm that lie within 7 degrees of the wall, at 2 to 3.6 cm, overlapping like shingles. The
//! growth thins to a fringe within 0.3 m of the top and the sides.

use engine_sdk::Vec3;

use super::common::{Layers, Rng, card, stem};
use crate::kit::{Parts, Surface};

/// Metres between nodes of a shoot.
const STEP: f32 = 0.06;

struct Growth {
    p: Parts,
    rng: Rng,
    layers: Layers,
    w: f32,
    h: f32,
}

impl Growth {
    /// The share of leaves kept at `(x, y)`: 1 inside, a fringe within 0.3 m of the border.
    fn keep(&self, x: f32, y: f32) -> f32 {
        let edge = x.min(self.w - x).min(self.h - y);
        (edge / 0.3).clamp(0.3, 1.0)
    }

    fn leaf(&mut self, at: [f32; 2], dir: [f32; 2]) {
        if self.rng.f() > self.keep(at[0], at[1]) {
            return;
        }
        let s = self.rng.range(0.07, 0.11);
        let tilt = [self.rng.range(-0.12, 0.12), self.rng.range(-0.12, 0.12)];
        let n = Vec3::new(tilt[0], tilt[1], 1.0).normalize();
        let d = Vec3::new(dir[0], dir[1], 0.0);
        let along = (d - n * d.dot(n)).normalize();
        let centre = [at[0] + along.x * 0.5 * s, at[1] + along.y * 0.5 * s];
        let Some(zc) = self.layers.z(&mut self.rng, centre, tilt, (0.026, 0.04)) else {
            return;
        };
        let base = Vec3::new(at[0], at[1], zc - along.z * 0.5 * s);
        // Keep the whole card on the wall.
        let tip = base + along * s;
        let wide = along.cross(n) * (0.5 * s);
        for q in [base - wide, base + wide, tip - wide, tip + wide] {
            if q.x < 0.0 || q.x > self.w || q.y < 0.0 || q.y > self.h {
                return;
            }
        }
        let (cell, flip) = (self.rng.leaf(), self.rng.f() < 0.5);
        card(
            self.p.on(Surface::LeafIvy),
            (base, along, n),
            s,
            cell,
            flip,
            n,
        );
    }

    /// Grow one shoot from `from`, leaning `ang` radians from straight up, for `len` metres.
    fn shoot(&mut self, from: [f32; 2], ang: f32, len: f32, depth: u32) {
        let r = [0.0075, 0.005, 0.0035][depth.min(2) as usize];
        let (mut pos, mut ang) = (from, ang);
        let mut path = vec![Vec3::new(pos[0], pos[1], r + 0.004)];
        let side0 = if ang < 0.0 { -1.0 } else { 1.0 };
        for i in 0..(len / STEP) as u32 {
            // Wander; a main shoot returns to the vertical, a twig turns up from its side.
            let pull = if depth == 0 {
                -ang * 0.12
            } else {
                -side0 * 0.06
            };
            ang += (self.rng.f() - 0.5) * 0.55 + pull;
            let dir = [ang.sin(), ang.cos()];
            let next = [pos[0] + dir[0] * STEP, pos[1] + dir[1] * STEP];
            if next[0] < 0.04 || next[0] > self.w - 0.04 {
                ang = -ang;
                continue;
            }
            if next[1] > self.h - 0.03 || next[1] < 0.03 {
                break;
            }
            pos = next;
            if i % 2 == 1 {
                path.push(Vec3::new(pos[0], pos[1], r + 0.004 + 0.003 * self.rng.f()));
            }
            // One or two leaves per node, on alternate sides, tipped down by gravity.
            for k in 0..2 {
                let side = if (i + k) % 2 == 0 { 1.0 } else { -1.0 };
                let a = ang + side * self.rng.range(0.7, 1.4);
                let (x, y) = (a.sin(), a.cos() - 0.35);
                let l = (x * x + y * y).sqrt();
                self.leaf(pos, [x / l, y / l]);
            }
            let chance = [0.3, 0.2, 0.0][depth as usize];
            if self.rng.f() < chance {
                let side = if self.rng.f() < 0.5 { -1.0 } else { 1.0 };
                let (a, l) = (
                    ang + side * self.rng.range(0.8, 1.4),
                    self.rng.range(0.25, 0.7),
                );
                self.shoot(pos, a, l / (1.0 + depth as f32 * 0.6), depth + 1);
            }
        }
        if path.len() >= 2 {
            stem(&mut self.p, &path, r);
        }
    }
}

/// Ivy growing from roots at the foot over a wall `wall_w` by `wall_h` metres (R23, R24).
#[must_use]
pub fn ivy(wall_w: f32, wall_h: f32, seed: u32) -> Parts {
    let mut g = Growth {
        p: Parts::new(),
        rng: Rng::new(seed, 0x1_7B),
        layers: Layers::default(),
        w: wall_w,
        h: wall_h,
    };
    let roots = ((wall_w / 0.7).round() as u32).clamp(1, 10);
    for i in 0..roots {
        let x = wall_w * (i as f32 + 0.5 + 0.3 * (g.rng.f() - 0.5)) / roots as f32;
        let len = wall_h * g.rng.range(0.55, 0.95);
        let lean = g.rng.range(-0.2, 0.2);
        g.shoot([x, 0.03], lean, len, 0);
    }
    g.p
}
