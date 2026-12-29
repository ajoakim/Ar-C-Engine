//! A grass tuft (R27) for a crack at a wall foot or a kerb: 12 blades of 5 to 12 cm, each a bent
//! ribbon of three triangles drawn from both sides.

use engine_sdk::Vec3;

use super::common::Rng;
use crate::kit::{Parts, Surface};

/// A grass tuft for a crack at a wall foot or kerb: 5 to 12 cm, 12 blades (R27).
#[must_use]
pub fn grass_tuft(seed: u32) -> Parts {
    let mut p = Parts::new();
    let mut rng = Rng::new(seed, 0x6A55);
    let m = p.on(Surface::Moss);
    for k in 0..12 {
        // Golden-angle spacing: no two blades lie in parallel planes (no z-fighting at the root).
        let phi = k as f32 * 2.399_963 + rng.range(-0.03, 0.03);
        let a = phi + rng.range(-0.3, 0.3);
        let lean = Vec3::new(phi.cos(), 0.0, phi.sin());
        let wide = Vec3::new(-phi.sin(), 0.0, phi.cos());
        let h = rng.range(0.05, 0.12);
        let w = rng.range(0.005, 0.008);
        let foot = Vec3::new(a.cos(), 0.0, a.sin()) * rng.range(0.0, 0.018);
        let mid = foot + lean * 0.2 * h + Vec3::Y * 0.55 * h;
        let tip = foot + lean * rng.range(0.35, 0.6) * h + Vec3::Y * h * 0.95;
        let (a0, a1, b0, b1) = (
            foot - wide * w,
            foot + wide * w,
            mid - wide * 0.7 * w,
            mid + wide * 0.7 * w,
        );
        for back in [false, true] {
            let (q, t) = if back {
                (
                    [b0, b1, a1, a0],
                    [tip, mid + wide * 0.7 * w, mid - wide * 0.7 * w],
                )
            } else {
                (
                    [a0, a1, b1, b0],
                    [mid - wide * 0.7 * w, mid + wide * 0.7 * w, tip],
                )
            };
            m.quad(q, 4.0);
            m.tri(t, 4.0);
        }
    }
    p
}
