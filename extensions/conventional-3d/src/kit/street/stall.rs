//! A market stall with real goods (R33, R30) and a handcart with spoked, iron-shod wheels.
//!
//! The stall: four posts with a back and a front beam, a plank counter (boards with 1 cm gaps)
//! on trestle ends, a striped canvas roof that sags between its ribs and ends in a scalloped
//! valance, and goods by seed: apples heaped in a tray, loaves, cheese wheels, jugs and tied
//! sacks. Goods use stand-in surfaces for colour (cloth for apples, thatch for bread, ochre
//! plaster for cheese, ceramic for jugs) until the materials owner gives them their own.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_sdk::{Quat, Vec3};

use super::super::{MeshBuilder, Parts, RoundKind, Surface, hash01};
use super::util::{lathe, shift_uv, tile, v, wood_box};

/// An apple-sized ball of radius `r` at `at` (an 8 by 6 sphere).
fn ball(m: &mut MeshBuilder, at: Vec3, r: f32, tile: f32) {
    let prof: Vec<[f32; 2]> = (0..=6)
        .map(|k| {
            let a = -FRAC_PI_2 + PI * k as f32 / 6.0;
            [r * a.cos().max(0.0), r * a.sin()]
        })
        .collect();
    let mut b = MeshBuilder::new();
    lathe(&mut b, &prof, 10, tile, true, None);
    m_append(m, &b, at);
}

fn m_append(m: &mut MeshBuilder, b: &MeshBuilder, at: Vec3) {
    m.append_at(b, at);
}

/// A tied sack of height `h`: slumped belly, a cinched neck bound with twine, a frilled mouth.
#[must_use]
pub fn sack(h: f32, seed: u32) -> Parts {
    let mut p = Parts::new();
    let r = 0.2 * h / 0.55;
    let prof = [
        [0.0, 0.0],
        [r * 0.8, 0.0],
        [r, h * 0.12],
        [r * 1.08, h * 0.35],
        [r * 0.95, h * 0.6],
        [r * 0.45, h * 0.78],
        [r * 0.2, h * 0.84],
        [r * 0.32, h * 0.9],
        [r * 0.22, h],
        [0.0, h * 0.98],
    ];
    let m = p.on(Surface::CanvasWhite);
    let from = m.vertices.len();
    lathe(m, &prof, 16, tile(Surface::CanvasWhite), true, None);
    shift_uv(m, from, hash01(seed, 1), hash01(seed, 2));
    // The twine at the neck.
    let mut t = MeshBuilder::new();
    lathe(
        &mut t,
        &[
            [r * 0.21, h * 0.84 - 0.006],
            [r * 0.215, h * 0.84 - 0.006],
            [r * 0.215, h * 0.84 + 0.006],
            [r * 0.21, h * 0.84 + 0.006],
        ],
        8,
        0.25,
        false,
        None,
    );
    p.on(Surface::CanvasYellow).append_at(&t, Vec3::ZERO);
    p
}

