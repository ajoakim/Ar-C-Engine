//! GAT-07: the visual regression gate of the scripted scenes (ADR-0093, `docs/scripting-visual-gate.md`).
//!
//! Five pictures are rendered by the CPU ray tracer (no libm, no GPU: the same bits on every
//! platform) or, for the PBR sphere sheet, by the engine's CPU PBR reference, and compared with
//! the golden PNGs under `tests/golden`: the scripted pool, the scene script, the slide of four
//! blocks (wet, hot), the breaking glass and the sphere sheet. Each negative control changes one
//! thing (a script line, the seed, a library value, a state) and must be rejected by the same
//! bound; if the gate ever lets one through it checks nothing and the test fails.
//!
//! `ARC_UPDATE_GOLDENS=1` rewrites the goldens and writes `target/image-diff/scripting-contact-sheet.png`
//! (one row per picture); a failed comparison writes `target/image-diff/scripting-gate-<name>.png`
//! (golden | actual | difference x 8).

use engine_sdk::{VarDef, Vars};
use physics_core::{DVec3, World, WorldConfig};
use physics_demo::play::PlaySession;
use physics_demo::pool::{SceneDesc, scene_camera};
use physics_demo::pool_render::render_pool;
use physics_demo::{Camera, Image, render};
use physics_materials::{SurfaceLibrary, SurfaceState, Swatch, render_spheres};
use scripted_demos::{
    PoolScripting, ScriptedSim, SimHost, default_color, draw_world, surface_color,
};
use std::path::{Path, PathBuf};

const SIZE: (u32, u32) = (320, 180);

fn asset(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/scripts")
            .join(name),
    )
    .unwrap()
}

fn script_file(tag: &str, text: &str) -> PathBuf {
    // One directory per call: the tests run on parallel threads.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!("arc-gate-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join("s.rhai");
    std::fs::write(&p, text).unwrap();
    p
}

fn must_replace(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "script has no `{from}`");
    text.replacen(from, to, 1)
}

/// The scene script after `ticks` ticks, drawn from the side.
fn scene_pic(text: &str, spawn_every: i64, ticks: u32, cam: &Camera) -> Image {
    let mut vars = Vars::new();
    vars.register(VarDef::int(
        "scene.spawn_every",
        "ticks between spawns",
        spawn_every,
        1,
        600,
    ))
    .unwrap();
    vars.register(VarDef::text("scene.note", "a note", "none"))
        .unwrap();
    let host = SimHost::new(World::new(WorldConfig::default()), vars);
    let mut sim = ScriptedSim::open(&script_file("scene", text), host, 1).unwrap();
    for _ in 0..ticks {
        sim.tick();
    }
    assert!(sim.last_error.is_none());
    let h = sim.host.borrow();
    render(
        &draw_world(&h.world, |b| match b.kind {
            physics_core::BodyKind::Static if b.position.y < 0.0 => [88, 96, 110],
            physics_core::BodyKind::Static => [176, 138, 92],
            physics_core::BodyKind::Dynamic => default_color(b),
        }),
        cam,
        SIZE.0,
        SIZE.1,
    )
}

fn scene_cam() -> Camera {
    Camera {
        eye: DVec3::new(2.3, 1.7, 2.9),
        target: DVec3::new(0.0, 0.5, 0.0),
        tan_half_fov: 0.36,
    }
}

/// The pool script playing `shots` shots, then 60 steps more.
fn pool_pic(text: &str, shots: usize) -> Image {
    let mut s = PlaySession::new(&SceneDesc::default()).unwrap();
    let mut sc = PoolScripting::open(&script_file("pool", text), 1000).unwrap();
    sc.autoplay = true;
    sc.attach(&mut s);
    for _ in 0..200_000 {
        for _ in 0..4 {
            s.tick();
        }
        sc.drive(&mut s);
        if s.shots().len() >= shots {
            break;
        }
    }
    assert!(sc.last_error.is_none(), "{:?}", sc.last_error);
    for _ in 0..60 {
        s.tick();
    }
    render_pool(&s.game, &scene_camera("break"), SIZE.0, SIZE.1, 2)
}

