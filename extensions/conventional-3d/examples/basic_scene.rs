//! Conventional 3D reference app: a lit, textured glTF scene with a directional light
//! and a fly camera, built on the SDK only.
//!
//! Controls: WASD/arrows move, E/Space up, Q/Ctrl down, Shift boost,
//! hold right mouse button to look, Esc quits.
//!
//! Usage: `basic_scene [--model <path.glb>] [--headless <frames>] [--instances <n>]
//! [--gpu-instancing] [--hzb]`. `--instances` adds `n` copies of a cube as one instance bucket
//! (one draw call); `--gpu-instancing` culls them on the GPU into indirect draws; `--hzb` adds
//! depth-pyramid occlusion culling (needs `--gpu-instancing`).
//!
//! Shadows (off by default): `--shadows` renders cascaded sun shadows (`--shadow-res <n>`, a power
//! of two from 256 to 8192, and `--shadow-distance <m>` set the cascade resolution and reach),
//! `--contact-shadows` adds screen-space contact shadows. F3 shows the cost per pass
//! (`shadow-cascades`, `contact-shadows`) with the `egui-overlay` feature.
//!
//! Lights and occlusion (Phase 26, all off by default): `--lights <n>` adds `n` small point lights
//! around the props, `--cluster` culls them per view cluster on the GPU, `--local-shadows` lets the
//! most important of them cast shadows, `--ao` adds ambient occlusion and `--probes` replaces the
//! constant ambient with a baked probe volume.
#![allow(clippy::result_large_err)]

use std::path::PathBuf;

use conventional_3d::instances::grid_batch;
use conventional_3d::procedural::{cube_mesh, plane_mesh, procedural_cube_model};
use conventional_3d::{
    FlyCamera, ImportLimits, ModelAssets, ModelLoader, SceneBuilder, upload_registered,
};
use engine_sdk::prelude::*;
use engine_sdk::tracing;
use engine_sdk::{Engine, EngineConfig, EntityId, NullBackend, Runtime, WindowConfig};

const USAGE: &str = "usage: basic_scene [--model <path>] [--headless <frames>] [--instances <n>] [--gpu-instancing] [--hzb] [--shadows] [--contact-shadows] [--shadow-res <n>] [--shadow-distance <m>] [--lights <n>] [--cluster] [--local-shadows] [--ao] [--probes] [--taa] [--render-scale <0.5..1>] [--oit] [--tonemap <aces|reinhard|clamp|filmic|neutral>] [--vignette <0..1>] [--lut <file.cube>] [--auto-exposure-hist] [--atmosphere] [--sun-elevation <deg>] [--aerial-scale <k>] [--compute-atmosphere] [--fog <density>] [--fog-g <g>] [--fog-distance <m>]";

struct BasicScene {
    loader: Option<ModelLoader>,
    model_path: PathBuf,
    builder: Option<SceneBuilder>,
    fly: FlyCamera,
    spinner: Option<EntityId>,
    angle: f32,
    base: DVec3,
    quit: bool,
    instances: usize,
    gpu_instancing: bool,
    hzb: bool,
    shadows: engine_sdk::ShadowSettings,
    contact: bool,
    lights: usize,
    cluster: bool,
    local_shadows: bool,
    ao: bool,
    probes: bool,
    /// Image quality (Phase 27): the HDR chain is switched on when any of these is set.
    iq: ImageQuality,
    /// Outdoor sky (Phase 28): the atmosphere with a time-of-day sun.
    sky: SkyOptions,
    /// Froxel volumetric fog (Phase 28), off unless `--fog` is given.
    fog: Option<engine_sdk::FogSettings>,
    /// F3 toggles the overlay (feature `egui-overlay`).
    overlay_on: bool,
    #[cfg(feature = "egui-overlay")]
    report: Option<engine_sdk::DiagnosticsSnapshot>,
}

/// The Phase 28 command-line options: the atmosphere, its sun and the aerial perspective.
#[derive(Clone, Copy)]
struct SkyOptions {
    on: bool,
    elevation_deg: f32,
    aerial_scale: f32,
    compute: bool,
}

impl Default for SkyOptions {
    fn default() -> Self {
        Self {
            on: false,
            elevation_deg: 35.0,
            aerial_scale: 1.0,
            compute: false,
        }
    }
}

/// Height of the camera above the ground plane at `base` in metres.
fn camera_height(scene: &SceneState, base: DVec3) -> f32 {
    (scene.camera.position.local().y - base.y).max(0.0) as f32
}

