//! Stone bridge and lane arch with real masonry (R9, R16): spandrel walls with arch openings cut
//! as holes, a ring of separate voussoirs on both faces (each stone its own window of the quoin
//! texture, never more than 0.5 m along the arc), a barrel-vault soffit, cutwaters on the piers,
//! a string course, a paved deck with kerbs, parapets 0.9 m high with a bevelled coping and
//! capped end piers. All wall UVs are metres over the ashlar tile.

use std::f32::consts::{FRAC_PI_2, PI};

use engine_sdk::{Quat, Vec3};

use super::super::{MeshBuilder, Parts, Surface, hash01, structures};
use super::util::{balustrade, facing_quad, prism, prism_along, shift_uv, tile, v};

/// One arched opening of a wall: centre x, the floor and spring heights, the radius of the
/// intrados (the inner curve).
#[derive(Debug, Clone, Copy)]
pub(super) struct Arch {
    pub cx: f32,
    pub floor: f32,
    pub spring: f32,
    pub r_in: f32,
}

/// Radial thickness of the voussoir ring (m).
const RING: f32 = 0.42;
/// How deep a voussoir reaches into the wall from each face (m).
const REACH: f32 = 0.42;

/// A wall of `x0..x1`, `y_bot..y_top`, `z0..z1` with the arched openings `arches`: the spandrel
/// plate (holes cut, reveals inside), the voussoir ring on both faces and the barrel soffit.
pub(super) fn arched_wall(
    out: &mut Parts,
    (x0, x1): (f32, f32),
    (y_bot, y_top): (f32, f32),
    (z0, z1): (f32, f32),
    arches: &[Arch],
    seed: u32,
) {
    let ta = tile(Surface::Ashlar);
    let tq = tile(Surface::Quoin);
    let outline = vec![[x0, y_bot], [x1, y_bot], [x1, y_top], [x0, y_top]];
    let mut holes = Vec::new();
    for a in arches {
        let big = a.r_in + RING;
        let mut h = vec![[a.cx - a.r_in, a.floor], [a.cx + a.r_in, a.floor]];
        h.push([a.cx + a.r_in, a.spring]);
        h.push([a.cx + big, a.spring]);
        let steps = 24;
        for k in 1..steps {
            let t = PI * k as f32 / steps as f32;
            h.push([a.cx + big * t.cos(), a.spring + big * t.sin()]);
        }
        h.push([a.cx - big, a.spring]);
        h.push([a.cx - a.r_in, a.spring]);
        holes.push(h);
    }
    let mut plate = MeshBuilder::new();
    plate.extrude_with_holes(&outline, &holes, z1 - z0, ta);
    out.on(Surface::Ashlar).append_at(&plate, v(0.0, 0.0, z0));

    for (k, a) in arches.iter().enumerate() {
        // The ring: an odd number of stones, none longer than 0.5 m along the intrados.
        let mut n = (PI * a.r_in / 0.48).ceil() as u32;
        if n.is_multiple_of(2) {
            n += 1;
        }
        let q = out.on(Surface::Quoin);
        let gap = 0.004;
        for face in [false, true] {
            let (za, zb) = if face {
                (z1 - REACH, z1 + 0.04)
            } else {
                (z0 - 0.04, z0 + REACH)
            };
            for s in 0..n {
                let (t0, t1) = (
                    PI * s as f32 / n as f32 + gap / a.r_in,
                    PI * (s + 1) as f32 / n as f32 - gap / a.r_in,
                );
                // The keystone stands a little taller than its neighbours.
                let key = if s == n / 2 { 0.07 } else { 0.0 };
                let (ri, ro) = (a.r_in, a.r_in + RING + 0.01 + key);
                let pt = |t: f32, r: f32| [a.cx + r * t.cos(), a.spring + r * t.sin()];
                // Counter-clockwise: inner at t0, inner at t1, outer at t1, outer at t0 runs
                // clockwise for increasing t, so go the other way round.
                let poly = [pt(t1, ri), pt(t0, ri), pt(t0, ro), pt(t1, ro)];
                let from = q.vertices.len();
                prism(q, &poly, za, zb, tq);
                let id = k as u32 * 97 + s * 2 + u32::from(face);
                shift_uv(q, from, hash01(seed, id), hash01(seed, id + 5000));
            }
        }
        // The barrel vault between the two rings.
        let (za, zb) = (z0 + REACH, z1 - REACH);
        if zb > za {
            let steps = 24;
            let m = out.on(Surface::Ashlar);
            for s in 0..steps {
                let (t0, t1) = (
                    PI * s as f32 / steps as f32,
                    PI * (s + 1) as f32 / steps as f32,
                );
                let at =
                    |t: f32, z: f32| v(a.cx + a.r_in * t.cos(), a.spring + a.r_in * t.sin(), z);
                let tm = 0.5 * (t0 + t1);
                let n = v(-tm.cos(), -tm.sin(), 0.0);
                let (u0, u1) = (a.r_in * t0 / ta, a.r_in * t1 / ta);
                facing_quad(
                    m,
                    [at(t0, za), at(t1, za), at(t1, zb), at(t0, zb)],
                    n,
                    [[u0, za / ta], [u1, za / ta], [u1, zb / ta], [u0, zb / ta]],
                );
            }
        }
    }
}