/// A materials script on `library`, drawn at `tick` by each body's look.
fn materials_pic(text: &str, library: SurfaceLibrary, tick: u32, cam: &Camera) -> Image {
    let host = SimHost::new(World::new(WorldConfig::default()), Vars::new())
        .with_surfaces(library)
        .unwrap();
    let mut sim = ScriptedSim::open(&script_file("mat", text), host, 1).unwrap();
    for _ in 0..tick {
        sim.tick();
    }
    assert!(sim.last_error.is_none(), "{:?}", sim.last_error);
    let h = sim.host.borrow();
    render(
        &draw_world(&h.world, |b| surface_color(&h, b)),
        cam,
        SIZE.0,
        SIZE.1,
    )
}

fn slide_cam() -> Camera {
    Camera {
        eye: DVec3::new(-0.5, 2.6, 1.9),
        target: DVec3::new(-0.5, 0.0, 0.0),
        tan_half_fov: 0.42,
    }
}

fn fracture_cam() -> Camera {
    Camera {
        eye: DVec3::new(0.0, 1.5, 2.9),
        target: DVec3::new(0.0, 0.2, 0.0),
        tan_half_fov: 0.4,
    }
}

/// Felt, wood, steel and glass at five states, shaded by the PBR reference.
fn sheet_pic(wet: f64, heat: f64) -> Image {
    let lib = SurfaceLibrary::starter();
    let dry = SurfaceState::default();
    let states = [
        dry,
        SurfaceState {
            wetness: wet,
            ..dry
        },
        SurfaceState { wear: 1.0, ..dry },
        SurfaceState { heat, ..dry },
    ];
    let sw: Vec<Swatch> = ["felt", "wood", "steel", "glass"]
        .iter()
        .flat_map(|n| {
            let s = lib.surfaces[lib.index(n).unwrap()].clone();
            states.iter().map(move |st| Swatch { look: s.look(st) })
        })
        .collect();
    let (w, h, rgb) = render_spheres(&sw, 4, 80);
    Image {
        width: w,
        height: h,
        rgb,
    }
}

