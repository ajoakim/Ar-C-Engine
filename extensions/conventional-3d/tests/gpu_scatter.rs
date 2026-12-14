//! The demonstration meadow (terrain, conifers, broadleaf trees, grass, rice; phase 83, ADR-0099)
//! on a real adapter, hardware or software: instances are drawn, the GPU cull equals the CPU cull,
//! and with `ARC_SCATTER_PNG_DIR` set the pictures are written for inspection. Skips without an
//! adapter unless `ARC_REQUIRE_ADAPTER=1`.
#![allow(clippy::result_large_err)]

mod support;

use engine_render_wgpu::WgpuBackend;
use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, RenderBackend, Runtime};
use support::meadow;

/// Hardware renders the full picture; a software rasteriser a quarter-size one (it is the same
/// scene, ten times slower).
const SIZE: (u32, u32) = (960, 540);
const SOFT: (u32, u32) = (320, 180);

struct Scene {
    gpu_cull: bool,
    with_instances: bool,
    total: usize,
}

impl App for Scene {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        self.total = meadow::populate(res, scene)?;
        if !self.with_instances {
            scene.instances.clear();
        }
        meadow::sky(scene);
        scene.instancing.gpu_cull = self.gpu_cull;
        let root = scene.frames.root();
        scene.camera = Camera::new(WorldPos::new(root, DVec3::new(-34.0, 9.0, 44.0))?);
        scene.camera.orientation = Quat::from_rotation_y(-0.83) * Quat::from_rotation_x(-0.13);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn adapter() -> Option<(WgpuBackend, (u32, u32))> {
    let hard = if std::env::var("ARC_SOFTWARE").is_ok_and(|v| v == "1") {
        None
    } else {
        WgpuBackend::new_offscreen(SIZE.0, SIZE.1)
            .ok()
            .filter(|b| !b.capabilities().software)
    };
    if let Some(b) = hard {
        return Some((b, SIZE));
    }
    let soft = WgpuBackend::new_offscreen_software(SOFT.0, SOFT.1);
    if soft.is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "gpu_scatter: no adapter"
        );
        println!("SKIP gpu_scatter: no adapter");
    }
    soft.ok().map(|b| (b, SOFT))
}

fn write_png(name: &str, size: (u32, u32), rgba: &[u8]) {
    let Ok(dir) = std::env::var("ARC_SCATTER_PNG_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("dir");
    let file =
        std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("header")
        .write_image_data(rgba)
        .expect("data");
}

fn render(gpu_cull: bool, with_instances: bool, name: &str) -> Option<(Vec<u8>, usize, u32, u32)> {
    let (backend, size) = adapter()?;
    let mut app = Scene {
        gpu_cull,
        with_instances,
        total: 0,
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..3 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    // The GPU cull's counter comes from an asynchronous readback: slow adapters need more frames.
    let mut t = rt.backend_mut().timings();
    for _ in 0..600 {
        if t.instances_visible > 0 {
            break;
        }
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        t = rt.backend_mut().timings();
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    write_png(name, size, &rgba);
    Some((rgba, app.total, t.instances_visible, t.instance_draws))
}

#[test]
fn the_meadow_draws_its_instances_and_both_culls_agree() {
    let Some((gpu, total, gpu_visible, gpu_draws)) = render(true, true, "meadow_gpu_cull") else {
        return;
    };
    let (cpu, _, cpu_visible, cpu_draws) = render(false, true, "meadow_cpu_cull").expect("adapter");
    let (bare, ..) = render(false, false, "meadow_bare").expect("adapter");
    println!(
        "meadow: {total} instances, visible gpu {gpu_visible} cpu {cpu_visible}, draws {gpu_draws}/{cpu_draws}"
    );
    assert!(total > 5_000, "{total}");
    assert_eq!(gpu_draws, 4);
    assert_eq!(cpu_draws, 4);
    assert_eq!(gpu_visible, cpu_visible);
    assert!(gpu_visible > 1_000);
    let bad = gpu
        .iter()
        .zip(&cpu)
        .filter(|(a, b)| a.abs_diff(**b) > 2)
        .count();
    assert!(
        (bad as f64) < 0.002 * gpu.len() as f64,
        "{bad} channels differ between the culls"
    );
    let changed = gpu
        .iter()
        .zip(&bare)
        .filter(|(a, b)| a.abs_diff(**b) > 12)
        .count();
    assert!(
        (changed as f64) > 0.04 * gpu.len() as f64,
        "foliage covers too little: {changed}"
    );
}
