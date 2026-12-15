//! The village as an application on the SDK: it builds the scene in `setup`, then every frame
//! moves the camera, the animated props and the lights, and splits the trees into levels of detail.

use std::path::PathBuf;

use conventional_3d::FlyCamera;
use engine_sdk::prelude::*;
use engine_sdk::{InstanceBatch, Light, MeshHandle};

use crate::build::{self, Assembled};
use crate::look::{self, Weather};
use crate::sky;

/// What to show and how.
#[derive(Debug, Clone)]
pub struct Options {
    /// Weather (material states).
    pub weather: Weather,
    /// Sun elevation in degrees (a low sun is dusk).
    pub sun_deg: f32,
    /// Name of the camera shot (see `shot`).
    pub shot: String,
    /// Time of the first frame in seconds (drives the waves, the fire and the animation).
    pub start_s: f32,
    /// Material pack directory.
    pub assets: PathBuf,
    /// Frame size in pixels (for level-of-detail selection).
    pub size: (u32, u32),
    /// The Rhai script that runs the tavern game room.
    pub script: PathBuf,
    /// A camera tour (RON keyframes) that replaces the shot's camera.
    pub tour: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            weather: Weather::Dry,
            sun_deg: 4.0,
            shot: "square".to_owned(),
            start_s: 0.0,
            assets: look::materials_dir(),
            size: (1280, 720),
            script: crate::physics::default_script(),
            tour: None,
        }
    }
}

/// The camera shots by name: an eye and a target in the world, or in the tavern's own frame.
pub const SHOTS: &[&str] = &[
    "square", "tavern", "interior", "mill", "church", "aerial", "stream", "barn", "game",
];

/// Eye and target of a shot (`None` for an unknown name). The tavern shots need the tavern.
#[must_use]
pub fn shot(name: &str, tavern: &build::Tavern) -> Option<(DVec3, DVec3)> {
    let w = |e: [f64; 3], t: [f64; 3]| (DVec3::from_array(e), DVec3::from_array(t));
    let t = |e: [f32; 3], tg: [f32; 3]| {
        let (e, tg) = (
            tavern.to_world(Vec3::from_array(e)),
            tavern.to_world(Vec3::from_array(tg)),
        );
        (
            DVec3::new(f64::from(e.x), f64::from(e.y), f64::from(e.z)),
            DVec3::new(f64::from(tg.x), f64::from(tg.y), f64::from(tg.z)),
        )
    };
    Some(match name {
        "square" => w([-12.5, 2.3, 10.5], [20.0, 3.4, -4.0]),
        "tavern" => w([5.0, 2.0, 8.5], [24.0, 2.8, 0.5]),
        "interior" => t([1.5, 1.6, 2.6], [-6.0, 1.1, -0.3]),
        "mill" => w([-20.0, 3.0, 55.5], [-30.0, 1.6, 48.6]),
        "church" => w([-2.0, 2.4, -2.0], [8.0, 9.0, -26.0]),
        "aerial" => w([-62.0, 36.0, 66.0], [0.0, 0.0, 0.0]),
        "game" => t([1.2, 1.3, 1.0], [-3.8, 0.15, 3.3]),
        "barn" => {
            let (ex, ez) = (36.0, 22.0);
            let y = f64::from(crate::world::height(ex as f32, ez as f32)) + 2.0;
            (DVec3::new(ex, y, ez), DVec3::new(50.0, y + 0.8, 30.0))
        }
        "stream" => w([14.5, 3.4, 49.0], [-14.0, 0.5, 62.0]),
        _ => return None,
    })
}

/// Yaw and pitch that look from `eye` at `target`.
#[must_use]
pub fn look_at(eye: DVec3, target: DVec3) -> Quat {
    let (yaw, pitch) = look_angles(eye, target);
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch)
}

/// Yaw about +Y and pitch (up positive) that look from `eye` at `target`.
#[must_use]
pub fn look_angles(eye: DVec3, target: DVec3) -> (f32, f32) {
    let d = target - eye;
    ((-d.x).atan2(-d.z) as f32, d.y.atan2(d.x.hypot(d.z)) as f32)
}

