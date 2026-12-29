//! WP3 (metalwork, drainage, signs, lamps, cloth): CPU tests of the builders through the public
//! API, and the close-up renderer that makes the pictures of `docs/village-redesign/img/wp3/`.
//!
//! The renderer is a small CPU rasteriser (z-buffer, flat albedo per surface, one sun and a fill
//! light, 2x2 supersampling, back faces in magenta so a flipped face is impossible to miss). It
//! judges geometry, not materials: those are WP1's. Run it with
//! `cargo test -p conventional-3d --test street_metal -- --ignored render_wp3 --nocapture`.

use std::path::PathBuf;

use conventional_3d::kit::audit::{registry, run, subjects};
use conventional_3d::kit::{Parts, Surface};
use engine_sdk::Vec3;

#[test]
fn the_wp3_rules_and_subjects_are_registered() {
    let rules: Vec<_> = registry().iter().map(|c| c.rule).collect();
    for r in ["R11", "R15", "R29"] {
        assert!(rules.contains(&r), "{r} missing from the registry");
    }
    let names: Vec<_> = subjects().into_iter().map(|s| s.name).collect();
    for n in [
        "gutter",
        "downpipe",
        "sign",
        "lantern",
        "post lamp",
        "hardware",
    ] {
        assert!(names.iter().any(|x| x.starts_with(n)), "no subject {n}");
    }
    let findings = run(&subjects(), &registry());
    assert!(
        findings.is_empty(),
        "{} findings:
{}",
        findings.len(),
        findings
            .iter()
            .take(25)
            .map(|(who, f)| format!("{who}: {} {}", f.rule, f.what))
            .collect::<Vec<_>>()
            .join(
                "
"
            )
    );
}

// ---------------------------------------------------------------------------------------------
// The close-up renderer.

