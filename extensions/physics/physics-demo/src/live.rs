//! The live window (`--live`, SOL-04 and POL-04; ADR-0078): the same worlds drawn by the engine's
//! own wgpu path through `engine-sdk`, with the physics advanced by the engine `Timeline`.
//!
//! Every body of the world becomes one lit item each frame (spheres and boxes from two unit
//! meshes), balls carry a generated equirectangular texture of their number, stripe or dots
//! (`pool_render::ball_color`, so the window and the PNGs paint the same ball), and the cascaded
//! sun shadow of the SDK grounds them on the table. Keys: Space plays the next scripted shot of a
//! pool scene (and the ones that follow it with `settle_steps: 0`), Enter resets the scene, Esc quits.

#![allow(clippy::result_large_err)] // `SdkError` is the SDK's own error type, the `App` trait's result

use crate::looks::{self, FELT_TILE_M, SurfaceMaps, WOOD_TILE_M};
use crate::pool::{PoolGame, Shot, Surface};
use engine_sdk::prelude::*;
use engine_sdk::{
    AppConfig, AppControl, MeshHandle, PbrMap, PbrMaterialDesc, ShadowSettings, Timeline, run_app,
};
use physics_core::{DVec3 as PVec, Shape, World};
use std::collections::HashMap;

/// What the window simulates.
pub enum LiveContent {
    /// A pool game and its shot list.
    Pool(Box<PoolGame>, Vec<Shot>),
    /// Any world with one colour per body (the bouncing-balls scene).
    Bodies(Box<World>, Vec<[u8; 3]>),
}

/// Camera placement of the window: eye, target and the tangent of the half vertical field of view.
#[derive(Debug, Clone, Copy)]
pub struct LiveCamera {
    pub eye: PVec,
    pub target: PVec,
    pub tan_half_fov: f64,
}

/// Window size and title are the caller's (`AppConfig`); this is the scene.
pub struct PhysicsLive {
    content: LiveContent,
    start: Option<LiveContent>,
    cam: LiveCamera,
    sphere: Option<MeshHandle>,
    cube: Option<MeshHandle>,
    /// Mesh per world body drawn at its own size (table pieces), `None` for the unit meshes.
    body_meshes: Vec<Option<MeshHandle>>,
    /// Material per world body, then the extras (floor, diamonds).
    body_materials: Vec<MaterialId>,
    extra: Vec<(PVec, PVec, MaterialId)>,
    next_shot: usize,
    quit: bool,
    steps: u64,
}

