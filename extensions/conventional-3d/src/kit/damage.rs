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
/// per 5 m of frontage (R21) and a few small chips, all inside the wall with 0.3 m to spare. Each
/// outline is a star-shaped ragged polygon of 12 to 30 vertices: a low octave (the 5 cm scale) and
/// per-vertex jitter (the 1 cm scale) on an ellipse, so it never crosses itself. Plaster comes off
/// where the wall is hurt, not anywhere: 45 percent of the patches sit at the foot (splash, damp
/// and knocks), 30 percent at a corner (carts and weather), the rest under the eaves (gutter
/// overflow). The ellipse is turned by up to 30 degrees and its aspect runs from 0.6 to 1.9, so no
/// two patches are the same shape.
#[must_use]
pub fn patches(seed: u32, wall_w: f32, wall_h: f32) -> Vec<Patch> {
    let mut out = Vec::new();
    let big = (wall_w / 5.0).floor() as u32;
    let small = ((wall_w / 3.0).ceil() as u32).min(5);
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    for k in 0..big + small {
        let h = |i: u32| hash01(seed.wrapping_add(k * 7919), 3000 + i);
        let is_big = k < big;
        // Radius of the patch and the aspect of its ellipse (half width over half height).
        let r = if is_big {
            0.26 + 0.2 * h(0)
        } else {
            0.05 + 0.07 * h(0)
        };
        let aspect = 0.6 + 1.3 * h(1);
        let (rx, ry) = (r * aspect.sqrt(), r / aspect.sqrt());
        let rot = (h(10) - 0.5) * 1.05;
        // The outline reaches 1.4 radii of the longer axis whatever the turn.
        let e = 1.4 * rx.max(ry);
        let m = 0.3;
        if wall_w < 2.0 * (e + m) || wall_h < 2.0 * (e + m) {
            continue;
        }
        let across = wall_w - 2.0 * (e + m);
        let up = wall_h - 2.0 * (e + m);
        let site = h(3);
        let (cx, cy) = if site < 0.45 {
            // The foot: from just above the ground to knee height.
            (e + m + across * h(2), e + m + up.min(0.8) * h(4) * h(4))
        } else if site < 0.75 {
            // A corner: within 0.8 m of an end, mostly low.
            let near = 0.8 * h(2);
            let x = if h(11) < 0.5 {
                e + m + near.min(across)
            } else {
                wall_w - e - m - near.min(across)
            };
            (x, e + m + up * h(4).powi(2))
        } else {
            // Under the eaves.
            (e + m + across * h(2), wall_h - e - m - up.min(0.7) * h(4))
        };
        if placed
            .iter()
            .any(|&(x, y, q)| (x - cx).hypot(y - cy) < q + e + 0.3)
        {
            continue;
        }
        placed.push((cx, cy, e));
        let n = 12 + (h(5) * 19.0) as u32;
        let (p1, p2, p3) = (h(6) * TAU, h(7) * TAU, h(8) * TAU);
        let (sr, cr) = rot.sin_cos();
        let outline = (0..n)
            .map(|i| {
                let a = TAU * i as f32 / n as f32;
                // Radius 1 +- 0.34 at the large scale, +- 0.1 per vertex at the small one.
                let rad = 1.0
                    + 0.2 * (2.0 * a + p1).sin()
                    + 0.1 * (3.0 * a + p2).sin()
                    + 0.04 * (5.0 * a + p3).sin()
                    + 0.1 * (hash01(seed.wrapping_add(k * 7919), 4000 + i) - 0.5);
                let (x, y) = (rx * rad * a.cos(), ry * rad * a.sin());
                [cx + x * cr - y * sr, cy + x * sr + y * cr]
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

    #[test]
    fn patches_sit_at_the_foot_corners_and_eaves_and_differ_in_shape() {
        let (w, h) = (9.0, 3.4);
        let (mut total, mut sited) = (0, 0);
        let (mut lo, mut hi) = (f32::MAX, 0.0f32);
        let mut areas = Vec::new();
        for seed in 0..200 {
            for p in patches(seed, w, h) {
                let xs = p.outline.iter().map(|q| q[0]);
                let ys = p.outline.iter().map(|q| q[1]);
                let (x0, x1) = (
                    xs.clone().fold(f32::MAX, f32::min),
                    xs.fold(f32::MIN, f32::max),
                );
                let (y0, y1) = (
                    ys.clone().fold(f32::MAX, f32::min),
                    ys.fold(f32::MIN, f32::max),
                );
                let (cx, cy) = (0.5 * (x0 + x1), 0.5 * (y0 + y1));
                total += 1;
                // Foot (under 1.5 m), a corner (within 1.9 m of an end) or the eaves (top 1 m).
                if cy < 1.5 || cx < 1.9 || cx > w - 1.9 || cy > h - 1.0 {
                    sited += 1;
                }
                let aspect = (x1 - x0) / (y1 - y0);
                lo = lo.min(aspect);
                hi = hi.max(aspect);
                areas.push(area(&p.outline));
            }
        }
        assert!(total > 400, "{total}");
        assert!(sited as f32 >= 0.9 * total as f32, "{sited} of {total}");
        assert!(lo < 0.75 && hi > 1.6, "aspects {lo} {hi}");
        areas.sort_by(f32::total_cmp);
        assert!(areas[areas.len() - 1] > 8.0 * areas[0], "sizes vary");
    }
}
