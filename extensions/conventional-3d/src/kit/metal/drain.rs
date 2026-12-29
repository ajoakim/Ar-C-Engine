//! Rainwater goods (R11, R12): the half-round gutter with end caps and hangers, and the round
//! downpipe with hopper head, collars, wall clips and shoe.

use std::f32::consts::{PI, TAU};

use engine_sdk::Vec3;

use super::{TILE, rivet};
use crate::kit::cloth::skin::skin;
use crate::kit::{MeshBuilder, Parts, RoundKind, Surface, Terminal, hash01};

/// Outer radius of the downpipe (dia 0.10).
const PIPE_R: f32 = 0.05;
/// Wall to the pipe surface (R11: 3 to 4 cm).
const STANDOFF: f32 = 0.035;
/// Wall to the pipe axis.
pub(crate) const AXIS: f32 = STANDOFF + PIPE_R;
/// Sides around the pipe.
const SIDES: u32 = 16;
/// Outer radius of the half-round gutter (0.124 wide), and the wall of its sheet.
const GUTTER_R: f32 = 0.062;
const SHEET: f32 = 0.004;
/// Wall to the back of the gutter.
const GUTTER_GAP: f32 = 0.03;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A ring of `sides + 1` points (the last repeats the first) of radius `r` round `c`, in the plane
/// across the direction `t`, which must be perpendicular to x. The ring runs so that a pipe along
/// `t` has its outside to the front of `d(column) x d(row)`.
fn ring(c: Vec3, t: Vec3, r: f32, sides: u32) -> Vec<Vec3> {
    let b = t.cross(Vec3::X).normalize();
    (0..=sides)
        .map(|k| {
            let a = TAU * k as f32 / sides as f32;
            c + (Vec3::X * a.cos() + b * a.sin()) * r
        })
        .collect()
}

/// A hollow round pipe of outer radius `r_out` and inner radius `r_in` along `path` (a planar
/// path in y-z), open at both ends with a rim, smooth shaded.
fn hollow_pipe(m: &mut MeshBuilder, path: &[Vec3], r_out: f32, r_in: f32, sides: u32) {
    let tangent = |i: usize| {
        let (a, b) = (path[i.saturating_sub(1)], path[(i + 1).min(path.len() - 1)]);
        (b - a).normalize()
    };
    let rings = |r: f32| -> Vec<Vec<Vec3>> {
        path.iter()
            .enumerate()
            .map(|(i, c)| ring(*c, tangent(i), r, sides))
            .collect()
    };
    let (outer, inner) = (rings(r_out), rings(r_in));
    // A 10 cm pipe carries the wear map at a quarter of the usual size: the blotches stay
    // blotches of a few centimetres, not polka dots as wide as the pipe.
    skin(m, &outer, TILE * 0.5, false, true);
    skin(m, &inner, TILE, true, true);
    let last = path.len() - 1;
    skin(
        m,
        &[outer[last].clone(), inner[last].clone()],
        TILE,
        false,
        false,
    );
    skin(m, &[outer[0].clone(), inner[0].clone()], TILE, true, false);
}

/// A wall clip round the pipe at height `y`: band, stem to the wall and a plate with two rivets.
pub(crate) fn pipe_clip(p: &mut Parts, y: f32) {
    let m = p.on(Surface::Iron);
    // The band: a ring 3 cm tall, 4 mm thick, closed on the pipe.
    let r = PIPE_R;
    let mut band = MeshBuilder::new();
    band.revolve(
        Vec3::ZERO,
        &[
            [r - 0.001, -0.015],
            [r + 0.004, -0.015],
            [r + 0.004, 0.015],
            [r - 0.001, 0.015],
        ],
        SIDES,
        TILE,
    );
    m.append_at(&band, v(0.0, y, AXIS));
    // The stem from the band back to the plate on the wall; its end is buried in the pipe on its axis,
    // so its end face is coplanar with no timber face (frame faces stand 3.2 to 4 cm out).
    m.cuboid(
        v(-0.011, y - 0.012, 0.004),
        v(0.011, y + 0.012, AXIS),
        TILE,
    );
    m.cuboid(v(-0.03, y - 0.03, -0.006), v(0.03, y + 0.03, 0.0125), TILE);
    for sx in [-1.0f32, 1.0] {
        rivet(m, v(sx * 0.018, y, 0.0125), Vec3::Z, 0.007);
    }
    p.hang(v(0.0, y, 0.0), -Vec3::Z);
    p.mount(v(0.0, y, 0.0));
}

