//! WP2 (facade and hero buildings): CPU tests of the facade parts and the eight hero types through
//! the public API, and the close-up renderer that makes the pictures of
//! `docs/village-redesign/img/wp2/`.
//!
//! The renderer is a small CPU rasteriser (z-buffer, flat albedo per surface, one sun and a fill
//! light, 2x2 supersampling, back faces in magenta so a flipped face is impossible to miss). It
//! judges geometry, not materials: those are WP1's. Run it with
//! `cargo test -p conventional-3d --test street_facade -- --ignored render_wp2 --nocapture`.

use std::path::PathBuf;

use conventional_3d::kit::{Parts, Surface};
use engine_sdk::Vec3;

// ---------------------------------------------------------------------------------------------
// The close-up renderer.

fn albedo(s: Surface) -> [f32; 3] {
    match s {
        Surface::PaintedIron => [0.05, 0.05, 0.055],
        Surface::Iron => [0.11, 0.1, 0.09],
        Surface::Plank => [0.30, 0.19, 0.10],
        Surface::Timber => [0.09, 0.06, 0.04],
        Surface::TimberRed => [0.16, 0.07, 0.04],
        Surface::ShutterGreen => [0.08, 0.14, 0.07],
        Surface::ShutterBlue => [0.07, 0.10, 0.17],
        Surface::SignBoard => [0.6, 0.3, 0.1],
        Surface::Glass => [0.02, 0.03, 0.04],
        Surface::GlassDark => [0.05, 0.07, 0.10],
        Surface::Lead => [0.1, 0.1, 0.11],
        Surface::Interior => [6.0, 2.6, 0.7],
        Surface::InteriorDim => [2.0, 0.8, 0.2],
        Surface::Water => [0.02, 0.04, 0.05],
        Surface::Spray => [0.6, 0.7, 0.75],
        Surface::Fire | Surface::Window => [20.0, 12.0, 4.0],
        Surface::Soot => [0.02, 0.02, 0.02],
        Surface::Plaster | Surface::Trim => [0.62, 0.56, 0.45],
        Surface::PlasterOchre => [0.50, 0.36, 0.15],
        Surface::PlasterPeach => [0.55, 0.36, 0.28],
        Surface::PlasterBlue => [0.28, 0.34, 0.38],
        Surface::PlasterGreen => [0.30, 0.36, 0.22],
        Surface::PlasterCream => [0.65, 0.58, 0.40],
        Surface::PlasterRose => [0.45, 0.25, 0.22],
        Surface::PlasterDamp => [0.35, 0.32, 0.28],
        Surface::Paving => [0.25, 0.24, 0.23],
        Surface::Kerb => [0.30, 0.29, 0.28],
        Surface::Stone | Surface::Ashlar | Surface::Course => [0.33, 0.28, 0.22],
        Surface::Quoin => [0.42, 0.34, 0.25],
        Surface::CastleStone => [0.28, 0.26, 0.24],
        Surface::RubbleFill => [0.22, 0.19, 0.16],
        Surface::Daub => [0.20, 0.13, 0.07],
        Surface::Lath => [0.12, 0.08, 0.05],
        Surface::Brick => [0.30, 0.12, 0.08],
        Surface::Tile => [0.20, 0.08, 0.05],
        Surface::Slate => [0.08, 0.09, 0.11],
        Surface::Thatch => [0.28, 0.22, 0.12],
        Surface::Brass => [0.5, 0.4, 0.1],
        Surface::Ceramic => [0.3, 0.2, 0.1],
        Surface::Cloth | Surface::CanvasWhite => [0.5, 0.47, 0.4],
        Surface::CanvasBlue => [0.1, 0.22, 0.55],
        Surface::CanvasYellow => [0.8, 0.55, 0.12],
        Surface::Bark => [0.3, 0.2, 0.12],
        Surface::LeafIvy | Surface::LeafRose | Surface::LeafHedge | Surface::Leaf => {
            [0.06, 0.16, 0.05]
        }
        Surface::Flower => [0.6, 0.1, 0.1],
        _ => [0.5, 0.5, 0.5],
    }
}

/// An item to draw: the parts moved by `at`.
struct Item<'a>(&'a Parts, Vec3);

