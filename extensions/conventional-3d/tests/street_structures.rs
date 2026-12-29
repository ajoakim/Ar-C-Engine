//! WP5 (street structures and props): CPU tests of the builders through the public API, and the
//! close-up renderer that makes the pictures of `docs/village-redesign/img/wp5/`.
//!
//! The renderer is a small CPU rasteriser (z-buffer, one sun and a fill light, 2x2 supersampling,
//! back faces in magenta). Unlike a flat-colour view it samples WP1's baked albedo maps through the
//! mesh UVs, so a stretched grain or a wrong-axis UV shows. Run it with
//! `cargo test -p conventional-3d --test street_structures -- --ignored render_wp5 --nocapture`.

use std::collections::HashMap;
use std::path::PathBuf;

use conventional_3d::kit::audit::{registry, run, subjects};
use conventional_3d::kit::street;
use conventional_3d::kit::{Parts, Surface};
use conventional_3d::texgen::street as tex;
use engine_sdk::Vec3;

#[test]
fn the_wp5_rules_and_subjects_are_registered_and_clean() {
    let findings = run(&subjects(), &registry());
    assert!(
        findings.is_empty(),
        "{} findings:\n{}",
        findings.len(),
        findings
            .iter()
            .take(2000)
            .map(|(who, f)| format!("{who}: {} {}", f.rule, f.what))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let names: Vec<_> = subjects().into_iter().map(|s| s.name).collect();
    for n in street::SUBJECT_NAMES {
        assert!(names.iter().any(|x| x.starts_with(n)), "no subject {n}");
    }
}

// ---------------------------------------------------------------------------------------------
// The close-up renderer.

struct Tex {
    rgb: Vec<[f32; 3]>,
    side: usize,
}

fn tex_of(m: &conventional_3d::texgen::MaterialMaps) -> Tex {
    let side = m.albedo.width as usize;
    let rgb = m
        .albedo
        .rgba8
        .chunks(4)
        .map(|p| [0, 1, 2].map(|k| (p[k] as f32 / 255.0).powf(2.2)))
        .collect();
    Tex { rgb, side }
}

fn textures() -> HashMap<Surface, Tex> {
    let mut t = HashMap::new();
    let plank = std::sync::Arc::new(tex_of(&tex::plank_boards(512, 6, None)));
    let beam = tex_of(&tex::beam_timber(512, 5));
    let ash = tex_of(&tex::ashlar_courses(1024, 7));
    let quoin = tex_of(&tex::quoin(512, 3));
    let cob = tex_of(&tex::cobble_setts(1024, 1, false));
    let iron = tex_of(&tex::painted_iron(256, 10));
    let cl = |x: &Tex| Tex {
        rgb: x.rgb.clone(),
        side: x.side,
    };
    t.insert(
        Surface::Plank,
        Tex {
            rgb: plank.rgb.clone(),
            side: plank.side,
        },
    );
    t.insert(Surface::Timber, cl(&beam));
    t.insert(Surface::TimberRed, cl(&beam));
    t.insert(Surface::Ashlar, cl(&ash));
    t.insert(Surface::Stone, cl(&ash));
    t.insert(Surface::CastleStone, cl(&ash));
    t.insert(Surface::Kerb, cl(&ash));
    t.insert(Surface::Quoin, cl(&quoin));
    t.insert(Surface::Course, cl(&quoin));
    t.insert(Surface::Paving, cl(&cob));
    t.insert(Surface::Gutter, cl(&cob));
    t.insert(Surface::PaintedIron, cl(&iron));
    t.insert(Surface::Iron, iron);
    t
}

fn albedo(s: Surface) -> [f32; 3] {
    match s {
        Surface::Thatch => [0.55, 0.42, 0.18],
        Surface::CanvasYellow => [0.55, 0.42, 0.2],
        Surface::CanvasWhite => [0.6, 0.57, 0.5],
        Surface::CanvasBlue => [0.1, 0.22, 0.5],
        Surface::Cloth => [0.5, 0.1, 0.08],
        Surface::Bark => [0.22, 0.15, 0.09],
        Surface::Soot => [0.02, 0.02, 0.02],
        Surface::Glass => [0.02, 0.05, 0.07],
        Surface::Moss => [0.12, 0.2, 0.06],
        Surface::Slate => [0.17, 0.18, 0.2],
        Surface::Tile => [0.38, 0.17, 0.1],
        Surface::Plaster => [0.62, 0.56, 0.45],
        Surface::PlasterOchre => [0.65, 0.5, 0.2],
        Surface::Ceramic => [0.5, 0.25, 0.12],
        Surface::Flower => [0.6, 0.3, 0.35],
        Surface::Grape => [0.2, 0.05, 0.12],
        Surface::LeafHedge | Surface::Leaf => [0.1, 0.22, 0.06],
        Surface::Brass => [0.5, 0.38, 0.12],
        Surface::Fire => [20.0, 12.0, 4.0],
        _ => [0.5, 0.5, 0.5],
    }
}

/// An item to draw: the parts moved by `at`.
struct Item<'a>(&'a Parts, Vec3);

