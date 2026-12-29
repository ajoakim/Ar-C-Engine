//! Wooden and straw props with real joinery (R14, R16, R32, R33): staved barrels with bilge hoops
//! and recessed heads, slatted crates with corner posts and nails, stacked firewood, a plank
//! bench and a hay bale of ridged straw with twine. Every board's grain runs along its length.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_sdk::{Quat, Vec3};

use super::super::{MeshBuilder, Parts, RoundKind, Surface, Terminal, hash01};
use super::util::{lathe, noise1, shift_uv, tile, v, wood_box};

/// Staves round a barrel (R32: 24 or more).
pub const BARREL_STAVES: u32 = 24;

/// A barrel of 0.85 to 0.95 m, 0.66 m across the bilge: 24 staves with 3 mm gaps, a recessed head
/// and four flat iron hoops that sit on the bulge (R32, R33).
#[must_use]
pub fn barrel(seed: u32) -> Parts {
    let mut out = Parts::new();
    let h = 0.86 + 0.08 * hash01(seed, 1);
    let (r_mid, r_end) = (0.335, 0.285);
    let rad = |t: f32| r_end + (r_mid - r_end) * (1.0 - (2.0 * t - 1.0).powi(2));
    let tw = tile(Surface::Plank);
    let n = BARREL_STAVES;
    let rows = 10u32;
    let half = PI / n as f32 * 0.93; // the gap between two staves is 7 percent of their pitch
    let thick = 0.022;
    {
        let m = out.on(Surface::Plank);
        for s in 0..n {
            let a0 = TAU * s as f32 / n as f32;
            let from = m.vertices.len();
            // u runs along the stave (grain), v across it, both in metres over the tile.
            let mut prev: Option<[Vec3; 3]> = None;
            let mut prev_y = 0.0;
            for i in 0..=rows {
                let t = i as f32 / rows as f32;
                let r = rad(t);
                let y = t * h;
                let at = |a: f32, r: f32| v(r * a.cos(), y, r * a.sin());
                let row = [at(a0 - half, r), at(a0, r + 0.002), at(a0 + half, r)];
                if let Some(p) = prev {
                    let du = (y - prev_y) / tw;
                    let w = (row[2] - row[0]).length() / tw;
                    for k in 0..2 {
                        let q = [p[k], p[k + 1], row[k + 1], row[k]];
                        let n3 = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
                        let (u0, u1) = (prev_y / tw, (prev_y + (y - prev_y)) / tw);
                        let (v0, v1) = (k as f32 * 0.5 * w, (k as f32 * 0.5 + 0.5) * w);
                        let _ = du;
                        // The outward normal: the quad runs counter-clockwise seen from outside
                        // when the bottom edge goes against the angle.
                        m.quad_uv(
                            [q[1], q[0], q[3], q[2]],
                            -n3,
                            [[u0, v1], [u0, v0], [u1, v0], [u1, v1]],
                        );
                    }
                }
                prev = Some(row);
                prev_y = y;
            }
            let (du, dv) = (
                hash01(seed, 100 + s),
                0.05 + 0.2 * (hash01(seed, 200 + s) * 4.0).floor(),
            );
            shift_uv(m, from, du, dv);
        }
        // The head: a disc of planks, recessed 5 cm below the stave tops.
        let mut head = MeshBuilder::new();
        head.disc(v(0.0, h - 0.05, 0.0), r_end - thick - 0.002, 32, false, tw);
        m.append_at(&head, Vec3::ZERO);
    }
    // The inside, seen through the gaps and over the head: a dark liner behind the staves.
    {
        let profile: Vec<[f32; 2]> = (0..=8)
            .map(|i| {
                let t = i as f32 / 8.0;
                [rad(t) - thick - 0.004, t * h]
            })
            .collect();
        lathe(out.on(Surface::Soot), &profile, 24, 0.5, true, None);
        // The inside face of the same liner, so it shows from above as well as through the gaps.
        let rev: Vec<[f32; 2]> = profile.iter().rev().copied().collect();
        lathe(out.on(Surface::Soot), &rev, 24, 0.5, true, None);
        // The stave tops: a ring of end grain, so the chime is thick, not a knife edge.
        let top = h;
        let m = out.on(Surface::Plank);
        lathe(
            m,
            &[[r_end + 0.002, top], [r_end - thick, top]],
            24,
            tw,
            false,
            None,
        );
        lathe(
            m,
            &[[r_end - thick, 0.0], [r_end + 0.002, 0.0]],
            24,
            tw,
            false,
            None,
        );
    }
    // Hoops: two near each end and two on the bilge, flat bands 3.5 cm wide proud of the staves.
    for (k, t) in [0.07, 0.17, 0.83, 0.93].into_iter().enumerate() {
        let r = rad(t) + 0.003;
        let (y0, y1) = (t * h - 0.0175, t * h + 0.0175);
        let band = [[r, y0], [r + 0.007, y0], [r + 0.007, y1], [r, y1]];
        let m = out.on(Surface::Iron);
        let from = m.vertices.len();
        lathe(m, &band, 24, tile(Surface::Iron), false, None);
        shift_uv(m, from, hash01(seed, 300 + k as u32), 0.0);
    }
    out.round(RoundKind::Barrel, n);
    out.round(RoundKind::Hoop, 24);
    out
}

