//! Planet frame baseline (Phase 22 plan 22-01): bit-exact hashes of the generated-planet reference
//! views (desert, ice, airless rocky at orbit, limb and near-surface, HDR post on, GPU cull as the
//! app configures it) captured BEFORE the render graph migration. The hash file is hardware adapter
//! output on this machine: a bit-exact hash holds only for the adapter that wrote it, so the hashes
//! are compared on a hardware adapter only. On a software adapter (WARP, lavapipe; the planetary
//! pipeline renders there, audited in Phase 81, ADR-0098) the same views are rendered and checked
//! instead: not black, and the GPU-cull desert view equals the CPU-cull one within a small tolerance.
//!
//! - `ARC_UPDATE_GOLDENS=1`: write `tests/golden/<os>/frame_baseline_planet_hashes.txt`.
//! - `ARC_REQUIRE_GOLDENS=1`: a missing hash file fails instead of skipping.
//! - `ARC_SOFTWARE=1`: render on the software adapter (the checks described above).
//! - `ARC_BASELINE_DIR=<dir>`: also write every view as a PNG there.

#[path = "support/review_view.rs"]
mod view;

use std::path::{Path, PathBuf};

use engine_render::RenderBackend;
use engine_render_wgpu::WgpuBackend;
use engine_sdk::{Engine, EngineConfig, Runtime};
use planetary_app::{AppSettings, PlanetaryApp};
use planetary_core::{Archetype, PlanetProfile, PlanetTerrain};

const W: u32 = 320;
const H: u32 = 180;

fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The view and whether it came from a software adapter.
fn render(arch: Archetype, pose: &view::Pose, gpu_cull: bool) -> Option<(Vec<u8>, bool)> {
    let made = if env_flag("ARC_SOFTWARE") {
        WgpuBackend::new_offscreen_software(W, H)
    } else {
        WgpuBackend::new_offscreen(W, H)
    };
    let backend = match made {
        Ok(b) => b,
        Err(e) => {
            assert!(!env_flag("ARC_REQUIRE_ADAPTER"), "no adapter: {e}");
            println!("SKIP frame_baseline_planet: no adapter: {e}");
            return None;
        }
    };
    let software = backend.capabilities().software;
    let profile = PlanetProfile::from_seed(1, Some(arch));
    let mut s = AppSettings::default();
    s.set_generated(&profile).expect("generated planet");
    s.terrain.gpu_cull = gpu_cull;
    s.terrain.morph_enabled = true;
    s.terrain.settle_each_frame = true;
    s.viewport_width = W;
    s.viewport_height = H;
    s.post = true;
    s.sun = view::pose_sun(pose.sun);
    let (seed, params) = (s.terrain.world_seed, s.terrain.terrain);
    let radius = profile.radius_earth * 6_371_000.0;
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
    Some((rgba, software))
}

fn hash_file() -> PathBuf {
    let os = if cfg!(windows) { "windows" } else { "linux" };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(os)
        .join("frame_baseline_planet_hashes.txt")
}

#[test]
fn planet_frame_baseline_hashes_are_unchanged() {
    let dir = std::env::var("ARC_BASELINE_DIR").ok().map(PathBuf::from);
    let mut lines = Vec::new();
    let mut software = false;
    let mut desert: Vec<(String, Vec<u8>)> = Vec::new();
    let runs = [
        (Archetype::Desert, false),
        (Archetype::Ice, false),
        (Archetype::RockyAirless, false),
        (Archetype::Desert, true),
    ];
    for (arch, gpu_cull) in runs {
        for pose in view::POSES.iter().take(3) {
            let Some((img, sw)) = render(arch, pose, gpu_cull) else {
                return;
            };
            software = sw;
            assert!(
                img.chunks(4).any(|p| p[..3] != [0, 0, 0]),
                "{arch:?} {} rendered black",
                pose.name
            );
            let cull = if gpu_cull { "_gpucull" } else { "" };
            let name = format!("{}{cull}_{}", arch.name(), pose.name);
            if let Some(d) = &dir {
                std::fs::create_dir_all(d).expect("dir");
                view::write_png(&d.join(format!("{name}.png")), &img, W, H);
            }
            lines.push(format!("{name} {:016x}", fnv(&img)));
            if arch == Archetype::Desert {
                desert.push((format!("{}{cull}", pose.name), img));
            }
        }
    }
    if software {
        // A bit-exact hash is per adapter; here the GPU cull must show what the CPU cull shows.
        for (name, a) in desert.iter().filter(|(n, _)| !n.ends_with("_gpucull")) {
            let (_, b) = desert
                .iter()
                .find(|(n, _)| *n == format!("{name}_gpucull"))
                .expect("gpu cull view");
            let bad = a
                .chunks(4)
                .zip(b.chunks(4))
                .filter(|(p, q)| (0..4).any(|c| p[c].abs_diff(q[c]) > 4))
                .count();
            assert!(
                (bad as f64) / f64::from(W * H) <= 0.005,
                "{name}: gpu cull differs from cpu cull in {bad} pixels"
            );
        }
        return;
    }
    let text = lines.join("\n") + "\n";
    let path = hash_file();
    if env_flag("ARC_UPDATE_GOLDENS") {
        std::fs::write(&path, &text).expect("write hashes");
        println!("wrote {}", path.display());
        return;
    }
    let Ok(golden) = std::fs::read_to_string(&path) else {
        assert!(
            !env_flag("ARC_REQUIRE_GOLDENS"),
            "no hashes at {}",
            path.display()
        );
        println!("SKIP no hashes at {}", path.display());
        return;
    };
    assert_eq!(
        text, golden,
        "planet reference views changed against the baseline"
    );
}