struct Shot {
    eye: Vec3,
    target: Vec3,
    fov: f32,
    size: (usize, usize),
}

type ShotList = Vec<(String, Vec<(Parts, Vec3)>, Shot)>;

fn render(items: &[Item], shot: &Shot, texs: &HashMap<Surface, Tex>) -> (Vec<u8>, usize, usize) {
    const SS: usize = 2;
    let (w, h) = (shot.size.0 * SS, shot.size.1 * SS);
    let mut col = vec![[0.0f32; 3]; w * h];
    let mut depth = vec![f32::MAX; w * h];
    for (i, c) in col.iter_mut().enumerate() {
        let t = (i / w) as f32 / h as f32;
        *c = [0.55 - 0.2 * t, 0.62 - 0.15 * t, 0.72 - 0.1 * t];
    }
    let f = (shot.target - shot.eye).normalize();
    let r = f.cross(Vec3::Y).normalize();
    let u = r.cross(f);
    let th = (shot.fov.to_radians() * 0.5).tan();
    let asp = w as f32 / h as f32;
    let sun = Vec3::new(0.45, 0.75, 0.5).normalize();
    for Item(parts, at) in items {
        for (surface, m) in &parts.0 {
            let base = albedo(*surface);
            let tx = texs.get(surface);
            let cam = |p: Vec3| {
                let d = p + *at - shot.eye;
                Vec3::new(d.dot(r), d.dot(u), d.dot(f))
            };
            for t in m.indices.as_chunks::<3>().0 {
                let vs = t.map(|i| &m.vertices[i as usize]);
                let ps = vs.map(|v| Vec3::from(v.position));
                let gn = (ps[1] - ps[0]).cross(ps[2] - ps[0]);
                let front = gn.dot(shot.eye - (ps[0] + *at)) > 0.0;
                let mut poly: Vec<(Vec3, Vec3, [f32; 2])> = (0..3)
                    .map(|k| (cam(ps[k]), Vec3::from(vs[k].normal), vs[k].uv))
                    .collect();
                let near = 0.05;
                let mut clipped = Vec::new();
                for k in 0..poly.len() {
                    let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                    let (ia, ib) = (a.0.z >= near, b.0.z >= near);
                    if ia {
                        clipped.push(a);
                    }
                    if ia != ib {
                        let t = (near - a.0.z) / (b.0.z - a.0.z);
                        clipped.push((
                            a.0 + (b.0 - a.0) * t,
                            a.1 + (b.1 - a.1) * t,
                            [
                                a.2[0] + (b.2[0] - a.2[0]) * t,
                                a.2[1] + (b.2[1] - a.2[1]) * t,
                            ],
                        ));
                    }
                }
                poly = clipped;
                for fan in 1..poly.len().saturating_sub(1) {
                    let tri = [poly[0], poly[fan], poly[fan + 1]];
                    let cs = tri.map(|q| q.0);
                    let sc = cs.map(|c| {
                        [
                            (0.5 + 0.5 * c.x / (c.z * th * asp)) * w as f32,
                            (0.5 - 0.5 * c.y / (c.z * th)) * h as f32,
                        ]
                    });
                    let area = (sc[1][0] - sc[0][0]) * (sc[2][1] - sc[0][1])
                        - (sc[2][0] - sc[0][0]) * (sc[1][1] - sc[0][1]);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    let lo = |k: usize| sc.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
                    let hi = |k: usize| sc.iter().map(|p| p[k]).fold(f32::MIN, f32::max);
                    let x0 = lo(0).floor().max(0.0) as usize;
                    let x1 = (hi(0).ceil() as i64).clamp(0, w as i64 - 1) as usize;
                    let y0 = lo(1).floor().max(0.0) as usize;
                    let y1 = (hi(1).ceil() as i64).clamp(0, h as i64 - 1) as usize;
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                            let e = |a: [f32; 2], b: [f32; 2]| {
                                ((b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])) / area
                            };
                            let l = [e(sc[1], sc[2]), e(sc[2], sc[0]), e(sc[0], sc[1])];
                            if l.iter().any(|v| *v < 0.0) {
                                continue;
                            }
                            let wi = [1.0 / cs[0].z, 1.0 / cs[1].z, 1.0 / cs[2].z];
                            let den: f32 = (0..3).map(|k| l[k] * wi[k]).sum();
                            let z = 1.0 / den;
                            if z >= depth[y * w + x] {
                                continue;
                            }
                            depth[y * w + x] = z;
                            let b = [l[0] * wi[0] * z, l[1] * wi[1] * z, l[2] * wi[2] * z];
                            let n = (0..3)
                                .map(|k| tri[k].1 * b[k])
                                .sum::<Vec3>()
                                .normalize_or_zero();
                            let n = if front { n } else { -n };
                            let mut a = base;
                            if let Some(tx) = tx {
                                let uv = [
                                    (0..3).map(|k| tri[k].2[0] * b[k]).sum::<f32>(),
                                    (0..3).map(|k| tri[k].2[1] * b[k]).sum::<f32>(),
                                ];
                                let s = tx.side as f32;
                                let ix = ((uv[0].rem_euclid(1.0) * s) as usize).min(tx.side - 1);
                                let iy = ((uv[1].rem_euclid(1.0) * s) as usize).min(tx.side - 1);
                                a = tx.rgb[iy * tx.side + ix];
                            }
                            let lit = 0.22
                                + 0.15 * (n.y * 0.5 + 0.5)
                                + 0.75 * n.dot(sun).max(0.0)
                                + 0.25 * n.dot(-f).max(0.0);
                            col[y * w + x] = if front {
                                a.map(|c| c * lit)
                            } else {
                                [1.0, 0.0, 1.0]
                            };
                        }
                    }
                }
            }
        }
    }
    let (ow, oh) = shot.size;
    let mut out = vec![0u8; ow * oh * 3];
    for y in 0..oh {
        for x in 0..ow {
            for k in 0..3 {
                let mut s = 0.0;
                for dy in 0..SS {
                    for dx in 0..SS {
                        s += col[(y * SS + dy) * w + x * SS + dx][k].min(1.0);
                    }
                }
                out[(y * ow + x) * 3 + k] =
                    ((s / (SS * SS) as f32).powf(1.0 / 2.2) * 255.0).round() as u8;
            }
        }
    }
    (out, ow, oh)
}