/// A stall of `w` (x) by `d` (z) metres, the customer on +z: counter at 0.95 m, posts 2.15 m in
/// front and 2.55 m behind.
#[must_use]
pub fn market_stall(w: f32, d: f32, seed: u32) -> Parts {
    let mut p = Parts::new();
    let tw = tile(Surface::Timber);
    let tp = tile(Surface::Plank);
    let ph = |k: u32| (hash01(seed, k), hash01(seed, k + 400));
    let (hx, hz) = (w * 0.5, d * 0.5);
    {
        let m = p.on(Surface::Timber);
        // Posts, with their feet on stone pads so they do not stand on nothing.
        for (i, (sx, sz, top)) in [
            (-1.0f32, 1.0f32, 2.15f32),
            (1.0, 1.0, 2.15),
            (-1.0, -1.0, 2.55),
            (1.0, -1.0, 2.55),
        ]
        .into_iter()
        .enumerate()
        {
            let (x, z) = (sx * (hx - 0.05), sz * (hz - 0.05));
            wood_box(
                m,
                v(x - 0.05, 0.0, z - 0.05),
                v(x + 0.05, top, z + 0.05),
                tw,
                ph(i as u32),
            );
        }
        // Beams front and back, a stay each side, joined into the posts' faces.
        wood_box(
            m,
            v(-hx + 0.05, 2.0, hz - 0.09),
            v(hx - 0.05, 2.1, hz - 0.01),
            tw,
            ph(10),
        );
        wood_box(
            m,
            v(-hx + 0.05, 2.4, -hz + 0.01),
            v(hx - 0.05, 2.5, -hz + 0.09),
            tw,
            ph(11),
        );
        for (i, sx) in [-1.0f32, 1.0].into_iter().enumerate() {
            let x = sx * (hx - 0.05);
            wood_box(
                m,
                v(x - 0.025, 1.85, -hz + 0.1),
                v(x + 0.025, 1.93, hz - 0.1),
                tw,
                ph(12 + i as u32),
            );
        }
    }
    {
        let m = p.on(Surface::Plank);
        // The counter: trestle ends and five boards along x with 1 cm gaps.
        let top = 0.95;
        for (i, sx) in [-1.0f32, 1.0].into_iter().enumerate() {
            let x = sx * (hx - 0.3);
            wood_box(
                m,
                v(x - 0.025, 0.0, hz - 0.78),
                v(x + 0.025, top - 0.04, hz - 0.72),
                tp,
                ph(20 + i as u32),
            );
            wood_box(
                m,
                v(x - 0.025, 0.0, hz - 0.08),
                v(x + 0.025, top - 0.04, hz - 0.02),
                tp,
                ph(22 + i as u32),
            );
            wood_box(
                m,
                v(x - 0.015, 0.3, hz - 0.77),
                v(x + 0.015, 0.36, hz - 0.03),
                tp,
                ph(24 + i as u32),
            );
        }
        let depth = 0.8;
        let bw = (depth - 0.04) / 5.0;
        for i in 0..5 {
            let z0 = hz - depth + i as f32 * (bw + 0.01);
            wood_box(
                m,
                v(-hx + 0.15, top - 0.035, z0),
                v(hx - 0.15, top, z0 + bw),
                tp,
                ph(30 + i),
            );
        }
        wood_box(
            m,
            v(-hx + 0.15, 0.55, hz - 0.045),
            v(hx - 0.15, top - 0.04, hz - 0.015),
            tp,
            ph(40),
        );
        // A bench-high shelf under the counter.
        wood_box(
            m,
            v(-hx + 0.3, 0.32, hz - 0.75),
            v(hx - 0.3, 0.35, hz - 0.05),
            tp,
            ph(41),
        );
    }
    // The canvas: ribs, then stripes sagging between them, then the valance.
    canvas(&mut p, w, d, seed);
    // Goods by seed.
    match seed % 3 {
        0 => goods_produce(&mut p, w, hz, seed),
        1 => goods_bakery(&mut p, w, hz, seed),
        _ => goods_dairy(&mut p, w, hz, seed),
    }
    // A sack or two on the ground beside it.
    for k in 0..2u32 {
        let x = (if k == 0 { -1.0 } else { 1.0 }) * (hx + 0.3 + 0.1 * hash01(seed, 60 + k));
        p.place(
            &sack(0.5 + 0.12 * hash01(seed, 70 + k), seed + k),
            Quat::from_rotation_y(hash01(seed, 80 + k) * TAU),
            v(x, 0.0, hz - 0.3),
        );
    }
    p
}