/// The rainwater head: a flared box on the wall, open on top (soot inside) with a lip, and a plate
/// for the stamped date on its face. Its top is y = 0, its bottom y = -0.22.
fn hopper(p: &mut Parts) {
    let (x0, x1, z1, z1b) = (0.09, 0.06, 0.18, 0.15);
    let m = p.on(Surface::PaintedIron);
    // Rings run (+x, back) (+x, front) (-x, front) (-x, back) so the outside faces out going down.
    let top = vec![
        v(x0, 0.0, 0.0),
        v(x0, 0.0, z1),
        v(-x0, 0.0, z1),
        v(-x0, 0.0, 0.0),
    ];
    let bottom = vec![
        v(x1, -0.22, 0.0),
        v(x1, -0.22, z1b),
        v(-x1, -0.22, z1b),
        v(-x1, -0.22, 0.0),
    ];
    m.loft(&[top.clone(), bottom.clone()], false, TILE);
    // The same walls seen from inside, a little smaller, dark.
    let inside = |ring: &[Vec3]| -> Vec<Vec3> {
        ring.iter()
            .rev()
            .map(|q| v(q.x * 0.96, q.y, (q.z * 0.96 + 0.004).max(0.0)))
            .collect()
    };
    p.on(Surface::Soot)
        .loft(&[inside(&top), inside(&bottom)], false, TILE);
    let m = p.on(Surface::PaintedIron);
    // The lip, 3 cm tall, round the top.
    m.cuboid(v(-0.098, -0.02, 0.0), v(-x0, 0.006, z1 + 0.008), TILE);
    m.cuboid(v(x0, -0.02, 0.0), v(0.098, 0.006, z1 + 0.008), TILE);
    m.cuboid(v(-x0, -0.02, z1), v(x0, 0.006, z1 + 0.008), TILE);
    // The date plate on the face.
    m.cuboid(v(-0.04, -0.15, 0.162), v(0.04, -0.07, 0.175), TILE);
    // The outlet socket under it, where the pipe goes in.
    let mut socket = MeshBuilder::new();
    socket.revolve(
        Vec3::ZERO,
        &[[0.054, -0.06], [0.062, -0.05], [0.062, -0.01], [0.056, 0.0]],
        SIDES,
        TILE,
    );
    m.append_at(&socket, v(0.0, -0.20, AXIS));
    // The dark inside, seen from above.
    p.on(Surface::Soot).quad(
        [
            v(-0.09, -0.04, 0.0),
            v(-0.09, -0.04, z1 - 0.004),
            v(0.09, -0.04, z1 - 0.004),
            v(0.09, -0.04, 0.0),
        ],
        TILE,
    );
}

/// A downpipe `h` metres tall; the top of its hopper is y = 0 and the ground y = -h.
pub fn downpipe(h: f32, seed: u32) -> Parts {
    let h = h.max(1.4);
    let mut p = Parts::new();
    hopper(&mut p);

    // The pipe: straight down, then a 45 degree shoe that ends 15 cm above the ground.
    let bend_r = 0.2;
    let y_bend = -h + 0.34;
    let mut path = vec![v(0.0, -0.20, AXIS), v(0.0, y_bend, AXIS)];
    let steps = 6;
    for k in 1..=steps {
        let a = PI * (40.0 / 180.0) * k as f32 / steps as f32;
        path.push(v(
            0.0,
            y_bend - bend_r * a.sin(),
            AXIS + bend_r * (1.0 - a.cos()),
        ));
    }
    let tail = (path[path.len() - 1] - path[path.len() - 2]).normalize();
    path.push(path[path.len() - 1] + tail * 0.03);
    hollow_pipe(
        p.on(Surface::PaintedIron),
        &path,
        PIPE_R,
        PIPE_R - 0.004,
        SIDES,
    );
    p.round(RoundKind::Pipe, SIDES);
    p.end(path[path.len() - 1], tail, Some(Terminal::Shoe));

    // Collars every 1.9 m from the top, and one at the start of the shoe.
    let mut collars: Vec<f32> = (0..)
        .map(|k| -0.9 - 1.9 * k as f32)
        .take_while(|y| *y > y_bend + 0.4)
        .collect();
    collars.push(y_bend + 0.04);
    let mut collar = MeshBuilder::new();
    collar.revolve(
        Vec3::ZERO,
        &[
            [PIPE_R - 0.001, -0.025],
            [PIPE_R + 0.012, -0.02],
            [PIPE_R + 0.012, 0.02],
            [PIPE_R - 0.001, 0.025],
        ],
        SIDES,
        TILE,
    );
    for y in &collars {
        p.on(Surface::PaintedIron)
            .append_at(&collar, v(0.0, *y, AXIS));
    }

    // Wall clips 1.15 to 1.35 m apart, centred between the hopper and the shoe.
    let (y1, y2) = (-0.55, y_bend - 0.15);
    let avail = y1 - y2;
    let step = 1.15 + 0.2 * hash01(seed, 1);
    let gaps = (avail / step).floor().max(0.0) as u32;
    let first = y1 - (avail - gaps as f32 * step) * 0.5;
    for k in 0..=gaps {
        let mut y = if gaps == 0 {
            (y1 + y2) * 0.5
        } else {
            first - step * k as f32
        };
        if collars.iter().any(|c| (c - y).abs() < 0.07) {
            y -= 0.09;
        }
        pipe_clip(&mut p, y);
    }
    p
}

