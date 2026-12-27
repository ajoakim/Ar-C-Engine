//! Live material lab viewer (Phase 47, GPB-03, ADR-0062): the rendered sheet shown in a window.
//!
//! The image comes from the CPU renderer or the GPU pass (`lab.gpu`) and is drawn on one quad with
//! the engine's lit pipeline set to ambient 1 and no light, so the window shows the lab image
//! unchanged. Sheet and material selection go through [`Vars`](engine_sdk::Vars):
//! `lab.sheet` (a name from the sheets folder), `lab.material` (empty for the whole sheet, else
//! one sphere of that material), `lab.preset` (empty keeps the sheet's own rig, else a name from
//! [`PRESETS`]), `lab.labels` (empty keeps the sheet's, else `off`, `name` or `source`), `lab.gpu`,
//! `lab.threads` (CPU render threads, 0 = all cores), `lab.filter` (empty keeps the sheet's, else
//! `bilinear` or `trilinear`), `lab.environment` (empty keeps the sheet's, else `off`, `studio` or
//! `daylight`), `lab.depth`, `lab.self_shadow`, `lab.projection`, `lab.auto_exposure`, `lab.anti_tile` (empty keeps
//! the sheet's; ADR-0071), `lab.exposure` and `lab.ambient`; they can be set with `ARC_VARS`, from the console and with the
//! keys Up/Down (sheet), Left/Right (material), P (next preset), Enter (next label mode), Space
//! (CPU/GPU) and Esc (quit). The viewer renders on the frame thread when a variable changes.

use std::path::{Path, PathBuf};

use engine_sdk::prelude::*;
use engine_sdk::{
    AppControl, ComputeRunner, DirectionalLight, InputEvent, KeyCode, MeshHandle, TextureId,
    VarDef, VertexPosNormalUv, tracing,
};

use std::sync::Arc;

use crate::lab::{self, FilterMode, LabelMode, PRESETS, Sheet};
use crate::lab_assets;
use crate::lab_env::EnvMode;
use crate::lab_gpu::{GpuSheet, STORAGE_BUFFERS};

/// What the viewer shows at start.
#[derive(Debug, Clone)]
pub struct LabViewConfig {
    /// Folder of `*.sheet.ron` files offered by `lab.sheet`.
    pub sheets_dir: PathBuf,
    /// Folder of `*.material.ron` files (the starter set by default).
    pub materials_dir: PathBuf,
    /// Sheet name (file stem without `.sheet`) shown first.
    pub sheet: String,
    /// Material shown first as a single sphere; empty shows the sheet.
    pub material: String,
    /// Preset applied first (empty keeps each sheet's own).
    pub preset: String,
    /// Label mode first (`off`, `name`, `source`; empty keeps each sheet's own).
    pub labels: String,
    /// Texture filter first (`bilinear`, `trilinear`; empty keeps each sheet's own).
    pub filter: String,
    /// Environment first (`off`, `studio`, `daylight`; empty keeps each sheet's own).
    pub environment: String,
    /// Relief depth, self-shadow, sphere projection and auto exposure first (`standard|deep|
    /// displace`, `on|off`, `latlong|sinusoidal`, `on|off`; empty keeps each sheet's own).
    pub depth: String,
    /// See `depth`.
    pub self_shadow: String,
    /// See `depth`.
    pub projection: String,
    /// See `depth`.
    pub auto_exposure: String,
    /// Anti-tiling for the materials that do not choose (`on|off`; empty keeps the sheet's).
    pub anti_tile: String,
    /// Render with the GPU pass first.
    pub gpu: bool,
    /// Image width in pixels; the height follows the grid (a single material is square).
    pub width: u32,
    /// Initial window size, used for the aspect until the first resize event.
    pub window: (u32, u32),
    /// Directories whose `*.wgsl` edits reload the GPU pass at once (scanned every frame, ADR-0065);
    /// empty leaves reloading to `ARC_SHADER_RELOAD`, which also covers the quad pipeline.
    pub shader_dirs: Vec<PathBuf>,
}

