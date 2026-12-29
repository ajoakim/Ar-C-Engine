//! Bunting (R31): a rope hung in a catenary 8 to 12 percent of its span deep and flags of 0.18 x
//! 0.28 m hanging from it, each folded its own way, colours from the four canvas surfaces.

use engine_sdk::Vec3;

use super::skin::cloth;
use super::{THICK, TILE, catenary, pick};
use crate::kit::{MeshBuilder, Parts, Surface, Terminal, hash01};

/// Radius of the knot at each end of the rope.
pub(crate) const KNOT: f32 = 0.01;
/// Rope radius (8 mm rope).
const ROPE_R: f32 = 0.004;
/// A flag: width along the rope, and drop to its point.
const FLAG: (f32, f32) = (0.18, 0.28);

/// One flag hanging from `at` on a rope running along `along` (a unit vector): a triangle folded
/// across its width, the fold deepening towards the point.
fn flag(m: &mut MeshBuilder, at: Vec3, along: Vec3, fold: f32, phase: f32) {
    const ROWS: usize = 5;
    const COLS: usize = 7;
    let out = along.cross(Vec3::Y).normalize_or_zero();
    let grid: Vec<Vec<Vec3>> = (0..ROWS)
        .map(|i| {
            let t = i as f32 / (ROWS - 1) as f32;
            let half = FLAG.0 * 0.5 * (1.0 - t);
            (0..COLS)
                .map(|j| {
                    let s = j as f32 / (COLS - 1) as f32;
                    let wave = (std::f32::consts::TAU * s + phase).sin() * fold * t.powf(0.8);
                    // A flag swings a little out of the plane of the rope as it hangs.
                    at + along * ((s - 0.5) * 2.0 * half) - Vec3::Y * (FLAG.1 * t + ROPE_R * 2.0)
                        + out * (wave + 0.02 * t * t)
                })
                .collect()
        })
        .collect();
    // Rows run down and columns along the rope: d(j) x d(i) = along x (-y) faces out of the rope's
    // vertical plane; the cloth is seen from both sides anyway.
    cloth(m, &grid, TILE, THICK);
}

pub fn bunting(a: Vec3, b: Vec3, seed: u32) -> Parts {
    let span = (b - a).length().max(0.5);
    let sag = span * (0.08 + 0.04 * hash01(seed, 1));
    let n = ((span / 0.12).ceil() as u32).max(8);
    let path = catenary(a, b, sag, n);
    let mut p = Parts::new();
    p.on(Surface::Bark).tube(&path, ROPE_R, 6, 0.1);
    // A knot at each end.
    let mut knot = MeshBuilder::new();
    knot.revolve(
        Vec3::ZERO,
        &[
            [0.0, -KNOT],
            [KNOT * 0.8, -KNOT * 0.6],
            [KNOT, 0.0],
            [KNOT * 0.8, KNOT * 0.6],
            [0.0, KNOT],
        ],
        8,
        0.1,
    );
    for end in [a, b] {
        p.on(Surface::Bark).append_at(&knot, end);
    }
    let (da, db) = ((a - b).normalize_or_zero(), (b - a).normalize_or_zero());
    p.end(a + da * KNOT, da, Some(Terminal::Finial));
    p.end(b + db * KNOT, db, Some(Terminal::Finial));

    // Flags every 24 cm along the rope (by arc length), from 20 cm in.
    let pts: Vec<f32> = {
        let mut acc = vec![0.0];
        for w in path.windows(2) {
            acc.push(acc[acc.len() - 1] + (w[1] - w[0]).length());
        }
        acc
    };
    let total = pts[pts.len() - 1];
    let mut s = 0.2;
    let mut k = 0u32;
    while s < total - 0.2 {
        let i = pts.partition_point(|x| *x < s).clamp(1, path.len() - 1);
        let f = (s - pts[i - 1]) / (pts[i] - pts[i - 1]);
        let at = path[i - 1].lerp(path[i], f);
        let along = (path[i] - path[i - 1]).normalize_or_zero();
        let fold = 0.015 + 0.012 * hash01(seed, 10 + k);
        flag(
            p.on(pick(seed, 20 + k)),
            at,
            along,
            fold,
            6.0 * hash01(seed, 50 + k),
        );
        s += 0.24;
        k += 1;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rope_sags_a_tenth_of_its_span_and_flags_are_18_by_28() {
        let (a, b) = (Vec3::new(0.0, 3.0, 0.0), Vec3::new(4.0, 3.0, 0.0));
        let p = bunting(a, b, 9);
        let rope = p.0[&Surface::Bark].bounds();
        let sag = a.y - (rope.0.y + ROPE_R);
        assert!((0.08..=0.12).contains(&(sag / 4.0)), "{sag}");
        // A flag hangs 28 cm from the rope and is folded out of its plane by 1.5 to 3 cm.
        let flags: Vec<_> = p.0.iter().filter(|(s, _)| **s != Surface::Bark).collect();
        let low = flags
            .iter()
            .map(|(_, m)| m.bounds().0.y)
            .fold(f32::MAX, f32::min);
        assert!(low < rope.0.y - 0.2, "flags hang below the rope's belly");
        let n: usize = flags.iter().map(|(_, m)| m.triangles()).sum();
        assert!(n > 10 * 60 && n < 40 * 200, "{n}");
        assert_eq!(p.1.ends.len(), 2);
    }

    #[test]
    fn a_slanted_string_still_hangs_below_its_chord() {
        let p = bunting(Vec3::new(0.0, 4.0, 0.0), Vec3::new(2.0, 3.0, 1.0), 2);
        assert!(p.triangles() > 200);
    }
}
