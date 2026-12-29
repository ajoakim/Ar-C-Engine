//! The market fountain (R32: 48 round): two paving steps, a stone basin with a rounded coping and
//! a mossy foot, a fluted column on a stepped pedestal with a capital, an upper bowl, a finial,
//! four stone spouts with falling water, and water surfaces with ripples.

use std::f32::consts::TAU;

use engine_sdk::Vec3;

use super::super::{MeshBuilder, Parts, RoundKind, Surface};
use super::util::{lathe, noise1, tile, v};

/// Segments round the basin and the column (R32: 48).
pub const SEGMENTS: u32 = 48;

/// Height of the basin water above the ground (y = 0 is the paving).
pub const WATER_Y: f32 = 0.78;

/// A market fountain of basin radius `r` (1.6 to 3.0 m): the basin top is 0.93 m, the column and
/// bowl rise to 3 m, the paving around it is two steps of 14 cm.
#[must_use]
pub fn fountain(r: f32) -> Parts {
    let mut p = Parts::new();
    let ta = tile(Surface::Ashlar);
    let c = 0.30; // wall thickness of the basin
    {
        let m = p.on(Surface::Ashlar);
        // Steps, basin wall, coping and the floor of the basin as one profile, bottom to centre.
        let basin = [
            [r + 0.62, -0.3],
            [r + 0.62, 0.14],
            [r + 0.32, 0.14],
            [r + 0.32, 0.28],
            [r + 0.04, 0.28],
            [r + 0.04, 0.82],
            [r + 0.07, 0.82],
            [r + 0.07, 0.88],
            [r + 0.04, 0.93],
            [r - c + 0.03, 0.93],
            [r - c, 0.88],
            [r - c, 0.45],
            [0.0, 0.45],
        ];
        lathe(m, &basin, SEGMENTS, ta, false, None);
        // The column: plinth, stepped pedestal, fluted shaft, astragals, capital.
        let col = [
            [0.64, 0.44],
            [0.64, 0.6],
            [0.56, 0.6],
            [0.56, 0.7],
            [0.42, 0.74],
            [0.34, 0.8],
            [0.27, 0.9],
            [0.23, 0.95],
            [0.23, 1.0],
            [0.2, 1.0],
        ];
        lathe(m, &col, SEGMENTS, ta, false, None);
        lathe(
            m,
            &[[0.2, 1.0], [0.2, 1.9]],
            SEGMENTS,
            ta,
            false,
            Some((12, 0.014)),
        );
        let cap = [
            [0.2, 1.9],
            [0.23, 1.9],
            [0.23, 1.95],
            [0.2, 1.95],
            [0.2, 2.0],
            [0.3, 2.12],
            [0.46, 2.2],
            [0.5, 2.24],
        ];
        lathe(m, &cap, SEGMENTS, ta, true, None);
        // The upper bowl: outer curve, rim, inner curve down to the stem.
        let bowl = [
            [0.5, 2.24],
            [0.66, 2.3],
            [0.84, 2.42],
            [0.97, 2.58],
            [1.03, 2.72],
            [1.05, 2.78],
            [1.0, 2.82],
            [0.93, 2.82],
            [0.91, 2.76],
            [0.82, 2.62],
            [0.6, 2.5],
            [0.3, 2.44],
            [0.1, 2.42],
        ];
        lathe(m, &bowl, SEGMENTS, ta, true, None);
        // The stem and a finial ball rising out of the bowl.
        let stem = [
            [0.1, 2.42],
            [0.075, 2.5],
            [0.075, 2.78],
            [0.13, 2.84],
            [0.16, 2.92],
            [0.13, 3.0],
            [0.05, 3.06],
            [0.0, 3.1],
        ];
        lathe(m, &stem, 32, ta, true, None);
        // Four spouts: short stone pipes on the bowl at the compass points.
        for k in 0..4 {
            let a = TAU * k as f32 / 4.0;
            let spout = {
                let mut s = MeshBuilder::new();
                lathe(
                    &mut s,
                    &[[0.055, 0.0], [0.055, 0.2], [0.075, 0.2], [0.075, 0.23]],
                    16,
                    ta,
                    false,
                    None,
                );
                s
            };
            // A pipe along +x out of the rim at y = 2.58, then turned to the compass point.
            let rot = engine_sdk::Quat::from_rotation_y(-a)
                * engine_sdk::Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2);
            m.append(
                &spout,
                rot,
                engine_sdk::Quat::from_rotation_y(-a) * v(0.96, 2.58, 0.0),
            );
        }
    }
    // The mossy foot: a ragged band on the outer wall, up to 25 cm, 1.2 cm proud.
    {
        let m = p.on(Surface::Moss);
        let tm = tile(Surface::Moss);
        let n = 96u32;
        for k in 0..n {
            let (a0, a1) = (TAU * k as f32 / n as f32, TAU * (k + 1) as f32 / n as f32);
            let top = |a: f32| 0.28 + 0.04 + 0.24 * noise1(11, a * 5.0).powf(2.2);
            // Patches, not a ribbon: skip the stretches where a slow noise is low.
            if noise1(23, (a0 + a1) * 1.5) < 0.42 {
                continue;
            }
            let (t0, t1) = (top(a0), top(a1));
            let rr = r + 0.052;
            let q = |a: f32, y: f32| v(rr * a.cos(), y, rr * a.sin());
            m.quad_uv(
                [q(a1, 0.28), q(a0, 0.28), q(a0, t0), q(a1, t1)],
                Vec3::new(((a0 + a1) * 0.5).cos(), 0.0, ((a0 + a1) * 0.5).sin()),
                [
                    [a1 * rr / tm, -0.28 / tm],
                    [a0 * rr / tm, -0.28 / tm],
                    [a0 * rr / tm, -t0 / tm],
                    [a1 * rr / tm, -t1 / tm],
                ],
            );
        }
    }
    // Water: the basin and the bowl, rippled (3 mm), rings of 48.
    {
        let m = p.on(Surface::Glass);
        let ripple = |x: f32, z: f32| {
            let d = (x * x + z * z).sqrt();
            let mut h = 0.003 * (d * 22.0).sin() * (-d * 0.5).exp();
            // Where the four jets land.
            for k in 0..4 {
                let a = TAU * k as f32 / 4.0;
                let l = (r - 0.55).max(1.0);
                let (jx, jz) = (l * a.cos(), l * a.sin());
                let dd = ((x - jx).powi(2) + (z - jz).powi(2)).sqrt();
                h += 0.004 * (dd * 38.0).sin() * (-dd * 3.0).exp();
            }
            h
        };
        water(m, 0.6, r - c - 0.01, WATER_Y, &ripple, tile(Surface::Glass));
        let ripple_bowl = |x: f32, z: f32| 0.002 * ((x * x + z * z).sqrt() * 30.0).sin();
        water(m, 0.1, 0.7, 2.6, &ripple_bowl, tile(Surface::Glass));
        // Falling water from each spout to the basin: a thin tube along a parabola.
        let l = (r - 0.55).max(1.0);
        for k in 0..4 {
            let a = TAU * k as f32 / 4.0;
            let dir = v(a.cos(), 0.0, a.sin());
            let (r0, y0) = (1.19, 2.58);
            let path: Vec<Vec3> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    let rr = r0 + (l - r0) * t;
                    let y = y0 + (WATER_Y - y0) * t * t;
                    dir * rr + v(0.0, y, 0.0)
                })
                .collect();
            // A ribbon, not a wire: a flat sheet 5 cm wide that follows the arc, seen from both
            // sides, widening a little as it falls.
            let side = v(-a.sin(), 0.0, a.cos());
            let tl = tile(Surface::PlasterBlue);
            let arc: Vec<f32> = path
                .iter()
                .scan((Vec3::ZERO, 0.0f32), |st, p| {
                    let d = if st.1 == 0.0 && st.0 == Vec3::ZERO {
                        0.0
                    } else {
                        (*p - st.0).length()
                    };
                    st.1 += d;
                    st.0 = *p;
                    Some(st.1)
                })
                .collect();
            for (i, w) in path.windows(2).enumerate() {
                let (h0, h1) = (0.02 + 0.008 * i as f32, 0.02 + 0.008 * (i + 1) as f32);
                let q = [
                    w[0] - side * h0,
                    w[0] + side * h0,
                    w[1] + side * h1,
                    w[1] - side * h1,
                ];
                let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
                // Metres along the arc and across it, so the texels are square.
                let (s0, s1) = (arc[i] / tl, arc[i + 1] / tl);
                let (wd0, wd1) = (h0 / tl, h1 / tl);
                let uv = [[-wd0, s0], [wd0, s0], [wd1, s1], [-wd1, s1]];
                let jet = p.on(Surface::PlasterBlue);
                jet.quad_uv(q, n, uv);
                jet.quad_uv([q[0], q[3], q[2], q[1]], -n, [uv[0], uv[3], uv[2], uv[1]]);
            }
        }
    }
    p.round(RoundKind::Fountain, SEGMENTS);
    p
}