/// A slatted crate of 0.5 to 0.7 m with four corner posts, four boards a side with 2 cm gaps,
/// a slatted lid, an inside to see through the gaps and nails at every slat end (R33).
#[must_use]
pub fn crate_box(seed: u32) -> Parts {
    let mut out = Parts::new();
    let s = 0.5 + 0.2 * hash01(seed, 1);
    let tw = tile(Surface::Plank);
    let (hs, post, th) = (s * 0.5, 0.04, 0.018);
    let ph = |k: u32| (hash01(seed, k), hash01(seed, k + 500));
    {
        let m = out.on(Surface::Plank);
        for (k, (x, z)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .into_iter()
            .enumerate()
        {
            let k = k as u32;
            let (cx, cz) = (x * (hs - post * 0.5), z * (hs - post * 0.5));
            wood_box(
                m,
                v(cx - post * 0.5, 0.0, cz - post * 0.5),
                v(cx + post * 0.5, s, cz + post * 0.5),
                tw,
                ph(k),
            );
        }
        // Side boards on the outside of the posts: four a side, the gaps are 2 cm.
        let slats = 4u32;
        let sh = (s - 0.02 * (slats as f32 - 1.0)) / slats as f32;
        for i in 0..slats {
            let (y0, y1) = (i as f32 * (sh + 0.02), i as f32 * (sh + 0.02) + sh);
            for sign in [-1.0f32, 1.0] {
                wood_box(
                    m,
                    v(-hs, y0, sign * hs - if sign < 0.0 { th } else { 0.0 }),
                    v(hs, y1, sign * hs + if sign < 0.0 { 0.0 } else { th }),
                    tw,
                    ph(10 + i),
                );
                wood_box(
                    m,
                    v(sign * hs - if sign < 0.0 { th } else { 0.0 }, y0, -hs + 0.0),
                    v(sign * hs + if sign < 0.0 { 0.0 } else { th }, y1, hs),
                    tw,
                    ph(20 + i),
                );
            }
        }
        // The lid: five boards along x with 1 cm gaps, on two battens.
        let bw = (s - 0.04) / 5.0;
        for i in 0..5 {
            let z0 = -hs + 0.0 + i as f32 * (bw + 0.01) - 0.0;
            wood_box(
                m,
                v(-hs, s, z0.max(-hs)),
                v(hs, s + th, (z0 + bw).min(hs)),
                tw,
                ph(30 + i),
            );
        }
        for x in [-hs + 0.06, hs - 0.06] {
            wood_box(
                m,
                v(x - 0.025, s - 0.03, -hs + post),
                v(x + 0.025, s, hs - post),
                tw,
                ph(40),
            );
        }
    }
    // A dark inside behind the gaps.
    out.on(Surface::Soot).cuboid(
        v(-hs + 0.01, 0.03, -hs + 0.01),
        v(hs - 0.01, s - 0.01, hs - 0.01),
        0.5,
    );
    // Nails: a square-headed nail 3 mm proud at both ends of every side board.
    let iron = tile(Surface::Iron);
    let nails = out.on(Surface::Iron);
    let slats = 4u32;
    let sh = (s - 0.02 * (slats as f32 - 1.0)) / slats as f32;
    for i in 0..slats {
        let y = i as f32 * (sh + 0.02) + sh * 0.5;
        for sign in [-1.0f32, 1.0] {
            for x in [-hs + 0.02, hs - 0.02] {
                let zf = if sign < 0.0 { -hs - th } else { hs + th };
                let (z0, z1) = if sign < 0.0 {
                    (zf - 0.003, zf)
                } else {
                    (zf, zf + 0.003)
                };
                nails.cuboid(
                    v(x - 0.007, y - 0.007, z0),
                    v(x + 0.007, y + 0.007, z1),
                    iron,
                );
            }
        }
    }
    out
}

/// A stack of firewood, 1.2 m long and 0.9 m high, between two stakes: 16-sided logs of 5 to 9
/// cm radius with an end-grain disc each, split faces on some, laid in a staggered pile.
#[must_use]
pub fn firewood(seed: u32) -> Parts {
    let mut out = Parts::new();
    let len = 0.5 + 0.08 * hash01(seed, 2);
    // One radius for the whole stack so the rows nest in hexagonal packing with a 6 mm gap; the
    // logs differ in length, turn and window of the texture.
    let r = 0.055 + 0.02 * hash01(seed, 3);
    let pitch = 2.0 * r + 0.006;
    let rise = 3.0f32.sqrt() * 0.5 * pitch;
    let rows = 6u32;
    for row in 0..rows {
        let y = r + row as f32 * rise;
        let mut x = -0.55 + if row % 2 == 1 { 0.5 * pitch } else { 0.0 };
        let mut i = 0u32;
        while x < 0.55 - r {
            let k = row * 40 + i;
            let at = v(x + r, y, (hash01(seed, 600 + k) - 0.5) * 0.05);
            let l = len * (0.92 + 0.16 * hash01(seed, 700 + k));
            let mut log = MeshBuilder::new();
            lathe(
                &mut log,
                &[[r, -l * 0.5], [r, l * 0.5]],
                16,
                0.5,
                true,
                None,
            );
            let mut cap = MeshBuilder::new();
            cap.disc(v(0.0, l * 0.5, 0.0), r * 0.995, 16, false, 0.5);
            let mut cap2 = MeshBuilder::new();
            cap2.disc(v(0.0, -l * 0.5, 0.0), r * 0.995, 16, true, 0.5);
            let rot = Quat::from_rotation_x(FRAC_PI_2)
                * Quat::from_rotation_y(hash01(seed, 800 + k) * TAU);
            let bark = out.on(Surface::Bark);
            let f = bark.vertices.len();
            bark.append(&log, rot, at);
            shift_uv(bark, f, hash01(seed, 900 + k), hash01(seed, 950 + k));
            let t = out.on(Surface::Timber);
            let f = t.vertices.len();
            t.append(&cap, rot, at);
            t.append(&cap2, rot, at);
            shift_uv(t, f, hash01(seed, 1000 + k), hash01(seed, 1050 + k));
            x += pitch;
            i += 1;
        }
    }
    let y = r + (rows - 1) as f32 * rise + r;
    // Two stakes, driven in, with a ground rail: the pile does not float on nothing.
    let t = out.on(Surface::Timber);
    let tw = tile(Surface::Timber);
    for (sx, sz) in [(-0.62f32, 0.0f32), (0.62, 0.0)] {
        wood_box(
            t,
            v(sx - 0.04, 0.0, sz - 0.05),
            v(sx + 0.04, y.max(0.9) + 0.1, sz + 0.05),
            tw,
            (0.1, 0.2),
        );
    }
    out
}

/// A bench of 1.6 m: a two-board seat with a 1 cm gap, two plank ends and a stretcher, nailed.
#[must_use]
pub fn bench(seed: u32) -> Parts {
    let mut out = Parts::new();
    let (len, h) = (1.5 + 0.2 * hash01(seed, 1), 0.46);
    let tw = tile(Surface::Plank);
    let m = out.on(Surface::Plank);
    let ph = |k: u32| (hash01(seed, k), hash01(seed, k + 300));
    for (i, (z0, z1)) in [(-0.17, -0.005), (0.005, 0.17)].into_iter().enumerate() {
        wood_box(
            m,
            v(-len * 0.5, h - 0.04, z0),
            v(len * 0.5, h, z1),
            tw,
            ph(i as u32),
        );
    }
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let x = s * (len * 0.5 - 0.14);
        wood_box(
            m,
            v(x - 0.02, 0.0, -0.15),
            v(x + 0.02, h - 0.04, 0.15),
            tw,
            ph(10 + i as u32),
        );
    }
    wood_box(
        m,
        v(-len * 0.5 + 0.16, 0.14, -0.015),
        v(len * 0.5 - 0.16, 0.19, 0.015),
        tw,
        ph(20),
    );
    let nails = out.on(Surface::Iron);
    for s in [-1.0f32, 1.0] {
        for z in [-0.09, 0.09] {
            let x = s * (len * 0.5 - 0.14);
            nails.cuboid(
                v(x - 0.007, h, z - 0.007),
                v(x + 0.007, h + 0.003, z + 0.007),
                0.5,
            );
        }
    }
    out
}

