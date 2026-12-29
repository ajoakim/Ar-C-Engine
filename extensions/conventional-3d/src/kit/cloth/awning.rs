//! The awning (R30): an iron frame (wall rail, front rail, ribs every 60 cm) with striped canvas
//! stretched between the ribs, sagging 3 to 6 cm in each bay, and a scalloped valance with sine
//! folds hanging from the front rail.

use std::f32::consts::{PI, TAU};

use engine_sdk::Vec3;

use super::skin::cloth;
use super::{THICK, TILE, pick};
use crate::kit::metal::wall_plate;
use crate::kit::{Parts, Surface, Terminal, hash01};

/// Width of one stripe.
const STRIPE: f32 = 0.12;
/// Rows along the slope.
const ROWS: usize = 7;
/// Height of the valance.
const VALANCE: f32 = 0.18;
/// Distance of the wall rail's axis from the wall.
const RAIL_Z: f32 = 0.014;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The sag of the canvas at position `t_x` (0 to 1) across a bay of depth `s` at `t_r` (0 to 1) up
/// the slope: parabolic across the bay, nothing at the rails.
pub(crate) fn sag_at(s: f32, t_x: f32, t_r: f32) -> f32 {
    s * 4.0 * t_x * (1.0 - t_x) * (PI * t_r).sin().max(0.0).sqrt()
}