fn write_png(path: &std::path::Path, img: (Vec<u8>, usize, usize)) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.1 as u32, img.2 as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&img.0)
        .unwrap();
}

fn out_dir() -> PathBuf {
    std::env::var_os("WP5_OUT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/village-redesign/img/wp5"),
        PathBuf::from,
    )
}

/// Cobbles under everything: a 12 x 12 m slab at y = 0.
fn ground() -> Parts {
    let mut p = Parts::new();
    p.on(Surface::Paving)
        .cuboid(Vec3::new(-8.0, -0.3, -8.0), Vec3::new(8.0, 0.0, 8.0), 2.56);
    p
}

#[test]
#[ignore = "writes pictures; run on demand"]
fn render_wp5_closeups() {
    let only = std::env::var("WP5_ONLY").unwrap_or_default();
    let dir = out_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let v = Vec3::new;
    let g = ground();
    let mut shots: ShotList = Vec::new();
    let mut add =
        |name: &str, mut parts: Vec<(Parts, Vec3)>, eye: Vec3, target: Vec3, fov: f32, size| {
            if !only.is_empty() && !only.split(',').any(|o| name.starts_with(o)) {
                return;
            }
            if !["bridge", "arch", "kerb"]
                .iter()
                .any(|n| name.starts_with(n))
            {
                parts.push((g.clone(), Vec3::ZERO));
            }
            shots.push((
                name.into(),
                parts,
                Shot {
                    eye,
                    target,
                    fov,
                    size,
                },
            ));
        };
    let big = (1280, 720);
    let sq = (900, 900);

    // Props at 0.5 and 1 m.
    let barrel = street::barrel(3);
    add(
        "barrel_05m",
        vec![(barrel.clone(), Vec3::ZERO)],
        v(0.45, 1.0, 0.75),
        v(0.0, 0.5, 0.0),
        60.0,
        sq,
    );
    add(
        "barrel_1m",
        vec![(barrel, Vec3::ZERO)],
        v(0.9, 1.5, 1.4),
        v(0.0, 0.45, 0.0),
        60.0,
        big,
    );
    let cr = street::crate_box(2);
    add(
        "crate_05m",
        vec![(cr, Vec3::ZERO)],
        v(0.55, 0.9, 0.7),
        v(0.0, 0.3, 0.0),
        60.0,
        sq,
    );
    let fw = street::firewood(1);
    add(
        "firewood_1m",
        vec![(fw, Vec3::ZERO)],
        v(0.6, 1.2, 1.5),
        v(0.0, 0.45, 0.0),
        60.0,
        big,
    );
    let bn = street::bench(1);
    add(
        "bench_1m",
        vec![(bn, Vec3::ZERO)],
        v(0.9, 1.3, 1.5),
        v(0.0, 0.35, 0.0),
        60.0,
        big,
    );
    let hay = street::hay_bale(4);
    add(
        "hay_05m",
        vec![(hay.clone(), v(0.0, 0.0, 0.0))],
        v(0.5, 0.9, 0.9),
        v(0.0, 0.25, 0.0),
        60.0,
        big,
    );
    add(
        "hay_1m",
        vec![(hay, v(0.0, 0.0, 0.0))],
        v(0.9, 1.5, 1.6),
        v(0.0, 0.25, 0.0),
        60.0,
        big,
    );

    let f = street::fountain(2.2);
    add(
        "fountain_far",
        vec![(f.clone(), Vec3::ZERO)],
        v(0.0, 1.7, 7.5),
        v(0.0, 1.2, 0.0),
        60.0,
        big,
    );
    add(
        "fountain_basin_05m",
        vec![(f.clone(), Vec3::ZERO)],
        v(2.1, 1.2, 3.6),
        v(0.0, 0.8, 2.3),
        60.0,
        big,
    );
    add(
        "fountain_spout_1m",
        vec![(f, Vec3::ZERO)],
        v(1.4, 1.8, 2.9),
        v(0.9, 2.4, 0.2),
        60.0,
        big,
    );

    // Stairs.
    let st = street::stairs(1.5, 1.6);
    add(
        "stairs_05m",
        vec![(st.clone(), Vec3::ZERO)],
        v(-0.6, 1.0, 0.9),
        v(0.6, 0.3, 0.0),
        65.0,
        big,
    );
    add(
        "stairs_street",
        vec![(st, Vec3::ZERO)],
        v(-2.5, 1.7, 1.2),
        v(1.5, 0.8, 0.0),
        65.0,
        big,
    );

    // The bridge over a river at y = 0 with its bed at -1.6: water and a bank.
    let mut river = Parts::new();
    river
        .on(Surface::Glass)
        .cuboid(v(-20.0, -0.3, -12.0), v(20.0, 0.0, 12.0), 2.0);
    river
        .on(Surface::Paving)
        .cuboid(v(-20.0, -0.5, 6.0), v(20.0, 3.0, 12.0), 2.56);
    river
        .on(Surface::Paving)
        .cuboid(v(-20.0, -0.5, -12.0), v(20.0, 3.0, -6.0), 2.56);
    let br = street::bridge(3, 6.0, 6.0, 3.12);
    add(
        "bridge_deck",
        vec![(br.clone(), Vec3::ZERO), (river.clone(), Vec3::ZERO)],
        v(-8.0, 4.8, 0.7),
        v(2.0, 3.3, 0.0),
        65.0,
        big,
    );
    add(
        "bridge_bank_5m",
        vec![(br.clone(), Vec3::ZERO), (river.clone(), Vec3::ZERO)],
        v(2.0, 4.6, 8.5),
        v(0.0, 1.6, 0.0),
        60.0,
        big,
    );
    add(
        "bridge_soffit_2m",
        vec![(br, Vec3::ZERO), (river, Vec3::ZERO)],
        v(0.0, 0.25, 1.0),
        v(0.0, 2.2, -1.0),
        85.0,
        big,
    );
    let ar = street::arch(3.8, 5.0);
    let mut lane = Parts::new();
    lane.on(Surface::Paving)
        .cuboid(v(-8.0, -0.3, -8.0), v(8.0, 0.0, 8.0), 2.56);
    add(
        "arch_street",
        vec![(ar.clone(), Vec3::ZERO), (lane, Vec3::ZERO)],
        v(2.0, 1.7, 7.0),
        v(0.0, 2.2, 0.0),
        65.0,
        big,
    );
    add(
        "arch_soffit",
        vec![(ar, Vec3::ZERO)],
        v(0.0, 1.7, -3.2),
        v(0.0, 3.0, 0.5),
        80.0,
        big,
    );

    // Stall, cart, sack.
    for (name, seed) in [
        ("stall_produce", 0u32),
        ("stall_bakery", 1),
        ("stall_dairy", 2),
    ] {
        let st = street::market_stall(2.8, 1.8, seed);
        add(
            &format!("{name}_street"),
            vec![(st, Vec3::ZERO)],
            v(0.6, 1.7, 4.2),
            v(0.0, 1.2, 0.0),
            65.0,
            big,
        );
    }
    let st = street::market_stall(2.8, 1.8, 0);
    add(
        "stall_goods_1m",
        vec![(st, Vec3::ZERO)],
        v(-0.5, 1.7, 2.6),
        v(-0.6, 0.95, 0.9),
        65.0,
        big,
    );
    let ct = street::cart(1);
    add(
        "cart_1m",
        vec![(ct, Vec3::ZERO)],
        v(1.6, 1.4, 2.4),
        v(0.2, 0.5, 0.0),
        65.0,
        big,
    );

    // Towers, gate, wall.
    let tw = street::round_tower(2.6, 9.0, 4.5, Surface::Ashlar, 3);
    add(
        "tower_street",
        vec![(tw.clone(), Vec3::ZERO)],
        v(2.0, 1.7, 9.5),
        v(0.0, 6.0, 0.0),
        65.0,
        (900, 1100),
    );
    add(
        "tower_corbel_2m",
        vec![(tw, Vec3::ZERO)],
        v(3.5, 1.7, 5.5),
        v(0.0, 8.8, 0.0),
        75.0,
        big,
    );
    let gt = street::gate_tower(7.0, 6.0, 9.0, 3.2, 5);
    add(
        "gate_street",
        vec![(gt.clone(), Vec3::ZERO)],
        v(3.0, 1.7, 11.0),
        v(0.0, 4.8, 0.0),
        65.0,
        big,
    );
    add(
        "gate_passage",
        vec![(gt, Vec3::ZERO)],
        v(0.0, 1.7, -6.5),
        v(0.0, 2.2, 1.0),
        70.0,
        big,
    );
    let wl = street::town_wall(18.0, 5.0, 4);
    add(
        "wall_end_street",
        vec![(wl.clone(), v(-4.0, 0.0, 0.0))],
        v(2.5, 1.7, 6.0),
        v(-4.0, 3.0, 0.0),
        65.0,
        big,
    );
    add(
        "wall_far",
        vec![(wl, v(-9.0, 0.0, 0.0))],
        v(0.0, 1.7, 14.0),
        v(0.0, 3.0, 0.0),
        60.0,
        big,
    );

    // Kerb and gutter along a street that runs into a plaza, joined.
    let h = |x: f32, z: f32| 0.04 * (x * 0.2).sin() + 0.015 * z;
    let plaza = [6.0, -4.0, 14.0, 4.0];
    let pts = [[-8.0, 0.8], [0.0, 0.3], [6.5, 0.0]];
    let mut road = Parts::new();
    road.on(Surface::Paving).append_at(
        &street::paving(&pts, 3.2, 2.56, 0.04, &h, Some(plaza)),
        Vec3::ZERO,
    );
    road.on(Surface::Paving).append_at(
        &street::plaza_paving(plaza, 1.0, 2.56, 0.04, &h),
        Vec3::ZERO,
    );
    let edge = street::road_edge(&pts, 1.6, 3, 0.04, &h);
    add(
        "kerb_join_1m",
        vec![(road.clone(), Vec3::ZERO), (edge.clone(), Vec3::ZERO)],
        v(2.0, 1.7, 2.3),
        v(6.0, 0.0, 0.2),
        70.0,
        big,
    );
    add(
        "kerb_05m",
        vec![(road, Vec3::ZERO), (edge, Vec3::ZERO)],
        v(-2.0, 0.9, 1.4),
        v(0.0, 0.0, 0.4),
        60.0,
        big,
    );

    let texs = textures();
    for (name, parts, shot) in &shots {
        let items: Vec<Item> = parts.iter().map(|(p, at)| Item(p, *at)).collect();
        write_png(
            &dir.join(format!("{name}.png")),
            render(&items, shot, &texs),
        );
        println!("wrote {name}");
    }
}

