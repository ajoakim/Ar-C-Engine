//! Plaster loss (R18, village redesign WP2): where a wall has lost its render and what shows
//! beneath. WP2 owns this file; WP1 reads [`Patch`] to bake the small ones as a height step, WP2 cuts
//! the large ones as holes of a two-layer wall (`MeshBuilder::extrude_with_holes`). Both read the
//! same patches, so the geometry and the texture agree.

use std::f32::consts::TAU;

use super::hash01;

/// What shows where the plaster is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Substrate {
    /// Lath and daub (`Surface::Daub` with `Surface::Lath`).
    LathDaub,
    /// Fired brick (`Surface::Brick`).
    Brick,
    /// Rubble stone (`Surface::RubbleFill`).
    Rubble,
}

/// One patch of lost plaster.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    /// Ragged outline in wall metres (x along the wall from its left edge, y up from the ground),
    /// counter-clockwise, 12 to 30 vertices.
    pub outline: Vec<[f32; 2]>,
    /// What is exposed.
    pub substrate: Substrate,
}

/// The patches of a wall `wall_w` by `wall_h` metres, deterministic in `seed`: at most one big patch
/// per 5 m of frontage (R21), a few small ones, all inside the wall with 0.3 m to spare. Each
/// outline is a star-shaped ragged polygon of 12 to 30 vertices: a low octave (the 5 cm scale) and
/// per-vertex jitter (the 1 cm scale) on an ellipse, so it never crosses itself.
#[must_use]
pub fn patches(seed: u32, wall_w: f32, wall_h: f32) -> Vec<Patch> {
    let mut out = Vec::new();
    let big = (wall_w / 5.0).floor() as u32;
    let small = ((wall_w / 4.0).ceil() as u32).min(3);
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    for k in 0..big + small {
        let h = |i: u32| hash01(seed.wrapping_add(k * 7919), 3000 + i);
        let is_big = k < big;
        // Half width and half height in metres.
        let (rx, ry) = if is_big {
            (0.3 + 0.25 * h(0), 0.22 + 0.2 * h(1))
        } else {
            (0.06 + 0.07 * h(0), 0.05 + 0.06 * h(1))
        };
        let m = 0.3;
        if wall_w < 2.0 * (rx + m) || wall_h < 2.0 * (ry + m) {
            continue;
        }
        let cx = rx + m + (wall_w - 2.0 * (rx + m)) * h(2);
        // Most patches sit low, where damp lifts the render.
        let low = h(3) < 0.55;
        let span = (wall_h - 2.0 * (ry + m)).max(0.0);
        let cy = ry
            + m
            + if low {
                span.min(1.0) * h(4)
            } else {
                span * h(4)
            };
        if placed
            .iter()
            .any(|&(x, y, r)| (x - cx).hypot(y - cy) < r + rx.max(ry) + 0.3)
        {
            continue;
        }
        placed.push((cx, cy, rx.max(ry)));
        let n = 12 + (h(5) * 19.0) as u32;
        let (p1, p2, p3) = (h(6) * TAU, h(7) * TAU, h(8) * TAU);
        let outline = (0..n)
            .map(|i| {
                let a = TAU * i as f32 / n as f32;
                // Radius 1 +- 0.34 at the large scale, +- 0.1 per vertex at the small one.
                let r = 1.0
                    + 0.2 * (2.0 * a + p1).sin()
                    + 0.1 * (3.0 * a + p2).sin()
                    + 0.04 * (5.0 * a + p3).sin()
                    + 0.1 * (hash01(seed.wrapping_add(k * 7919), 4000 + i) - 0.5);
                [cx + rx * r * a.cos(), cy + ry * r * a.sin()]
            })
            .collect();
        let substrate = match (h(9) * 20.0) as u32 {
            0..=8 => Substrate::LathDaub,
            9..=15 => Substrate::Rubble,
            _ => Substrate::Brick,
        };
        out.push(Patch { outline, substrate });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[[f32; 2]]) -> f32 {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f32>()
            * 0.5
    }

    #[test]
    fn patches_are_ragged_counter_clockwise_and_inside_the_wall() {
        let mut seen = 0;
        for seed in 0..60 {
            let (w, h) = (6.0 + (seed % 5) as f32, 3.0);
            let ps = patches(seed, w, h);
            assert_eq!(ps, patches(seed, w, h), "deterministic");
            let big = ps.iter().filter(|p| area(&p.outline) > 0.12).count();
            assert!(big as f32 <= (w / 5.0).floor(), "one big patch per 5 m");
            for p in &ps {
                seen += 1;
                assert!((12..=30).contains(&p.outline.len()), "{}", p.outline.len());
                assert!(area(&p.outline) > 0.0, "counter-clockwise");
                for q in &p.outline {
                    assert!(q[0] > 0.1 && q[0] < w - 0.1 && q[1] > 0.1 && q[1] < h - 0.1);
                }
            }
        }
        assert!(seen > 30, "{seen}");
    }
}