/// The application.
pub struct Village {
    /// Options it was made with.
    pub opts: Options,
    /// Seconds since the start.
    pub time_s: f32,
    built: Option<Assembled>,
    eye: DVec3,
    fly: Option<FlyCamera>,
    tour: Option<crate::tour::Tour>,
    game: Option<crate::physics::Game>,
    meshes: Option<crate::physics::Meshes>,
    surfaces: std::collections::BTreeMap<conventional_3d::kit::Surface, MaterialId>,
    static_items: usize,
    smoke: Option<(MeshHandle, Vec<MaterialId>)>,
    sky_ibl: f32,
    sky_ambient: [f32; 3],
    quit: bool,
    /// Triangles of the static village (for reports).
    pub static_triangles: usize,
}

impl Village {
    /// A village that builds itself in `setup`.
    #[must_use]
    pub fn new(opts: Options) -> Self {
        Self {
            time_s: opts.start_s,
            opts,
            built: None,
            eye: DVec3::ZERO,
            fly: None,
            tour: None,
            game: None,
            meshes: None,
            surfaces: std::collections::BTreeMap::new(),
            static_items: 0,
            smoke: None,
            sky_ibl: 1.0,
            sky_ambient: [0.0; 3],
            quit: false,
            static_triangles: 0,
        }
    }

    /// A village for a window: the camera starts at the shot and flies (WASD, right mouse to look,
    /// Shift to go faster, Esc quits).
    #[must_use]
    pub fn live(opts: Options) -> Self {
        let mut v = Self::new(opts);
        v.fly = Some(FlyCamera::new());
        v
    }

    /// What was built (after `setup`).
    #[must_use]
    pub fn built(&self) -> Option<&Assembled> {
        self.built.as_ref()
    }

    /// Turn the wheel, swing the sign and lay out the smoke for the scene time.
    fn animate(&self, scene: &mut SceneState) {
        let (Some(b), Some((mesh, levels))) = (&self.built, &self.smoke) else {
            return;
        };
        let t = self.time_s;
        for i in &b.wheel.items {
            scene.items[*i].rotation =
                b.wheel.rest * Quat::from_rotation_z(crate::anim::wheel_angle(t));
        }
        for i in &b.sign.items {
            scene.items[*i].rotation =
                b.sign.rest * Quat::from_rotation_x(crate::anim::sign_angle(t));
        }
        let root = scene.frames.root();
        for (c, top) in b.chimneys.iter().enumerate() {
            for k in 0..crate::anim::PUFFS {
                let p = crate::anim::puff(c, k, *top, t);
                let at = DVec3::new(f64::from(p.at.x), f64::from(p.at.y), f64::from(p.at.z));
                let Ok(pos) = WorldPos::new(root, at) else {
                    continue;
                };
                let mut it = RenderItem::new(*mesh, pos).with_material(levels[p.level]);
                it.scale = Vec3::splat(p.radius);
                scene.items.push(it);
            }
        }
    }

    fn lights(&self, scene: &SceneState) -> Vec<Light> {
        let Some(b) = &self.built else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (i, (p, c, range)) in b.lamps.iter().enumerate() {
            let k = sky::flicker(self.time_s, i as f32 * 1.7);
            if let Some(l) = sky::point(scene, *p, *c, 5.0 * k, *range) {
                out.push(l);
            }
        }
        out
    }
}

