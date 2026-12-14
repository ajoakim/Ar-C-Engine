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
    use_lod: bool,
    size: (u32, u32),
    made: Option<meadow::Populated>,
    camera: DVec3,
    triangles: usize,
}

impl App for Scene {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let made = meadow::populate(res, scene, self.use_lod)?;
        if !self.with_instances {
            scene.instances.clear();
        }
        self.made = Some(made);
        meadow::sky(scene);
        scene.instancing.gpu_cull = self.gpu_cull;
        let root = scene.frames.root();
        self.camera = DVec3::new(-34.0, 9.0, 44.0);
        scene.camera = Camera::new(WorldPos::new(root, self.camera)?);
        scene.camera.orientation = Quat::from_rotation_y(-0.83) * Quat::from_rotation_x(-0.13);
        Ok(())
    }

    fn update(&mut self, _dt: f64, s: &mut SceneState) -> AppControl {
        if let Some(made) = self
            .made
            .as_mut()
            .filter(|_| self.with_instances && self.use_lod)
        {
            let view = meadow::lod_view(self.size.1);
            s.instances = made
                .lod
                .iter_mut()
                .flat_map(|b| b.select(self.camera, &view))
                .collect();
            self.triangles = made.lod.iter().map(|b| b.triangles_last()).sum();
        }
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

struct Shot {
    rgba: Vec<u8>,
    total: usize,
    full_triangles: usize,
    triangles: usize,
    visible: u32,
    draws: u32,
}

fn render(gpu_cull: bool, with_instances: bool, use_lod: bool, name: &str) -> Option<Shot> {
    let (backend, size) = adapter()?;
    let mut app = Scene {
        gpu_cull,
        with_instances,
        use_lod,
        size,
        made: None,
        camera: DVec3::ZERO,
        triangles: 0,
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..3 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    // The GPU cull's counter comes from an asynchronous readback: slow adapters need more frames.
    let mut t = rt.backend_mut().timings();
    for _ in 0..600 {
        if t.instances_visible > 0 || !with_instances {
            break;
        }
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        t = rt.backend_mut().timings();
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    write_png(name, size, &rgba);
    let made = app.made.as_ref().expect("populated");
    Some(Shot {
        rgba,
        total: made.total,
        full_triangles: made.full_triangles,
        triangles: app.triangles,
        visible: t.instances_visible,
        draws: t.instance_draws,
    })
}

#[test]
fn the_meadow_draws_its_instances_and_both_culls_agree() {
    let Some(gpu) = render(true, true, false, "meadow_gpu_cull") else {
        return;
    };
    let cpu = render(false, true, false, "meadow_cpu_cull").expect("adapter");
    let bare = render(false, false, false, "meadow_bare").expect("adapter");
    println!(
        "meadow: {} instances, visible gpu {} cpu {}, draws {}/{}",
        gpu.total, gpu.visible, cpu.visible, gpu.draws, cpu.draws
    );
    assert!(gpu.total > 5_000, "{}", gpu.total);
    assert_eq!(gpu.draws, 4);
    assert_eq!(cpu.draws, 4);
    assert_eq!(gpu.visible, cpu.visible);
    assert!(gpu.visible > 1_000);
    let bad = gpu
        .rgba
        .iter()
        .zip(&cpu.rgba)
        .filter(|(a, b)| a.abs_diff(**b) > 2)
        .count();
    assert!(
        (bad as f64) < 0.002 * gpu.rgba.len() as f64,
        "{bad} channels differ between the culls"
    );
    let changed = gpu
        .rgba
        .iter()
        .zip(&bare.rgba)
        .filter(|(a, b)| a.abs_diff(**b) > 12)
        .count();
    assert!(
        (changed as f64) > 0.04 * gpu.rgba.len() as f64,
        "foliage covers too little: {changed}"
    );
}

/// Phase 84: the same meadow with level selection draws fewer triangles and the picture stays
/// close to the full-detail one.
#[test]
fn level_of_detail_draws_fewer_triangles_and_the_picture_stays_close() {
    let Some(full) = render(false, true, false, "meadow_full_detail") else {
        return;
    };
    let lod = render(false, true, true, "meadow_lod").expect("adapter");
    println!(
        "lod: {} of {} triangles, draws {} (full {})",
        lod.triangles, lod.full_triangles, lod.draws, full.draws
    );
    assert_eq!(lod.total, full.total);
    assert!(
        lod.triangles * 10 < lod.full_triangles * 7,
        "level selection should save at least 30 percent: {} of {}",
        lod.triangles,
        lod.full_triangles
    );
    assert!(lod.draws > full.draws, "levels are separate buckets");
    let far = lod
        .rgba
        .iter()
        .zip(&full.rgba)
        .filter(|(a, b)| a.abs_diff(**b) > 40)
        .count();
    println!(
        "lod: {far} of {} channels differ by more than 40",
        lod.rgba.len()
    );
    assert!(
        (far as f64) < 0.02 * lod.rgba.len() as f64,
        "the lod picture drifted: {far}"
    );
}