/// A rippled disc or annulus of water from `r0` to `r1` at height `y`, in 48 by 10 cells.
fn water(
    m: &mut MeshBuilder,
    r0: f32,
    r1: f32,
    y: f32,
    ripple: &dyn Fn(f32, f32) -> f32,
    tile: f32,
) {
    let (rings, segs) = (10u32, SEGMENTS);
    let at = |i: u32, s: u32| {
        let r = r0 + (r1 - r0) * i as f32 / rings as f32;
        let a = TAU * (s % segs) as f32 / segs as f32;
        let (x, z) = (r * a.cos(), r * a.sin());
        v(x, y + ripple(x, z), z)
    };
    for i in 0..rings {
        for s in 0..segs {
            let q = [at(i, s), at(i + 1, s), at(i + 1, s + 1), at(i, s + 1)];
            let n = (q[2] - q[0]).cross(q[1] - q[3]).normalize_or_zero();
            let n = if n.y < 0.0 { -n } else { n };
            let uv = q.map(|p| [p.x / tile, p.z / tile]);
            // Counter-clockwise seen from above is q0, q3, q2, q1 for a ring growing outwards.
            m.quad_uv([q[0], q[3], q[2], q[1]], n, [uv[0], uv[3], uv[2], uv[1]]);
        }
    }
}
