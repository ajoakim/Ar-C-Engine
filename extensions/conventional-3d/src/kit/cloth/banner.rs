//! The hanging banner: an iron pole on two stays, cloth with a swallow-tail hem hung from it in sine
//! folds, and the emblem as a painted square laid on the cloth (it follows the folds).

use std::f32::consts::TAU;

use engine_sdk::Vec3;

use super::skin::{cloth, skin};
use super::{THICK, TILE, pick};
use crate::kit::metal::wall_plate;
use crate::kit::{Emblem, Parts, Surface, hash01};

/// How far the pole stands out of the wall.
const POLE_Z: f32 = 0.15;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

pub fn banner(w: f32, h: f32, emblem: Emblem, seed: u32) -> Parts {
    let (w, h) = (w.max(0.3), h.max(0.5));
    let mut p = Parts::new();

    // Pole with ball ends, two stays and plates.
    let half = w * 0.5 + 0.08;
    {
        let m = p.on(Surface::Iron);
        m.tube(
            &[v(-half, 0.0, POLE_Z), v(half, 0.0, POLE_Z)],
            0.012,
            8,
            0.5,
        );
        for sx in [-1.0f32, 1.0] {
            let x = sx * (w * 0.5 + 0.04);
            m.beam(v(x, 0.0, 0.0), v(x, 0.0, POLE_Z), 0.02, 0.02, Vec3::X, 0.5);
        }
    }
    for sx in [-1.0f32, 1.0] {
        let x = sx * (w * 0.5 + 0.04);
        wall_plate(&mut p, v(x, 0.0, 0.0), 0.035);
        crate::kit::metal::finial(&mut p, v(sx * half, 0.0, POLE_Z), v(sx, 0.0, 0.0), 0.016);
    }

    // The cloth hangs from the pole, folded in waves along its width that deepen to the hem.
    let amp = 0.025 + 0.015 * hash01(seed, 1);
    let phase = TAU * hash01(seed, 2);
    let wave = w / (2.0 + (hash01(seed, 3) * 2.0).floor());
    let cols = ((w / 0.025).ceil() as usize).max(10);
    let rows = 14usize;
    let at = |x: f32, t: f32| -> Vec3 {
        // The hem is a swallow tail: the middle 12 cm higher than the edges.
        let tail = 0.12 * (1.0 - (x / (w * 0.5)).abs());
        let y = -0.03 - (h - 0.03 - tail) * t;
        let z = POLE_Z + 0.028 + amp * (TAU * x / wave + phase).sin() * t.powf(0.9) + 0.015 * t;
        v(x, y, z)
    };
    // Columns run from +x to -x and rows down, so the front faces +z.
    let grid: Vec<Vec<Vec3>> = (0..rows)
        .map(|i| {
            let t = i as f32 / (rows - 1) as f32;
            (0..cols)
                .map(|j| at(w * 0.5 - w * j as f32 / (cols - 1) as f32, t))
                .collect()
        })
        .collect();
    cloth(p.on(pick(seed, 5)), &grid, TILE, THICK);

    // The emblem: a square painting, 70 percent of the width, 20 cm under the pole.
    let side = (w * 0.7).min(0.5);
    let (n, y0) = (10usize, 0.2f32);
    let t_of = |y: f32| ((-y - 0.03) / (h - 0.03 - 0.12 * 0.5)).clamp(0.0, 1.0);
    let patch: Vec<Vec<Vec3>> = (0..=n)
        .map(|i| {
            let y = -y0 - side * i as f32 / n as f32;
            (0..=n)
                .map(|j| {
                    let x = side * 0.5 - side * j as f32 / n as f32;
                    // The same fold as the cloth under it, 4 mm proud of the front.
                    let q = at(x, t_of(y));
                    v(q.x, y, q.z + THICK + 0.004)
                })
                .collect()
        })
        .collect();
    let m = p.on(Surface::SignBoard);
    let base = m.vertices.len();
    skin(m, &patch, side, false, false);
    // The painting maps the whole cell: u to the viewer's right (-x), v down.
    for (k, vert) in m.vertices[base..].iter_mut().enumerate() {
        let (i, j) = (k / (n + 1), k % (n + 1));
        let [u0, v0, u1, v1] = crate::texgen::emblems::cell_uv(emblem);
        vert.uv = [
            u0 + (u1 - u0) * j as f32 / n as f32,
            v0 + (v1 - v0) * i as f32 / n as f32,
        ];
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_banner_hangs_from_its_pole_and_carries_one_whole_emblem() {
        let b = banner(0.6, 1.4, Emblem::Crown, 3);
        let (lo, hi) = b.bounds();
        assert!(lo.y < -1.3 && hi.y < 0.04, "{lo:?} {hi:?}");
        assert!(hi.z > POLE_Z && hi.z < POLE_Z + 0.12, "{}", hi.z);
        let patch = &b.0[&Surface::SignBoard];
        let (mut ulo, mut uhi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for q in &patch.vertices {
            for k in 0..2 {
                ulo[k] = ulo[k].min(q.uv[k]);
                uhi[k] = uhi[k].max(q.uv[k]);
            }
        }
        // One whole cell of the emblem atlas (Crown is the fourth cell of the first row, 0.25 wide).
        let [u0, v0, u1, v1] = crate::texgen::emblems::cell_uv(Emblem::Crown);
        assert_eq!((ulo, uhi), ([u0, v0], [u1, v1]));
        assert_eq!(b.1.hangs.len(), 2, "two plates on the wall");
        assert!(b.triangles() < 5000, "{}", b.triangles());
    }
}
