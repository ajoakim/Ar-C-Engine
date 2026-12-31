//! The village as an application on the SDK: it builds the scene in `setup`, then every frame
//! moves the camera, the animated props and the lights, and splits the trees into levels of detail.

use std::path::PathBuf;

use conventional_3d::FlyCamera;
use engine_sdk::prelude::*;
use engine_sdk::{InstanceBatch, Light, MeshHandle, Tonemap};

use crate::build::{self, Assembled};
use crate::look::{self, Weather};
use crate::sky;

/// What to show and how.
#[derive(Debug, Clone)]
pub struct Options {
    /// Weather (material states).
    pub weather: Weather,
    /// Sun elevation in degrees (default -1.2, the blue hour; 8 is sunset, 40 is noon).
    pub sun_deg: f32,
    /// Sun azimuth in degrees (0 is +x, 90 is +z; default 157.5, the south-west).
    pub azimuth_deg: f32,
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
    /// Directory of the photographic texture sets; `None` draws the procedural maps.
    pub photo: Option<PathBuf>,
    /// Longest side of a photographic map in pixels (larger maps are averaged down); `None` keeps
    /// them whole. The tests give a software adapter small maps.
    pub photo_max_px: Option<u32>,
    /// Tone-mapping curve (`aces`, `filmic`, `neutral`, `reinhard`).
    pub tonemap: Tonemap,
    /// Film grain amplitude (0 off, at most 0.5).
    pub grain: f32,
    /// Chromatic aberration (0 off, at most 0.05).
    pub aberration: f32,
    /// Draw with the normal maps (off: every surface is flat shaded, for comparison).
    pub bump: bool,
    /// Parallax occlusion mapping of the cobbles and stone: relief depth, 1 as authored (0 off,
    /// at most 4; v1.23).
    pub pom: f32,
    /// Depth of field: blur radius in pixels of what is infinitely far, at 720 lines (scaled
    /// with the picture height); 0 off, at most 12. The focus is the shot's target, so it only
    /// applies to a shot (not to a tour or a live camera).
    pub dof: f32,
    /// Screen-space reflections: strength of the ray-marched reflection over the sky probe
    /// (0 off, at most 1, default 1).
    pub ssr: f32,
    /// Ambient occlusion strength (the exponent of the visibility, 0 off, at most 2, default 1.5; v1.38):
    /// contact shadows under eaves, in corners, at the wall foot and in window reveals.
    pub ao: f32,
    /// Bounce light (v1.39): the strength of the baked probe volume that carries the sunlit
    /// walls' and cobbles' light into the shade (0 off, at most 2, default 1.5).
    pub bounce: f32,
    /// Light shafts from the sun: strength (0 off, at most 2). They fade in over the first three
    /// degrees of sun elevation and are off for a sun below the horizon.
    pub shafts: f32,
    /// Side in kilometres of the window over which the clouds' shadow falls on the ground (0 off,
    /// at most 20, default 6; v1.29). Only a daylight sky has clouds.
    pub cloud_shadow_km: f32,
    /// Wind strength (0 off, at most 2, default 1; v1.30): the sway of the tree crowns, the vine
    /// leaves and the grapes, in multiples of their authored amplitude. The material amplitude is
    /// fixed when the village is built, so it is read once at start.
    pub wind: f32,
    /// Close-range detail of the plaster walls: strength of the fine relief and mottling within a few
    /// metres of the eye (0 off, at most 2, default 1; v1.44, ADR-0157).
    pub detail: f32,
    /// Street clutter density: carts, stacks of crates and barrels, sacks, firewood, hay, benches,
    /// signs, stalls, washing lines and banners (0 bare streets, 1 full, default 1; v1.24).
    pub props: f32,
    /// Collect the frame profiler and draw its rows as the overlay (`--profile`).
    pub profile: bool,
    /// Cull draws against the camera and every shadow layer's frustum (`--no-cull` draws all).
    pub cull: bool,
    /// Keep the two far shadow cascades and the point-light shadow tiles between frames and draw
    /// them again only when the camera outruns them (v1.37; `--no-shadow-cache` draws every one
    /// every frame). Needs `cull`.
    pub shadow_cache: bool,
    /// The far shadow cascades draw proxy meshes for the instance buckets that have them
    /// (`--no-shadow-lod` turns it off; ADR-0154).
    pub shadow_lod: bool,
    /// Two-phase occlusion culling of the instance buckets against a depth pyramid
    /// (`--occlusion`; ADR-0157).
    pub occlusion: bool,
    /// Write a per-frame CSV of the real window's frames (`--trace <file>`, ADR-0158).
    pub trace: Option<PathBuf>,
    /// Quit after this many seconds of wall time (`--trace-secs`; default: when a tour ends).
    pub trace_secs: Option<f64>,
    /// Show the elapsed time and frame number in the window title of `--live` (default on; `--no-timer`).
    pub timer: bool,
    /// Draw the timer into `--shot` frames too (`--shot --timer`; a still shows the simulation time).
    pub timer_shot: bool,
    /// Set by `--live`: there is a window whose title can carry the timer.
    pub live_window: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            weather: Weather::Dry,
            sun_deg: -1.2,
            azimuth_deg: sky::SUN_AZIMUTH_DEG,
            shot: "square".to_owned(),
            start_s: 0.0,
            assets: look::materials_dir(),
            size: (1280, 720),
            script: crate::physics::default_script(),
            tour: None,
            photo: Some(look::photo_dir()),
            photo_max_px: None,
            tonemap: Tonemap::Aces,
            grain: 0.01,
            aberration: 0.0004,
            bump: true,
            pom: 1.0,
            dof: 1.0,
            ssr: 1.0,
            ao: 1.5,
            bounce: 1.5,
            shafts: 0.0,
            cloud_shadow_km: 6.0,
            wind: 1.0,
            detail: 1.0,
            props: 1.0,
            profile: false,
            cull: true,
            shadow_cache: true,
            shadow_lod: true,
            occlusion: false,
            trace: None,
            trace_secs: None,
            timer: true,
            timer_shot: false,
            live_window: false,
        }
    }
}