// ---------------------------------------------------------------------------------------------
// Unit tests of the builders.

#[test]
fn the_street_meets_the_plaza_with_equal_height_and_a_skirt() {
    let h = |x: f32, z: f32| 0.04 * (x * 0.2).sin() + 0.015 * z;
    let plaza = [6.0, -4.0, 14.0, 4.0];
    let pts = [[-8.0, 0.8], [0.0, 0.3], [6.5, 0.0]];
    let road = street::paving(&pts, 3.2, 2.56, 0.04, &h, Some(plaza));
    // The last street row lies exactly on the plaza boundary x = 6, at the ground height.
    let edge: Vec<_> = road
        .vertices
        .iter()
        .filter(|v| (v.position[0] - 6.0).abs() < 1e-4)
        .collect();
    assert!(edge.len() >= 4, "street does not reach the plaza edge");
    for v in &edge {
        assert!((v.position[1] - (h(6.0, v.position[2]) + 0.04)).abs() < 1e-4);
    }
    // The skirt hangs below the surface.
    let low = road
        .vertices
        .iter()
        .map(|v| v.position[1])
        .fold(f32::MAX, f32::min);
    let top = road
        .vertices
        .iter()
        .map(|v| v.position[1])
        .fold(f32::MIN, f32::max);
    assert!(top - low > 0.1, "no skirt");
}