/// A named change that must be rejected.
type Control = (&'static str, Box<dyn Fn() -> Image>);

struct Pic {
    name: &'static str,
    golden: fn() -> Image,
    /// CPU ray traced pictures are exact; the PBR sheet uses libm (`powf`, `exp`) and may differ
    /// by a level between platforms.
    exact: bool,
    controls: Vec<Control>,
}

fn pictures() -> Vec<Pic> {
    let pool = || asset("pool.rhai");
    let slide = || asset("materials_slide.rhai");
    let frac = || asset("materials_fracture.rhai");
    vec![
        Pic {
            name: "pool",
            golden: || pool_pic(&asset("pool.rhai"), 3),
            exact: true,
            controls: vec![
                (
                    "seed",
                    Box::new(move || pool_pic(&must_replace(&pool(), "rack(7)", "rack(8)"), 3)),
                ),
                (
                    "break power",
                    Box::new(move || pool_pic(&must_replace(&pool(), "{ 0.9 }", "{ 0.6 }"), 3)),
                ),
                ("one shot fewer", Box::new(move || pool_pic(&pool(), 2))),
                (
                    "scratch rule: ball in hand after every shot",
                    Box::new(move || {
                        pool_pic(
                            &must_replace(
                                &pool(),
                                "    let me = this.player;",
                                "    ball_in_hand();\n    let me = this.player;",
                            ),
                            3,
                        )
                    }),
                ),
            ],
        },
        Pic {
            name: "scene",
            golden: || scene_pic(&asset("scene.rhai"), 30, 300, &scene_cam()),
            exact: true,
            controls: vec![
                (
                    "spawn rate (variable)",
                    Box::new(|| scene_pic(&asset("scene.rhai"), 20, 300, &scene_cam())),
                ),
                (
                    "ball radius (script)",
                    Box::new(|| {
                        scene_pic(
                            &must_replace(&asset("scene.rhai"), "0.08, 0.4", "0.12, 0.4"),
                            30,
                            300,
                            &scene_cam(),
                        )
                    }),
                ),
                (
                    "table height (script)",
                    Box::new(|| {
                        scene_pic(
                            &must_replace(
                                &asset("scene.rhai"),
                                "0.4, 0.0, 1.0, 0.05",
                                "0.3, 0.0, 1.0, 0.05",
                            ),
                            30,
                            300,
                            &scene_cam(),
                        )
                    }),
                ),
                (
                    "a later moment",
                    Box::new(|| scene_pic(&asset("scene.rhai"), 30, 420, &scene_cam())),
                ),
                (
                    "camera",
                    Box::new(|| {
                        scene_pic(
                            &asset("scene.rhai"),
                            30,
                            300,
                            &Camera {
                                eye: DVec3::new(2.5, 1.7, 2.9),
                                ..scene_cam()
                            },
                        )
                    }),
                ),
            ],
        },
        Pic {
            name: "slide",
            golden: || {
                materials_pic(
                    &asset("materials_slide.rhai"),
                    SurfaceLibrary::starter(),
                    60,
                    &slide_cam(),
                )
            },
            exact: true,
            controls: vec![
                (
                    "no heat on the steel block",
                    Box::new(move || {
                        materials_pic(
                            &must_replace(
                                &slide(),
                                "set_heat(this.hot, 900.0)",
                                "set_heat(this.hot, 0.0)",
                            ),
                            SurfaceLibrary::starter(),
                            60,
                            &slide_cam(),
                        )
                    }),
                ),
                (
                    "no puddle",
                    Box::new(move || {
                        materials_pic(
                            &must_replace(
                                &slide(),
                                "add_zone(-0.4, 0.0, 0.1, 3.0, 0.5, 0.5, 1.0, 0.0);",
                                "",
                            ),
                            SurfaceLibrary::starter(),
                            60,
                            &slide_cam(),
                        )
                    }),
                ),
                (
                    "wet block dry",
                    Box::new(move || {
                        materials_pic(
                            &must_replace(
                                &slide(),
                                "set_wetness(this.wet, 1.0)",
                                "set_wetness(this.wet, 0.0)",
                            ),
                            SurfaceLibrary::starter(),
                            60,
                            &slide_cam(),
                        )
                    }),
                ),
                (
                    "wood grips more when wet (library)",
                    Box::new(|| {
                        let mut l = SurfaceLibrary::starter();
                        let i = l.index("wood").unwrap();
                        l.surfaces[i].wetting.grip = 1.0;
                        materials_pic(&asset("materials_slide.rhai"), l, 60, &slide_cam())
                    }),
                ),
                (
                    "felt colour (library)",
                    Box::new(|| {
                        let mut l = SurfaceLibrary::starter();
                        let i = l.index("felt").unwrap();
                        l.surfaces[i].appearance.albedo = [0.2, 0.05, 0.05];
                        materials_pic(&asset("materials_slide.rhai"), l, 60, &slide_cam())
                    }),
                ),
            ],
        },
        Pic {
            name: "fracture",
            golden: || {
                materials_pic(
                    &asset("materials_fracture.rhai"),
                    SurfaceLibrary::starter(),
                    45,
                    &fracture_cam(),
                )
            },
            exact: true,
            controls: vec![
                (
                    "glass threshold too high to break",
                    Box::new(|| {
                        let mut l = SurfaceLibrary::starter();
                        let i = l.index("glass").unwrap();
                        l.surfaces[i].breakable.as_mut().unwrap().threshold = 1.0e6;
                        materials_pic(&asset("materials_fracture.rhai"), l, 45, &fracture_cam())
                    }),
                ),
                (
                    "plate not breakable",
                    Box::new(|| {
                        let mut l = SurfaceLibrary::starter();
                        let i = l.index("ceramic").unwrap();
                        l.surfaces[i].breakable = None;
                        materials_pic(&asset("materials_fracture.rhai"), l, 45, &fracture_cam())
                    }),
                ),
                (
                    "ball dropped from lower",
                    Box::new(move || {
                        materials_pic(
                            &must_replace(&frac(), "ball(0.4, 1.0)", "ball(0.4, 0.5)"),
                            SurfaceLibrary::starter(),
                            45,
                            &fracture_cam(),
                        )
                    }),
                ),
                (
                    "shards kicked harder (library)",
                    Box::new(|| {
                        let mut l = SurfaceLibrary::starter();
                        let i = l.index("glass").unwrap();
                        l.surfaces[i].breakable.as_mut().unwrap().kick = 0.4;
                        materials_pic(&asset("materials_fracture.rhai"), l, 45, &fracture_cam())
                    }),
                ),
            ],
        },
        Pic {
            name: "sheet",
            golden: || sheet_pic(1.0, 900.0),
            exact: false,
            controls: vec![
                (
                    "wetness 0.6 instead of 1",
                    Box::new(|| sheet_pic(0.6, 900.0)),
                ),
                (
                    "heat 600 K instead of 900",
                    Box::new(|| sheet_pic(1.0, 600.0)),
                ),
                ("no heat", Box::new(|| sheet_pic(1.0, 0.0))),
            ],
        },
    ]
}

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.png"))
}