impl SkyOptions {
    /// The atmosphere for a camera `height` above the ground (the planet centre follows the
    /// camera every frame).
    fn atmosphere(&self, height: f32) -> engine_sdk::AtmosphereSettings {
        engine_sdk::AtmosphereSettings {
            aerial_distance_scale: self.aerial_scale,
            compute_tables: self.compute,
            ..engine_sdk::AtmosphereSettings::ground_scene(
                self.elevation_deg.to_radians(),
                0.9,
                height,
            )
        }
    }
}

/// The Phase 27 command-line options.
#[derive(Default)]
struct ImageQuality {
    taa: bool,
    render_scale: Option<f32>,
    oit: bool,
    tonemap: Option<engine_sdk::Tonemap>,
    vignette: f32,
    lut: Option<PathBuf>,
    hist: bool,
}

impl ImageQuality {
    fn any(&self) -> bool {
        self.taa
            || self.render_scale.is_some()
            || self.oit
            || self.tonemap.is_some()
            || self.vignette > 0.0
            || self.lut.is_some()
            || self.hist
    }

    fn post(&self) -> Result<engine_sdk::PostSettings, SdkError> {
        let mut p = engine_sdk::PostSettings::default();
        if let Some(t) = self.tonemap {
            p.tonemap = t;
        }
        if self.taa || self.render_scale.is_some() {
            p.taa = Some(engine_sdk::TaaSettings {
                render_scale: self.render_scale.unwrap_or(1.0),
                ..engine_sdk::TaaSettings::default()
            });
        }
        p.grade.vignette = self.vignette;
        if let Some(path) = &self.lut {
            let text = std::fs::read_to_string(path).map_err(|e| SdkError::App(e.to_string()))?;
            p.grade.lut = Some(
                engine_sdk::ColorLut::from_cube(&text).map_err(|e| SdkError::App(e.to_string()))?,
            );
        }
        if self.hist {
            p.auto_exposure = Some(engine_sdk::AutoExposure {
                histogram: true,
                ..engine_sdk::AutoExposure::earth_like()
            });
        }
        Ok(p)
    }
}

impl BasicScene {
    fn new(model_path: PathBuf) -> Self {
        Self {
            loader: None,
            model_path,
            builder: None,
            fly: FlyCamera::new(),
            spinner: None,
            angle: 0.0,
            base: DVec3::new(1.0e6, 0.0, 0.0),
            quit: false,
            instances: 0,
            gpu_instancing: false,
            hzb: false,
            shadows: engine_sdk::ShadowSettings {
                max_distance: 80.0,
                caster_distance: 60.0,
                ..engine_sdk::ShadowSettings::default()
            },
            contact: false,
            lights: 0,
            cluster: false,
            local_shadows: false,
            ao: false,
            probes: false,
            iq: ImageQuality::default(),
            sky: SkyOptions::default(),
            fog: None,
            overlay_on: false,
            #[cfg(feature = "egui-overlay")]
            report: None,
        }
    }
}