pub fn awning(w: f32, d: f32, seed: u32) -> Parts {
    let (w, d) = (w.max(0.6), d.max(0.5));
    let drop = 0.4 * d;
    let slope = v(0.0, -drop, d - RAIL_Z);
    let up_normal = v(0.0, d - RAIL_Z, drop).normalize();
    let mut p = Parts::new();

    // The frame.
    let bays = (w / 0.6).ceil().max(1.0) as usize;
    let xs: Vec<f32> = (0..=bays)
        .map(|k| -w * 0.5 + w * k as f32 / bays as f32)
        .collect();
    {
        let m = p.on(Surface::Iron);
        m.tube(
            &[
                v(-w * 0.5 - 0.03, 0.0, RAIL_Z),
                v(w * 0.5 + 0.03, 0.0, RAIL_Z),
            ],
            0.012,
            8,
            0.5,
        );
        m.tube(
            &[v(-w * 0.5 - 0.02, -drop, d), v(w * 0.5 + 0.02, -drop, d)],
            0.01,
            8,
            0.5,
        );
        for x in &xs {
            m.tube(&[v(*x, 0.0, RAIL_Z), v(*x, -drop, d)], 0.008, 8, 0.5);
        }
    }
    for sx in [-1.0f32, 1.0] {
        p.end(
            v(sx * (w * 0.5 + 0.03), 0.0, RAIL_Z),
            v(sx, 0.0, 0.0),
            Some(Terminal::Cap),
        );
        p.end(
            v(sx * (w * 0.5 + 0.02), -drop, d),
            v(sx, 0.0, 0.0),
            Some(Terminal::Cap),
        );
        wall_plate(&mut p, v(sx * (w * 0.5 + 0.0), 0.0, 0.0), 0.035);
    }

    // The canvas: stripes of 12 cm, each with three columns, in bays between the ribs.
    let stripes = (w / STRIPE).round().max(2.0) as usize;
    let sag_of_bay: Vec<f32> = (0..bays)
        .map(|b| 0.03 + 0.03 * hash01(seed, 100 + b as u32))
        .collect();
    let pos = |x: f32, t_r: f32| -> Vec3 {
        let bay = xs.partition_point(|rx| *rx <= x).clamp(1, bays) - 1;
        let t_x = ((x - xs[bay]) / (xs[bay + 1] - xs[bay])).clamp(0.0, 1.0);
        let base = v(x, 0.0, RAIL_Z) + slope * t_r;
        base - up_normal * sag_at(sag_of_bay[bay], t_x, t_r)
    };
    let (c0, c1) = (pick(seed, 1), pick(seed, 2));
    let (c0, c1) = if c0 == c1 {
        (c0, Surface::CanvasWhite)
    } else {
        (c0, c1)
    };
    for s in 0..stripes {
        let surf = if s % 2 == 0 { c0 } else { c1 };
        let cols: Vec<f32> = (0..=2)
            .map(|k| -w * 0.5 + w * (s as f32 + k as f32 * 0.5) / stripes as f32)
            .collect();
        // Rows run down the slope and columns along x; d(j) x d(i) = x cross slope points up and out.
        let grid: Vec<Vec<Vec3>> = (0..ROWS)
            .map(|i| {
                let t = i as f32 / (ROWS - 1) as f32;
                cols.iter().map(|x| pos(*x, t)).collect()
            })
            .collect();
        cloth(p.on(surf), &grid, TILE, THICK);
    }

    // The valance: hangs from the front rail, folds in sine waves of 16 cm and 3 cm, scalloped hem.
    let fold_amp = 0.025 + 0.015 * hash01(seed, 7);
    let wave = 0.16;
    let cols_n = ((w / 0.02).ceil() as usize).max(8);
    for s in 0..stripes {
        let surf = if s % 2 == 0 { c0 } else { c1 };
        let (xa, xb) = (
            -w * 0.5 + w * s as f32 / stripes as f32,
            -w * 0.5 + w * (s + 1) as f32 / stripes as f32,
        );
        let n = (((xb - xa) / (w / cols_n as f32)).ceil() as usize).max(6);
        let grid: Vec<Vec<Vec3>> = (0..4)
            .map(|i| {
                let t = i as f32 / 3.0;
                (0..=n)
                    .map(|j| {
                        let x = xa + (xb - xa) * j as f32 / n as f32;
                        // Scalloped hem: rounded tabs 12 cm wide with a notch between them.
                        let tab = (PI * (x + w * 0.5) / 0.12).sin().abs();
                        let hem = VALANCE - 0.05 * (1.0 - tab);
                        let z = d + fold_amp * (TAU * x / wave).sin() * t.sqrt() + 0.012 * t;
                        v(x, -drop - hem * t, z)
                    })
                    .collect()
            })
            .collect();
        // Rows run down and columns along +x: x cross (-y) = -z, so the front faces the wall; the
        // cloth is two-sided.
        cloth(p.on(surf), &grid, TILE, THICK);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_canvas_sags_three_to_six_centimetres_between_ribs() {
        for seed in 0..8 {
            let a = awning(2.4, 1.2, seed);
            // The deepest point of the canvas below the plane of its ribs: sample the sag function
            // the way the builder does.
            let bays = (2.4f32 / 0.6).ceil() as u32;
            for b in 0..bays {
                let s = 0.03 + 0.03 * hash01(seed, 100 + b);
                assert!((0.03..=0.06).contains(&s));
                assert!(
                    (sag_at(s, 0.5, 0.5) - s).abs() < 1e-6,
                    "full sag at the middle"
                );
                assert!(sag_at(s, 0.0, 0.5) == 0.0 && sag_at(s, 0.5, 0.0) == 0.0);
            }
            assert!(a.triangles() < 9000, "{}", a.triangles());
        }
    }

    #[test]
    fn the_awning_reaches_out_its_depth_and_its_valance_folds_two_to_five_centimetres() {
        let a = awning(2.4, 1.2, 1);
        let (lo, hi) = a.bounds();
        assert!((hi.x - lo.x - 2.5).abs() < 0.15, "{}", hi.x - lo.x);
        assert!(hi.z > 1.2 && hi.z < 1.2 + 0.07, "{}", hi.z);
        assert!(
            lo.y < -0.4 - VALANCE + 0.02 && lo.y > -0.4 - VALANCE - 0.1,
            "{}",
            lo.y
        );
        // Valance folds: z range of the hanging part.
        let zs: Vec<f32> =
            a.0.iter()
                .filter(|(s, _)| super::super::is_cloth(**s))
                .flat_map(|(_, m)| m.vertices.iter())
                .filter(|q| q.position[1] < -0.5)
                .map(|q| q.position[2])
                .collect();
        let span = zs.iter().cloned().fold(f32::MIN, f32::max)
            - zs.iter().cloned().fold(f32::MAX, f32::min);
        assert!((0.04..=0.11).contains(&span), "peak to peak {span}");
        // 8 segments to a wave: columns every 2 cm over a 16 cm wave.
        assert_eq!(a.1.hangs.len(), 2);
    }

    #[test]
    fn a_narrow_awning_still_has_two_ribs_and_stripes_of_two_colours() {
        let a = awning(0.7, 0.8, 3);
        let canvas = a.0.keys().filter(|s| super::super::is_cloth(**s)).count();
        assert_eq!(canvas, 2);
    }
}