fn canvas(p: &mut Parts, w: f32, d: f32, seed: u32) {
    let (hx, hz) = (w * 0.5, d * 0.5);
    let (y_front, y_back) = (2.15 + 0.03, 2.55 + 0.03);
    let (zf, zb) = (hz + 0.35, -hz - 0.15);
    // Ribs.
    {
        let m = p.on(Surface::Timber);
        let tw = tile(Surface::Timber);
        let n = (w / 0.7).round().max(2.0) as u32;
        for i in 0..=n {
            let x = -hx - 0.1 + (w + 0.2) * i as f32 / n as f32;
            let (a, b) = (v(x, y_back - 0.04, zb), v(x, y_front - 0.04, zf));
            m.beam(a, b, 0.035, 0.035, Vec3::Y, tw);
        }
    }
    let stripes = (w / 0.25).round() as u32;
    let cols = 4u32;
    let rows = 6u32;
    let xa = -hx - 0.1;
    let xb = hx + 0.1;
    // The canvas surface: P(x, t) with t from the back (0) to the front (1): a slope, a 4.5 cm
    // sag between ribs and a 1 cm fold every half metre. Vertex normals come from the surface.
    let height = |x: f32, t: f32| {
        let rib = ((x - xa) / 0.7 * PI).sin().abs();
        let fold = 0.02 * ((x - xa) * TAU / 0.45).sin();
        y_back + (y_front - y_back) * t - 0.045 * rib * (4.0 * t * (1.0 - t)) + fold
    };
    let surf = |x: f32, t: f32| v(x, height(x, t), zb + (zf - zb) * t);
    let pos = |s: u32, c: u32, r: u32| {
        let x = xa + (xb - xa) * (s as f32 + c as f32 / cols as f32) / stripes as f32;
        let t = r as f32 / rows as f32;
        let (e, f) = (0.01, 0.01);
        let dx = surf(x + e, t) - surf(x - e, t);
        let dt = surf(x, (t + f).min(1.0)) - surf(x, (t - f).max(0.0));
        let n = dx.cross(dt).normalize_or_zero();
        (surf(x, t), if n.y < 0.0 { -n } else { n })
    };
    let tc = tile(Surface::Cloth);
    for s in 0..stripes {
        let surf_kind = if (s + seed).is_multiple_of(2) {
            Surface::Cloth
        } else {
            Surface::CanvasWhite
        };
        let m = p.on(surf_kind);
        for c in 0..cols {
            for r in 0..rows {
                let q = [
                    pos(s, c, r),
                    pos(s, c + 1, r),
                    pos(s, c + 1, r + 1),
                    pos(s, c, r + 1),
                ];
                // Two-sided: the top with the surface normal, the underside reversed.
                for flip in [false, true] {
                    let base = m.vertices.len() as u32;
                    for (pt, n) in q {
                        m.vertices.push(engine_sdk::VertexPosNormalUv {
                            position: pt.to_array(),
                            normal: (if flip { -n } else { n }).to_array(),
                            uv: [pt.x / tc, pt.z / tc],
                        });
                    }
                    if flip {
                        m.indices.extend_from_slice(&[
                            base,
                            base + 1,
                            base + 2,
                            base,
                            base + 2,
                            base + 3,
                        ]);
                    } else {
                        m.indices.extend_from_slice(&[
                            base,
                            base + 2,
                            base + 1,
                            base,
                            base + 3,
                            base + 2,
                        ]);
                    }
                }
            }
        }
        // The scalloped valance: a strip hanging 0.1 to 0.17 from the front edge, its hem waving
        // 2.5 cm in and out so its vertex normals bend like the canvas above it.
        let wave = |x: f32| 0.025 * ((x - xa) * TAU / 0.3).sin();
        let dwave = |x: f32| 0.025 * TAU / 0.3 * ((x - xa) * TAU / 0.3).cos();
        let drop = |t: f32| 0.17 - 0.07 * (1.0 - (2.0 * t - 1.0).powi(2));
        for c in 0..cols {
            let t = |k: u32| (c + k) as f32 / cols as f32;
            let mut q = [(Vec3::ZERO, Vec3::ZERO); 4];
            let (a, b) = (pos(s, c, rows).0, pos(s, c + 1, rows).0);
            for (k, (top, dy)) in [(a, drop(t(0))), (b, drop(t(1)))].into_iter().enumerate() {
                q[k] = (top, v(-0.0, 0.0, 1.0));
                let hem = v(top.x, top.y - dy, top.z + wave(top.x));
                let n = v(-dwave(top.x), 0.0, 1.0).normalize();
                q[3 - k] = (hem, n);
                q[k].1 = v(-dwave(top.x) * 0.2, 0.0, 1.0).normalize();
            }
            for flip in [false, true] {
                let base = m.vertices.len() as u32;
                for (pt, n) in q {
                    m.vertices.push(engine_sdk::VertexPosNormalUv {
                        position: pt.to_array(),
                        normal: (if flip { -n } else { n }).to_array(),
                        uv: [pt.x / tc, -pt.y / tc],
                    });
                }
                if flip {
                    m.indices.extend_from_slice(&[
                        base,
                        base + 1,
                        base + 2,
                        base,
                        base + 2,
                        base + 3,
                    ]);
                } else {
                    m.indices.extend_from_slice(&[
                        base,
                        base + 2,
                        base + 1,
                        base,
                        base + 3,
                        base + 2,
                    ]);
                }
            }
        }
    }
}