fn read_png(path: &Path) -> Option<Image> {
    let file = std::fs::File::open(path).ok()?;
    let mut r = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some(Image {
        width: info.width,
        height: info.height,
        rgb: buf,
    })
}

/// `(pixels over `level`, largest channel difference)`.
fn diff(a: &Image, b: &Image, level: u8) -> (usize, u8) {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let (mut over, mut max) = (0, 0);
    for (p, q) in a.rgb.chunks(3).zip(b.rgb.chunks(3)) {
        let d = (0..3).map(|k| p[k].abs_diff(q[k])).max().unwrap_or(0);
        over += usize::from(d > level);
        max = max.max(d);
    }
    (over, max)
}

/// Exact pictures: at most 0.02 percent of the pixels over 2 levels, none over 24. The PBR sheet:
/// at most 0.5 percent over 3 levels, none over 24 (platform libm).
fn within_bound(a: &Image, b: &Image, exact: bool) -> bool {
    let (level, per) = if exact { (2, 5000) } else { (3, 200) };
    let (over, max) = diff(a, b, level);
    over * per <= (a.width * a.height) as usize && max <= 24
}

fn triptych(a: &Image, b: &Image) -> Image {
    let d = Image {
        width: a.width,
        height: a.height,
        rgb: a
            .rgb
            .iter()
            .zip(&b.rgb)
            .map(|(p, q)| p.abs_diff(*q).saturating_mul(8))
            .collect(),
    };
    Image::sheet(&[a.clone(), b.clone(), d], 3)
}

fn artifact_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/image-diff")
}

#[test]
fn update_goldens_and_write_the_contact_sheet() {
    if std::env::var("ARC_UPDATE_GOLDENS").is_err() {
        return;
    }
    let mut rows = Vec::new();
    for p in pictures() {
        let new = (p.golden)();
        let old = read_png(&golden_path(p.name)).unwrap_or_else(|| new.clone());
        new.write_png(&golden_path(p.name)).unwrap();
        rows.push(triptych(&old, &new));
    }
    // One row per picture: old | new | difference x 8.
    let w = rows[0].width;
    let h: u32 = rows.iter().map(|r| r.height).sum();
    let mut rgb = Vec::new();
    for r in &rows {
        assert_eq!(r.width, w);
        rgb.extend_from_slice(&r.rgb);
    }
    let sheet = Image {
        width: w,
        height: h,
        rgb,
    };
    sheet
        .write_png(&artifact_dir().join("scripting-contact-sheet.png"))
        .unwrap();
}

#[test]
fn the_pictures_match_their_goldens() {
    if std::env::var("ARC_UPDATE_GOLDENS").is_ok() {
        return;
    }
    for p in pictures() {
        let golden = read_png(&golden_path(p.name))
            .unwrap_or_else(|| panic!("no golden for {}: run with ARC_UPDATE_GOLDENS=1", p.name));
        let actual = (p.golden)();
        if !within_bound(&golden, &actual, p.exact) {
            let out = artifact_dir().join(format!("scripting-gate-{}.png", p.name));
            let _ = triptych(&golden, &actual).write_png(&out);
            panic!(
                "{} differs from its golden: {:?}; see {}",
                p.name,
                diff(&golden, &actual, 2),
                out.display()
            );
        }
    }
}

#[test]
fn every_negative_control_is_rejected() {
    for p in pictures() {
        let Some(golden) = read_png(&golden_path(p.name)) else {
            if std::env::var("ARC_UPDATE_GOLDENS").is_ok() {
                return;
            }
            panic!("no golden for {}", p.name);
        };
        for (what, make) in &p.controls {
            let c = make();
            assert!(
                !within_bound(&golden, &c, p.exact),
                "{}: the control `{what}` was accepted ({:?}): the gate checks nothing",
                p.name,
                diff(&golden, &c, 2)
            );
        }
    }
}