#[test]
fn dressing_is_deterministic_clustered_and_off_the_centreline() {
    let spec = street::StreetSpec {
        centreline: vec![[0.0, 0.0], [40.0, 0.0]],
        width: 6.0,
    };
    let a = street::dressing(&spec, 7);
    let b = street::dressing(&spec, 7);
    assert_eq!(a.len(), b.len());
    assert!(a.len() >= 4);
    for (p, q) in a.iter().zip(&b) {
        assert_eq!((p.at, p.yaw, p.seed), (q.at, q.yaw, q.seed));
        assert!(p.at[1].abs() > 1.0, "prop {:?} on the centreline", p.at);
    }
    for (i, p) in a.iter().enumerate() {
        for q in &a[i + 1..] {
            let d = (p.at[0] - q.at[0]).hypot(p.at[1] - q.at[1]);
            assert!(d >= street::MIN_APART, "{d} m apart");
        }
    }
    // Irregular: the gaps along the street are not all alike.
    let mut xs: Vec<f32> = a.iter().map(|p| p.at[0]).collect();
    xs.sort_by(f32::total_cmp);
    let gaps: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
    let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
    let var = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / gaps.len() as f32;
    assert!(var > 0.25, "gaps too even: variance {var}");
}

#[test]
fn a_barrel_has_its_declared_staves_and_stairs_have_even_steps() {
    let b = street::barrel(1);
    assert!(
        b.1.rounds.iter().any(|r| r.segments >= 24),
        "barrel declares fewer than 24 staves"
    );
    let (n, rise) = street::steps_for(1.0);
    assert!(n >= 6);
    assert!((0.139..=0.181).contains(&rise));
}

