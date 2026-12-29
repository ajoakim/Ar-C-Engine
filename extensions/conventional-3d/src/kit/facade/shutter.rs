//! Shutters (R10): boarded leaves with three iron straps and hinge pintles. Closed leaves meet in
//! the middle with a 3 mm gap and stand 1.5 cm clear of the frame; open leaves lie against the
//! wall beside the window and are held by a shutter dog.
//!
//! Local frame: as the window (origin at the middle of the bottom edge of the opening).

use engine_sdk::Vec3;

use crate::kit::{Parts, Surface, hash01};

use super::ShutterSpec;
use super::common::{v, wood};

/// Thickness of a leaf, metres.
const T: f32 = 0.03;

/// Both leaves of `spec`.
#[must_use]
pub fn shutter(spec: &ShutterSpec) -> Parts {
    let (w, h) = (spec.rect.w, spec.rect.h);
    let hw = w * 0.5;
    let paint = if hash01(spec.seed, 61) < 0.5 {
        Surface::ShutterGreen
    } else {
        Surface::ShutterBlue
    };
    let mut p = Parts::new();
    for s in [-1.0f32, 1.0] {
        // x of the hinge edge and the free edge of this leaf.
        let (hinge, free) = if spec.open {
            (s * (hw + 0.07), s * (hw + 0.07 + hw))
        } else {
            (s * (hw + 0.015), s * 0.0015)
        };
        let (x0, x1) = (hinge.min(free), hinge.max(free));
        let width = x1 - x0;
        let n = ((width / 0.11).round() as u32).max(3);
        let bw = width / n as f32;
        let key = spec
            .seed
            .wrapping_mul(977)
            .wrapping_add(if s > 0.0 { 50 } else { 0 });
        for i in 0..n {
            let x = x0 + bw * (i as f32 + 0.5);
            wood(
                &mut p,
                paint,
                v(x, 0.0, T * 0.5),
                v(x, h, T * 0.5),
                bw - 0.003,
                T,
                Vec3::Z,
                key + i,
            );
        }
        // Three straps from the hinge edge, a pintle through each.
        for f in [0.12, 0.5, 0.88] {
            let y = h * f;
            let len = (width * 0.8).min(0.55);
            // The strap runs from the hinge edge towards the free edge.
            let (xa, xb) = if free > hinge {
                (hinge, hinge + len)
            } else {
                (hinge - len, hinge)
            };
            p.on(Surface::Iron).cuboid(
                v(xa, y - 0.018, T - 0.003),
                v(xb, y + 0.018, T + 0.008),
                0.5,
            );
            // Pintle: a short round pin on the jamb side.
            p.on(Surface::Iron).tube(
                &[v(hinge, y - 0.045, T * 0.5), v(hinge, y + 0.045, T * 0.5)],
                0.009,
                8,
                0.5,
            );
        }
        if spec.open {
            // A shutter dog on the wall beside the free edge.
            let x = free + s * 0.04;
            p.on(Surface::Iron).cuboid(
                v(x - 0.012, h * 0.5 - 0.04, -0.02),
                v(x + 0.012, h * 0.5 + 0.04, 0.03),
                0.5,
            );
        }
    }
    p
}
