//! A window grille: a flat frame, round bars about 11 cm apart through a cross rail, spear heads on
//! top and four stays into the wall (R4: nothing ends in plaster).

use engine_sdk::Vec3;

use super::TILE;
use crate::kit::{MeshBuilder, Parts, RoundKind, Surface, hash01};

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A grille `w` wide and `h` high with its lower left corner at the origin and its bars 3 cm in
/// front of the wall plane z = 0.
#[must_use]
pub fn window_grille(w: f32, h: f32, seed: u32) -> Parts {
    let (w, h) = (w.max(0.3), h.max(0.3));
    let mut p = Parts::new();
    let (z0, z1, zc) = (0.02, 0.04, 0.03);
    {
        let m = p.on(Surface::Iron);
        // Frame: bottom, top and the two sides; a cross rail half way.
        m.cuboid(v(0.0, 0.0, z0), v(w, 0.025, z1), TILE);
        m.cuboid(v(0.0, h - 0.025, z0), v(w, h, z1), TILE);
        m.cuboid(v(0.0, 0.025, z0), v(0.025, h - 0.025, z1), TILE);
        m.cuboid(v(w - 0.025, 0.025, z0), v(w, h - 0.025, z1), TILE);
        let mid = h * (0.45 + 0.1 * hash01(seed, 1));
        m.cuboid(
            v(0.025, mid - 0.009, zc - 0.007),
            v(w - 0.025, mid + 0.009, zc + 0.007),
            TILE,
        );
        // Round bars every 11 cm or so, 14 mm thick, with a spear head above the top rail.
        let n = ((w - 0.05) / 0.11).round().max(1.0) as u32;
        let mut spear = MeshBuilder::new();
        spear.revolve(
            Vec3::ZERO,
            &[[0.0, 0.0], [0.011, 0.008], [0.011, 0.012], [0.0, 0.05]],
            8,
            TILE,
        );
        for k in 0..n {
            let x = 0.025 + (w - 0.05) * (k as f32 + 0.5) / n as f32;
            m.tube(&[v(x, 0.01, zc), v(x, h, zc)], 0.007, 8, TILE);
            m.append_at(&spear, v(x, h, zc));
        }
        // Stays: a flat bar from each corner back into the wall.
        for (x, y) in [
            (0.0125, 0.0125),
            (w - 0.0125, 0.0125),
            (0.0125, h - 0.0125),
            (w - 0.0125, h - 0.0125),
        ] {
            m.cuboid(
                v(x - 0.005, y - 0.01, -0.023),
                v(x + 0.005, y + 0.01, z1 - 0.003),
                TILE,
            );
        }
    }
    for (x, y) in [
        (0.0125, 0.0125),
        (w - 0.0125, 0.0125),
        (0.0125, h - 0.0125),
        (w - 0.0125, h - 0.0125),
    ] {
        p.hang(v(x, y, 0.0), -Vec3::Z);
    }
    p.round(RoundKind::Stem, 8);
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grille_has_bars_every_eleven_centimetres_and_four_stays() {
        let g = window_grille(0.7, 0.9, 3);
        let (lo, hi) = g.bounds();
        assert!((hi.x - lo.x - 0.7).abs() < 0.01 && hi.y - lo.y > 0.9 && hi.y - lo.y < 1.0);
        assert!(
            lo.z < 0.0 && hi.z < 0.05,
            "bars stand 4 cm out, stays reach the wall"
        );
        assert_eq!(g.1.hangs.len(), 4);
        assert!(g.triangles() < 800, "{}", g.triangles());
    }
}