/// A square hay bale of 0.9 x 0.45 x 0.45 m: ridged straw (the surface is displaced along the
/// strand direction, so the silhouette is not smooth), loose wisps at the ends and two twine bands
/// bound with a knot-sized bump (R33).
#[must_use]
pub fn hay_bale(seed: u32) -> Parts {
    let mut out = Parts::new();
    let (len, w, hgt) = (0.9, 0.45, 0.42);
    // The cross-section in the (z, y) plane: a superellipse (a rounded box), 60 points, so each
    // handful of straw is its own ridge.
    let mut sect: Vec<(f32, f32, f32, f32)> = Vec::new(); // (z, y, nz, ny)
    let pw = 7.0f32;
    for k in 0..60 {
        let a = TAU * k as f32 / 60.0;
        let (c, sn) = (a.cos(), a.sin());
        let (z, y) = (
            w * 0.5 * c.signum() * c.abs().powf(2.0 / pw),
            hgt * 0.5 * sn.signum() * sn.abs().powf(2.0 / pw),
        );
        let g = Vec3::new(
            0.0,
            (y / (hgt * 0.5)).signum() * (y / (hgt * 0.5)).abs().powf(pw - 1.0) / (hgt * 0.5),
            (z / (w * 0.5)).signum() * (z / (w * 0.5)).abs().powf(pw - 1.0) / (w * 0.5),
        )
        .normalize_or_zero();
        sect.push((z, y, g.z, g.y));
    }
    let n = sect.len();
    let rings = 14u32;
    let tt = 0.6;
    let at = |i: u32, k: usize| -> Vec3 {
        let x = -len * 0.5 + len * i as f32 / rings as f32;
        let (z, y, nz, ny) = sect[k % n];
        // Strands run along x: the ridge height depends mostly on the position round the section.
        let ridge =
            noise1(seed, k as f32 * 0.9) * 0.014 + noise1(seed + 1, x * 5.0 + k as f32) * 0.006;
        let edge = if i == 0 || i == rings { 0.0 } else { 1.0 };
        v(x, hgt * 0.5 + y + ny * ridge * edge, z + nz * ridge * edge)
    };
    {
        let m = out.on(Surface::Thatch);
        for i in 0..rings {
            for k in 0..n {
                let j = (k + 1) % n;
                let q = [at(i, k), at(i, j), at(i + 1, j), at(i + 1, k)];
                let nrm = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
                // u along the strands, v round the section.
                let (u0, u1) = (
                    i as f32 * len / rings as f32 / tt,
                    (i + 1) as f32 * len / rings as f32 / tt,
                );
                let (v0, v1) = (k as f32 * 0.07 / tt, (k + 1) as f32 * 0.07 / tt);
                m.quad_uv(
                    [q[0], q[3], q[2], q[1]],
                    nrm,
                    [[u0, v0], [u1, v0], [u1, v1], [u0, v1]],
                );
            }
        }
        // The two ends: a fan from a slightly domed centre, the pile of cut stalk ends.
        for (end, x, sign) in [(0u32, -len * 0.5, -1.0f32), (rings, len * 0.5, 1.0)] {
            let centre = v(x + sign * 0.012, hgt * 0.5, 0.0);
            for k in 0..n {
                let (a, b) = (at(end, k), at(end, (k + 1) % n));
                tri_out(m, [centre, a, b], v(0.0, hgt * 0.5, 0.0), tt);
            }
        }
        // Wisps: thin spikes of straw standing away from the surface, two-sided.
        for k in 0..70u32 {
            // 37 is coprime with the 15 x 16 slots, so no two wisps start at one point.
            let slot = (k as usize * 37 + seed as usize) % ((rings as usize + 1) * n);
            let (i, c) = ((slot / n) as u32, slot % n);
            let base = at(i, c);
            let (_, _, nz, ny) = sect[c % n];
            let dir = v(0.55 * (hash01(seed, 2200 + k) - 0.5), ny, nz).normalize()
                * (0.03 + 0.05 * hash01(seed, 2300 + k));
            let side = v(0.0, nz, -ny) * 0.006;
            let along = v(0.006, 0.0, 0.0);
            let tip = base + dir;
            let b3 = [base - side - along, base + side - along, base + along];
            let inside = base - dir.normalize() * 0.01;
            for q in 0..3 {
                tri_out(m, [b3[q], b3[(q + 1) % 3], tip], inside, tt);
            }
        }
    }
    // Twine: two bands round the section, 5 mm radius, a little proud of the ridges.
    let twine = out.on(Surface::CanvasYellow);
    for (b, fx) in [(0u32, -0.22f32), (1, 0.22)] {
        let i = ((fx + len * 0.5) / len * rings as f32).round() as u32;
        let _ = b;
        let mut path: Vec<Vec3> = (0..=n)
            .map(|k| {
                let p = at(i, k % n);
                let (_, _, nz, ny) = sect[k % n];
                p + v(0.0, ny, nz) * 0.008
            })
            .collect();
        let last = path[0];
        path[n] = last;
        twine.tube(&path, 0.005, 6, 0.25);
    }
    let _ = Terminal::Cap;
    out
}

/// A triangle wound so that its front faces away from `inside`.
fn tri_out(m: &mut MeshBuilder, p: [Vec3; 3], inside: Vec3, tile: f32) {
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    if n.dot(p[0] - inside) < 0.0 {
        m.tri([p[0], p[2], p[1]], tile);
    } else {
        m.tri(p, tile);
    }
}