impl App for Village {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let snow = self.opts.weather == Weather::Snow;
        let looks = look::build(res, scene, &self.opts.assets, self.opts.weather)?;
        let built = build::assemble(res, scene, &looks, snow)?;
        self.static_triangles = built.triangles;
        sky::setup(scene, self.opts.sun_deg, snow)?;
        self.sky_ibl = scene.ibl.intensity;
        self.sky_ambient = scene.light.ambient;
        scene.instancing.gpu_cull = true;
        scene.instances = built.plain.clone();
        let (eye, target) = shot(&self.opts.shot, &built.tavern).ok_or_else(|| {
            SdkError::App(format!(
                "unknown shot `{}` (one of {})",
                self.opts.shot,
                SHOTS.join(", ")
            ))
        })?;
        self.eye = eye;
        scene.camera = Camera::new(WorldPos::new(scene.frames.root(), eye)?);
        scene.camera.orientation = look_at(eye, target);
        if let Some(f) = self.fly.as_mut() {
            (f.yaw, f.pitch) = look_angles(eye, target);
        }
        if let Some(path) = &self.opts.tour {
            let tour = crate::tour::Tour::load(path).map_err(SdkError::App)?;
            let (e, g) = tour.at(f64::from(self.opts.start_s), &built.tavern);
            scene.camera = Camera::new(WorldPos::new(scene.frames.root(), e)?);
            scene.camera.orientation = look_at(e, g);
            self.tour = Some(tour);
            self.fly = None;
        }
        self.built = Some(built);
        self.surfaces = looks.surface.clone();
        self.static_items = scene.items.len();
        self.meshes = Some(crate::physics::Meshes::new(res)?);
        // Smoke: a unit sphere and a material per alpha level (the transparent pass sorts them).
        let ball = conventional_3d::procedural::sphere_mesh(1.0, 8, 12);
        let mesh = res.create_lit_mesh("smoke", &ball.vertices, &ball.indices)?;
        let mut levels = Vec::new();
        for l in 0..crate::anim::LEVELS {
            levels.push(scene.add_material(Material {
                base_color: [0.42, 0.4, 0.4, crate::anim::level_alpha(l)],
                roughness: 1.0,
                ..Material::default()
            })?);
        }
        scene.oit.enabled = true;
        self.smoke = Some((mesh, levels));
        let mut game = crate::physics::Game::open(&self.opts.script).map_err(SdkError::App)?;
        // Run the game room up to the start time, so a picture can show what happened.
        for _ in 0..(self.opts.start_s * 60.0).round() as u32 {
            game.advance(1.0 / 60.0);
        }
        self.game = Some(game);
        Ok(())
    }

    fn input(&mut self, event: &InputEvent, _scene: &mut SceneState) {
        if let InputEvent::KeyPressed {
            key: KeyCode::Escape,
            ..
        } = event
        {
            self.quit = true;
        }
        if let Some(f) = self.fly.as_mut() {
            f.handle_input(event);
        }
    }

    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        self.time_s += dt as f32;
        if let (Some(t), Some(b)) = (&self.tour, &self.built) {
            let (e, g) = t.at(f64::from(self.time_s), &b.tavern);
            if let Ok(p) = WorldPos::new(scene.frames.root(), e) {
                scene.camera.position = p;
                scene.camera.orientation = look_at(e, g);
            }
        }
        if let Some(f) = self.fly.as_mut() {
            let _ = f.update(dt, &mut scene.camera);
        }
        let eye = scene.camera.position.local();
        self.eye = eye;
        if let (Some(g), Some(m), Some(b)) = (
            self.game.as_mut(),
            self.meshes.as_ref(),
            self.built.as_ref(),
        ) {
            g.advance(dt);
            scene.items.truncate(self.static_items);
            let surfaces = &self.surfaces;
            let mat = |s| surfaces[&s];
            if let Ok(items) = g.items(&b.tavern, m, &mat, scene.frames.root()) {
                scene.items.extend(items);
            }
        }
        self.animate(scene);
        sky::refresh(scene, eye, self.time_s, self.opts.sun_deg);
        if let Some(b) = &self.built {
            // Indoors the sky's ambient and sun fade out: the room is lit by its own flames.
            let k = b.tavern.indoors(eye.as_vec3());
            let dim = 1.0 - 0.85 * k;
            scene.ibl.intensity = self.sky_ibl * dim;
            scene.light.ambient = self.sky_ambient.map(|a| a * dim);
        }
        scene.lights = self.lights(scene);
        if let Some(b) = self.built.as_mut() {
            let v = crate::scene::lod_view(self.opts.size.1);
            let mut batches: Vec<InstanceBatch> = b.plain.clone();
            for l in &mut b.lod {
                batches.extend(l.select(eye, &v));
            }
            scene.instances = batches;
        }
        if self.quit {
            AppControl::Exit
        } else {
            AppControl::Continue
        }
    }
}

/// The view the village selects levels of detail with.
#[must_use]
pub fn lod_view(height_px: u32) -> conventional_3d::mesh_lod::LodView {
    conventional_3d::mesh_lod::LodView {
        pixels_per_metre: height_px as f32 / (2.0 * (Camera::DEFAULT_FOV_Y * 0.5).tan()),
        threshold_px: 6.0,
        hysteresis: 0.2,
    }
}
