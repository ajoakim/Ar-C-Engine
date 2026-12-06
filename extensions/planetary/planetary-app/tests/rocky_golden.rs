//! Rocky-airless golden (Phase 20, ARCH-02 criterion 3). Captured before any desert work: a CPU
//! hash golden (palette, terrain samples, patch samples, mesh uv, params) and a GPU image-diff
//! golden at orbit, limb and near-surface poses. A mismatch means the airless world changed; fix
//! the shared change, never regenerate to pass.
//!
//! - `ARC_UPDATE_GOLDENS=1`: rewrite the goldens (only for an intended airless change).
//! - `ARC_REQUIRE_GOLDENS=1`: a missing image golden fails instead of skipping.
//! - `ARC_GEN_SOFTWARE=1`: render on the software adapter (default: hardware, WARP crashes here).
//! - `ARC_REQUIRE_ADAPTER=1`: a missing adapter fails instead of skipping.

#[path = "support/review_view.rs"]
mod view;

use std::io::Cursor;
use std::path::{Path, PathBuf};

use engine_render_wgpu::WgpuBackend;
use engine_sdk::{DVec3, Engine, EngineConfig, Runtime};
use planetary_app::{AppSettings, PlanetaryApp};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{Archetype, Face, PatchId, PlanetProfile, PlanetTerrain, build_patch};
use planetary_terrain::palette_rgba8_airless;

const CHANNEL_TOLERANCE: u8 = 4;
const MAX_BAD_FRACTION: f64 = 0.005;

fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn fnv_f(vals: impl IntoIterator<Item = f64>) -> u64 {
    let bytes: Vec<u8> = vals
        .into_iter()
        .flat_map(|v| v.to_bits().to_le_bytes())
        .collect();
    fnv(&bytes)
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    fn dir(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(self.unit(), self.unit(), self.unit());
            let l = v.length();
            if l > 0.1 && l <= 1.0 {
                return v / l;
            }
        }
    }
}

fn airless_settings() -> AppSettings {
    let profile = PlanetProfile::from_seed(1, Some(Archetype::RockyAirless));
    let mut s = AppSettings::default();
    s.set_generated(&profile).expect("generated planet");
    s
}

#[test]
fn rocky_airless_cpu_golden() {
    let s = airless_settings();
    let (seed, params) = (s.terrain.world_seed, s.terrain.terrain);
    let t = PlanetTerrain::new(seed, params, 16).expect("terrain");
    let mut lines = vec![format!("palette {:016x}", fnv(&palette_rgba8_airless(1)))];
    let mut rng = Rng(0x00A1_2E55);
    let samples: Vec<_> = (0..256).map(|_| t.sample(rng.dir())).collect();
    lines.push(format!(
        "sample_height {:016x}",
        fnv_f(samples.iter().map(|x| x.height))
    ));
    lines.push(format!(
        "sample_mask {:016x}",
        fnv_f(samples.iter().map(|x| x.mask))
    ));
    let ids = [
        PatchId::root(Face::PosX),
        PatchId::new(Face::PosY, 4, 5, 9).expect("id"),
        PatchId::new(Face::NegZ, 8, 100, 37).expect("id"),
    ];
    for id in ids {
        let h = fnv_f(t.patch_samples(id).iter().map(|x| x.height));
        lines.push(format!("patch_{:x} {h:016x}", id.raw()));
    }
    let model = LodModel::from_terrain(&t, DEFAULT_KAPPA);
    let mesh = build_patch(&t, &model, ids[1]);
    let uv = fnv_f(
        mesh.vertices
            .iter()
            .flat_map(|v| [f64::from(v.uv[0]), f64::from(v.uv[1])]),
    );
    lines.push(format!("mesh_uv {uv:016x}"));
    lines.push(format!(
        "params {:016x}",
        fnv_f([params.max_relief(), params.sea_level])
    ));
    let text = lines.join("\n") + "\n";
    let path = golden_dir().join("rocky_airless_cpu.txt");
    if env_flag("ARC_UPDATE_GOLDENS") {
        std::fs::write(&path, &text).expect("write golden");
    }
    let want = std::fs::read_to_string(&path).expect("golden (ARC_UPDATE_GOLDENS=1 creates it)");
    assert_eq!(
        text,
        want.replace("\r\n", "\n"),
        "rocky airless CPU output changed"
    );
}

