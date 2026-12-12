//! The conventional scene (ground plane and a lit cube scatter, laid out with `grid_batch`) on a
//! real GPU: 100k instances take one draw call on the GPU-cull path and draw the same picture as
//! the CPU path (Phase 24, DRAW-05). Skips without a hardware adapter. With
//! `ARC_INSTANCE_PNG_DIR` set the pictures are written for inspection.
#![allow(clippy::result_large_err)]

use conventional_3d::instances::grid_batch;
use conventional_3d::procedural::{cube_mesh, plane_mesh};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, RenderBackend, Runtime};

const SIZE: (u32, u32) = (960, 540);

struct Scene {
    gpu_cull: bool,
}

impl App for Scene {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let base = DVec3::new(1.0e6, 0.0, 0.0);
        let root = scene.frames.root();
        let plane = plane_mesh(400.0);
        let ground = res.create_lit_mesh("ground", &plane.vertices, &plane.indices)?;
        let ground_mat = scene.add_material(Material {
            base_color: [0.35, 0.37, 0.4, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        scene
            .items
            .push(RenderItem::new(ground, WorldPos::new(root, base)?).with_material(ground_mat));
        let cube = cube_mesh(0.8);
        let mesh = res.create_lit_mesh("cube", &cube.vertices, &cube.indices)?;
        let mat = scene.add_material(Material {
            base_color: [0.85, 0.5, 0.3, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        let batch = grid_batch(
            mesh,
            mat,
            &cube,
            root,
            base + DVec3::new(0.0, 0.5, -20.0),
            100_000,
            2.5,
        )
        .map_err(|e| SdkError::App(e.to_string()))?;
        scene.instances.push(batch);
        scene.instancing.gpu_cull = self.gpu_cull;
        scene.light = DirectionalLight {
            direction: Vec3::new(-0.5, -1.0, -0.3).normalize(),
            color: [1.0, 0.97, 0.9],
            intensity: 1.0,
            ambient: [0.15, 0.15, 0.18],
            specular: 0.0,
        };
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        scene.camera = Camera::new(WorldPos::new(root, base + DVec3::new(0.0, 6.0, 12.0))?);
        scene.camera.orientation = Quat::from_rotation_x(-0.25);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn render(gpu_cull: bool, name: &str) -> Option<(Vec<u8>, u32, u32, u32)> {
    let backend = WgpuBackend::new_offscreen(SIZE.0, SIZE.1).ok()?;
    if backend.capabilities().software
        || backend
            .adapter_summary()
            .to_lowercase()
            .contains("paravirtual")
    {
        println!("SKIP: software or paravirtual adapter");
        return None;
    }
    let mut app = Scene { gpu_cull };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..12 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    let t = rt.backend_mut().timings();
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    if let Ok(dir) = std::env::var("ARC_INSTANCE_PNG_DIR") {
        std::fs::create_dir_all(&dir).expect("dir");
        let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png")))
            .expect("png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), SIZE.0, SIZE.1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("header")
            .write_image_data(&rgba)
            .expect("data");
    }
    Some((
        rgba,
        t.instances_total,
        t.instances_visible,
        t.instance_draws,
    ))
}

#[test]
fn the_conventional_scene_draws_100k_instances_with_one_call_and_matches_the_cpu_path() {
    let Some((gpu, total, drawn, draws)) = render(true, "conventional_100k_gpu") else {
        return;
    };
    let Some((cpu, _, cpu_drawn, cpu_draws)) = render(false, "conventional_100k_cpu") else {
        return;
    };
    println!(
        "gpu: total {total} drawn {drawn} draws {draws}; cpu: drawn {cpu_drawn} draws {cpu_draws}"
    );
    assert_eq!(total, 100_000);
    assert_eq!(draws, 1);
    assert_eq!(cpu_draws, 1);
    assert!(drawn > 0 && drawn < total);
    assert_eq!(drawn, cpu_drawn, "both culls keep the same instances");
    let bad = gpu
        .iter()
        .zip(&cpu)
        .filter(|(a, b)| a.abs_diff(**b) > 2)
        .count();
    println!(
        "conventional 100k: {bad} of {} channels differ by more than 2",
        gpu.len()
    );
    assert!((bad as f64) < 0.002 * gpu.len() as f64);
}