impl App for BasicScene {
    #[cfg(feature = "egui-overlay")]
    fn overlay_frame(&mut self) -> Option<engine_sdk::DiagnosticsSnapshot> {
        self.report.clone()
    }

    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let mut loader = ModelLoader::new(1).map_err(|e| SdkError::App(e.to_string()))?;
        let ticket = loader.load(&self.model_path, ImportLimits::default());
        // Resources exist only during setup (ADR-0007), so block on the import job here.
        let model = match loader.wait(ticket) {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!(error = %e, "model import failed, using procedural cube");
                procedural_cube_model()
            }
        };
        self.loader = Some(loader);

        // Route through the asset registry, then upload from the registered handles.
        let mut assets = ModelAssets::new();
        let registered = assets
            .register("basic_scene/model", model)
            .map_err(|e| SdkError::App(e.to_string()))?;
        let uploaded = upload_registered(res, scene, &assets, &registered)?;

        let plane = plane_mesh(40.0);
        let ground_mesh = res.create_lit_mesh("ground", &plane.vertices, &plane.indices)?;
        let ground_mat = scene.add_material(Material {
            base_color: [0.35, 0.37, 0.4, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;

        let base = self.base;
        let mut builder = SceneBuilder::new(scene.frames.root());
        builder.spawn_mesh(ground_mesh, ground_mat, Transform::from_translation(base))?;
        for x in -1i32..=1 {
            for z in -1i32..=1 {
                let pos = base + DVec3::new(f64::from(x) * 3.0, 0.5, f64::from(z) * 3.0);
                let yaw = (x * 3 + z + 4) as f32 * 0.35;
                let t = Transform::new(pos, Quat::from_rotation_y(yaw), Vec3::ONE);
                let root = builder.spawn_nodes(&registered.nodes, &uploaded, t)?;
                if x == 0 && z == 0 {
                    self.spinner = Some(root);
                }
            }
        }
        self.builder = Some(builder);

        if self.instances > 0 {
            let cube = cube_mesh(0.8);
            let mesh = res.create_lit_mesh("instance-cube", &cube.vertices, &cube.indices)?;
            let mat = scene.add_material(Material {
                base_color: [0.85, 0.5, 0.3, 1.0],
                base_color_texture: None,
                ..Material::default()
            })?;
            let center = base + DVec3::new(0.0, 0.5, -20.0);
            let batch = grid_batch(
                mesh,
                mat,
                &cube,
                scene.frames.root(),
                center,
                self.instances,
                2.5,
            )
            .map_err(|e| SdkError::App(e.to_string()))?;
            scene.instances.push(batch);
            scene.instancing.gpu_cull = self.gpu_instancing;
            scene.instancing.occlusion = self.hzb && self.gpu_instancing;
        }

        scene.light = DirectionalLight {
            direction: Vec3::new(-0.5, -1.0, -0.3).normalize(),
            color: [1.0, 0.97, 0.9],
            intensity: 1.0,
            ambient: [0.15, 0.15, 0.18],
            specular: 0.0,
        };
        scene.shadows = self.shadows;
        scene.contact_shadows.enabled = self.contact;
        let root = scene.frames.root();
        for i in 0..self.lights {
            let a = i as f64 * 2.399;
            let r = 2.0 + (i % 7) as f64 * 1.5;
            let h = i as f32 * 0.37;
            scene.lights.push(engine_sdk::Light::Point {
                position: WorldPos::new(root, base + DVec3::new(r * a.cos(), 1.2, r * a.sin()))?,
                color: [
                    0.5 + 0.5 * h.sin(),
                    0.5 + 0.5 * (h + 2.1).sin(),
                    0.5 + 0.5 * (h + 4.2).sin(),
                ],
                intensity: 1.5,
                range: 4.0,
            });
        }
        scene.clusters.enabled = self.cluster;
        scene.local_shadows.enabled = self.local_shadows;
        scene.ao.enabled = self.ao;
        if self.iq.any() || self.sky.on || self.fog.is_some() {
            scene.post = Some(self.iq.post()?);
            scene.oit.enabled = self.iq.oit;
        }
        if let (Some(f), Some(p)) = (&self.fog, scene.post.as_mut()) {
            p.fog = Some(f.clone());
        }
        if self.sky.on {
            // Sun colour and sky ambient from the atmosphere (transmittance to the top, the
            // planet's shadow and the sky irradiance), so the lit scene agrees with the sky.
            let height = 2.5;
            let a = self.sky.atmosphere(height);
            let tables = engine_sdk::AtmosphereTables::build(&a);
            let sun = tables.sun_light(&a, height);
            let s = a.sun_direction;
            scene.light = DirectionalLight {
                direction: -Vec3::from(s),
                color: sun.color,
                intensity: 1.0,
                ambient: sun.ambient,
                specular: 0.0,
            };
            if let Some(p) = scene.post.as_mut() {
                p.atmosphere = Some(a);
            }
        }
        if self.probes {
            // Every prop is a 1 m box; the sky is a two-tone gradient.
            let occluders: Vec<engine_sdk::Occluder> = (-1i32..=1)
                .flat_map(|x| (-1i32..=1).map(move |z| (x, z)))
                .map(|(x, z)| {
                    let c = base + DVec3::new(f64::from(x) * 3.0, 0.5, f64::from(z) * 3.0);
                    engine_sdk::Occluder {
                        min: c - DVec3::splat(0.5),
                        max: c + DVec3::splat(0.5),
                    }
                })
                .collect();
            let sky = |v: Vec3| {
                if v.y > 0.0 {
                    [0.35, 0.45, 0.6]
                } else {
                    [0.12, 0.11, 0.1]
                }
            };
            scene.probes = Some(
                engine_sdk::bake_probe_volume(
                    base + DVec3::new(-8.0, 0.25, -8.0),
                    1.0,
                    [17, 4, 17],
                    128,
                    &sky,
                    &occluders,
                )
                .map_err(|e| SdkError::App(e.to_string()))?,
            );
            scene.probe_settings.enabled = true;
        }
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        let cam_pos = WorldPos::new(scene.frames.root(), base + DVec3::new(0.0, 2.5, 9.0))?;
        scene.camera = Camera::new(cam_pos);
        self.fly.pitch = -0.2;
        self.fly.update(0.0, &mut scene.camera)?;
        Ok(())
    }

    fn input(&mut self, event: &InputEvent, _scene: &mut SceneState) {
        self.fly.handle_input(event);
        match event {
            InputEvent::KeyPressed {
                key: KeyCode::F3,
                repeat: false,
            } => self.overlay_on = !self.overlay_on,
            InputEvent::KeyPressed {
                key: KeyCode::Escape,
                ..
            }
            | InputEvent::CloseRequested => self.quit = true,
            _ => {}
        }
    }

    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        if self.quit {
            return AppControl::Exit;
        }
        #[cfg(feature = "egui-overlay")]
        {
            self.report = self.overlay_on.then(|| {
                let mut r = engine_sdk::gpu_report(&scene.caps, &scene.timings.backend);
                for line in &scene.shader_notes {
                    r = r.note(line.clone());
                }
                r
            });
        }
        if let Err(e) = self.fly.update(dt, &mut scene.camera) {
            tracing::warn!(error = %e, "fly camera update failed");
        }
        let height = camera_height(scene, self.base);
        if let Some(a) = scene.post.as_mut().and_then(|p| p.atmosphere.as_mut()) {
            a.planet_center = [0.0, -(a.planet_radius_m + height), 0.0];
        }
        if let Some(f) = scene.post.as_mut().and_then(|p| p.fog.as_mut()) {
            f.camera_height_m = height;
        }
        self.angle += dt as f32;
        if let (Some(builder), Some(spinner)) = (self.builder.as_mut(), self.spinner) {
            let t = Transform::new(
                self.base + DVec3::new(0.0, 0.5, 0.0),
                Quat::from_rotation_y(self.angle),
                Vec3::ONE,
            );
            if let Err(e) = builder.set_local(spinner, t) {
                tracing::warn!(error = %e, "spinner update failed");
            }
        }
        if let Some(builder) = self.builder.as_mut()
            && let Err(e) = builder.flush(&mut scene.items)
        {
            tracing::warn!(error = %e, "scene flush failed");
        }
        AppControl::Continue
    }
}