fn sphere_mesh() -> (Vec<VertexPosNormalUv>, Vec<u32>) {
    let (lon_n, lat_n) = (96_u32, 48_u32);
    let mut v = Vec::new();
    for j in 0..=lat_n {
        let lat = std::f64::consts::PI * (0.5 - f64::from(j) / f64::from(lat_n));
        for i in 0..=lon_n {
            let lon = std::f64::consts::TAU * f64::from(i) / f64::from(lon_n);
            let d = [
                (lat.cos() * lon.cos()) as f32,
                lat.sin() as f32,
                (lat.cos() * lon.sin()) as f32,
            ];
            v.push(VertexPosNormalUv {
                position: d,
                normal: d,
                uv: [i as f32 / lon_n as f32, j as f32 / lat_n as f32],
            });
        }
    }
    let mut idx = Vec::new();
    for j in 0..lat_n {
        for i in 0..lon_n {
            let a = j * (lon_n + 1) + i;
            let b = a + lon_n + 1;
            // Counter-clockwise seen from outside (lat falls with j, lon grows with i).
            idx.extend([a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    (v, idx)
}

fn cube_mesh() -> (Vec<VertexPosNormalUv>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for (n, u, w) in [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
    ] {
        let base = v.len() as u32;
        for (su, sw) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = |k: usize| 0.5 * (n[k] + su * u[k] + sw * w[k]);
            v.push(VertexPosNormalUv {
                position: [p(0), p(1), p(2)],
                normal: n,
                uv: [(su + 1.0) * 0.5, (sw + 1.0) * 0.5],
            });
        }
        // Winding follows the normal: u x w points along n for every face above.
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (v, idx)
}

/// A box of half extents `half` at its real size, textured at `tile` metres per texture repeat with
/// `u` running along the longer side of each face (so a grain follows a rail).
fn sized_box_mesh(half: PVec, tile: f64) -> (Vec<VertexPosNormalUv>, Vec<u32>) {
    let h = [half.x, half.y, half.z];
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for (n, u, w) in [
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
    ] {
        let axes: Vec<usize> = (0..3).filter(|&k| n[k] == 0.0).collect();
        let (a, b) = if h[axes[0]] >= h[axes[1]] {
            (axes[0], axes[1])
        } else {
            (axes[1], axes[0])
        };
        let base = v.len() as u32;
        for (su, sw) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = |k: usize| h[k] * (n[k] + su * u[k] + sw * w[k]);
            let pos = [p(0), p(1), p(2)];
            v.push(VertexPosNormalUv {
                position: [pos[0] as f32, pos[1] as f32, pos[2] as f32],
                normal: [n[0] as f32, n[1] as f32, n[2] as f32],
                uv: [(pos[a] / tile) as f32, (pos[b] / tile) as f32],
            });
        }
        idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (v, idx)
}

/// A PBR material from generated maps.
#[allow(clippy::too_many_arguments)]
fn pbr(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    label: &'static str,
    maps: &SurfaceMaps,
    roughness: f32,
    reflectance: f32,
    clearcoat: (f32, f32),
    normal_strength: f32,
) -> Result<MaterialId, SdkError> {
    fn map(m: &looks::Map) -> PbrMap<'_> {
        PbrMap {
            width: m.width,
            height: m.height,
            rgba8: &m.rgba,
        }
    }
    let tex = res.create_pbr_material(&PbrMaterialDesc {
        label,
        base: map(&maps.base),
        normal: maps.normal.as_ref().map(map),
        orm: maps.orm.as_ref().map(map),
        roughness,
        metallic: 0.0,
        clearcoat: clearcoat.0,
        clearcoat_roughness: clearcoat.1,
        reflectance,
        normal_strength,
        occlusion_strength: 1.0,
    })?;
    scene.add_material(Material {
        base_color_texture: Some(tex),
        ..Material::default()
    })
}

impl PhysicsLive {
    pub fn new(content: LiveContent, cam: LiveCamera) -> Self {
        let start = match &content {
            LiveContent::Pool(g, s) => Some(LiveContent::Pool(g.clone(), s.clone())),
            LiveContent::Bodies(w, c) => Some(LiveContent::Bodies(w.clone(), c.clone())),
        };
        Self {
            content,
            start,
            cam,
            sphere: None,
            cube: None,
            body_meshes: Vec::new(),
            body_materials: Vec::new(),
            extra: Vec::new(),
            next_shot: 0,
            quit: false,
            steps: 0,
        }
    }

    fn world(&self) -> &World {
        match &self.content {
            LiveContent::Pool(g, _) => &g.world,
            LiveContent::Bodies(w, _) => w,
        }
    }

    /// Simulated steps so far (tests and the title).
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// The pool game, when the content is one.
    pub fn game(&self) -> Option<&PoolGame> {
        match &self.content {
            LiveContent::Pool(g, _) => Some(g),
            LiveContent::Bodies(..) => None,
        }
    }

    /// Strike the next scripted shot and every following one whose predecessor has no settle time.
    pub fn play_next_shot(&mut self) {
        let LiveContent::Pool(game, shots) = &mut self.content else {
            return;
        };
        while let Some(shot) = shots.get(self.next_shot) {
            if let Err(e) = game.strike(shot) {
                engine_sdk::tracing::warn!(error = %e, "shot not played");
            }
            self.next_shot += 1;
            if shot.settle_steps > 0 {
                break;
            }
        }
    }

    fn reset(&mut self) {
        if let Some(s) = &self.start {
            self.content = match s {
                LiveContent::Pool(g, sh) => LiveContent::Pool(g.clone(), sh.clone()),
                LiveContent::Bodies(w, c) => LiveContent::Bodies(w.clone(), c.clone()),
            };
        }
        self.next_shot = 0;
        self.steps = 0;
    }
}

impl App for PhysicsLive {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let (v, i) = sphere_mesh();
        self.sphere = Some(res.create_lit_mesh("physics-sphere", &v, &i)?);
        let (v, i) = cube_mesh();
        self.cube = Some(res.create_lit_mesh("physics-cube", &v, &i)?);
        let flat = |res: &mut Resources<'_>, scene: &mut SceneState, c: [u8; 3], rough: f64| {
            pbr(
                res,
                scene,
                "physics-flat",
                &looks::flat(c, rough),
                1.0,
                0.5,
                (0.0, 0.1),
                1.0,
            )
        };
        let mut mats = Vec::new();
        let mut meshes: Vec<Option<MeshHandle>> = Vec::new();
        match &self.content {
            LiveContent::Pool(game, _) => {
                let felt = looks::felt(512, [15, 88, 58], 11);
                let cloth = pbr(res, scene, "pool-cloth", &felt, 1.0, 0.2, (0.0, 0.1), 1.0)?;
                let rubber_maps = looks::cushion(256, [14, 84, 58]);
                let rubber = pbr(
                    res,
                    scene,
                    "pool-cushion",
                    &rubber_maps,
                    1.0,
                    0.2,
                    (0.0, 0.1),
                    0.8,
                )?;
                let wood = pbr(
                    res,
                    scene,
                    "pool-wood",
                    &looks::wood(),
                    1.0,
                    0.5,
                    (0.7, 0.12),
                    1.0,
                )?;
                let slate = flat(res, scene, [46, 48, 54], 0.8)?;
                let mut boxes: HashMap<(u8, [u64; 3]), MeshHandle> = HashMap::new();
                for p in game.pieces.iter() {
                    let (mat, tile) = match p.surface {
                        Surface::Cloth => (cloth, FELT_TILE_M),
                        Surface::Rubber => (rubber, FELT_TILE_M),
                        Surface::Wood => (wood, WOOD_TILE_M),
                        Surface::Slate => (slate, 1.0),
                    };
                    let key = (
                        p.surface as u8,
                        [p.half.x.to_bits(), p.half.y.to_bits(), p.half.z.to_bits()],
                    );
                    let mesh = match boxes.get(&key) {
                        Some(m) => *m,
                        None => {
                            let (v, i) = sized_box_mesh(p.half, tile);
                            let m = res.create_lit_mesh("pool-piece", &v, &i)?;
                            boxes.insert(key, m);
                            m
                        }
                    };
                    mats.push(mat);
                    meshes.push(Some(mesh));
                }
                for &(number, _) in &game.balls {
                    let maps = looks::ball(number);
                    mats.push(pbr(
                        res,
                        scene,
                        "pool-ball",
                        &maps,
                        1.0,
                        0.5,
                        (1.0, 0.04),
                        1.0,
                    )?);
                    meshes.push(None);
                }
                let t = &game.table;
                let floor = t.shaft_depth + 0.45;
                self.extra.push((
                    PVec::new(0.0, -floor - 0.05, 0.0),
                    PVec::new(8.0, 0.1, 8.0),
                    flat(res, scene, [34, 30, 28], 1.0)?,
                ));
                let reach = t.cushion_half * 2.0_f64.sqrt() * 2.0 + t.rail_width * 0.5;
                let pearl = pbr(
                    res,
                    scene,
                    "pool-pearl",
                    &looks::flat([225, 220, 200], 0.3),
                    1.0,
                    0.5,
                    (0.8, 0.1),
                    1.0,
                )?;
                let y = t.rail_height + 0.0005;
                let size = PVec::new(0.014, 0.001, 0.014);
                for sz in [-1.0, 1.0] {
                    for k in [1.0, 2.0, 3.0] {
                        for sx in [-1.0, 1.0] {
                            self.extra.push((
                                PVec::new(
                                    sx * t.half_length * k * 0.25,
                                    y,
                                    sz * (t.half_width + reach),
                                ),
                                size,
                                pearl,
                            ));
                        }
                    }
                }
                for sx in [-1.0, 1.0] {
                    for k in [-1.0, 0.0, 1.0] {
                        self.extra.push((
                            PVec::new(sx * (t.half_length + reach), y, k * t.half_width * 0.5),
                            size,
                            pearl,
                        ));
                    }
                }
                // Three lamps over the table, like a billiard-hall fixture.
                let h = 1.55;
                for k in [-0.5, 0.0, 0.5] {
                    let at = WorldPos::new(
                        scene.frames.root(),
                        PVec::new(k * t.half_length * 1.2, h, 0.0),
                    )
                    .map_err(SdkError::Math)?;
                    scene.lights.push(engine_sdk::Light::Spot {
                        position: at,
                        direction: Vec3::NEG_Y,
                        color: [1.0, 0.93, 0.80],
                        intensity: 1.7,
                        range: 6.0,
                        inner_angle: 0.55,
                        outer_angle: 0.95,
                    });
                }
                scene.local_shadows = engine_sdk::LocalShadowSettings {
                    enabled: true,
                    max_lights: 3,
                    resolution: 1024,
                    ..engine_sdk::LocalShadowSettings::default()
                };
            }
            LiveContent::Bodies(w, colors) => {
                for &c in colors.iter().take(w.bodies().len()) {
                    mats.push(flat(res, scene, c, 0.5)?);
                    meshes.push(None);
                }
                self.extra.push((
                    PVec::new(0.0, -2.05, 0.0),
                    PVec::new(10.0, 0.1, 10.0),
                    flat(res, scene, [60, 64, 74], 1.0)?,
                ));
            }
        }
        self.body_materials = mats;
        self.body_meshes = meshes;
        scene.timeline = Timeline::new(self.world().timeline_config());
        let pool = matches!(self.content, LiveContent::Pool(..));
        scene.light = DirectionalLight {
            direction: Vec3::new(-0.4, -1.0, -0.3).normalize(),
            color: [1.0, 0.96, 0.88],
            intensity: if pool { 0.35 } else { 1.9 },
            ambient: if pool {
                [0.05, 0.055, 0.06]
            } else {
                [0.2, 0.21, 0.24]
            },
            specular: 0.0,
        };
        scene.shadows = ShadowSettings {
            enabled: true,
            max_distance: 12.0,
            resolution: 2048,
            ..ShadowSettings::default()
        };
        scene.contact_shadows.enabled = true;
        scene.clear_color = [0.02, 0.02, 0.025, 1.0];
        scene.post = Some(engine_sdk::PostSettings {
            exposure_ev: 0.0,
            bloom_strength: 0.05,
            ..engine_sdk::PostSettings::default()
        });
        scene.window_title = Some("physics - Space: shot, Enter: reset, Esc: quit".to_owned());
        Ok(())
    }

    fn input(&mut self, event: &InputEvent, _scene: &mut SceneState) {
        match event {
            InputEvent::KeyPressed { key, repeat: false } => match key {
                KeyCode::Escape => self.quit = true,
                KeyCode::Space => self.play_next_shot(),
                KeyCode::Enter => self.reset(),
                _ => {}
            },
            InputEvent::CloseRequested => self.quit = true,
            _ => {}
        }
    }

    fn update(&mut self, _dt: f64, scene: &mut SceneState) -> AppControl {
        if self.quit {
            return AppControl::Exit;
        }
        for _ in 0..scene.timeline.last().fixed_ticks {
            match &mut self.content {
                LiveContent::Pool(g, _) => g.step(),
                LiveContent::Bodies(w, _) => w.step(),
            }
            self.steps += 1;
        }
        let (Some(sphere), Some(cube)) = (self.sphere, self.cube) else {
            return AppControl::Continue;
        };
        let root = scene.frames.root();
        let to_f32 = |q: physics_core::DQuat| {
            Quat::from_xyzw(q.x as f32, q.y as f32, q.z as f32, q.w as f32)
        };
        scene.items.clear();
        let mut put = |mesh, at: PVec, rot: Quat, scale: Vec3, mat| {
            if let Ok(p) = WorldPos::new(root, at) {
                let mut item = RenderItem::new(mesh, p).with_material(mat);
                item.rotation = rot;
                item.scale = scale;
                scene.items.push(item);
            }
        };
        let world = match &self.content {
            LiveContent::Pool(g, _) => &g.world,
            LiveContent::Bodies(w, _) => w,
        };
        for (k, (b, &mat)) in world.bodies().iter().zip(&self.body_materials).enumerate() {
            let rot = to_f32(b.orientation);
            if let Some(Some(mesh)) = self.body_meshes.get(k) {
                put(*mesh, b.position, rot, Vec3::ONE, mat);
                continue;
            }
            match b.shape {
                Shape::Sphere { radius } => {
                    put(sphere, b.position, rot, Vec3::splat(radius as f32), mat)
                }
                Shape::Box { half_extents: h } => put(
                    cube,
                    b.position,
                    rot,
                    Vec3::new(2.0 * h.x as f32, 2.0 * h.y as f32, 2.0 * h.z as f32),
                    mat,
                ),
                Shape::Plane => {}
            }
        }
        for &(at, size, mat) in &self.extra {
            put(
                cube,
                at,
                Quat::IDENTITY,
                Vec3::new(size.x as f32, size.y as f32, size.z as f32),
                mat,
            );
        }
        // Camera: yaw then pitch from the look direction (-z forward).
        let f = (self.cam.target - self.cam.eye).normalize();
        let yaw = (-f.x).atan2(-f.z);
        let pitch = f.y.asin();
        let q =
            physics_core::DQuat::from_rotation_y(yaw) * physics_core::DQuat::from_rotation_x(pitch);
        if let Ok(p) = WorldPos::new(root, self.cam.eye) {
            let mut cam = Camera::new(p);
            cam.orientation = to_f32(q);
            cam.fov_y_radians = (2.0 * self.cam.tan_half_fov.atan()) as f32;
            scene.camera = cam;
        }
        AppControl::Continue
    }
}

/// Open the window on a pool game (blocks until it closes).
pub fn run_pool_window(
    game: PoolGame,
    shots: Vec<Shot>,
    cam: &crate::Camera,
) -> Result<(), SdkError> {
    run_window(
        LiveContent::Pool(Box::new(game), shots),
        LiveCamera {
            eye: cam.eye,
            target: cam.target,
            tan_half_fov: cam.tan_half_fov,
        },
    )
}

/// Open the window on any content (blocks until it closes).
pub fn run_window(content: LiveContent, cam: LiveCamera) -> Result<(), SdkError> {
    run_app(
        PhysicsLive::new(content, cam),
        AppConfig {
            window: engine_sdk::WindowConfig {
                title: "physics".into(),
                width: 1280,
                height: 720,
            },
            ..Default::default()
        },
    )
}