/// The camera shots by name: an eye and a target in the world, or in the tavern's own frame.
pub const SHOTS: &[&str] = &[
    "street",
    "square",
    "tavern",
    "interior",
    "mill",
    "church",
    "aerial",
    "bridge",
    "stream",
    "lane",
    "vineyard",
    "vineyard-close",
    "barn",
    "game",
    "cobbles",
    "wall",
    "roofs",
    "sky",
    "castle",
    "abbey",
    "north",
    "south",
    "clutter",
    "market",
    "puddles",
    "meadow",
    "street-eye",
    "corner",
    "courtyard",
    "hilltop",
    "tower",
    "arch",
    "stairs",
    "waterside",
    "steps",
    "footpath",
    "wallfoot",
];

/// Eye and target of a shot (`None` for an unknown name). The tavern shots need the tavern.
#[must_use]
pub fn shot(name: &str, tavern: &build::Tavern) -> Option<(DVec3, DVec3)> {
    let w = |e: [f64; 3], t: [f64; 3]| (DVec3::from_array(e), DVec3::from_array(t));
    // Heights above the ground under the eye and under the target.
    let r = |e: [f64; 3], t: [f64; 3]| {
        let gh = |p: [f64; 3]| f64::from(crate::world::height(p[0] as f32, p[2] as f32));
        w([e[0], e[1] + gh(e), e[2]], [t[0], t[1] + gh(t), t[2]])
    };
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
        "street" => r([-19.0, 1.7, -0.8], [-66.0, 6.0, -3.4]),
        "square" => r([-11.0, 1.7, 2.0], [12.0, 3.5, -7.0]),
        "tavern" => r([2.0, 1.8, 3.0], [14.0, 3.4, -0.5]),
        "interior" => t([1.5, 1.6, 2.6], [-6.0, 1.1, -0.3]),
        "mill" => r([-12.0, 2.0, 98.0], [-30.0, 6.0, 58.0]),
        "church" => r([-14.0, 2.0, -68.0], [4.0, 11.0, -48.0]),
        "aerial" => w([40.0, 28.0, 112.0], [-4.0, 22.0, 28.0]),
        "bridge" => r([-26.0, 2.5, 98.0], [12.0, 5.5, 58.0]),
        "stream" => r([-46.0, 1.8, 102.0], [-4.0, 5.0, 60.0]),
        "lane" => r([-14.6, 1.7, 16.8], [-24.0, 4.0, 48.0]),
        "vineyard" => w([-14.0, 16.0, -52.0], [-26.0, 24.0, -112.0]),
        "vineyard-close" => r([12.0, 2.4, -70.0], [2.0, 1.2, -92.0]),
        "game" => t([1.2, 1.3, 1.0], [-3.8, 0.15, 3.3]),
        "barn" => r([62.0, 1.8, 50.0], [72.0, 2.4, 38.0]),
        "cobbles" => r([-24.0, 0.45, 1.2], [-17.0, 0.0, -0.4]),
        "wall" => r([-26.0, 1.9, -0.6], [-27.0, 2.6, -4.6]),
        "castle" => w([-40.0, 52.0, -66.0], [-108.0, 84.0, -128.0]),
        "abbey" => w([90.0, 12.0, -6.0], [64.0, 6.0, -40.0]),
        "north" => r([4.0, 1.7, -11.5], [4.0, 6.0, -36.0]),
        "south" => r([0.0, 1.7, 12.0], [0.0, 5.0, 54.0]),
        "clutter" => r([20.0, 1.7, 36.0], [46.0, 2.6, 36.2]),
        "market" => r([-1.5, 1.7, 0.8], [-10.6, 1.8, 6.2]),
        "puddles" => r([-6.0, 1.3, 2.8], [1.5, 1.0, -9.0]),
        "sky" => r([-26.0, 2.5, 98.0], [10.0, 40.0, 40.0]),
        "meadow" => r([-20.0, 0.8, 30.0], [-26.0, 0.3, 38.0]),
        "street-eye" => r([4.0, 1.7, -14.0], [3.0, 2.8, -40.0]),
        "corner" => r([-13.0, 1.7, -0.3], [-21.5, 2.3, 6.0]),
        "courtyard" => r([-19.0, 1.6, 44.0], [-27.0, 1.6, 47.0]),
        "hilltop" => r([-58.0, 1.7, -62.0], [-84.0, 7.0, -100.0]),
        "tower" => w([-58.0, 66.0, -76.0], [80.0, 42.0, 40.0]),
        "arch" => r([-23.0, 1.7, 37.0], [-18.5, 3.2, 26.1]),
        "stairs" => r([-30.0, 1.7, 15.0], [-23.5, 2.6, 24.0]),
        "waterside" => r([-18.0, 3.4, 51.0], [-21.5, 0.2, 59.5]),
        "footpath" => r([63.0, 3.2, -24.0], [56.5, 0.5, -38.0]),
        "wallfoot" => r([-68.0, 0.9, -13.0], [-66.6, 0.3, -24.0]),
        "steps" => r([-24.9, 2.3, 53.6], [-23.7, 2.6, 42.0]),
        "woods" => r([66.0, 1.7, -14.0], [96.0, 7.0, -44.0]),
        "roofs" => r([-30.0, 13.0, 9.0], [-36.0, 12.0, 4.0]),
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
    /// Wall time of the phases of `setup`, in milliseconds (for the benchmark report).
    pub setup_ms: Vec<(&'static str, f64)>,
    /// Between the slices of a staged setup: the materials and the town.
    staging: Option<Staging>,
    profiler: Option<engine_sdk::FrameProfiler>,
    /// The first presented frames in ms (`--profile`; warm-up frames, whose step is 0, are not in it).
    first_frames: Vec<f64>,
    trace: Option<crate::trace::Trace>,
    frame_no: u64,
    live_clock: std::time::Instant,
}

/// What the slices of `setup` hand on.
/// What the worker thread of a loading screen hands to the slices.
struct Prebuilt {
    looks: look::Prebaked,
    houses: build::Houses,
}

struct Staging {
    looks: look::Looks,
    houses: Option<build::Houses>,
    clear: [f32; 2],
    built: Option<Assembled>,
    started: std::time::Instant,
}

fn ms_since(t: std::time::Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1.0e3
}

impl Village {
    /// A village that builds itself in `setup`.
    #[must_use]
    pub fn new(opts: Options) -> Self {
        let opts_profile = opts.profile;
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
            setup_ms: Vec::new(),
            staging: None,
            profiler: opts_profile.then(|| engine_sdk::FrameProfiler::new(240)),
            first_frames: Vec::new(),
            trace: None,
            frame_no: 0,
            live_clock: std::time::Instant::now(),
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
                // A camera-facing sprite: the quad's +Z is turned to the viewer.
                it.rotation = scene.camera.orientation * Quat::from_rotation_z(p.roll);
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
            if let Some(l) = sky::point(scene, *p, *c, 1.1 * k, *range) {
                out.push(l);
            }
        }
        out
    }
}