/// A stone bridge along x of `spans` arches of `span` metres, `width` wide (z), the deck top
/// `deck` above the water (y = 0, where the arches spring). Cutwaters on both sides of every
/// pier, a string course, a paved deck between kerbs, parapets 0.9 m with coping and end piers.
#[must_use]
pub fn bridge(spans: u32, span: f32, width: f32, deck: f32) -> Parts {
    let mut out = Parts::new();
    let spans = spans.max(1);
    let total = span * spans as f32;
    let (x0, x1) = (-total * 0.5, total * 0.5);
    let (z0, z1) = (-width * 0.5, width * 0.5);
    let r_in = (span * 0.34).min(deck - RING - 0.5).max(0.8);
    let arches: Vec<Arch> = (0..spans)
        .map(|i| Arch {
            cx: x0 + span * (i as f32 + 0.5),
            floor: -1.0,
            spring: 0.0,
            r_in,
        })
        .collect();
    arched_wall(&mut out, (x0, x1), (-1.6, deck), (z0, z1), &arches, 7);

    // Cutwaters: a pointed stone nose on each side of every pier, flat-topped with a cap.
    let ta = tile(Surface::Ashlar);
    let pier_w = span - 2.0 * (r_in + RING);
    let top = (r_in * 0.55).max(0.5);
    for i in 1..spans {
        let px = x0 + span * i as f32;
        let hw = (pier_w * 0.5 + RING).min(1.4);
        for side in [-1.0f32, 1.0] {
            let zf = if side < 0.0 { z0 } else { z1 };
            let nose = zf + side * (hw * 1.15);
            // Plan polygon (x, -z) counter-clockwise from above is turned by the rotation below.
            let tri = |g: f32, zz: f32| [[px - hw - g, -(zf)], [px + hw + g, -(zf)], [px, -zz]];
            let plan = if side < 0.0 {
                // Nose towards -z: plan y = -z grows with the nose.
                tri(0.0, nose)
            } else {
                // Nose towards +z: reverse so the polygon stays counter-clockwise.
                let t = tri(0.0, nose);
                [t[1], t[0], t[2]]
            };
            let mut m = MeshBuilder::new();
            prism(&mut m, &plan, -1.6, top, ta);
            let rot = Quat::from_rotation_x(-FRAC_PI_2);
            out.on(Surface::Ashlar).append(&m, rot, Vec3::ZERO);
            let cap = tri(0.04, nose + side * 0.04);
            let cap = if side < 0.0 {
                cap
            } else {
                [cap[1], cap[0], cap[2]]
            };
            let mut c = MeshBuilder::new();
            prism(&mut c, &cap, top, top + 0.1, ta);
            out.on(Surface::Ashlar).append(&c, rot, Vec3::ZERO);
        }
    }

    // The string course under the parapet, proud of the spandrel, on both faces.
    {
        let m = out.on(Surface::Ashlar);
        for (za, zb) in [(z0 - 0.06, z0), (z1, z1 + 0.06)] {
            m.cuboid(
                v(x0 - 0.05, deck - 0.24, za),
                v(x1 + 0.05, deck - 0.02, zb),
                ta,
            );
        }
    }
    // The carriageway and its kerbs.
    let kerb_w = 0.3;
    {
        let tk = tile(Surface::Kerb);
        let m = out.on(Surface::Kerb);
        for (za, zb) in [(z0 + 0.5, z0 + 0.5 + kerb_w), (z1 - 0.5 - kerb_w, z1 - 0.5)] {
            let mut x = x0;
            let mut i = 0;
            while x < x1 - 0.01 {
                let l = (0.7 + 0.5 * hash01(3, i)).min(x1 - x);
                let from = m.vertices.len();
                m.cuboid(
                    v(x + 0.003, deck, za),
                    v(x + l - 0.003, deck + 0.13, zb),
                    tk,
                );
                shift_uv(m, from, hash01(4, i), hash01(5, i));
                x += l;
                i += 1;
            }
        }
        out.on(Surface::Paving).quad(
            [
                v(x0, deck + 0.01, z1 - 0.5 - kerb_w),
                v(x1, deck + 0.01, z1 - 0.5 - kerb_w),
                v(x1, deck + 0.01, z0 + 0.5 + kerb_w),
                v(x0, deck + 0.01, z0 + 0.5 + kerb_w),
            ],
            tile(Surface::Paving),
        );
        // The deck under the kerbs and parapet feet.
        out.on(Surface::Ashlar).quad(
            [
                v(x0, deck + 0.005, z1),
                v(x1, deck + 0.005, z1),
                v(x1, deck + 0.005, z0),
                v(x0, deck + 0.005, z0),
            ],
            ta,
        );
    }
    // Parapets: 0.5 thick, 0.9 high, a bevelled coping, and a capped pier at each end.
    for (za, zb) in [(z0, z0 + 0.5), (z1 - 0.5, z1)] {
        {
            let m = out.on(Surface::Ashlar);
            m.cuboid(v(x0, deck + 0.0, za), v(x1, deck + 0.9, zb), ta);
        }
        // The coping: a profile across the wall (z) and up, extruded along x.
        let zc = 0.5 * (za + zb);
        let prof = [
            [-0.31, 0.0],
            [0.31, 0.0],
            [0.31, 0.06],
            [0.24, 0.12],
            [-0.24, 0.12],
            [-0.31, 0.06],
        ];
        let mut c = MeshBuilder::new();
        prism_along(&mut c, &prof, 0.0, total + 0.1, ta);
        // Local z runs along the bridge: rotate it onto +x.
        out.on(Surface::Ashlar).append(
            &c,
            Quat::from_rotation_y(FRAC_PI_2),
            v(x0 - 0.05, deck + 0.9, zc),
        );
        for x in [x0 - 0.1, x1 + 0.1] {
            let m = out.on(Surface::Ashlar);
            m.cuboid(
                v(x - 0.4, deck - 0.2, zc - 0.4),
                v(x + 0.4, deck + 1.25, zc + 0.4),
                ta,
            );
            // A pyramid cap.
            let (a, b) = (
                v(x - 0.45, deck + 1.25, zc - 0.45),
                v(x + 0.45, deck + 1.25, zc + 0.45),
            );
            let tip = v(x, deck + 1.6, zc);
            m.cuboid(v(a.x, a.y, a.z), v(b.x, a.y + 0.08, b.z), ta);
            let c4 = [
                v(a.x, a.y + 0.08, a.z),
                v(b.x, a.y + 0.08, a.z),
                v(b.x, a.y + 0.08, b.z),
                v(a.x, a.y + 0.08, b.z),
            ];
            for k in 0..4 {
                m.tri([c4[(k + 1) % 4], c4[k], tip], ta);
            }
        }
    }
    out
}

