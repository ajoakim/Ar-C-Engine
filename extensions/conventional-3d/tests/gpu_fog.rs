//! Froxel volumetric fog in the conventional scene on a real GPU (Phase 28, VOL-01 to VOL-03): a
//! row of pillars between the camera and a low sun, cascaded shadows on, so the fog shows light
//! shafts; per-pass timings; fog under TAA with a moving camera. Skips without a hardware
//! adapter. With `ARC_FOG_PNG_DIR` set the pictures are written for inspection.
#![allow(clippy::result_large_err)]

use conventional_3d::procedural::{cube_mesh, plane_mesh};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, FogSettings, RenderBackend, Runtime};

const SIZE: (u32, u32) = (640, 360);
const BASE: DVec3 = DVec3::new(1.0e6, 0.0, 0.0);
/// Direction (azimuth, radians) the camera looks along and the sun stands in.
const AZ: f32 = 0.0;

#[derive(Clone)]
struct Shot {
    fog: Option<FogSettings>,
    shadows: bool,
    taa: bool,
    /// Camera x drift per frame in metres (a sideways pan).
    drift: f64,
    elevation_deg: f32,
}

impl Shot {
    fn new() -> Self {
        Self {
            fog: Some(shaft_fog()),
            shadows: true,
            taa: false,
            drift: 0.0,
            elevation_deg: 22.0,
        }
    }
}

fn shaft_fog() -> FogSettings {
    FogSettings {
        density: 0.035,
        anisotropy: 0.65,
        near_m: 0.5,
        max_distance_m: 60.0,
        grid: [96, 54, 64],
        history_weight: 0.0,
        ambient: 0.6,
        ..FogSettings::uniform(0.035)
    }
}