fn platform_dir() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn read_png(path: &Path) -> (Vec<u8>, u32, u32) {
    let bytes = std::fs::read(path).expect("read golden");
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .expect("decode");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("size")];
    let info = reader.next_frame(&mut buf).expect("frame");
    buf.truncate(info.buffer_size());
    (buf, info.width, info.height)
}

const W: u32 = 320;
const H: u32 = 180;

fn render(pose: &view::Pose, backend: WgpuBackend) -> Vec<u8> {
    let mut s = airless_settings();
    s.terrain.morph_enabled = true;
    s.terrain.settle_each_frame = true;
    s.viewport_width = W;
    s.viewport_height = H;
    s.post = true;
    s.sun = view::pose_sun(pose.sun);
    let (seed, params) = (s.terrain.world_seed, s.terrain.terrain);
    let radius =
        PlanetProfile::from_seed(1, Some(Archetype::RockyAirless)).radius_earth * 6_371_000.0;
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    let mut app = PlanetaryApp::new(s).expect("app");
    rt.setup(&mut app).expect("setup");
    let (up, _, _) = view::frame();
    let t = PlanetTerrain::new(seed, params, 16).expect("terrain");
    let (pos, rot) = view::pose_camera(pose, radius + t.sample(up).height);
    app.set_pose_override(Some((pos, rot)));
    let (mut frames, mut stable) = (0u32, 0);
    while frames < 800 {
        rt.frame(&mut app, 1.0 / 30.0).expect("frame");
        frames += 1;
        let r = app.report();
        stable = if r.wanted_leaves == r.drawn_leaves && r.stream.pending == 0 {
            stable + 1
        } else {
            0
        };
        if frames >= 40 && stable >= 4 {
            break;
        }
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    app.shutdown();
    rgba
}

#[test]
fn rocky_airless_image_golden() {
    for pose in view::POSES.iter().take(3) {
        // Deviation from the plan: WARP crashes (STATUS_ILLEGAL_INSTRUCTION) on the planetary
        // pipeline on this machine, so the default is the hardware adapter; set
        // `ARC_GEN_SOFTWARE=1` for the software adapter. Goldens are per-machine GPU output.
        let backend = match if env_flag("ARC_GEN_SOFTWARE") {
            WgpuBackend::new_offscreen_software(W, H)
        } else {
            WgpuBackend::new_offscreen(W, H)
        } {
            Ok(b) => b,
            Err(e) => {
                assert!(!env_flag("ARC_REQUIRE_ADAPTER"), "no adapter: {e}");
                println!("SKIP rocky_golden: no adapter: {e}");
                return;
            }
        };
        let actual = render(pose, backend);
        let path = golden_dir()
            .join(platform_dir())
            .join(format!("rocky_airless_{}.png", pose.name));
        if env_flag("ARC_UPDATE_GOLDENS") {
            view::write_png(&path, &actual, W, H);
            println!("wrote golden {}", path.display());
            continue;
        }
        if !path.exists() {
            assert!(
                !env_flag("ARC_REQUIRE_GOLDENS"),
                "no golden at {}",
                path.display()
            );
            println!("SKIP no golden at {}", path.display());
            continue;
        }
        let (golden, gw, gh) = read_png(&path);
        assert_eq!((gw, gh), (W, H), "golden size");
        let bad = actual
            .chunks(4)
            .zip(golden.chunks(4))
            .filter(|(a, g)| (0..4).any(|c| a[c].abs_diff(g[c]) > CHANNEL_TOLERANCE))
            .count();
        if bad as f64 / f64::from(W * H) > MAX_BAD_FRACTION {
            let out = PathBuf::from("C:/development/gate-target/review20/golden-diff");
            std::fs::create_dir_all(&out).expect("dir");
            view::write_png(
                &out.join(format!("{}_actual.png", pose.name)),
                &actual,
                W,
                H,
            );
            let diff: Vec<u8> = actual
                .chunks(4)
                .zip(golden.chunks(4))
                .flat_map(|(a, g)| {
                    let d = (0..3).map(|c| a[c].abs_diff(g[c])).max().unwrap_or(0);
                    let v = d.saturating_mul(8);
                    [v, v, v, 255]
                })
                .collect();
            view::write_png(&out.join(format!("{}_diff.png", pose.name)), &diff, W, H);
            panic!(
                "rocky airless {} changed: {bad} pixels differ by more than {CHANNEL_TOLERANCE}",
                pose.name
            );
        }
    }
}