thread_local! {
    static BACK: std::cell::RefCell<std::collections::BTreeMap<String, usize>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

struct Shot {
    eye: Vec3,
    target: Vec3,
    fov: f32,
    size: (usize, usize),
}

fn render(items: &[Item], shot: &Shot) -> (Vec<u8>, usize, usize) {
    const SS: usize = 2;
    let (w, h) = (shot.size.0 * SS, shot.size.1 * SS);
    let mut col = vec![[0.0f32; 3]; w * h];
    let mut depth = vec![f32::MAX; w * h];
    let mut back: Vec<Option<Surface>> = vec![None; w * h];
    let mut btri: Vec<Option<String>> = vec![None; w * h];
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
                            let a = base;
                            let lit = 0.22
                                + 0.15 * (n.y * 0.5 + 0.5)
                                + 0.75 * n.dot(sun).max(0.0)
                                + 0.25 * n.dot(-f).max(0.0);
                            back[y * w + x] = if front { None } else { Some(*surface) };
                            if std::env::var("WP2_BACKDBG").is_ok() {
                                btri[y * w + x] = (!front).then(|| {
                                    format!(
                                        "{surface:?} {:.2?} {:.2?} {:.2?}",
                                        ps[0] + *at,
                                        ps[1] + *at,
                                        ps[2] + *at
                                    )
                                });
                            }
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
    for t in btri.iter().flatten() {
        eprintln!("BACKTRI {t}");
    }
    for s in back.iter().flatten() {
        BACK.with(|b| *b.borrow_mut().entry(format!("{s:?}")).or_insert(0) += 1);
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
    std::env::var_os("WP2_OUT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/village-redesign/img/wp2"),
        PathBuf::from,
    )
}

fn save(
    name: &str,
    items: Vec<(Parts, Vec3)>,
    eye: Vec3,
    target: Vec3,
    fov: f32,
    size: (usize, usize),
) {
    let dir = out_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let list: Vec<Item> = items.iter().map(|(p, at)| Item(p, *at)).collect();
    BACK.with(|b| b.borrow_mut().clear());
    let img = render(
        &list,
        &Shot {
            eye,
            target,
            fov,
            size,
        },
    );
    BACK.with(|b| {
        if !b.borrow().is_empty() {
            println!("  back faces in {name}: {:?}", b.borrow());
        }
    });
    write_png(&dir.join(format!("{name}.png")), img);
}

fn ground() -> Parts {
    let mut p = Parts::new();
    p.on(Surface::Paving).cuboid(
        Vec3::new(-12.0, -0.3, -2.0),
        Vec3::new(12.0, 0.0, 30.0),
        1.0,
    );
    p
}

#[test]
#[ignore = "writes pictures; run on demand"]
fn render_wp2_parts() {
    use conventional_3d::kit::facade::{
        DoorSpec, Rect, ShutterSpec, WallSpec, WindowSpec, WindowStyle, default_panes, door,
        shutter, wall, window_styled,
    };
    let v = Vec3::new;
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    // A wall 5 m by 3.2 m with a window, a window with shutters and a door.
    let win = |seed: u32, w: f32, h: f32, quarries: bool| WindowSpec {
        rect: Rect { w, h },
        reveal: 0.15,
        panes: if quarries {
            (1, 1)
        } else {
            default_panes(Rect { w, h })
        },
        quarries,
        seed,
    };
    let (w1, w2) = (win(4, 0.7, 1.05, false), win(9, 0.7, 1.05, false));
    let dspec = DoorSpec {
        rect: Rect { w: 1.0, h: 2.1 },
        boards: 5,
        open: false,
        seed: 5,
    };
    let spec = WallSpec {
        len: 5.0,
        h: 3.2,
        holes: vec![
            rect(0.8, 1.0, 1.5, 2.05),
            rect(2.0, 1.0, 2.7, 2.05),
            rect(3.6, 0.0, 4.6, 2.28),
        ],
        outer: Surface::PlasterOchre,
        damage: true,
        bands: vec![],
        seed: 11,
        margin: 0.25,
        foot: true,
    };
    let (wp, patches) = wall(&spec);
    println!("patches: {}", patches.len());
    let mut items = vec![(ground(), v(0.0, 0.0, 0.0)), (wp, v(-2.5, 0.0, 0.0))];
    let lit = WindowStyle {
        lit: true,
        ..WindowStyle::from_seed(1)
    };
    let dark = WindowStyle {
        lit: false,
        ajar: false,
        curtain: false,
        ..WindowStyle::from_seed(2)
    };
    items.push((window_styled(&w1, &lit), v(-2.5 + 1.15, 1.0, 0.0)));
    items.push((window_styled(&w2, &dark), v(-2.5 + 2.35, 1.0, 0.0)));
    items.push((
        shutter(&ShutterSpec {
            rect: Rect { w: 0.7, h: 1.05 },
            open: true,
            seed: 3,
        }),
        v(-2.5 + 2.35, 1.0, 0.0),
    ));
    items.push((door(&dspec), v(-2.5 + 4.1, 0.18, 0.0)));
    save(
        "wall_front",
        items.clone(),
        v(0.0, 1.7, 6.5),
        v(0.0, 1.6, 0.0),
        60.0,
        (1280, 720),
    );
    save(
        "window_close",
        items.clone(),
        v(-1.3, 1.5, 1.4),
        v(-1.35, 1.5, 0.0),
        55.0,
        (1280, 720),
    );
    save(
        "window_dark_close",
        items.clone(),
        v(-0.1, 1.5, 1.4),
        v(-0.15, 1.5, 0.0),
        55.0,
        (1280, 720),
    );
    save(
        "door_close",
        items.clone(),
        v(1.9, 1.5, 2.0),
        v(1.6, 1.2, 0.0),
        55.0,
        (1280, 720),
    );
    save(
        "window_angle",
        items,
        v(-4.0, 1.4, 1.6),
        v(-1.3, 1.5, 0.0),
        60.0,
        (1280, 720),
    );
}

#[test]
#[ignore = "writes pictures; run on demand"]
fn render_wp2_plaster() {
    use conventional_3d::kit::damage::{Substrate, patches};
    use conventional_3d::kit::facade::{WallSpec, wall};
    let v = Vec3::new;
    // Walls of 6 m: find seeds with each substrate.
    let mut shown = [false; 3];
    for seed in 0..200u32 {
        let ps = patches(seed, 6.0, 3.0);
        for p in &ps {
            let k = match p.substrate {
                Substrate::LathDaub => 0,
                Substrate::Rubble => 1,
                Substrate::Brick => 2,
            };
            let big = p.outline.iter().map(|q| q[0]).fold(f32::MIN, f32::max)
                - p.outline.iter().map(|q| q[0]).fold(f32::MAX, f32::min);
            if shown[k] || big < 0.5 {
                continue;
            }
            shown[k] = true;
            let spec = WallSpec {
                len: 6.0,
                h: 3.0,
                holes: vec![],
                outer: Surface::PlasterCream,
                damage: true,
                bands: vec![],
                seed,
                margin: 0.25,
                foot: true,
            };
            let (w, kept) = wall(&spec);
            let q = kept
                .iter()
                .find(|q| q.substrate == p.substrate)
                .unwrap_or(&kept[0]);
            let cx = q.outline.iter().map(|a| a[0]).sum::<f32>() / q.outline.len() as f32;
            let cy = q.outline.iter().map(|a| a[1]).sum::<f32>() / q.outline.len() as f32;
            let name = ["lath", "rubble", "brick"][k];
            let items = vec![(w.clone(), v(-3.0, 0.0, 0.0))];
            save(
                &format!("patch_{name}_05m"),
                items.clone(),
                v(-3.0 + cx, cy, 0.9),
                v(-3.0 + cx, cy, 0.0),
                60.0,
                (1280, 720),
            );
            save(
                &format!("patch_{name}_angle"),
                items,
                v(-3.0 + cx - 0.7, cy + 0.1, 0.5),
                v(-3.0 + cx, cy, 0.0),
                60.0,
                (1280, 720),
            );
            let _ = &spec;
        }
    }
    assert!(shown.iter().all(|s| *s), "{shown:?}");
}

fn lot_of(kind: conventional_3d::kit::hero::HeroKind) -> conventional_3d::kit::hero::Lot {
    use conventional_3d::kit::hero::{HeroKind as K, Lot};
    let (width, depth, floors) = match kind {
        K::Burgher => (6.5, 9.0, 3),
        K::Merchant => (8.5, 10.0, 3),
        K::Narrow => (6.0, 7.0, 2),
        K::Inn => (9.0, 11.0, 3),
        K::Rathaus => (16.0, 11.0, 3),
        K::GateTower => (7.0, 6.0, 4),
        K::Church => (9.0, 22.0, 1),
        K::Mill => (8.0, 9.0, 2),
    };
    Lot {
        width,
        depth,
        floors,
    }
}

/// Heroes at 1.7 m eye height from three angles.
#[test]
#[ignore = "writes pictures; run on demand"]
fn render_wp2_heroes() {
    use conventional_3d::kit::hero::{HeroKind, hero};
    let only = std::env::var("WP2_KINDS").unwrap_or_default();
    let v = Vec3::new;
    for kind in HeroKind::ALL {
        let name = format!("{kind:?}").to_lowercase();
        if !only.is_empty() && !only.split(',').any(|k| k == name) {
            continue;
        }
        let lot = lot_of(kind);
        let seed = std::env::var("WP2_SEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(5);
        let (parts, _) = hero(kind, &lot, seed);
        println!("{name}: {} triangles", parts.triangles());
        let (lo, hi) = parts.bounds();
        let c = v(0.0, ((hi.y - lo.y) * 0.3).min(4.5), 0.0);
        let far = (lot.width.max(lot.depth) * 0.9 + 6.0).max(11.0);
        let items = vec![(parts, v(0.0, 0.0, 0.0)), (ground(), v(0.0, 0.0, 0.0))];
        let ang = |deg: f32| {
            let a = deg.to_radians();
            v(far * a.sin(), 1.7, lot.depth * 0.5 + far * a.cos())
        };
        for (tag, deg) in [("front", 0.0f32), ("left", -42.0), ("right", 42.0)] {
            save(
                &format!("hero_{name}_{tag}"),
                items.clone(),
                ang(deg),
                c,
                62.0,
                (1280, 800),
            );
        }
    }
}

/// One hero from an arbitrary viewpoint: `WP2_KIND`, `WP2_EYE=x,y,z`, `WP2_AT=x,y,z`, `WP2_OUT_NAME`.
#[test]
#[ignore = "debug view; run on demand"]
fn render_wp2_view() {
    use conventional_3d::kit::hero::{HeroKind, hero};
    let vec3 = |k: &str| -> Vec3 {
        let s = std::env::var(k).unwrap();
        let p: Vec<f32> = s.split(',').map(|x| x.parse().unwrap()).collect();
        Vec3::new(p[0], p[1], p[2])
    };
    let kind = HeroKind::ALL
        .iter()
        .copied()
        .find(|k| format!("{k:?}").to_lowercase() == std::env::var("WP2_KIND").unwrap())
        .unwrap();
    let seed = std::env::var("WP2_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let (parts, _) = hero(kind, &lot_of(kind), seed);
    let name = std::env::var("WP2_OUT_NAME").unwrap_or("view".into());
    save(
        &name,
        vec![(parts, Vec3::ZERO), (ground(), Vec3::ZERO)],
        vec3("WP2_EYE"),
        vec3("WP2_AT"),
        std::env::var("WP2_FOV")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(60.0),
        (1280, 800),
    );
}

/// Where the coplanar faces of one registered subject are: `WP2_SUBJECT=<name>`.
#[test]
#[ignore = "debug listing; run on demand"]
fn dbg_coplanar() {
    use conventional_3d::kit::audit::{coincident_faces, subjects};
    let name = std::env::var("WP2_SUBJECT").unwrap();
    let s = subjects().into_iter().find(|s| s.name == name).unwrap();
    let mut by: std::collections::BTreeMap<String, (usize, f32)> = Default::default();
    for (a, b, same, area, at, n) in coincident_faces(&s.parts, 0.002, 1e-4) {
        if same {
            let plane = at.dot(n);
            let k = format!(
                "{a:?}/{b:?} n={n:.1?} plane {plane:.2} e.g. ({:.2},{:.2},{:.2})",
                at.x, at.y, at.z
            );
            let key = format!(
                "{a:?}/{b:?} n={n:.1?} plane {plane:.2} at ({:.1},{:.1},{:.1})",
                at.x, at.y, at.z
            );
            let e = by.entry(key).or_default();
            e.0 += 1;
            e.1 += area;
            let _ = k;
        }
    }
    for (k, (c, a)) in by {
        println!("{c:4} {a:.4} {k}");
    }
}

/// The triangles of the first coplanar pairs of a subject: `WP2_SUBJECT`, `WP2_SURF=A/B` filter.
#[test]
#[ignore = "debug listing; run on demand"]
fn dbg_coplanar_tris() {
    use conventional_3d::kit::audit::{coincident_faces, subjects};
    let name = std::env::var("WP2_SUBJECT").unwrap();
    let want = std::env::var("WP2_SURF").unwrap_or_default();
    let s = subjects().into_iter().find(|s| s.name == name).unwrap();
    let mut shown = 0;
    for (a, b, same, _area, at, n) in coincident_faces(&s.parts, 0.002, 1e-4) {
        if !same || (!want.is_empty() && format!("{a:?}/{b:?}") != want) || shown >= 4 {
            continue;
        }
        shown += 1;
        println!("== {a:?}/{b:?} n={n:.1?} at {at:.3?}");
        for (surf, m) in &s.parts.0 {
            for t in m.indices.as_chunks::<3>().0.iter() {
                let q = |k: usize| Vec3::from(m.vertices[t[k] as usize].position);
                let c = (q(0) + q(1) + q(2)) / 3.0;
                let nn = (q(1) - q(0)).cross(q(2) - q(0)).normalize_or_zero();
                if nn.dot(n) > 0.99 && (c - at).dot(n).abs() < 0.003 && (c - at).length() < 0.5 {
                    println!("   {surf:?} {:.3?} {:.3?} {:.3?}", q(0), q(1), q(2));
                }
            }
        }
    }
}

// ---- Budgets and rules (run on every `cargo test`) ----

#[test]
fn hero_triangle_budgets() {
    use conventional_3d::kit::hero::{HeroKind as K, hero};
    let tris = |k: K, seed| hero(k, &lot_of(k), seed).0.triangles();
    assert!(
        tris(K::Burgher, 1) < 60_000,
        "hero A over budget {}",
        tris(K::Burgher, 1)
    );
    // A street of 14 lots: a mixed run of the eight kinds.
    let run = [
        K::Burgher,
        K::Merchant,
        K::Narrow,
        K::Burgher,
        K::Inn,
        K::Narrow,
        K::Rathaus,
        K::Merchant,
        K::Narrow,
        K::Burgher,
        K::GateTower,
        K::Inn,
        K::Mill,
        K::Burgher,
    ];
    let total: usize = run
        .iter()
        .enumerate()
        .map(|(i, k)| tris(*k, i as u32))
        .sum();
    assert!(total < 1_200_000, "14 lots use {total} triangles");
}

#[test]
fn heroes_use_no_retired_surfaces_and_are_deterministic() {
    use conventional_3d::kit::hero::{HeroKind, hero};
    for k in HeroKind::ALL {
        let (a, _) = hero(k, &lot_of(k), 7);
        let (b, _) = hero(k, &lot_of(k), 7);
        for (surf, m) in &a.0 {
            let o = &b.0[surf];
            assert_eq!(m.indices, o.indices, "{k:?} {surf:?} not deterministic");
            assert!(
                m.vertices
                    .iter()
                    .zip(&o.vertices)
                    .all(|(p, q)| p.position == q.position),
                "{k:?} {surf:?} not deterministic"
            );
        }
        for s in [
            Surface::Window,
            Surface::PlasterDamp,
            Surface::VineLeaf,
            Surface::LeafCard,
        ] {
            assert!(!a.0.contains_key(&s), "{k:?} uses retired {s:?}");
        }
    }
}

#[test]
fn walls_lose_plaster_in_real_patches() {
    use conventional_3d::kit::hero::{HeroKind, hero};
    let (p, _) = hero(HeroKind::Burgher, &lot_of(HeroKind::Burgher), 3);
    let substrate = [
        Surface::Lath,
        Surface::Daub,
        Surface::Brick,
        Surface::RubbleFill,
    ];
    assert!(
        substrate.iter().any(|s| p.0.contains_key(s)),
        "no substrate shows where plaster is lost"
    );
}

#[test]
fn weathering_cards_sit_under_sills_and_at_the_foot_of_a_ground_storey_only() {
    use conventional_3d::kit::facade::{WallSpec, wall};
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32| vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let spec = |foot, seed| WallSpec {
        len: 6.0,
        h: 3.2,
        holes: vec![rect(1.0, 1.1, 1.8, 2.1), rect(3.6, 0.0, 4.6, 2.2)],
        outer: Surface::PlasterCream,
        damage: false,
        bands: vec![],
        seed,
        margin: 0.25,
        foot,
    };
    let cards = |foot, seed| {
        let (p, _) = wall(&spec(foot, seed));
        p.0.get(&Surface::Stain)
            .map(|m| m.vertices.iter().map(|v| v.position).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let (mut ground, mut upper) = (Vec::new(), Vec::new());
    for seed in 0..12 {
        ground.extend(cards(true, seed));
        upper.extend(cards(false, seed));
    }
    assert!(
        ground.len() > upper.len(),
        "{} vs {}",
        ground.len(),
        upper.len()
    );
    // ADR-0175: weathering is a ground-storey effect (grime from the street and rising damp);
    // an upper storey carries no stain cards at all (they read as blocks high on the wall).
    assert!(upper.is_empty(), "{} upper-storey cards", upper.len());
    // Nothing is laid across the door (x 3.6..4.6) below its head.
    for p in &ground {
        assert!(!(p[0] > 3.65 && p[0] < 4.55 && p[1] < 2.1), "{p:?}");
    }
}