impl Default for LabViewConfig {
    fn default() -> Self {
        Self {
            sheets_dir: Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sheets"),
            materials_dir: lab::default_materials_dir(),
            sheet: "starter".to_owned(),
            material: String::new(),
            preset: String::new(),
            labels: String::new(),
            filter: String::new(),
            environment: String::new(),
            depth: String::new(),
            self_shadow: String::new(),
            projection: String::new(),
            auto_exposure: String::new(),
            anti_tile: String::new(),
            gpu: false,
            width: 960,
            window: (1280, 720),
            shader_dirs: Vec::new(),
        }
    }
}

fn stems(dir: &Path, suffix: &str) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(suffix))
                .map(str::to_owned)
        })
        .collect();
    v.sort();
    v
}

/// The viewer application.
pub struct LabViewer {
    cfg: LabViewConfig,
    sheets: Vec<String>,
    materials: Vec<String>,
    presets: Vec<String>,
    runner: Option<ComputeRunner>,
    /// Render threads of the job system below (0 = all cores).
    jobs: Option<(usize, engine_sdk::JobSystem)>,
    dirty: bool,
    quit: bool,
    window: (u32, u32),
    aspect: f32,
    mesh: Option<MeshHandle>,
    textures: Vec<TextureId>,
    status: String,
    /// Failed shader edits (compute pass and quad pipeline), shown in the title and the overlay.
    shader_notes: Vec<String>,
    #[cfg(feature = "egui-overlay")]
    report: Option<engine_sdk::DiagnosticsSnapshot>,
    /// Graph and residency of the shown sheet (ADR-0064); freed when the next sheet loads.
    assets: Option<lab_assets::LoadedSheet>,
}

impl LabViewer {
    /// A viewer; the window opens in [`App::setup`].
    pub fn new(cfg: LabViewConfig) -> Self {
        let sheets = stems(&cfg.sheets_dir, ".sheet.ron");
        let materials = stems(&cfg.materials_dir, ".material.ron");
        let window = cfg.window;
        Self {
            cfg,
            sheets,
            materials,
            presets: PRESETS.iter().map(|p| (*p).to_owned()).collect(),
            assets: None,
            runner: None,
            jobs: None,
            dirty: true,
            quit: false,
            window,
            aspect: 1.5,
            mesh: None,
            textures: Vec::new(),
            status: String::new(),
            shader_notes: Vec::new(),
            #[cfg(feature = "egui-overlay")]
            report: None,
        }
    }

    /// Last status line (also the window title).
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Number of textures uploaded so far (each change uploads one; none are freed, see ADR-0062).
    pub fn uploads(&self) -> usize {
        self.textures.len()
    }