fn main() -> Result<(), SdkError> {
    let mut model_path = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/textured_cube.glb"
    ));
    let mut headless: Option<u32> = None;
    let (mut instances, mut gpu_instancing, mut hzb) = (0usize, false, false);
    let mut shadows = engine_sdk::ShadowSettings {
        max_distance: 80.0,
        caster_distance: 60.0,
        ..engine_sdk::ShadowSettings::default()
    };
    let mut contact = false;
    let (mut lights, mut cluster, mut local_shadows, mut ao, mut probes) =
        (0usize, false, false, false, false);
    let mut iq = ImageQuality::default();
    let mut sky = SkyOptions::default();
    let mut fog: Option<engine_sdk::FogSettings> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => {
                let n = args
                    .next()
                    .and_then(|v| v.parse::<u32>().ok())
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
                headless = Some(n);
            }
            "--instances" => {
                instances = args
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
            }
            "--gpu-instancing" => gpu_instancing = true,
            "--hzb" => hzb = true,
            "--shadows" => shadows.enabled = true,
            "--contact-shadows" => contact = true,
            "--lights" => {
                lights = args
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
            }
            "--cluster" => cluster = true,
            "--local-shadows" => local_shadows = true,
            "--ao" => ao = true,
            "--probes" => probes = true,
            "--fog" => {
                let d: f32 = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f32| v.is_finite() && (0.0..=10.0).contains(v))
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
                fog.get_or_insert_with(|| engine_sdk::FogSettings::uniform(d))
                    .density = d;
            }
            "--fog-g" => {
                let g: f32 = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f32| v.is_finite() && v.abs() < 0.99)
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
                fog.get_or_insert_with(|| engine_sdk::FogSettings::uniform(0.02))
                    .anisotropy = g;
            }
            "--fog-distance" => {
                let d: f32 = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f32| v.is_finite() && *v > 2.0)
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
                fog.get_or_insert_with(|| engine_sdk::FogSettings::uniform(0.02))
                    .max_distance_m = d;
            }
            "--atmosphere" => sky.on = true,
            "--compute-atmosphere" => sky.compute = true,
            "--sun-elevation" => {
                sky.elevation_deg = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f32| v.is_finite() && (-90.0..=90.0).contains(v))
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
            }
            "--aerial-scale" => {
                sky.aerial_scale = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .filter(|v: &f32| v.is_finite() && (0.0..=1.0e4).contains(v))
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
            }
            "--taa" => iq.taa = true,
            "--oit" => iq.oit = true,
            "--auto-exposure-hist" => iq.hist = true,
            "--render-scale" => {
                iq.render_scale = Some(
                    args.next()
                        .and_then(|v| v.parse::<f32>().ok())
                        .ok_or_else(|| SdkError::App(USAGE.into()))?,
                );
            }
            "--vignette" => {
                iq.vignette = args
                    .next()
                    .and_then(|v| v.parse::<f32>().ok())
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
            }
            "--lut" => {
                iq.lut = Some(PathBuf::from(
                    args.next().ok_or_else(|| SdkError::App(USAGE.into()))?,
                ));
            }
            "--tonemap" => {
                use engine_sdk::Tonemap;
                iq.tonemap = Some(match args.next().as_deref() {
                    Some("aces") => Tonemap::Aces,
                    Some("reinhard") => Tonemap::Reinhard,
                    Some("clamp") => Tonemap::Clamp,
                    Some("filmic") => Tonemap::Filmic,
                    Some("neutral") => Tonemap::Neutral,
                    _ => return Err(SdkError::App(USAGE.into())),
                });
            }
            "--shadow-res" => {
                shadows.resolution = args
                    .next()
                    .and_then(|v| v.parse::<u32>().ok())
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
            }
            "--shadow-distance" => {
                shadows.max_distance = args
                    .next()
                    .and_then(|v| v.parse::<f32>().ok())
                    .ok_or_else(|| SdkError::App(USAGE.into()))?;
            }
            "--model" => {
                let p = args.next().ok_or_else(|| SdkError::App(USAGE.into()))?;
                model_path = PathBuf::from(p);
            }
            _ => return Err(SdkError::App(USAGE.into())),
        }
    }

    let mut app = BasicScene::new(model_path);
    app.instances = instances;
    app.gpu_instancing = gpu_instancing;
    app.hzb = hzb;
    app.shadows = shadows;
    app.contact = contact;
    app.lights = lights;
    app.cluster = cluster;
    app.local_shadows = local_shadows;
    app.ao = ao;
    app.probes = probes;
    app.iq = iq;
    app.sky = sky;
    app.fog = fog;
    if let Some(n) = headless {
        let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new())?;
        rt.setup(&mut app)?;
        for _ in 0..n {
            rt.frame(&mut app, 1.0 / 60.0)?;
        }
        let draws = rt
            .backend()
            .last_frame()
            .map_or(0, |f| f.passes.iter().map(|p| p.draws.len()).sum::<usize>());
        let submitted = rt.backend().submitted_count();
        println!(
            "basic_scene headless: {n} frames, {draws} draws in last frame, {submitted} submits"
        );
        if let Some(s) = rt.backend().shadows() {
            println!(
                "basic_scene headless: shadows {} ({} cascades of {}), contact shadows {}",
                if s.settings.enabled { "on" } else { "off" },
                s.cascades.len(),
                s.settings.resolution,
                if s.contact.enabled { "on" } else { "off" },
            );
        }
        let l = rt.backend().lighting();
        println!(
            "basic_scene headless: {} lights, clusters {}, local shadows {}, ao {}, probes {}",
            rt.backend().lights().len(),
            if l.cluster.is_some() { "on" } else { "off" },
            l.local_shadows.as_ref().map_or(0, |s| s.slots.len()),
            if l.ao.is_some() { "on" } else { "off" },
            if l.probes.is_some() { "on" } else { "off" },
        );
        if let Some(p) = &app.iq.any().then(|| app.iq.post()).transpose()? {
            println!(
                "basic_scene headless: post on, taa {} (render scale {}), oit {}, tonemap {:?}, vignette {}, lut {}, histogram exposure {}",
                if p.taa.is_some() { "on" } else { "off" },
                p.taa.map_or(1.0, |t| t.render_scale),
                if app.iq.oit { "on" } else { "off" },
                p.tonemap,
                p.grade.vignette,
                if p.grade.lut.is_some() { "on" } else { "off" },
                if p.auto_exposure.is_some_and(|a| a.histogram) {
                    "on"
                } else {
                    "off"
                },
            );
        }
        if instances > 0 {
            let (buckets, total) = rt.backend().instance_counts();
            println!("basic_scene headless: {total} instances in {buckets} bucket(s)");
        }
        rt.shutdown()?;
        if draws == 0 {
            return Err(SdkError::App("headless run produced zero draws".into()));
        }
        return Ok(());
    }
    run_app(
        app,
        AppConfig {
            window: WindowConfig {
                title: "conventional-3d basic scene".into(),
                ..Default::default()
            },
            ..Default::default()
        },
    )
}
