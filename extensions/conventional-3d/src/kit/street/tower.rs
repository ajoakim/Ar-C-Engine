//! Towers, gate and town wall built as masonry rather than placeholders: a round tower with a
//! batter, arrow slits with stone frames and a corbel table of separate stepped corbels carrying a
//! slate cone (no inverted cone under it); a gate tower with a through passage, vaulted and ringed
//! with voussoirs, quoin stacks that stand on the ground, a battlement of separate merlons and a
//! tiled roof; a town wall whose ends are capped by quoined piers, so nothing ends ragged.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_sdk::{Quat, Vec3};

use super::super::{MeshBuilder, Parts, RoundKind, Surface, hash01};
use super::bridge::{Arch, arched_wall};
use super::util::{lathe, prism_along, prism_along_varied, shift_uv, tile, v};

/// Segments of the tower cone (R32).
pub const CONE_SEGMENTS: u32 = 32;

/// An arrow slit in a wall facing +x at the origin: two jamb stones, a lintel, a sloped sill and a
/// dark slit between them (local frame: the wall surface is x = 0, the slit is 0.09 wide and 0.9
/// high from y = 0).
fn slit() -> Parts {
    let mut p = Parts::new();
    let tq = tile(Surface::Quoin);
    {
        let m = p.on(Surface::Quoin);
        for (k, z) in [-0.125f32, 0.075].into_iter().enumerate() {
            let from = m.vertices.len();
            m.cuboid(v(-0.12, -0.05, z), v(0.07, 1.0, z + 0.05 + 0.0), tq);
            shift_uv(m, from, hash01(1, k as u32), 0.3);
        }
        let from = m.vertices.len();
        m.cuboid(v(-0.12, 1.0, -0.22), v(0.07, 1.2, 0.22), tq);
        shift_uv(m, from, 0.4, 0.1);
        let from = m.vertices.len();
        m.cuboid(v(-0.12, -0.12, -0.22), v(0.1, -0.05, 0.22), tq);
        shift_uv(m, from, 0.7, 0.6);
    }
    p.on(Surface::Soot)
        .cuboid(v(-0.01, 0.0, -0.075), v(0.02, 0.95, 0.075), 0.5);
    p
}

/// Stacked quoin stones on a vertical corner at (`cx`, `cz`) whose faces look towards `sx` along x
/// and `sz` along z (each +1 or -1), from y = `y0` to `y1`, alternating long and short. They start
/// at the ground, so none floats; every stone is 0.45 x 0.28 m at most (R9).
fn quoins(
    out: &mut Parts,
    (cx, cz): (f32, f32),
    (sx, sz): (f32, f32),
    (y0, y1): (f32, f32),
    seed: u32,
) {
    let tq = tile(Surface::Quoin);
    let m = out.on(Surface::Quoin);
    let ch = 0.3;
    let n = ((y1 - y0) / ch).floor() as u32;
    for k in 0..n {
        let long = if k % 2 == 0 {
            (0.45, 0.28)
        } else {
            (0.28, 0.45)
        };
        let (lx, lz) = long;
        let (xa, xb) = (cx - sx * (lx - 0.03), cx + sx * 0.03);
        let (za, zb) = (cz - sz * (lz - 0.03), cz + sz * 0.03);
        let from = m.vertices.len();
        let jitter = 0.004 * hash01(seed, k);
        m.cuboid(
            v(xa.min(xb), y0 + k as f32 * ch + jitter, za.min(zb)),
            v(xa.max(xb), y0 + (k + 1) as f32 * ch - 0.006, za.max(zb)),
            tq,
        );
        shift_uv(m, from, hash01(seed + 1, k), hash01(seed + 2, k));
    }
}