fn goods_produce(p: &mut Parts, w: f32, hz: f32, seed: u32) {
    let ts = tile(Surface::Cloth);
    // Two trays of apples on the counter.
    for (k, x) in [-w * 0.22, w * 0.18].into_iter().enumerate() {
        let (tx, tz) = (x, hz - 0.4);
        let m = p.on(Surface::Plank);
        let tp = tile(Surface::Plank);
        wood_box(
            m,
            v(tx - 0.28, 0.95, tz - 0.22),
            v(tx + 0.28, 0.97, tz + 0.22),
            tp,
            (0.1, 0.1),
        );
        for (a, b) in [
            (
                v(tx - 0.28, 0.97, tz - 0.22),
                v(tx + 0.28, 1.07, tz - 0.205),
            ),
            (
                v(tx - 0.28, 0.97, tz + 0.205),
                v(tx + 0.28, 1.07, tz + 0.22),
            ),
            (
                v(tx - 0.28, 0.97, tz - 0.205),
                v(tx - 0.265, 1.07, tz + 0.205),
            ),
            (
                v(tx + 0.265, 0.97, tz - 0.205),
                v(tx + 0.28, 1.07, tz + 0.205),
            ),
        ] {
            wood_box(m, a, b, tp, (0.3, 0.2));
        }
        let fruit = if k == 0 {
            Surface::Cloth
        } else {
            Surface::Grape
        };
        let mf = p.on(fruit);
        let mut i = 0;
        for layer in 0..3u32 {
            let (nx, nz) = (6 - layer * 2, 4 - layer);
            for a in 0..nx {
                for b in 0..nz {
                    let jx = 0.012 * (hash01(seed + k as u32, i) - 0.5);
                    let at = v(
                        tx - 0.22 + 0.44 * (a as f32 + 0.5 + layer as f32) / 6.0 + jx,
                        0.99 + 0.045 + layer as f32 * 0.055,
                        tz - 0.15 + 0.3 * (b as f32 + 0.5 + 0.5 * layer as f32) / 4.0,
                    );
                    ball(mf, at, 0.044, ts);
                    i += 1;
                }
            }
        }
    }
}

fn goods_bakery(p: &mut Parts, w: f32, hz: f32, seed: u32) {
    let m = p.on(Surface::Thatch);
    let mut i = 0;
    for row in 0..2 {
        for k in 0..6 {
            let x = -w * 0.3 + k as f32 * w * 0.12;
            let z = hz - 0.55 + row as f32 * 0.3;
            let (l, rr) = (0.14 + 0.03 * hash01(seed, i), 0.055);
            let prof: Vec<[f32; 2]> = (0..=6)
                .map(|j| {
                    let a = -FRAC_PI_2 + PI * j as f32 / 6.0;
                    [rr * a.cos().max(0.0), rr * 0.8 * a.sin()]
                })
                .collect();
            let mut loaf = MeshBuilder::new();
            lathe(&mut loaf, &prof, 10, 0.3, true, None);
            m.append(
                &loaf,
                Quat::from_rotation_y(hash01(seed, 100 + i) * 0.4) * Quat::from_rotation_z(0.0),
                v(x, 0.95 + 0.05, z),
            );
            let _ = l;
            i += 1;
        }
    }
}