/// Presented frames whose times `--profile` prints once.
const FIRST_FRAMES: usize = 8;

impl Village {
    fn slice_looks(
        &mut self,
        loaded: &mut Option<engine_sdk::Loaded>,
        res: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        let night = sky::night(self.opts.sun_deg);
        let started = std::time::Instant::now();
        let (pre, houses) = match loaded.take().and_then(|l| l.downcast::<Prebuilt>().ok()) {
            Some(b) => (b.looks, Some(b.houses)),
            None => (look::Prebaked::default(), None),
        };
        let looks = look::build(
            res,
            scene,
            &self.opts.assets,
            self.opts.photo.as_deref().map(|dir| look::Photos {
                dir,
                max_px: self.opts.photo_max_px,
            }),
            self.opts.weather,
            night,
            self.opts.bump,
            self.opts.pom,
            self.opts.wind,
            self.opts.detail,
            pre,
        )?;
        self.setup_ms
            .push(("materials and textures", ms_since(started)));
        self.staging = Some(Staging {
            looks,
            houses,
            clear: [1.0e9; 2],
            built: None,
            started,
        });
        Ok(())
    }

    fn slice_town(
        &mut self,
        res: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        let snow = self.opts.weather == Weather::Snow;
        let night = sky::night(self.opts.sun_deg);
        let mut st = self
            .staging
            .take()
            .ok_or_else(|| SdkError::App("town before materials".into()))?;
        let (looks, started) = (&st.looks, st.started);
        let houses = st.houses.take();
        let dummy = build::Tavern {
            at: Vec3::ZERO,
            yaw: 0.0,
            hearth: conventional_3d::kit::tavern_interior(1.0, 1.0, 1.0).1,
            half: [0.0, 0.0],
        };
        let (start, view) = match &self.opts.tour {
            Some(path) => (
                crate::tour::Tour::load(path)
                    .ok()
                    .map(|t| t.at(f64::from(self.opts.start_s), &dummy).0),
                [0.0, 0.0],
            ),
            None => {
                let s = shot(&self.opts.shot, &dummy);
                let d = s.map_or(DVec3::ZERO, |(e, t)| t - e);
                let l = d.x.hypot(d.z).max(1e-6);
                (s.map(|s| s.0), [(d.x / l) as f32, (d.z / l) as f32])
            }
        };
        let clear = start.map_or([1.0e9; 2], |e| [e.x as f32, e.z as f32]);
        let built = build::assemble(
            res,
            scene,
            looks,
            build::Dressing {
                snow,
                wet: self.opts.weather == Weather::Wet,
                props: self.opts.props,
                view,
                cells: self.opts.cull,
            },
            night,
            clear,
            houses,
        )?;
        self.setup_ms
            .push(("town geometry and upload", ms_since(started)));
        st.clear = clear;
        st.built = Some(built);
        self.staging = Some(st);
        Ok(())
    }