    fn render(&mut self, vars: &engine_sdk::Vars) -> Result<(lab::RenderedImage, String), String> {
        let name = vars.get_text("lab.sheet").unwrap_or("").to_owned();
        let material = vars.get_text("lab.material").unwrap_or("").to_owned();
        let gpu = vars.get_bool("lab.gpu").unwrap_or(false);
        let threads = usize::try_from(vars.get_int("lab.threads").unwrap_or(0)).unwrap_or(0);
        let (mut sheet, dir, models) = if material.is_empty() {
            let path = self.cfg.sheets_dir.join(format!("{name}.sheet.ron"));
            let s = lab::load_sheet(&path).map_err(|e| e.to_string())?;
            let dir = lab::sheet_materials_dir(&s, Some(&path));
            let models = lab::sheet_models_dir(&s, Some(&path));
            (s, dir, models)
        } else {
            (
                Sheet::single(&material, self.cfg.width),
                self.cfg.materials_dir.clone(),
                lab::default_models_dir(),
            )
        };
        let w = self.cfg.width.max(sheet.columns).max(16);
        let h = (w * sheet.rows / sheet.columns).max(sheet.rows).max(16);
        sheet.resolution = (w, h);
        let preset = vars.get_text("lab.preset").unwrap_or("");
        if !preset.is_empty() {
            sheet.apply_preset(preset).map_err(|e| e.to_string())?;
        }
        let labels = vars.get_text("lab.labels").unwrap_or("");
        if !labels.is_empty() {
            sheet.labels =
                LabelMode::parse(labels).ok_or("lab.labels must be off, name or source")?;
        }
        let filter = vars.get_text("lab.filter").unwrap_or("");
        if !filter.is_empty() {
            sheet.filter =
                FilterMode::parse(filter).ok_or("lab.filter must be bilinear or trilinear")?;
        }
        let environment = vars.get_text("lab.environment").unwrap_or("");
        if !environment.is_empty() {
            sheet.environment = EnvMode::parse(environment)
                .ok_or("lab.environment must be off, studio or daylight")?;
        }
        for (var, name) in [
            ("lab.depth", "depth"),
            ("lab.self_shadow", "self-shadow"),
            ("lab.projection", "projection"),
            ("lab.auto_exposure", "auto-exposure"),
            ("lab.anti_tile", "anti-tile"),
        ] {
            let value = vars.get_text(var).unwrap_or("");
            if !value.is_empty() {
                sheet
                    .set_option(name, value)
                    .map_err(|e| format!("{var}: {e}"))?;
            }
        }
        sheet.exposure *= vars.get_float("lab.exposure").unwrap_or(1.0) as f32;
        sheet.ambient *= vars.get_float("lab.ambient").unwrap_or(1.0) as f32;
        sheet.validate().map_err(|e| e.to_string())?;
        if let Some(mut old) = self.assets.take() {
            old.release().map_err(|e| e.to_string())?;
        }
        let loaded =
            lab_assets::load_sheet_assets(&sheet, &dir, &models).map_err(|e| e.to_string())?;
        let mats = Arc::clone(&loaded.materials);
        let out = (|| -> Result<_, String> {
            if gpu {
                if self.runner.is_none() {
                    let mut r = ComputeRunner::new().map_err(|e| e.to_string())?;
                    if !self.cfg.shader_dirs.is_empty() {
                        r.watch_shaders(&self.cfg.shader_dirs, 1);
                    }
                    self.runner = Some(r);
                }
                let runner = self.runner.as_mut().ok_or("no gpu")?;
                if !runner.supports(STORAGE_BUFFERS) {
                    return Err("this adapter cannot run the PBR pass".to_owned());
                }
                let adapter = runner.adapter();
                let (img, run) = GpuSheet::new(&sheet, &mats)
                    .and_then(|g| g.run_blocking(|b, p, r| runner.run(b, p, r)))
                    .map_err(|e| e.to_string())?;
                Ok((img, format!("gpu {adapter}, {:.1} ms", run.wall_ms)))
            } else {
                let img = if threads == 1 {
                    lab::render_sheet(&sheet, &mats)
                } else {
                    if self.jobs.as_ref().is_none_or(|(n, _)| *n != threads) {
                        self.jobs = Some((
                            threads,
                            lab::render_jobs(threads).map_err(|e| e.to_string())?,
                        ));
                    }
                    let jobs = &self.jobs.as_ref().ok_or("no jobs")?.1;
                    lab::render_sheet_jobs(jobs, &Arc::new(sheet.clone()), &mats)
                }
                .map_err(|e| e.to_string())?;
                Ok((
                    img,
                    format!(
                        "cpu, {} thread(s)",
                        if threads == 0 {
                            "all".to_owned()
                        } else {
                            threads.to_string()
                        }
                    ),
                ))
            }
        })();
        self.assets = Some(loaded);
        out
    }

    fn cycle(
        vars: &mut engine_sdk::Vars,
        name: &str,
        options: &[String],
        step: isize,
        allow_empty: bool,
    ) {
        let cur = vars.get_text(name).unwrap_or("").to_owned();
        let mut all: Vec<&str> = Vec::new();
        if allow_empty {
            all.push("");
        }
        all.extend(options.iter().map(String::as_str));
        if all.is_empty() {
            return;
        }
        let at = all.iter().position(|o| *o == cur).unwrap_or(0) as isize;
        let next = all[(at + step).rem_euclid(all.len() as isize) as usize];
        if let Err(e) = vars.set(name, next) {
            tracing::warn!(error = %e, "lab variable not set");
        }
    }
}