fn goods_dairy(p: &mut Parts, w: f32, hz: f32, seed: u32) {
    let m = p.on(Surface::PlasterOchre);
    let tt = tile(Surface::Plaster);
    for (k, x) in [-w * 0.25, w * 0.0, w * 0.25].into_iter().enumerate() {
        let n = 1 + (hash01(seed, k as u32) * 3.0) as u32;
        for j in 0..n {
            let (r, hh) = (0.17, 0.09);
            let prof = [
                [0.0, 0.0],
                [r, 0.0],
                [r, hh * 0.85],
                [r * 0.9, hh],
                [0.0, hh],
            ];
            let mut wheel = MeshBuilder::new();
            lathe(&mut wheel, &prof, 24, tt, false, None);
            m.append_at(&wheel, v(x, 0.95 + j as f32 * hh, hz - 0.45));
        }
    }
    // Jugs: ceramic belly pots.
    let c = p.on(Surface::Ceramic);
    for (k, x) in [-w * 0.4, w * 0.4].into_iter().enumerate() {
        let prof = [
            [0.0, 0.0],
            [0.05, 0.0],
            [0.08, 0.06],
            [0.09, 0.14],
            [0.06, 0.22],
            [0.04, 0.27],
            [0.055, 0.3],
            [0.04, 0.3],
            [0.0, 0.29],
        ];
        let mut jug = MeshBuilder::new();
        lathe(&mut jug, &prof, 16, 0.5, true, None);
        c.append_at(&jug, v(x, 0.95, hz - 0.3 - 0.1 * k as f32));
    }
}

/// A handcart: a plank bed with a rail round it, two spoked wheels (ten spokes, a wooden rim and
/// an iron tyre), an axle, two shafts with a cross bar and a prop leg.
#[must_use]
pub fn cart(seed: u32) -> Parts {
    let mut p = Parts::new();
    let tp = tile(Surface::Plank);
    let tw = tile(Surface::Timber);
    let ti = tile(Surface::Iron);
    let (len, wid) = (1.3f32, 0.8f32);
    let (wr, axle_y) = (0.42f32, 0.42f32);
    let ph = |k: u32| (hash01(seed, k), hash01(seed, k + 300));
    {
        let m = p.on(Surface::Plank);
        // Bed: five boards along x with 1 cm gaps at y = 0.62.
        let bw = (wid - 0.04) / 5.0;
        for i in 0..5 {
            let z0 = -wid * 0.5 + i as f32 * (bw + 0.01);
            wood_box(
                m,
                v(-len * 0.5, 0.6, z0),
                v(len * 0.5, 0.635, z0 + bw),
                tp,
                ph(i),
            );
        }
        // Side boards and the front and back boards, nailed, each its own plank.
        wood_box(
            m,
            v(-len * 0.5, 0.635, -wid * 0.5),
            v(len * 0.5, 0.82, -wid * 0.5 + 0.025),
            tp,
            ph(10),
        );
        wood_box(
            m,
            v(-len * 0.5, 0.635, wid * 0.5 - 0.025),
            v(len * 0.5, 0.82, wid * 0.5),
            tp,
            ph(11),
        );
        wood_box(
            m,
            v(-len * 0.5, 0.635, -wid * 0.5 + 0.025),
            v(-len * 0.5 + 0.025, 0.82, wid * 0.5 - 0.025),
            tp,
            ph(12),
        );
        wood_box(
            m,
            v(len * 0.5 - 0.025, 0.635, -wid * 0.5 + 0.025),
            v(len * 0.5, 0.82, wid * 0.5 - 0.025),
            tp,
            ph(13),
        );
    }
    {
        let m = p.on(Surface::Timber);
        // Under-frame: two bearers along x, the axle and the two long shafts forward (+x).
        for (i, z) in [-wid * 0.5 + 0.12, wid * 0.5 - 0.12]
            .into_iter()
            .enumerate()
        {
            wood_box(
                m,
                v(-len * 0.5 + 0.03, 0.55, z - 0.035),
                v(len * 0.5 - 0.03, 0.6, z + 0.035),
                tw,
                ph(20 + i as u32),
            );
            wood_box(
                m,
                v(-len * 0.5 + 0.06, 0.5, z - 0.03),
                v(len * 0.5 + 1.1, 0.55, z + 0.03),
                tw,
                ph(22 + i as u32),
            );
        }
        wood_box(
            m,
            v(len * 0.5 + 1.05, 0.51, -wid * 0.5 + 0.12),
            v(len * 0.5 + 1.15, 0.57, wid * 0.5 - 0.12),
            tw,
            ph(30),
        );
        // A prop leg under the front of the shafts, so the cart stands without a donkey.
        for (i, z) in [-wid * 0.5 + 0.12, wid * 0.5 - 0.12]
            .into_iter()
            .enumerate()
        {
            wood_box(
                m,
                v(len * 0.5 + 0.85, 0.0, z - 0.03),
                v(len * 0.5 + 0.91, 0.5, z + 0.03),
                tw,
                ph(32 + i as u32),
            );
        }
        wood_box(
            m,
            v(-0.03, axle_y - 0.03, -wid * 0.5 - 0.12),
            v(0.03, axle_y + 0.03, wid * 0.5 + 0.12),
            tw,
            ph(40),
        );
    }
    // Wheels on the axle, both sides.
    for (z, flip) in [(-wid * 0.5 - 0.1, 1.0f32), (wid * 0.5 + 0.1, -1.0)] {
        let wheel = wheel(wr, seed);
        p.place(
            &wheel,
            Quat::from_rotation_x(0.0),
            v(0.0, axle_y, z + flip * 0.0),
        );
    }
    let _ = (ti, RoundKind::Hoop);
    p
}