fn albedo(s: Surface) -> [f32; 3] {
    match s {
        Surface::PaintedIron => [0.05, 0.05, 0.055],
        Surface::Iron => [0.11, 0.1, 0.09],
        Surface::Plank => [0.32, 0.2, 0.1],
        Surface::SignBoard => [0.6, 0.3, 0.1],
        Surface::Glass => [0.08, 0.12, 0.16],
        Surface::Fire | Surface::Window => [20.0, 12.0, 4.0],
        Surface::Soot => [0.02, 0.02, 0.02],
        Surface::Plaster => [0.62, 0.56, 0.45],
        Surface::Paving => [0.25, 0.24, 0.23],
        Surface::Cloth => [0.5, 0.1, 0.08],
        Surface::CanvasBlue => [0.1, 0.22, 0.55],
        Surface::CanvasWhite => [0.62, 0.59, 0.52],
        Surface::CanvasYellow => [0.8, 0.55, 0.12],
        Surface::Bark => [0.3, 0.2, 0.12],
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

/// A texture for the painted boards: the emblem cell as RGB.
type Tex = Option<(Vec<u8>, usize)>;
type ShotList = Vec<(String, Vec<(Parts, Vec3)>, Shot)>;

fn render(items: &[Item], shot: &Shot, tex: &Tex) -> (Vec<u8>, usize, usize) {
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
            let cam = |p: Vec3| {
                let d = p + *at - shot.eye;
                Vec3::new(d.dot(r), d.dot(u), d.dot(f))
            };
            for t in m.indices.as_chunks::<3>().0 {
                let vs = t.map(|i| &m.vertices[i as usize]);
                let ps = vs.map(|v| Vec3::from(v.position));
                let gn = (ps[1] - ps[0]).cross(ps[2] - ps[0]);
                let front = gn.dot(shot.eye - (ps[0] + *at)) > 0.0;
                // Clip to the near plane: polygon of (camera-space position, normal, uv).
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
                            if let (Surface::SignBoard, Some((img, side))) = (*surface, tex) {
                                {
                                    let uv = [
                                        (0..3).map(|k| tri[k].2[0] * b[k]).sum::<f32>(),
                                        (0..3).map(|k| tri[k].2[1] * b[k]).sum::<f32>(),
                                    ];
                                    let tx = (uv[0].clamp(0.0, 0.999) * *side as f32) as usize;
                                    let ty = (uv[1].clamp(0.0, 0.999) * *side as f32) as usize;
                                    let o = (ty * side + tx) * 3;
                                    a = [0, 1, 2].map(|k| (img[o + k] as f32 / 255.0).powf(2.2));
                                }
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

/// A plaster wall in the plane z = 0 (x from -4 to 4, y from -0.01 to 7) and cobbles in front.
fn street() -> Parts {
    let mut p = Parts::new();
    p.on(Surface::Plaster)
        .cuboid(Vec3::new(-4.0, 0.0, -0.4), Vec3::new(4.0, 7.0, 0.0), 1.0);
    p.on(Surface::Paving)
        .cuboid(Vec3::new(-6.0, -0.3, 0.0), Vec3::new(6.0, 0.0, 8.0), 1.0);
    p
}

fn out_dir() -> PathBuf {
    std::env::var_os("WP3_OUT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/village-redesign/img/wp3"),
        PathBuf::from,
    )
}

#[test]
#[ignore = "writes pictures; run on demand"]
fn render_wp3_closeups() {
    use conventional_3d::kit::{Emblem, metal};
    let dir = out_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let wall = street();
    let v = Vec3::new;
    let mut shots: ShotList = Vec::new();
    let mut add =
        |name: &str, parts: Vec<(Parts, Vec3)>, eye: Vec3, target: Vec3, fov: f32, size| {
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

    // Rainwater goods.
    let pipe = metal::downpipe(4.2, 3);
    let gut = metal::gutter(2.4, 1);
    add(
        "downpipe_full",
        vec![
            (pipe.clone(), v(0.0, 4.2, 0.0)),
            (gut.clone(), v(0.0, 4.2, 0.0)),
        ],
        v(1.4, 1.7, 3.4),
        v(0.0, 2.3, 0.0),
        62.0,
        (900, 1200),
    );
    add(
        "downpipe_head",
        vec![(pipe.clone(), v(0.0, 4.2, 0.0))],
        v(0.8, 1.7, 1.4),
        v(0.0, 4.0, 0.1),
        55.0,
        big,
    );
    add(
        "downpipe_foot",
        vec![(pipe.clone(), v(0.0, 4.2, 0.0))],
        v(0.7, 1.4, 1.0),
        v(0.0, 0.5, 0.1),
        55.0,
        big,
    );
    add(
        "gutter_end",
        vec![(gut.clone(), v(0.0, 3.6, 0.0))],
        v(-0.7, 1.7, 1.6),
        v(0.1, 3.5, 0.1),
        55.0,
        big,
    );

    // Brackets, signs.
    let sign = metal::sign(Emblem::Key, 2);
    add(
        "sign_front",
        vec![(sign.clone(), v(0.0, 3.0, 0.0))],
        v(2.6, 1.7, 0.7),
        v(0.0, 2.6, 0.55),
        60.0,
        big,
    );
    add(
        "sign_back",
        vec![(sign.clone(), v(0.0, 3.0, 0.0))],
        v(-2.6, 1.7, 0.7),
        v(0.0, 2.6, 0.55),
        60.0,
        big,
    );
    add(
        "sign_street",
        vec![(sign.clone(), v(0.0, 3.0, 0.0))],
        v(2.4, 1.7, 3.2),
        v(0.0, 2.8, 0.3),
        60.0,
        big,
    );
    for (e, name) in [
        (Emblem::Pretzel, "pretzel"),
        (Emblem::Boot, "boot"),
        (Emblem::Anvil, "anvil"),
        (Emblem::Fish, "fish"),
    ] {
        let s = metal::sign(e, 7);
        add(
            &format!("sign_front_{name}"),
            vec![(s, v(0.0, 3.0, 0.0))],
            v(2.2, 1.7, 0.6),
            v(0.0, 2.6, 0.6),
            50.0,
            sq,
        );
    }
    let br = metal::bracket(metal::BracketKind::Sign, 5);
    add(
        "bracket",
        vec![(br, v(0.0, 3.0, 0.0))],
        v(1.3, 1.7, 0.7),
        v(0.0, 2.8, 0.45),
        60.0,
        big,
    );

    // Lamps.
    let lw = metal::lantern(metal::LanternKind::Wall);
    add(
        "lantern_wall",
        vec![(lw, v(0.0, 2.6, 0.0))],
        v(1.2, 1.7, 1.0),
        v(0.0, 2.2, 0.3),
        55.0,
        big,
    );
    let lp = metal::lantern(metal::LanternKind::Post);
    add(
        "lamp_post",
        vec![(lp.clone(), v(0.0, 0.0, 3.0))],
        v(1.8, 1.7, 5.2),
        v(0.0, 1.6, 3.0),
        62.0,
        (700, 1000),
    );
    add(
        "lamp_foot",
        vec![(lp.clone(), v(0.0, 0.0, 3.0))],
        v(0.6, 1.4, 3.9),
        v(0.0, 0.6, 3.0),
        60.0,
        sq,
    );
    add(
        "lamp_lantern",
        vec![(lp, v(0.0, 0.0, 3.0))],
        v(1.2, 1.7, 4.3),
        v(0.0, 3.0, 3.0),
        55.0,
        sq,
    );

    // Door hardware at 0.5 m, a grille.
    let mut door = Parts::new();
    door.on(Surface::Plank)
        .cuboid(v(0.0, 0.0, -0.04), v(1.0, 2.1, 0.0), 1.0);
    let hw = metal::door_hardware(metal::HardwareKind::Ring);
    add(
        "door_hardware",
        vec![(door.clone(), v(0.0, 0.0, -0.004)), (hw, v(0.0, 0.0, 0.0))],
        v(0.7, 1.4, 1.5),
        v(0.6, 1.2, 0.0),
        55.0,
        big,
    );
    let lh = metal::door_hardware(metal::HardwareKind::Latch);
    add(
        "door_latch",
        vec![(door.clone(), v(0.0, 0.0, -0.004)), (lh, Vec3::ZERO)],
        v(0.6, 1.3, 0.55),
        v(0.7, 1.05, 0.0),
        55.0,
        big,
    );
    let kn = metal::door_hardware(metal::HardwareKind::Knocker);
    add(
        "door_knocker",
        vec![(door, v(0.0, 0.0, -0.004)), (kn, Vec3::ZERO)],
        v(0.5, 1.6, 0.55),
        v(0.5, 1.5, 0.0),
        55.0,
        big,
    );
    let gr = metal::window_grille(0.7, 0.9, 5);
    add(
        "grille",
        vec![(gr, v(0.0, 1.5, 0.0))],
        v(0.7, 1.7, 0.9),
        v(0.35, 1.9, 0.0),
        55.0,
        big,
    );

    // Cloth.
    use conventional_3d::kit::cloth;
    let aw = cloth::awning(2.4, 1.2, 1);
    add(
        "awning_front",
        vec![(aw.clone(), v(0.0, 2.7, 0.0))],
        v(1.2, 1.7, 3.6),
        v(0.0, 2.4, 0.6),
        60.0,
        big,
    );
    add(
        "awning_below",
        vec![(aw.clone(), v(0.0, 2.7, 0.0))],
        v(0.5, 1.7, 0.5),
        v(0.0, 2.6, 0.9),
        75.0,
        big,
    );
    add(
        "awning_side",
        vec![(aw, v(0.0, 2.7, 0.0))],
        v(3.4, 1.7, 1.4),
        v(0.0, 2.4, 0.6),
        55.0,
        big,
    );
    let bn = cloth::bunting(v(-2.0, 3.3, 0.5), v(2.0, 3.3, 0.5), 4);
    add(
        "bunting",
        vec![(bn, Vec3::ZERO)],
        v(0.5, 1.7, 4.0),
        v(0.0, 3.0, 0.5),
        60.0,
        big,
    );
    let wl = cloth::washing_line(v(-1.6, 3.0, 0.5), v(1.6, 3.1, 0.6), 6);
    add(
        "washing",
        vec![(wl, Vec3::ZERO)],
        v(0.4, 1.7, 3.6),
        v(0.0, 2.5, 0.5),
        60.0,
        big,
    );
    let sh = cloth::garment(cloth::GarmentKind::Shirt, 2);
    add(
        "shirt",
        vec![(sh, v(0.0, 2.6, 0.4))],
        v(0.3, 1.7, 1.5),
        v(0.0, 2.3, 0.4),
        55.0,
        sq,
    );
    let bnr = cloth::banner(0.6, 1.4, Emblem::Crown, 3);
    add(
        "banner",
        vec![(bnr, v(0.0, 4.0, 0.0))],
        v(0.8, 1.7, 3.4),
        v(0.0, 3.3, 0.3),
        60.0,
        (700, 1000),
    );

    {
        use conventional_3d::texgen::emblems as em;
        let w = em::COLUMNS * em::CELL;
        let file = std::fs::File::create(dir.join("emblem_atlas.png")).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, em::ROWS * em::CELL);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&em::render_atlas())
            .unwrap();
    }
    for (name, parts, shot) in shots {
        let emblem = if name == "banner" {
            Some(Emblem::Crown)
        } else if name.starts_with("sign") {
            Some(match name.as_str() {
                "sign_front_pretzel" => Emblem::Pretzel,
                "sign_front_boot" => Emblem::Boot,
                "sign_front_anvil" => Emblem::Anvil,
                "sign_front_fish" => Emblem::Fish,
                _ => Emblem::Key,
            })
        } else {
            None
        };
        let tex: Tex = emblem.map(|e| {
            let _ = e;
            let rgba = conventional_3d::texgen::emblems::render_atlas();
            (
                rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
                (conventional_3d::texgen::emblems::CELL * conventional_3d::texgen::emblems::COLUMNS)
                    as usize,
            )
        });
        let mut items = vec![Item(&wall, Vec3::ZERO)];
        items.extend(parts.iter().map(|(p, at)| Item(p, *at)));
        write_png(
            &dir.join(format!("{name}.png")),
            render(&items, &shot, &tex),
        );
        println!("wrote {name}");
    }
}