/// A round tower of radius `r`, `h` to the corbel table, a slate cone `roof_h` high on it:
/// a battered plinth, a shaft with arrow slits every 2.4 m, 24 stepped corbels under a stone
/// ring, an eaves lip and an iron finial. `wall` is the wall surface (ashlar or castle stone).
#[must_use]
pub fn round_tower(r: f32, h: f32, roof_h: f32, wall: Surface, seed: u32) -> Parts {
    let mut p = Parts::new();
    let ta = tile(wall);
    let corbel_top = h - 0.12;
    {
        let m = p.on(wall);
        let shaft = [
            [r + 0.3, -0.6],
            [r + 0.3, 0.55],
            [r + 0.05, 0.8],
            [r, 0.85],
            [r, corbel_top],
        ];
        lathe(m, &shaft, 48, ta, false, None);
        // The ring above the corbels: underside, rim, top.
        let ring = [
            [r + 0.02, corbel_top],
            [r + 0.34, corbel_top],
            [r + 0.34, h],
            [r - 0.02, h],
        ];
        lathe(m, &ring, 48, ta, false, None);
        // 24 corbels, each three steps out, each its own block.
        let n = 24u32;
        for k in 0..n {
            let a = TAU * (k as f32 + 0.5) / n as f32;
            let rot = Quat::from_rotation_y(-a);
            let mut c = MeshBuilder::new();
            for (i, out) in [0.12f32, 0.22, 0.32].into_iter().enumerate() {
                let y1 = corbel_top - 0.14 * i as f32;
                c.cuboid(v(r - 0.06, y1 - 0.14, -0.11), v(r + out, y1, 0.11), ta);
            }
            let _ = wall;
            p.on(wall).append(&c, rot, Vec3::ZERO);
        }
    }
    // Arrow slits: three rows, rotated by a hash so they do not stack in a line.
    let mut y = 2.0;
    let mut row = 0u32;
    while y + 1.5 < corbel_top - 0.4 {
        let slits = 3;
        for s in 0..slits {
            let a = TAU * (s as f32 + 0.3 * hash01(seed, row)) / slits as f32 + row as f32 * 0.7;
            p.place(
                &slit(),
                Quat::from_rotation_y(-a),
                v(r * a.cos(), y, r * a.sin()),
            );
        }
        y += 2.4;
        row += 1;
    }
    // The cone: an eaves lip then the slate, developed UVs.
    let lip = r + 0.5;
    {
        let m = p.on(Surface::Slate);
        let ts = tile(Surface::Slate);
        let cone = [
            [lip, h + 0.02],
            [lip, h + 0.1],
            [lip - 0.04, h + 0.16],
            [r * 0.12, h + roof_h],
            [0.0, h + roof_h + 0.05],
        ];
        lathe(m, &cone, CONE_SEGMENTS, ts, false, None);
        // The underside of the eaves.
        lathe(
            m,
            &[[r + 0.3, h + 0.02], [lip, h + 0.02]],
            CONE_SEGMENTS,
            ts,
            false,
            None,
        );
    }
    {
        let m = p.on(Surface::Iron);
        let fin = [
            [0.0, h + roof_h],
            [0.05, h + roof_h],
            [0.03, h + roof_h + 0.2],
            [0.06, h + roof_h + 0.3],
            [0.0, h + roof_h + 0.55],
        ];
        lathe(m, &fin, 16, tile(Surface::Iron), true, None);
    }
    p.round(RoundKind::TurretCone, CONE_SEGMENTS);
    p
}