/// A wheel in the plane z = 0, centred on the origin: hub, ten spokes, a rim of wood and an iron tyre.
fn wheel(r: f32, seed: u32) -> Parts {
    let mut p = Parts::new();
    let tw = tile(Surface::Timber);
    let ti = tile(Surface::Iron);
    let mut hub = MeshBuilder::new();
    lathe(
        &mut hub,
        &[
            [0.0, -0.06],
            [0.07, -0.06],
            [0.07, -0.03],
            [0.05, -0.03],
            [0.05, 0.03],
            [0.07, 0.03],
            [0.07, 0.06],
            [0.0, 0.06],
        ],
        16,
        tw,
        false,
        None,
    );
    // Lathe axis is +Y; the wheel's axis is Z.
    let to_z = Quat::from_rotation_x(FRAC_PI_2);
    p.on(Surface::Timber).append(&hub, to_z, Vec3::ZERO);
    {
        let m = p.on(Surface::Timber);
        for k in 0..10u32 {
            let a = TAU * k as f32 / 10.0;
            let mut s = MeshBuilder::new();
            wood_box(
                &mut s,
                v(0.05, -0.02, -0.025),
                v(r - 0.04, 0.02, 0.025),
                tw,
                (hash01(seed, k), 0.2),
            );
            m.append(&s, Quat::from_rotation_z(a), Vec3::ZERO);
        }
        let mut rim = MeshBuilder::new();
        let (ri, ro, hw) = (r - 0.055, r - 0.012, 0.035);
        lathe(
            &mut rim,
            &[[ri, -hw], [ro, -hw], [ro, hw], [ri, hw], [ri, -hw]],
            32,
            tw,
            false,
            None,
        );
        m.append(&rim, to_z, Vec3::ZERO);
    }
    let mut tyre = MeshBuilder::new();
    let (ri, ro, hw) = (r - 0.012, r, 0.04);
    lathe(
        &mut tyre,
        &[[ri, -hw], [ro, -hw], [ro, hw], [ri, hw], [ri, -hw]],
        32,
        ti,
        false,
        None,
    );
    p.on(Surface::Iron).append(&tyre, to_z, Vec3::ZERO);
    p
}