#[test]
fn placed_props_differ_in_size_arrangement_and_turn() {
    use street::PropKind::{Barrel, Crate};
    let sizes = |kind| -> Vec<(f32, f32)> {
        (0..60)
            .map(|seed| {
                let (lo, hi) = street::prop(kind, seed).bounds();
                (hi.y - lo.y, hi.x - lo.x)
            })
            .collect()
    };
    let crates = sizes(Crate);
    let (h_min, h_max) = crates
        .iter()
        .fold((f32::MAX, 0.0f32), |a, c| (a.0.min(c.0), a.1.max(c.0)));
    // A stack of two is about 1.8 times a single crate, and a third or more are stacks.
    assert!(h_max > 1.5 * h_min, "{h_min} {h_max}");
    let stacks = crates.iter().filter(|c| c.0 > 0.95).count();
    assert!(
        (15..=40).contains(&stacks),
        "{stacks} of 60 crates are stacks"
    );
    // Barrels: some lie on their side (wider than tall), sizes spread by about 20 percent.
    let barrels = sizes(Barrel);
    let lying = barrels.iter().filter(|b| b.1 > b.0).count();
    assert!((3..=20).contains(&lying), "{lying} of 60 barrels lie");
    let upright: Vec<f32> = barrels.iter().filter(|b| b.1 <= b.0).map(|b| b.0).collect();
    let (lo, hi) = upright
        .iter()
        .fold((f32::MAX, 0.0f32), |a, h| (a.0.min(*h), a.1.max(*h)));
    assert!(hi > 1.12 * lo, "{lo} {hi}");
}

#[test]
fn a_scaled_prop_keeps_its_leaf_cards_inside_their_atlas_cells() {
    use conventional_3d::kit::Surface;
    for seed in 124000..124100u32 {
        let p = street::prop(street::PropKind::Shrub, seed);
        for v in &p.0[&Surface::LeafHedge].vertices {
            assert!(
                v.uv.iter().all(|t| (0.0..=1.0).contains(t)),
                "seed {seed}: {:?}",
                v.uv
            );
        }
    }
}