impl App for LabViewer {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let v = &mut scene.vars;
        let reg = |v: &mut engine_sdk::Vars, d: VarDef| {
            v.register(d).map_err(|e| SdkError::App(e.to_string()))
        };
        reg(
            v,
            VarDef::text(
                "lab.sheet",
                "Sheet shown (name in the sheets folder)",
                &self.cfg.sheet,
            ),
        )?;
        reg(
            v,
            VarDef::text(
                "lab.material",
                "One material as a single sphere; empty shows the sheet",
                &self.cfg.material,
            ),
        )?;
        reg(
            v,
            VarDef::text(
                "lab.preset",
                "Camera and light preset (studio, photo-rim, overcast); empty keeps the sheet's",
                &self.cfg.preset,
            ),
        )?;
        reg(
            v,
            VarDef::text(
                "lab.labels",
                "Labels under the spheres (off, name, source); empty keeps the sheet's",
                &self.cfg.labels,
            ),
        )?;
        reg(
            v,
            VarDef::text(
                "lab.filter",
                "Texture filter (bilinear, trilinear); empty keeps the sheet's",
                &self.cfg.filter,
            ),
        )?;
        reg(
            v,
            VarDef::text(
                "lab.environment",
                "Image-based lighting (off, studio, daylight); empty keeps the sheet's",
                &self.cfg.environment,
            ),
        )?;
        for (name, help, value) in [
            (
                "lab.depth",
                "Relief depth (standard, deep, displace); empty keeps the sheet's",
                &self.cfg.depth,
            ),
            (
                "lab.self_shadow",
                "Height-field self-shadowing (on, off); empty keeps the sheet's",
                &self.cfg.self_shadow,
            ),
            (
                "lab.projection",
                "Sphere texture layout (latlong, sinusoidal); empty keeps the sheet's",
                &self.cfg.projection,
            ),
            (
                "lab.auto_exposure",
                "Metered exposure (on, off); empty keeps the sheet's",
                &self.cfg.auto_exposure,
            ),
            (
                "lab.anti_tile",
                "Hex-tiled texture fetches (on, off); empty keeps the sheet's",
                &self.cfg.anti_tile,
            ),
        ] {
            reg(v, VarDef::text(name, help, value))?;
        }
        reg(
            v,
            VarDef::boolean(
                "lab.gpu",
                "Render with the GPU PBR pass instead of the CPU",
                self.cfg.gpu,
            ),
        )?;
        reg(
            v,
            VarDef::int(
                "lab.threads",
                "CPU render threads (0 = all cores, 1 = the calling thread only); the image is the same",
                0,
                0,
                256,
            ),
        )?;
        reg(
            v,
            VarDef::float(
                "lab.exposure",
                "Exposure multiplier on top of the sheet",
                1.0,
                0.05,
                16.0,
            ),
        )?;
        reg(
            v,
            VarDef::float(
                "lab.ambient",
                "Sky ambient multiplier on top of the sheet",
                1.0,
                0.0,
                8.0,
            ),
        )?;
        let n = |x: f32, y: f32, u: f32, w: f32| VertexPosNormalUv {
            position: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            uv: [u, w],
        };
        let quad = [
            n(-0.5, -0.5, 0.0, 1.0),
            n(0.5, -0.5, 1.0, 1.0),
            n(0.5, 0.5, 1.0, 0.0),
            n(-0.5, 0.5, 0.0, 0.0),
        ];
        self.mesh = Some(res.create_lit_mesh("lab-quad", &quad, &[0, 1, 2, 0, 2, 3])?);
        // Ambient 1 and no light: the lit pipeline returns the texel unchanged.
        scene.light = DirectionalLight {
            direction: Vec3::new(0.0, 0.0, -1.0),
            color: [1.0; 3],
            intensity: 0.0,
            ambient: [1.0; 3],
            specular: 0.0,
        };
        scene.clear_color = [0.0, 0.0, 0.0, 1.0];
        Ok(())
    }

    fn input(&mut self, event: &InputEvent, scene: &mut SceneState) {
        match event {
            InputEvent::KeyPressed { key, repeat: false } => match key {
                KeyCode::Escape => self.quit = true,
                KeyCode::Up => Self::cycle(&mut scene.vars, "lab.sheet", &self.sheets, -1, false),
                KeyCode::Down => Self::cycle(&mut scene.vars, "lab.sheet", &self.sheets, 1, false),
                KeyCode::Left => {
                    Self::cycle(&mut scene.vars, "lab.material", &self.materials, -1, true)
                }
                KeyCode::Right => {
                    Self::cycle(&mut scene.vars, "lab.material", &self.materials, 1, true)
                }
                KeyCode::P => Self::cycle(&mut scene.vars, "lab.preset", &self.presets, 1, true),
                KeyCode::Enter => {
                    let modes: Vec<String> = ["off", "name", "source"].map(str::to_owned).into();
                    Self::cycle(&mut scene.vars, "lab.labels", &modes, 1, true);
                }
                KeyCode::Space => {
                    let on = scene.vars.get_bool("lab.gpu").unwrap_or(false);
                    let _ = scene.vars.set("lab.gpu", if on { "false" } else { "true" });
                }
                _ => {}
            },
            InputEvent::Resized { width, height } if *width > 0 && *height > 0 => {
                self.window = (*width, *height);
            }
            InputEvent::CloseRequested => self.quit = true,
            _ => {}
        }
    }

    fn update(&mut self, _dt: f64, scene: &mut SceneState) -> AppControl {
        if self.quit {
            return AppControl::Exit;
        }
        if scene
            .vars
            .drain_changed()
            .iter()
            .any(|n| n.starts_with("lab."))
        {
            self.dirty = true;
        }
        // Shader hot reload (ADR-0065): an applied edit of the compute pass shows on the next frame;
        // a bad edit keeps the old pipeline and its error is listed.
        if let Some(r) = self.runner.as_mut() {
            if r.poll_shader_reload() > 0 {
                self.dirty = true;
            }
            self.shader_notes = r.shader_notes();
        } else {
            self.shader_notes.clear();
        }
        self.shader_notes.extend(scene.shader_notes.iter().cloned());
        #[cfg(feature = "egui-overlay")]
        {
            self.report = (!self.shader_notes.is_empty()).then(|| {
                self.shader_notes.iter().fold(
                    engine_sdk::gpu_report(&scene.caps, &scene.timings.backend),
                    |r, l| r.note(l.clone()),
                )
            });
        }
        // Fit the quad: the camera looks down -z at a unit-height quad scaled by the image aspect.
        let half = Camera::DEFAULT_FOV_Y * 0.5;
        let win_aspect = self.window.0 as f32 / self.window.1 as f32;
        let need_h = 0.5 / half.tan();
        let need_w = 0.5 * self.aspect / (half.tan() * win_aspect);
        let z = f64::from(need_h.max(need_w));
        if let Ok(p) = WorldPos::new(scene.frames.root(), DVec3::new(0.0, 0.0, z)) {
            scene.camera = Camera::new(p);
        }
        scene.window_title = Some(match self.shader_notes.first() {
            Some(n) => format!("material lab - {} | {n}", self.status),
            None => format!("material lab - {}", self.status),
        });
        AppControl::Continue
    }

    #[cfg(feature = "egui-overlay")]
    fn overlay_frame(&mut self) -> Option<engine_sdk::DiagnosticsSnapshot> {
        self.report.clone()
    }

    fn gpu_frame(
        &mut self,
        res: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        if !self.dirty {
            return Ok(());
        }
        self.dirty = false;
        let Some(mesh) = self.mesh else { return Ok(()) };
        match self.render(&scene.vars) {
            Ok((img, note)) => {
                let rgba: Vec<u8> = img
                    .rgb
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|p| [p[0], p[1], p[2], 255])
                    .collect();
                let tex = res.create_texture("lab-image", img.width, img.height, &rgba)?;
                self.textures.push(tex);
                let mat = scene.add_material(Material {
                    base_color: [1.0; 4],
                    base_color_texture: Some(tex),
                    ..Material::default()
                })?;
                self.aspect = img.width as f32 / img.height as f32;
                let origin = WorldPos::new(scene.frames.root(), DVec3::ZERO)?;
                let mut item = RenderItem::new(mesh, origin).with_material(mat);
                item.scale = Vec3::new(self.aspect, 1.0, 1.0);
                scene.items.clear();
                scene.items.push(item);
                self.status = format!(
                    "{} {}{} [{note}]",
                    scene.vars.get_text("lab.sheet").unwrap_or(""),
                    scene.vars.get_text("lab.material").unwrap_or(""),
                    if scene.vars.get_bool("lab.gpu").unwrap_or(false) {
                        " gpu"
                    } else {
                        ""
                    },
                );
            }
            Err(e) => {
                // Keep the last good image and show why the change did not apply.
                self.status = format!("error: {e}");
                tracing::warn!(error = %e, "lab viewer render failed");
            }
        }
        Ok(())
    }
}