/// A gutter hanger at `x`: a strap round the outside of the gutter and a flat back to the wall,
/// with a plate and rivet on the wall.
pub(crate) fn gutter_hanger(p: &mut Parts, x: f32) {
    let z0 = GUTTER_GAP + GUTTER_R;
    let arc: Vec<Vec3> = (0..=12)
        .map(|k| {
            let a = PI + PI * k as f32 / 12.0;
            v(
                0.0,
                GUTTER_R * 1.05 * a.sin(),
                z0 + GUTTER_R * 1.05 * a.cos(),
            )
        })
        .collect();
    let rows: Vec<Vec<Vec3>> = [-0.012f32, 0.012]
        .iter()
        .map(|dx| arc.iter().map(|q| *q + v(x + dx, 0.0, 0.0)).collect())
        .collect();
    let m = p.on(Surface::Iron);
    // The band looks outwards.
    skin(m, &rows, TILE, true, false);
    m.cuboid(
        v(x - 0.012, -0.004, 0.0),
        v(x + 0.012, 0.004, GUTTER_GAP + 0.002),
        TILE,
    );
    m.cuboid(
        v(x - 0.022, -0.03, -0.006),
        v(x + 0.022, 0.012, 0.008),
        TILE,
    );
    rivet(m, v(x, -0.012, 0.008), Vec3::Z, 0.007);
    p.hang(v(x, 0.0, 0.0), -Vec3::Z);
}