    fn slice_rest(
        &mut self,
        res: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        let snow = self.opts.weather == Weather::Snow;
        let st = self
            .staging
            .take()
            .ok_or_else(|| SdkError::App("rest before town".into()))?;
        let (looks, started) = (st.looks, st.started);
        let built = st
            .built
            .ok_or_else(|| SdkError::App("rest before town".into()))?;
        self.static_triangles = built.triangles;
        sky::setup(
            scene,
            self.opts.sun_deg,
            self.opts.azimuth_deg,
            snow,
            self.opts.bounce > 0.0,
        )?;
        if let Some(c) = scene
            .post
            .as_mut()
            .and_then(|p| p.atmosphere.as_mut())
            .and_then(|a| a.clouds.as_mut())
        {
            c.ground_shadow_km = self.opts.cloud_shadow_km;
        }
        let sun_colour = scene.light.color;
        if let Some(post) = scene.post.as_mut() {
            post.tonemap = self.opts.tonemap;
            post.grade.grain = self.opts.grain;
            post.grade.chromatic = self.opts.aberration;
            if self.opts.shafts > 0.0 && self.opts.sun_deg > 0.0 {
                post.shafts = Some(engine_sdk::LightShafts {
                    intensity: self.opts.shafts * (self.opts.sun_deg / 3.0).min(1.0),
                    sun_dir: sky::sun_dir(self.opts.sun_deg, self.opts.azimuth_deg).to_array(),
                    color: sun_colour,
                    ..engine_sdk::LightShafts::default()
                });
            }
            if self.opts.ssr > 0.0 {
                post.ssr = Some(engine_sdk::ScreenSpaceReflections {
                    intensity: self.opts.ssr,
                    ..engine_sdk::ScreenSpaceReflections::default()
                });
            }
        }
        self.sky_ibl = scene.ibl.intensity;
        self.sky_ambient = scene.light.ambient;
        if self.opts.bounce > 0.0 {
            let l = &scene.light;
            let light = engine_sdk::BounceLight {
                to_sun: sky::sun_dir(self.opts.sun_deg, self.opts.azimuth_deg),
                sun: l.color.map(|c| c * l.intensity),
                fill: l.ambient,
            };
            let t = std::time::Instant::now();
            scene.probes =
                Some(crate::bounce::bake(light).map_err(|e| SdkError::App(e.to_string()))?);
            self.setup_ms.push(("bounce bake", ms_since(t)));
            scene.probe_settings = engine_sdk::ProbeSettings {
                enabled: true,
                strength: self.opts.bounce,
                fade: crate::bounce::FADE,
            };
        }
        if self.opts.ao > 0.0 {
            scene.ao = engine_sdk::AoSettings {
                enabled: true,
                intensity: self.opts.ao,
                radius: 0.9,
                denoise_radius: 1,
                ..engine_sdk::AoSettings::default()
            };
        }
        scene.instancing.gpu_cull = true;
        scene.instancing.shadow_cull = self.opts.cull;
        scene.instancing.draw_cull = self.opts.cull;
        scene.instancing.occlusion = self.opts.occlusion;
        if self.opts.cull && self.opts.shadow_cache {
            // The two far cascades are drawn again only when the camera outruns them (ADR-0150).
            scene.shadows.cache_from = 2;
            scene.shadows.cache_margin = 0.2;
            scene.shadows.cache_max_age = 12;
            scene.local_shadows.cache_max_age = 4;
        }
        if self.opts.cull && self.opts.shadow_lod {
            let v = lod_view(self.opts.size.1);
            scene.shadows.lod_angle = SHADOW_LOD_PX / v.pixels_per_metre;
        }
        scene.instances = built.plain.clone();
        let (eye, target) = shot(&self.opts.shot, &built.tavern).ok_or_else(|| {
            SdkError::App(format!(
                "unknown shot `{}` (one of {})",
                self.opts.shot,
                SHOTS.join(", ")
            ))
        })?;
        self.eye = eye;
        if self.opts.tour.is_none()
            && self.fly.is_none()
            && self.opts.dof > 0.0
            && let Some(post) = scene.post.as_mut()
        {
            // An eye-level shot focuses at most 10 m out (ADR-0166): the long street views used to
            // focus on the far end and blur the near walls; a shot from above keeps its target.
            let ground = f64::from(crate::world::height(eye.x as f32, eye.z as f32));
            let reach = if eye.y - ground < 3.0 { 10.0 } else { f32::MAX };
            post.dof = Some(engine_sdk::DepthOfField {
                focus_m: ((target - eye).length() as f32).clamp(1.0, reach.max(1.0)),
                radius_px: (self.opts.dof * self.opts.size.1 as f32 / 720.0).min(12.0),
            });
        }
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
        // Smoke: one camera-facing unit quad, a soft procedural puff texture and a material per
        // alpha level (the transparent pass sorts them; ADR-0167).
        let q = |x: f32, y: f32, u: f32, w: f32| VertexPosNormalUv {
            position: [x, y, 0.0],
            normal: [0.0, 0.0, 1.0],
            uv: [u, w],
        };
        let mesh = res.create_lit_mesh(
            "smoke",
            &[
                q(-1.0, -1.0, 0.0, 1.0),
                q(1.0, -1.0, 1.0, 1.0),
                q(1.0, 1.0, 1.0, 0.0),
                q(-1.0, 1.0, 0.0, 0.0),
            ],
            &[0, 1, 2, 0, 2, 3],
        )?;
        let tex = res.create_texture("smoke puff", 128, 128, &crate::anim::smoke_texture(128))?;
        let mut levels = Vec::new();
        for l in 0..crate::anim::LEVELS {
            levels.push(scene.add_material(Material {
                base_color: [1.0, 1.0, 1.0, crate::anim::level_alpha(l)],
                base_color_texture: Some(tex),
                roughness: 1.0,
                alpha_blend: true,
                double_sided: true,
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
        self.setup_ms.push(("setup total", ms_since(started)));
        if self.opts.profile {
            println!("setup (ms): {:.0?}", self.setup_ms);
        }
        Ok(())
    }
}

impl App for Village {
    fn warm_up_frames(&self) -> u32 {
        // The first frames build the render pipelines: they are drawn before the window shows.
        3
    }

    fn setup_slices(&self) -> &'static [&'static str] {
        &[
            "Materials and textures",
            "Town geometry",
            "Trees on the hills",
            "Trees by the town and the vines",
            "Grass and wildflowers",
            "Meadow cover",
            "Climbers and the horizon",
            "Sky, lights and props",
        ]
    }

    fn load_cpu(&mut self) -> Option<engine_sdk::LoadJob> {
        let photo = self.opts.photo.clone();
        let (max_px, weather) = (self.opts.photo_max_px, self.opts.weather);
        Some(Box::new(move |progress| {
            let photos = photo.as_deref().map(|dir| look::Photos { dir, max_px });
            // The materials' maps and the town's buildings are independent: two threads.
            let (looks, houses) = std::thread::scope(|sc| {
                let h = sc.spawn(|| {
                    progress.start("Building the town");
                    let h = build::houses();
                    progress.finish_one();
                    h
                });
                (look::prebake(photos, weather, progress), h.join())
            });
            let houses = houses.map_err(|_| SdkError::App("the town builder panicked".into()))?;
            progress.check()?;
            Ok(Box::new(Prebuilt {
                looks: looks?,
                houses,
            }) as engine_sdk::Loaded)
        }))
    }

    fn setup_slice(
        &mut self,
        n: u32,
        loaded: &mut Option<engine_sdk::Loaded>,
        res: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        let t = std::time::Instant::now();
        let done = match n {
            0 => self.slice_looks(loaded, res, scene),
            1 => self.slice_town(res, scene),
            n if (n as usize) < 2 + build::FOLIAGE_PARTS => {
                let missing = || SdkError::App("foliage before the town".into());
                let st = self.staging.as_mut().ok_or_else(missing)?;
                let built = st.built.as_mut().ok_or_else(missing)?;
                build::assemble_foliage(res, scene, &st.looks, built, st.clear, n as usize - 2)
            }
            _ => self.slice_rest(res, scene),
        };
        if self.opts.profile {
            println!(
                "slice {n} ({}): {:.0} ms",
                self.setup_slices()[n as usize],
                ms_since(t)
            );
        }
        done
    }

    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let mut loaded = None;
        for n in 0..self.setup_slices().len() as u32 {
            self.setup_slice(n, &mut loaded, res, scene)?;
        }
        Ok(())
    }

    fn overlay_frame(&mut self) -> Option<engine_sdk::DiagnosticsSnapshot> {
        self.profiler
            .as_ref()
            .map(engine_sdk::FrameProfiler::snapshot)
    }

    fn input(&mut self, event: &InputEvent, _scene: &mut SceneState) {
        if let InputEvent::KeyPressed {
            key: KeyCode::Escape,
            ..
        } = event
        {
            self.quit = true;
        }
        if let InputEvent::KeyPressed {
            key: KeyCode::Period,
            ..
        } = event
        {
            // The timer overlay's toggle (the title bar keeps it for the same flag).
            self.opts.timer = !self.opts.timer;
        }
        if let Some(f) = self.fly.as_mut() {
            f.handle_input(event);
        }
    }

    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        if let Some(p) = self.profiler.as_mut() {
            // The previous frame's numbers; the first frame has none.
            if scene.timings.submit_ms > 0.0 && dt > 0.0 {
                if self.first_frames.len() < FIRST_FRAMES {
                    self.first_frames.push(dt * 1.0e3);
                    if self.first_frames.len() == FIRST_FRAMES {
                        println!("first frames (ms): {:.1?}", self.first_frames);
                    }
                }
                p.record_frame(dt * 1.0e3, &scene.timings);
                if p.frames() % 240 == 0 {
                    println!("{}", p.text());
                }
            }
        }
        if let Some(path) = self.opts.trace.clone()
            && self.trace.is_none()
        {
            match crate::trace::Trace::create(&path, self.opts.trace_secs) {
                Ok(mut t) => {
                    t.note(&format!(
                        "adapter {} present {:?} monitor_mhz {:?}",
                        scene.startup.adapter,
                        scene.startup.present,
                        scene.startup.monitor_refresh_mhz
                    ));
                    self.trace = Some(t);
                }
                Err(e) => {
                    eprintln!("cannot write the trace {}: {e}", path.display());
                    self.opts.trace = None;
                }
            }
        }
        if let Some(t) = self.trace.as_mut() {
            let eye = scene.camera.position.local();
            t.record(dt, scene, [eye.x, eye.z], f64::from(self.time_s));
            if t.frames() % 240 == 0 {
                t.flush();
            }
            let tour_over = self
                .tour
                .as_ref()
                .is_some_and(|k| f64::from(self.time_s) > k.end_time() + 1.0 && !k.repeat);
            if t.limit_s.is_some_and(|l| t.elapsed_s() > l) || (t.limit_s.is_none() && tour_over) {
                t.flush();
                self.quit = true;
            }
        }
        self.frame_no += 1;
        if self.opts.timer && (self.opts.live_window || self.opts.timer_shot) {
            // The timer drawn by the engine's screen label path: `tour m:ss.t  wall m:ss.t  frame N`.
            // `tour` is the simulation clock the camera follows (also the trace `tour_t`), so a report
            // can say "at tour 0:54 I saw X"; `wall` is real time since start and is live-only.
            let wall = self
                .opts
                .live_window
                .then(|| self.live_clock.elapsed().as_secs_f64());
            let mut l = engine_sdk::Label::screen(
                crate::trace::timer_line(f64::from(self.time_s), wall, self.frame_no),
                8.0,
                14.0,
            );
            l.align = engine_sdk::LabelAlign::Left;
            l.size = engine_sdk::LabelSize::Scale(if self.opts.size.1 >= 900 { 3 } else { 2 });
            scene.labels.push(l);
        }
        if self.opts.timer && self.frame_no.is_multiple_of(6) && self.opts.live_window {
            // shortcut: the timer is in the window title (10 Hz), not drawn over the picture;
            // upgrade when the overlay can draw free text.
            scene.window_title = Some(format!(
                "village  {}",
                crate::trace::timer_line(
                    f64::from(self.time_s),
                    Some(self.live_clock.elapsed().as_secs_f64()),
                    self.frame_no
                )
            ));
        }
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
        sky::refresh(
            scene,
            eye,
            self.time_s,
            self.opts.sun_deg,
            self.opts.azimuth_deg,
        );
        if let Some(post) = scene.post.as_mut() {
            post.wind = (self.opts.wind > 0.0).then_some(engine_sdk::WindSettings {
                time_s: self.time_s,
            });
        }
        if let Some(b) = &self.built {
            // Indoors the sky's ambient and sun fade out: the room is lit by its own flames.
            let k = b.tavern.indoors(eye.as_vec3());
            let dim = 1.0 - 0.85 * k;
            scene.ibl.intensity = self.sky_ibl * dim;
            scene.light.ambient = self.sky_ambient.map(|a| a * dim);
            scene.probe_settings.strength = self.opts.bounce * dim;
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

/// Error, in pixels of the screen seen from the nearest receiver of a far cascade, up to which a shadow
/// proxy is drawn in its place (ADR-0154). The error of a proxy is a bound (the sum of two level
/// errors times the largest instance scale), far above the shadow's real difference: 96 px of it
/// changed a shadow-lit 1080p picture by at most 30 of 255 in a few per cent of its pixels (mean
/// 0.3) and the dusk picture not at all, while 24 px gave at most 13.
pub const SHADOW_LOD_PX: f32 = 96.0;

/// The view the village selects levels of detail with.
#[must_use]
pub fn lod_view(height_px: u32) -> conventional_3d::mesh_lod::LodView {
    conventional_3d::mesh_lod::LodView {
        pixels_per_metre: height_px as f32 / (2.0 * (Camera::DEFAULT_FOV_Y * 0.5).tan()),
        threshold_px: 6.0,
        hysteresis: 0.2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{self, Kind};

    fn tavern() -> build::Tavern {
        let spec = world::tavern_spec();
        let at = world::buildings()
            .iter()
            .find(|b| matches!(b.kind, Kind::Tavern(_)))
            .map(|b| (b.at, b.yaw))
            .expect("tavern");
        build::Tavern {
            at: Vec3::new(at.0[0], world::height(at.0[0], at.0[1]), at.0[1]),
            yaw: at.1,
            hearth: conventional_3d::kit::tavern_interior(spec.width, spec.depth, spec.storey).1,
            half: [spec.width * 0.5, spec.depth * 0.5],
        }
    }

    /// Close-ups and the tavern interior are meant to be near surfaces.
    const CLOSE: &[&str] = &["interior", "game", "cobbles", "wall", "roofs"];

    #[test]
    fn no_shot_has_a_prop_or_wall_in_front_of_the_lens() {
        let (t, b) = (tavern(), world::buildings());
        for name in SHOTS
            .iter()
            .chain(&["woods"])
            .filter(|n| !CLOSE.contains(n))
        {
            let (e, g) = shot(name, &t).expect("shot");
            let (e2, d) = ([e.x as f32, e.z as f32], (g - e).normalize());
            let fwd = [d.x as f32, d.z as f32];
            let flen = fwd[0].hypot(fwd[1]).max(1e-6);
            let fwd = [fwd[0] / flen, fwd[1] / flen];
            let props = world::props(e2, fwd);
            // The eye is not inside a building (grown 0.8 m) and no prop is within 1.5 m of it.
            assert!(
                !b.iter().any(|p| p.contains(e2[0], e2[1], 0.8)),
                "{name}: the camera is in a wall"
            );
            for p in &props {
                let (dx, dz) = (p[0] - e2[0], p[1] - e2[1]);
                let dist = dx.hypot(dz);
                assert!(
                    dist > 1.5,
                    "{name}: a prop at {p:?} is {dist:.1} m from the lens"
                );
                // A prop in the middle of the frame (15 degrees each side) within 8 m blocks the view.
                let cos = (dx * fwd[0] + dz * fwd[1]) / dist;
                assert!(
                    !(dist < 8.0 && cos > 0.966),
                    "{name}: a prop at {p:?} is {dist:.1} m ahead"
                );
            }
            // Nothing solid within 3 m straight ahead.
            for k in 1..=6 {
                let (x, z) = (
                    e2[0] + fwd[0] * k as f32 * 0.5,
                    e2[1] + fwd[1] * k as f32 * 0.5,
                );
                let hit = b.iter().find(|p| p.contains(x, z, 0.0));
                assert!(
                    hit.is_none(),
                    "{name}: a wall is {} m ahead ({:?} at {:?})",
                    k as f32 * 0.5,
                    hit.map(|p| format!("{:?}", p.kind).chars().take(20).collect::<String>()),
                    hit.map(|p| p.at)
                );
            }
        }
    }
}