/// A stone arch over a lane of `span` metres, `depth` metres along the lane (z): a masonry wall
/// with voussoirs, a string course, a paved walk at [`structures::ARCH_DECK`] and a balustrade on
/// both edges. The walls reach [`structures::ARCH_HALF`] either side.
#[must_use]
pub fn arch(span: f32, depth: f32) -> Parts {
    let mut out = Parts::new();
    let ta = tile(Surface::Ashlar);
    let half = structures::ARCH_HALF;
    let deck = structures::ARCH_DECK;
    let r_in = span * 0.5;
    let spring = deck - 0.8 - RING - r_in;
    let a = Arch {
        cx: 0.0,
        floor: -0.3,
        spring,
        r_in,
    };
    arched_wall(
        &mut out,
        (-half, half),
        (-0.6, deck),
        (-depth * 0.5, depth * 0.5),
        &[a],
        11,
    );
    let m = out.on(Surface::Ashlar);
    // Projecting course under the walk, on both faces.
    for (za, zb) in [
        (-depth * 0.5 - 0.1, -depth * 0.5),
        (depth * 0.5, depth * 0.5 + 0.1),
    ] {
        m.cuboid(
            v(-half - 0.06, deck - 0.22, za),
            v(half + 0.06, deck - 0.02, zb),
            ta,
        );
    }
    // The walk: paving between the balustrades, and the stone deck under them.
    out.on(Surface::Paving).quad(
        [
            v(-half, deck + 0.01, depth * 0.5 - 0.2),
            v(half, deck + 0.01, depth * 0.5 - 0.2),
            v(half, deck + 0.01, -depth * 0.5 + 0.2),
            v(-half, deck + 0.01, -depth * 0.5 + 0.2),
        ],
        tile(Surface::Paving),
    );
    out.on(Surface::Ashlar).quad(
        [
            v(-half, deck + 0.005, depth * 0.5),
            v(half, deck + 0.005, depth * 0.5),
            v(half, deck + 0.005, -depth * 0.5),
            v(-half, deck + 0.005, -depth * 0.5),
        ],
        ta,
    );
    let s = out.on(Surface::Ashlar);
    for z in [-depth * 0.5 + 0.1, depth * 0.5 - 0.1] {
        balustrade(s, v(-half + 0.15, deck, z), v(half - 0.15, deck, z), ta);
    }
    out
}