/// A half-round gutter along +X from x = 0 to `len`, its rim at y = 0, closed by an end plate at
/// each end, hung at most every 0.9 m.
pub fn gutter(len: f32, seed: u32) -> Parts {
    let len = len.max(0.5);
    let z0 = GUTTER_GAP + GUTTER_R;
    let mut p = Parts::new();
    let arc = |r: f32| -> Vec<Vec3> {
        (0..=12)
            .map(|k| {
                let a = PI + PI * k as f32 / 12.0;
                v(0.0, r * a.sin(), z0 + r * a.cos())
            })
            .collect()
    };
    let at_x =
        |pts: &[Vec3], x: f32| -> Vec<Vec3> { pts.iter().map(|q| *q + v(x, 0.0, 0.0)).collect() };
    let (outer, inner) = (arc(GUTTER_R), arc(GUTTER_R - SHEET));
    let m = p.on(Surface::PaintedIron);
    // Rows along x, columns along the arc: d(arc) x d(x) points down at the bottom, so the outside
    // is the flipped one.
    skin(
        m,
        &[at_x(&outer, 0.0), at_x(&outer, len)],
        TILE,
        true,
        false,
    );
    skin(
        m,
        &[at_x(&inner, 0.0), at_x(&inner, len)],
        TILE,
        false,
        false,
    );
    // The rim: from the outer edge to the inner edge, facing up, at both sides.
    for k in [0, 12] {
        let g = [
            vec![outer[k], inner[k]],
            vec![outer[k] + v(len, 0.0, 0.0), inner[k] + v(len, 0.0, 0.0)],
        ];
        skin(m, &g, TILE, k != 0, false);
    }
    // End plates: a half disc facing out of the gutter, with a raised bead round it.
    for (x, dir) in [(0.0, -Vec3::X), (len, Vec3::X)] {
        let c = v(x, 0.0, z0);
        for k in 0..12 {
            let (a, b) = (outer[k] + v(x, 0.0, 0.0), outer[k + 1] + v(x, 0.0, 0.0));
            let mut t = [c, a, b];
            if (t[1] - t[0]).cross(t[2] - t[0]).dot(dir) < 0.0 {
                t.swap(1, 2);
            }
            m.tri(t, TILE);
        }
    }
    for (x, dir) in [(0.0, -Vec3::X), (len, Vec3::X)] {
        p.end(v(x, -GUTTER_R * 0.5, z0), dir, Some(Terminal::Cap));
    }
    p.round(RoundKind::Pipe, 24);
    // Hangers at most 0.9 m apart, the outermost 12 cm from the ends.
    let n = ((len - 0.24) / 0.85).ceil().max(1.0) as u32;
    let jitter = 0.04 * (hash01(seed, 7) - 0.5);
    for k in 0..=n {
        let x =
            0.12 + (len - 0.24) * k as f32 / n as f32 + if k == 0 || k == n { 0.0 } else { jitter };
        gutter_hanger(&mut p, x);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_downpipe_is_round_clipped_and_ends_in_a_shoe() {
        let p = downpipe(4.2, 3);
        let (lo, hi) = p.bounds();
        // From the hopper lip (+0.006) down to 15 cm above the ground.
        assert!((hi.y - 0.006).abs() < 0.01);
        assert!(lo.y > -4.2 && lo.y < -4.2 + 0.2, "{}", lo.y);
        // 10 cm pipe; the hopper and the shoe fit in 20 cm of depth range from the wall.
        assert!(hi.x - lo.x < 0.21 && hi.z < 0.25);
        assert!(
            p.1.rounds
                .iter()
                .any(|r| r.kind == RoundKind::Pipe && r.segments >= 12)
        );
        let shoe =
            p.1.ends
                .iter()
                .find(|e| e.terminal == Some(Terminal::Shoe))
                .unwrap();
        let nearest = shoe.at.z - PIPE_R * (40.0f32).to_radians().cos();
        assert!(
            nearest > 0.1 && nearest < 0.2,
            "the shoe stands {nearest} clear of the wall"
        );
        assert!(p.triangles() < 2500, "{}", p.triangles());
    }

    #[test]
    fn pipe_skins_face_outwards_and_the_inside_faces_the_axis() {
        let p = downpipe(3.0, 1);
        let m = &p.0[&Surface::PaintedIron];
        // The top ring of the pipe (y = -0.2): outer skin out, inner skin in, rim along the pipe.
        let ring: Vec<_> = m
            .vertices
            .iter()
            .filter(|q| (q.position[1] + 0.2).abs() < 1e-4 && (q.position[2] - AXIS).abs() > 0.03)
            .collect();
        let radial = |q: &&engine_sdk::VertexPosNormalUv| {
            Vec3::from(q.normal).dot(Vec3::new(q.position[0], 0.0, q.position[2] - AXIS))
        };
        let out = ring
            .iter()
            .filter(|q| radial(q) > 0.5 * PIPE_R * 0.9)
            .count();
        let inn = ring
            .iter()
            .filter(|q| radial(q) < -0.5 * PIPE_R * 0.9)
            .count();
        assert!(out >= 8 && inn >= 8, "{out} out, {inn} in");
    }

    #[test]
    fn a_gutter_is_closed_at_both_ends_and_hung_every_90_cm() {
        for len in [1.0f32, 3.2, 6.5] {
            let g = gutter(len, 2);
            let (lo, hi) = g.bounds();
            assert!((hi.x - lo.x - len).abs() < 0.03, "{len}");
            assert_eq!(
                g.1.ends
                    .iter()
                    .filter(|e| e.terminal == Some(Terminal::Cap))
                    .count(),
                2
            );
            let hangers = g.1.hangs.len();
            assert!(hangers as f32 >= (len / 0.9).ceil(), "{hangers} for {len}");
            // Half round, 12 cm wide.
            assert!((hi.z - lo.z) < 0.3 && (hi.y - lo.y) < 0.09);
        }
    }
}
