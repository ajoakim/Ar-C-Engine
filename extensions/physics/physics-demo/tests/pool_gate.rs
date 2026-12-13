//! GAT-02: the visual regression gate of the pool scenes (ADR-0079, `docs/physics-visual-gate.md`).
//!
//! Each shipped scene is rendered at a fixed moment by the CPU ray tracer (no libm, no GPU, the
//! same bits on every platform) and compared with a golden PNG under `tests/golden`. The bound:
//! at most 0.02 percent of the pixels differ by more than 2 levels in a channel and none by more
//! than 24. The negative controls below each change one thing (a shot, the seed, a material, the
//! table, the camera, the moment) and must be rejected by the same bound; if the gate ever lets
//! one through it checks nothing and the test fails.
//!
//! `ARC_UPDATE_GOLDENS=1` rewrites the goldens and writes `target/image-diff/physics-contact-sheet.png`
//! (old | new | difference x 8 per scene); a failed comparison writes
//! `target/image-diff/physics-gate-<name>.png` (golden | actual | difference x 8).

use physics_core::{DVec3, MaterialTable};
use physics_demo::pool::{
    BREAK_SCENE, MATERIALS_RON, POCKET_SCENE, PoolGame, SPIN_SCENE, SceneDesc, scene_camera,
};
use physics_demo::pool_render::render_pool;
use physics_demo::{Camera, Image};
use std::path::{Path, PathBuf};

const SIZE: (u32, u32) = (320, 180);

/// One picture: a scene, a moment (steps from the start) and what to change for a control.
#[derive(Clone)]
struct Setup {
    name: &'static str,
    scene: SceneDesc,
    materials: MaterialTable,
    steps: u32,
    camera: Camera,
}

impl Setup {
    fn new(name: &'static str, ron: &str, steps: u32) -> Self {
        Self {
            name,
            scene: SceneDesc::from_ron(ron).unwrap(),
            materials: MaterialTable::from_ron(MATERIALS_RON).unwrap(),
            steps,
            camera: scene_camera(name),
        }
    }

    fn render(&self) -> Image {
        let mut g = PoolGame::with_materials(&self.scene, self.materials.clone()).unwrap();
        g.play_for(&self.scene.shots, self.steps).unwrap();
        render_pool(&g, &self.camera, SIZE.0, SIZE.1, 2)
    }
}

fn shipped() -> [Setup; 3] {
    [
        Setup::new("break", BREAK_SCENE, 90),
        Setup::new("spin", SPIN_SCENE, 75),
        Setup::new("pocket", POCKET_SCENE, 60),
    ]
}

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("pool_{name}.png"))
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

/// `(pixels over 2 levels, largest channel difference)`.
fn diff(a: &Image, b: &Image) -> (usize, u8) {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let mut over = 0;
    let mut max = 0;
    for (p, q) in a.rgb.chunks(3).zip(b.rgb.chunks(3)) {
        let d = (0..3).map(|k| p[k].abs_diff(q[k])).max().unwrap_or(0);
        over += usize::from(d > 2);
        max = max.max(d);
    }
    (over, max)
}

fn within_bound(a: &Image, b: &Image) -> bool {
    let (over, max) = diff(a, b);
    over * 5000 <= (a.width * a.height) as usize && max <= 24
}

/// golden | actual | difference x 8, side by side.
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/image-diff")
}

#[test]
fn update_goldens_and_write_the_contact_sheet() {
    if std::env::var("ARC_UPDATE_GOLDENS").is_err() {
        return;
    }
    let mut rows = Vec::new();
    for s in shipped() {
        let new = s.render();
        let old = read_png(&golden_path(s.name)).unwrap_or_else(|| Image {
            width: new.width,
            height: new.height,
            rgb: vec![128; new.rgb.len()],
        });
        let t = triptych(&old, &new);
        std::fs::create_dir_all(golden_path(s.name).parent().unwrap()).unwrap();
        new.write_png(&golden_path(s.name)).unwrap();
        rows.push(t);
    }
    std::fs::create_dir_all(artifact_dir()).unwrap();
    // Stack the rows (each triptych is as wide as the others).
    let (w, h) = (rows[0].width, rows[0].height);
    let mut rgb = Vec::new();
    for r in &rows {
        rgb.extend_from_slice(&r.rgb);
    }
    Image {
        width: w,
        height: h * rows.len() as u32,
        rgb,
    }
    .write_png(&artifact_dir().join("physics-contact-sheet.png"))
    .unwrap();
}

#[test]
fn the_pool_scenes_match_their_goldens() {
    for s in shipped() {
        let actual = s.render();
        let golden = read_png(&golden_path(s.name))
            .unwrap_or_else(|| panic!("missing golden {:?}", golden_path(s.name)));
        if !within_bound(&golden, &actual) {
            let _ = std::fs::create_dir_all(artifact_dir());
            let _ = triptych(&golden, &actual)
                .write_png(&artifact_dir().join(format!("physics-gate-{}.png", s.name)));
            panic!(
                "{}: {:?} pixels over 2 levels, max {}",
                s.name,
                diff(&golden, &actual).0,
                diff(&golden, &actual).1
            );
        }
    }
}

#[test]
fn the_gate_catches_visible_changes() {
    let [brk, spin, pocket] = shipped();
    let mut controls: Vec<(&str, Setup)> = Vec::new();
    let mut c = |what: &'static str, base: &Setup, f: &dyn Fn(&mut Setup)| {
        let mut s = base.clone();
        f(&mut s);
        controls.push((what, s));
    };
    c("break speed", &brk, &|s| s.scene.shots[0].speed = 8.5);
    c("break seed (rack order)", &brk, &|s| s.scene.seed = 8);
    c("break back spin", &brk, &|s| {
        s.scene.shots[0].offset = (0.0, -0.3)
    });
    c("break aim", &brk, &|s| s.scene.shots[0].aim = (1.0, 0.01));
    c("spin follow reduced", &spin, &|s| {
        s.scene.shots[0].offset = (0.0, 0.1)
    });
    c("spin cloth friction", &spin, &|s| {
        s.materials.pairs[1].props.kinetic_friction = 0.3;
        s.materials.pairs[1].props.static_friction = 0.35;
    });
    c("spin camera moved", &spin, &|s| {
        s.camera.eye += DVec3::new(0.05, 0.0, 0.0)
    });
    c("pocket aim", &pocket, &|s| s.scene.shots[0].aim.1 += 0.02);
    c("pocket hole size", &pocket, &|s| {
        s.scene.table.corner_half = 0.1
    });
    c("pocket rail height", &pocket, &|s| {
        s.scene.table.rail_height = 0.09
    });
    c("pocket moment", &pocket, &|s| s.steps += 3);
    c("pocket ball-ball restitution", &pocket, &|s| {
        s.materials.pairs[0].props.restitution = 0.5;
        s.materials.pairs[0].props.restitution_fast = 0.5;
    });
    assert!(controls.len() >= 9);
    for (what, s) in controls {
        let golden = read_png(&golden_path(s.name)).expect("golden");
        let img = s.render();
        println!("control `{what}`: {:?}", diff(&golden, &img));
        assert!(
            !within_bound(&golden, &img),
            "the gate let `{what}` through ({:?})",
            diff(&golden, &img)
        );
    }
    // And the untouched scene passes the very same bound.
    for s in shipped() {
        let golden = read_png(&golden_path(s.name)).expect("golden");
        assert!(within_bound(&golden, &s.render()), "{}", s.name);
    }
}