/// A gate tower `w` wide (x), `d` deep (z) and `h` high with a passage `pass_w` wide through it
/// along z: masonry walls, a ring of voussoirs and a barrel vault in the passage, quoins on the
/// four corners from the ground, arrow slits, a string course, a battlement of separate merlons
/// and a tiled roof.
#[must_use]
pub fn gate_tower(w: f32, d: f32, h: f32, pass_w: f32, seed: u32) -> Parts {
    let mut p = Parts::new();
    let ta = tile(Surface::Ashlar);
    let r_in = pass_w * 0.5;
    let spring = (h * 0.38).max(2.0) - 0.0;
    let arch = Arch {
        cx: 0.0,
        floor: -0.3,
        spring,
        r_in,
    };
    arched_wall(
        &mut p,
        (-w * 0.5, w * 0.5),
        (-0.6, h),
        (-d * 0.5, d * 0.5),
        &[arch],
        seed,
    );
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        quoins(
            &mut p,
            (sx * w * 0.5, sz * d * 0.5),
            (sx, sz),
            (-0.1, h),
            seed + 7,
        );
    }
    // String course, proud, under the battlement.
    {
        let m = p.on(Surface::Ashlar);
        m.cuboid(
            v(-w * 0.5 - 0.1, h - 0.7, -d * 0.5 - 0.1),
            v(w * 0.5 + 0.1, h - 0.5, d * 0.5 + 0.1),
            ta,
        );
    }
    // Arrow slits above the passage on both faces.
    for s in [-1.0f32, 1.0] {
        for x in [-w * 0.28, w * 0.28] {
            let rot = Quat::from_rotation_y(if s > 0.0 { -FRAC_PI_2 } else { FRAC_PI_2 });
            // Local +x is the outward direction after the turn.
            let rot = rot * Quat::IDENTITY;
            p.place(&slit(), rot, v(x, spring + r_in + RING_UP, s * d * 0.5));
        }
    }
    // Battlement: separate merlons on all four sides, 0.7 wide with 0.5 gaps, 0.55 high, capped.
    {
        let m = p.on(Surface::Ashlar);
        let (hx, hz) = (w * 0.5, d * 0.5);
        let t = 0.4;
        // The parapet wall, 0.9 high, round the edge.
        for (a, b) in [
            (v(-hx, h, hz - t), v(hx, h + 0.9, hz)),
            (v(-hx, h, -hz), v(hx, h + 0.9, -hz + t)),
            (v(-hx, h, -hz + t), v(-hx + t, h + 0.9, hz - t)),
            (v(hx - t, h, -hz + t), v(hx, h + 0.9, hz - t)),
        ] {
            m.cuboid(a, b, ta);
        }
        let mut x = -hx + 0.1;
        let mut i = 0;
        while x + 0.7 <= hx - 0.1 {
            for z in [hz - t, -hz] {
                let from = m.vertices.len();
                m.cuboid(v(x, h + 0.9, z), v(x + 0.7, h + 1.45, z + t), ta);
                m.cuboid(
                    v(x - 0.04, h + 1.45, z - 0.04),
                    v(x + 0.74, h + 1.53, z + t + 0.04),
                    ta,
                );
                shift_uv(m, from, hash01(seed + 3, i), 0.0);
            }
            x += 1.2;
            i += 1;
        }
        let mut z = -hz + t + 0.1;
        while z + 0.7 <= hz - t - 0.1 {
            for x in [-hx, hx - t] {
                m.cuboid(v(x, h + 0.9, z), v(x + t, h + 1.45, z + 0.7), ta);
                m.cuboid(
                    v(x - 0.04, h + 1.45, z - 0.04),
                    v(x + t + 0.04, h + 1.53, z + 0.74),
                    ta,
                );
            }
            z += 1.2;
        }
    }
    // The roof: a gable along x between the battlements, tiles on both slopes, gable ends in stone.
    {
        let tt = tile(Surface::Tile);
        let (hz, e) = (d * 0.5 - 0.7, h + 0.9);
        let ridge = e + hz * 0.9;
        let prof = [[-hz - 0.1, e - 0.1], [hz + 0.1, e - 0.1], [0.0, ridge]];
        let mut g = MeshBuilder::new();
        prism_along(&mut g, &prof, 0.0, w - 1.2, tt);
        // Local z runs along the roof: turn it onto +x, and the profile's x onto z.
        p.on(Surface::Tile).append(
            &g,
            Quat::from_rotation_y(FRAC_PI_2),
            v(-w * 0.5 + 0.6, 0.0, 0.0),
        );
    }
    p
}

/// How far above the crown of the passage arch the slits sit.
const RING_UP: f32 = 0.9;

/// Grime on both faces of a town wall (fixlist4 item 3): a dirty foot, and broad runs hanging from
/// the wall walk at random places, widths and lengths. The ashlar tile repeats every few metres;
/// the cards break the repeat and tie the wall to the ground. The faces are battered, so the cards
/// lie on the slope.
fn wall_cards(p: &mut Parts, len: f32, h: f32, seed: u32) {
    use super::super::facade::wall::{WINDOWS, stain_card, stain_plane};
    use crate::texgen::street::Stain;
    let slope = 0.16 / (h + 0.8);
    for (side, s) in [1.0f32, -1.0].into_iter().enumerate() {
        let k = seed.wrapping_mul(31).wrapping_add(side as u32 * 977);
        let n = Vec3::new(0.0, slope, s).normalize();
        // A point of the face at (x, y), lifted `off` along the normal.
        let at = |x: f32, y: f32, off: f32| v(x, y, s * (0.78 - slope * (y + 0.8))) + n * off;
        // Corners as seen from outside: x runs right on the +z face and left on the -z face.
        let card = |p: &mut Parts, kind, xa: f32, xb: f32, y0: f32, y1: f32, flip, win| {
            let (l, r) = if s > 0.0 { (xa, xb) } else { (xb, xa) };
            let off = stain_plane(kind);
            let c = [
                at(l, y0, off),
                at(r, y0, off),
                at(r, y1, off),
                at(l, y1, off),
            ];
            stain_card(p, kind, c, n, flip, win);
        };
        let spans = (len / 1.8).ceil().max(1.0) as u32;
        for i in 0..spans {
            let w = len / spans as f32;
            let top = 0.8 + 1.0 * hash01(k + 1, i);
            card(
                p,
                Stain::Damp,
                w * i as f32,
                w * (i + 1) as f32,
                0.0,
                top,
                hash01(k + 2, i) < 0.5,
                [0.0, 1.0],
            );
        }
        let mut taken: Vec<(f32, f32)> = Vec::new();
        for i in 0..(len / 2.5) as u32 {
            let w = 0.8 + 1.6 * hash01(k + 3, i);
            let x0 = 0.9 + (len - w - 1.8).max(0.0) * hash01(k + 4, i);
            let drop = (0.4 + 0.45 * hash01(k + 5, i)) * h;
            // Not across an arrow slit (every 6 m from 6, 0.4 m each side).
            let hit = (1..)
                .map(|j| 6.0 * j as f32)
                .take_while(|&sx| sx < len - 2.0)
                .any(|sx| x0 < sx + 0.5 && x0 + w > sx - 0.5);
            let clear = taken.iter().all(|&(a, b)| x0 + w < a || x0 > b);
            if x0 + w < len - 0.9 && !hit && clear {
                taken.push((x0, x0 + w));
                let win = WINDOWS[(hash01(k + 6, i) * 3.0) as usize % 3];
                card(
                    p,
                    Stain::Streak,
                    x0,
                    x0 + w,
                    h - drop,
                    h - 0.02,
                    hash01(k + 7, i) < 0.5,
                    win,
                );
            }
        }
    }
}