impl App for Shot {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let plane = plane_mesh(200.0);
        let ground = res.create_lit_mesh("ground", &plane.vertices, &plane.indices)?;
        let gm = scene.add_material(Material {
            base_color: [0.3, 0.32, 0.28, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        scene
            .items
            .push(RenderItem::new(ground, WorldPos::new(root, BASE)?).with_material(gm));
        let cube = cube_mesh(1.0);
        let mesh = res.create_lit_mesh("pillar", &cube.vertices, &cube.indices)?;
        let pm = scene.add_material(Material {
            base_color: [0.55, 0.5, 0.45, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        // Pillars across the view 14 m ahead (towards +X, the sun's side), 1.2 m wide and 9 m
        // tall, 3.4 m apart.
        for i in -4i32..=4 {
            let mut item = RenderItem::new(
                mesh,
                WorldPos::new(root, BASE + DVec3::new(14.0, 4.5, f64::from(i) * 3.4))?,
            )
            .with_material(pm);
            item.scale = Vec3::new(1.2, 9.0, 1.2);
            scene.items.push(item);
        }
        let e = self.elevation_deg.to_radians();
        let to_sun = Vec3::new(e.cos() * AZ.cos(), e.sin(), e.cos() * AZ.sin());
        scene.light = DirectionalLight {
            direction: -to_sun,
            color: [3.2, 2.9, 2.5],
            intensity: 1.0,
            ambient: [0.25, 0.3, 0.4],
            specular: 0.0,
        };
        scene.clear_color = [0.0, 0.0, 0.0, 1.0];
        scene.post = Some(engine_sdk::PostSettings {
            exposure_ev: -1.2,
            fog: self.fog.clone(),
            taa: self.taa.then(engine_sdk::TaaSettings::default),
            ..engine_sdk::PostSettings::default()
        });
        if self.shadows {
            scene.shadows = engine_sdk::ShadowSettings {
                enabled: true,
                max_distance: 60.0,
                caster_distance: 40.0,
                ..engine_sdk::ShadowSettings::default()
            };
        }
        scene.camera = Camera::new(WorldPos::new(root, BASE + DVec3::new(0.0, 2.0, 0.0))?);
        // Looking along +X: forward is -Z rotated by -90 degrees about Y.
        scene.camera.orientation =
            Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2) * Quat::from_rotation_x(0.1);
        Ok(())
    }

    fn update(&mut self, _dt: f64, s: &mut SceneState) -> AppControl {
        if self.drift != 0.0 {
            let root = s.frames.root();
            let p = s.camera.position.local();
            if let Ok(w) = WorldPos::new(root, p + DVec3::new(0.0, 0.0, self.drift)) {
                s.camera.position = w;
            }
        }
        AppControl::Continue
    }
}

struct Run {
    rgba: Vec<u8>,
    gpu_ms: Vec<(String, f64)>,
}

fn write_png(name: &str, rgba: &[u8]) {
    if let Ok(dir) = std::env::var("ARC_FOG_PNG_DIR") {
        std::fs::create_dir_all(&dir).expect("dir");
        let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png")))
            .expect("png");
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), SIZE.0, SIZE.1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("header")
            .write_image_data(rgba)
            .expect("data");
    }
}

fn render(shot: &Shot, frames: usize, name: &str) -> Option<Run> {
    let backend = WgpuBackend::new_offscreen(SIZE.0, SIZE.1).ok()?;
    if backend.capabilities().software
        || backend
            .adapter_summary()
            .to_lowercase()
            .contains("paravirtual")
        || !backend.capabilities().compute
    {
        println!("SKIP: software, paravirtual or no compute");
        return None;
    }
    let mut app = shot.clone();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..frames {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    // The GPU timings arrive a few frames late: run a few more frames until they do.
    let mut gpu_ms = Vec::new();
    for _ in 0..40 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        if let Some(g) = rt.backend_mut().timings().gpu {
            gpu_ms = g
                .passes
                .as_slice()
                .iter()
                .map(|(n, ms)| ((*n).to_string(), *ms))
                .collect();
            if gpu_ms.iter().any(|(n, _)| n == "fog-apply") || shot.fog.is_none() {
                break;
            }
        }
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    write_png(name, &rgba);
    Some(Run { rgba, gpu_ms })
}

fn luma(rgba: &[u8], x: u32, y: u32) -> f32 {
    let i = ((y * SIZE.0 + x) * 4) as usize;
    0.2126 * f32::from(rgba[i]) + 0.7152 * f32::from(rgba[i + 1]) + 0.0722 * f32::from(rgba[i + 2])
}

/// Standard deviation of the luminance along row `y` between columns `x0` and `x1`.
fn row_contrast(rgba: &[u8], y: u32, x0: u32, x1: u32) -> f32 {
    let v: Vec<f32> = (x0..x1).map(|x| luma(rgba, x, y)).collect();
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    (v.iter().map(|a| (a - mean) * (a - mean)).sum::<f32>() / v.len() as f32).sqrt()
}

#[test]
fn the_fog_shows_light_shafts_through_the_cascade_shadows() {
    let shot = Shot::new();
    let Some(shafts) = render(&shot, 6, "shafts_on") else {
        return;
    };
    let mut no_shadow = shot.clone();
    no_shadow.shadows = false;
    let flat = render(&no_shadow, 6, "shafts_no_shadows").expect("render");
    let mut none = shot.clone();
    none.fog = None;
    let clear = render(&none, 6, "shafts_no_fog").expect("render");
    // Above the pillars' tops the fog is in the open: rows near the top of the picture.
    let (a, b) = (
        row_contrast(&shafts.rgba, 150, 40, 600),
        row_contrast(&flat.rgba, 150, 40, 600),
    );
    println!("row contrast: shadowed fog {a}, unshadowed fog {b}");
    // The shadowed fog is structured by the pillars' shadow volumes; without shadows only the
    // pillars themselves vary the row.
    let diff: f32 = shafts
        .rgba
        .chunks(4)
        .zip(flat.rgba.chunks(4))
        .map(|(p, q)| (f32::from(p[1]) - f32::from(q[1])).abs())
        .sum::<f32>()
        / (SIZE.0 * SIZE.1) as f32;
    let fog_vs_clear: f32 = shafts
        .rgba
        .chunks(4)
        .zip(clear.rgba.chunks(4))
        .map(|(p, q)| (f32::from(p[1]) - f32::from(q[1])).abs())
        .sum::<f32>()
        / (SIZE.0 * SIZE.1) as f32;
    println!("mean green difference: shadows vs none {diff}, fog vs clear {fog_vs_clear}");
    assert!(fog_vs_clear > 3.0, "the fog is visible: {fog_vs_clear}");
    assert!(diff > 1.5, "the cascade shadows change the fog: {diff}");
    // Per-pass GPU timings of the fog are published (when the adapter reports timestamps).
    println!("gpu passes: {:?}", shafts.gpu_ms);
    if !shafts.gpu_ms.is_empty() {
        for pass in ["fog-inject", "fog-light", "fog-integrate", "fog-apply"] {
            assert!(
                shafts.gpu_ms.iter().any(|(n, _)| n == pass),
                "{pass} is timed: {:?}",
                shafts.gpu_ms
            );
        }
    }
}

#[test]
fn the_fog_composes_with_taa_and_a_moving_camera() {
    let mut shot = Shot::new();
    shot.taa = true;
    shot.drift = 0.05;
    if let Some(f) = shot.fog.as_mut() {
        f.history_weight = 0.85;
    }
    let Some(moving) = render(&shot, 20, "taa_moving") else {
        return;
    };
    let mut still = shot.clone();
    still.drift = 0.0;
    let still = render(&still, 20, "taa_still").expect("render");
    let mut plain = shot.clone();
    plain.taa = false;
    plain.drift = 0.0;
    if let Some(f) = plain.fog.as_mut() {
        f.history_weight = 0.0;
    }
    let plain = render(&plain, 20, "taa_off_still").expect("render");
    let mean = |a: &[u8], b: &[u8]| {
        a.chunks(4)
            .zip(b.chunks(4))
            .map(|(p, q)| (f32::from(p[1]) - f32::from(q[1])).abs())
            .sum::<f32>()
            / (SIZE.0 * SIZE.1) as f32
    };
    let (d_still, d_move) = (
        mean(&still.rgba, &plain.rgba),
        mean(&moving.rgba, &plain.rgba),
    );
    println!("difference to the unfiltered still frame: still {d_still}, moving {d_move}");
    // The reprojected history keeps the fog at the same brightness: no black or blown-out frame.
    let avg =
        |a: &[u8]| a.chunks(4).map(|p| f32::from(p[1])).sum::<f32>() / (SIZE.0 * SIZE.1) as f32;
    let (a_m, a_p) = (avg(&moving.rgba), avg(&plain.rgba));
    println!("mean green: moving {a_m}, plain {a_p}");
    assert!((a_m - a_p).abs() < 0.15 * a_p, "{a_m} vs {a_p}");
    assert!(d_still < 12.0, "{d_still}");
}