/// A stretch of town wall of `len` along x and height `h` above the ground: a battered body
/// 1.2 m thick at the top, a wall walk with an outer parapet of merlons (separate, capped) and an
/// inner kerb, buttresses every 6 m and, at both ends, a capped pier with quoins from the ground.
#[must_use]
pub fn town_wall(len: f32, h: f32, seed: u32) -> Parts {
    town_wall_at(len, h, seed, 0.0)
}

/// [`town_wall`] standing with its local y = 0 at world height `y0`: the bands of its varied
/// stone (`prism_along_varied`) end at the whole tiles of world height, where an application that
/// lays the tile from the world height has a course boundary.
#[must_use]
pub fn town_wall_at(len: f32, h: f32, seed: u32, y0: f32) -> Parts {
    let mut p = Parts::new();
    let ta = tile(Surface::Ashlar);
    // Body: profile across the wall (z) and up, extruded along the length.
    let prof = [[-0.78, -0.8], [0.78, -0.8], [0.62, h], [-0.62, h]];
    let mut body = MeshBuilder::new();
    prism_along_varied(&mut body, &prof, 0.0, len, ta, seed ^ 0x57A1, y0);
    // Local z is the length: turn it onto +x (local x goes to -z).
    let turn = Quat::from_rotation_y(FRAC_PI_2);
    p.on(Surface::Ashlar).append(&body, turn, Vec3::ZERO);
    {
        let m = p.on(Surface::Ashlar);
        // Walk paving and the outer parapet (z > 0 is the outside) with merlons.
        let t = 0.38;
        m.cuboid(v(0.0, h, 0.62 - t), v(len, h + 1.0, 0.62), ta);
        m.cuboid(v(0.0, h, -0.62), v(len, h + 0.2, -0.62 + 0.3), ta);
        let mut x = 0.9;
        let mut i = 0;
        while x + 0.7 <= len - 0.9 {
            let from = m.vertices.len();
            // Merlons differ in width and height; a worn one is lower still.
            let (mw, mh) = (
                0.6 + 0.25 * hash01(seed + 5, i),
                0.4 + 0.3 * hash01(seed + 6, i) - if i % 7 == 3 { 0.2 } else { 0.0 },
            );
            m.cuboid(v(x, h + 1.0, 0.62 - t), v(x + mw, h + 1.0 + mh, 0.62), ta);
            m.cuboid(
                v(x - 0.04, h + 1.0 + mh, 0.62 - t - 0.04),
                v(x + mw + 0.04, h + 1.08 + mh, 0.66),
                ta,
            );
            shift_uv(m, from, hash01(seed, i), hash01(seed + 7, i));
            x += mw + 0.5 + 0.2 * hash01(seed + 8, i);
            i += 1;
        }
        // Buttresses on the outside every 6 m.
        let mut bx = 3.0;
        while bx < len - 2.0 {
            m.cuboid(v(bx - 0.4, -0.9, 0.5), v(bx + 0.4, h - 0.5, 1.1), ta);
            m.cuboid(v(bx - 0.4, h - 0.5, 0.5), v(bx + 0.4, h - 0.3, 1.1), ta);
            bx += 6.0;
        }
    }
    // Arrow slits between the buttresses break up the long face (the batter puts the surface
    // at z = 0.78 - 0.16 (y + 0.8) / (h + 0.8)).
    let mut sx = 6.0;
    while sx < len - 2.0 {
        let y = h * 0.55;
        let zs = 0.78 - 0.16 * (y + 0.8) / (h + 0.8);
        p.place(&slit(), Quat::from_rotation_y(-FRAC_PI_2), v(sx, y, zs));
        sx += 6.0;
    }
    wall_cards(&mut p, len, h, seed);
    p.on(Surface::Paving).quad(
        [
            v(0.0, h + 0.01, -0.32),
            v(len, h + 0.01, -0.32),
            v(len, h + 0.01, 0.24),
            v(0.0, h + 0.01, 0.24),
        ],
        tile(Surface::Paving),
    );
    // End piers 1.6 m square, 0.9 m higher than the walk, quoined from below the ground.
    for x in [0.0, len] {
        let hh = h + 0.9;
        let m = p.on(Surface::Ashlar);
        m.cuboid(v(x - 0.8, -0.9, -0.8), v(x + 0.8, hh, 0.8), ta);
        for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            quoins(
                &mut p,
                (x + sx * 0.8, sz * 0.8),
                (sx, sz),
                (-0.1, hh),
                seed + 11,
            );
        }
        let m = p.on(Surface::Ashlar);
        m.cuboid(v(x - 0.92, hh, -0.92), v(x + 0.92, hh + 0.12, 0.92), ta);
        let tip = v(x, hh + 0.9, 0.0);
        let c = [
            v(x - 0.85, hh + 0.12, -0.85),
            v(x + 0.85, hh + 0.12, -0.85),
            v(x + 0.85, hh + 0.12, 0.85),
            v(x - 0.85, hh + 0.12, 0.85),
        ];
        for k in 0..4 {
            m.tri([c[(k + 1) % 4], c[k], tip], ta);
        }
    }
    p
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_varied_stone_of_a_wall_keeps_one_window_per_cell_and_jumps_between_cells() {
        let (len, h, y0) = (32.0, 6.5, 0.37);
        let p = town_wall_at(len, h, 3, y0);
        let m = &p.0[&Surface::Ashlar];
        let t = tile(Surface::Ashlar);
        let mut phases = std::collections::BTreeSet::new();
        let mut cells = 0;
        for quad in m.vertices.chunks(4).filter(|q| q[0].uv[0] >= 32.0) {
            let ph: Vec<f32> = quad
                .iter()
                .map(|q| super::super::util::panel_phase(q.uv[0], q.position[0], t))
                .collect();
            assert!(ph.iter().all(|x| (x - ph[0]).abs() < 1e-3), "{ph:?}");
            assert!((0.04..0.96).contains(&ph[0]), "{ph:?}");
            phases.insert((ph[0] * 1000.0) as i32);
            // No cell is a tile or more wide, so no texture repeats inside a cell.
            let w = quad
                .iter()
                .map(|q| q.position[0])
                .fold((9e9f32, -9e9f32), |a, x| (a.0.min(x), a.1.max(x)));
            assert!(w.1 - w.0 <= t + 1e-3);
            // A cell lies inside one band: the seams are at whole tiles of world height.
            let y = quad
                .iter()
                .map(|q| q.position[1] + y0)
                .fold((9e9f32, -9e9f32), |a, y| (a.0.min(y), a.1.max(y)));
            assert!(
                ((y.0 + 1e-3) / t).floor() == ((y.1 - 1e-3) / t).floor(),
                "{y:?}"
            );
            cells += 1;
        }
        assert!(
            cells > 30 && phases.len() > 20,
            "{cells} cells, {} windows",
            phases.len()
        );
    }

    #[test]
    fn a_town_wall_has_grime_cards_on_both_faces_lying_on_the_batter() {
        let (len, h) = (32.0, 6.5);
        let p = town_wall(len, h, 3);
        let stain = &p.0[&Surface::Stain];
        let (lo, hi) = stain.bounds();
        assert!(lo.z < -0.5 && hi.z > 0.5, "both faces: {lo:?} {hi:?}");
        assert!(lo.y >= -0.01 && hi.y <= h, "on the body: {lo:?} {hi:?}");
        let slope = 0.16 / (h + 0.8);
        for q in &stain.vertices {
            let on = 0.78 - slope * (q.position[1] + 0.8);
            let off = q.position[2].abs() - on;
            assert!(
                (0.0..0.03).contains(&off),
                "{off} off the face at {:?}",
                q.position
            );
        }
    }
}
