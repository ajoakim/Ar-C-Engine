//! The live window (`--live`, SOL-04 and POL-04; ADR-0078): the same worlds drawn by the engine's
//! own wgpu path through `engine-sdk`, with the physics advanced by the engine `Timeline`.
//!
//! Every body of the world becomes one lit item each frame (spheres and boxes from two unit
//! meshes), balls carry a generated equirectangular texture of their number, stripe or dots
//! (`pool_render::ball_color`, so the window and the PNGs paint the same ball), and the cascaded
//! sun shadow of the SDK grounds them on the table. Keys: Space plays the next scripted shot of a
//! pool scene (and the ones that follow it with `settle_steps: 0`), Enter resets the scene, Esc quits.

#![allow(clippy::result_large_err)] // `SdkError` is the SDK's own error type, the `App` trait's result

use crate::cue::Contact;
use crate::cue::{CUE_LENGTH, Drag, Phase, aim_line, cursor_on_cloth, meter_fill};
use crate::looks::{self, FELT_TILE_M, SurfaceMaps, WOOD_TILE_M};
use crate::play::PlaySession;
use crate::pool::{BALL_RADIUS, PoolGame, SceneDesc, Shot, Surface};
use crate::predict::{LegEnd, Prediction, Predictor, SLICE_STEPS, simplify};
use engine_sdk::prelude::*;
use engine_sdk::{
    AppConfig, AppControl, FrameId, Label, LabelAlign, LabelSize, MeshHandle, MouseButton, PbrMap,
    PbrMaterialDesc, ShadowSettings, Timeline, run_app,
};
use physics_core::{DVec3 as PVec, Shape, World};
use std::collections::HashMap;

/// Power change per second with Up and Down (coarse) and with Shift held (fine), and per wheel notch.
const COARSE_RATE: f64 = 0.5;
const FINE_RATE: f64 = 0.05;
const COARSE_WHEEL: f64 = 0.05;
const FINE_WHEEL: f64 = 0.01;

type Put<'a> = &'a mut dyn FnMut(MeshHandle, PVec, Quat, Vec3, MaterialId);

/// A line on the cloth from `a` to `b` as a thin lit slab, a little longer than the segment so
/// neighbouring segments overlap at the joints.
fn line(
    put: Put,
    cube: MeshHandle,
    a: (f64, f64),
    b: (f64, f64),
    y: f64,
    width: f64,
    mat: MaterialId,
) {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let l = dx.hypot(dz);
    if l < 1e-6 {
        return;
    }
    put(
        cube,
        PVec::new(0.5 * (a.0 + b.0), y, 0.5 * (a.1 + b.1)),
        Quat::from_rotation_y(-(dz.atan2(dx)) as f32),
        Vec3::new((l + width) as f32, 0.0008, width as f32),
        mat,
    );
}

/// Width of the predicted paths and of the ghost ring, m.
const PATH_WIDTH: f64 = 0.014;
const RING_WIDTH: f64 = 0.007;

/// The prediction on the cloth: one polyline per leg (simplified to 0.6 mm), the ghost ring where
/// the struck ball first touches a ball, a marker at every contact point, a dot where a path
/// ends at rest and a red one where a ball is pocketed. Depth 1 draws the paths before the first
/// contact only, depth 2 also the paths after it up to each ball's next contact.
#[allow(clippy::too_many_arguments)]
fn draw_prediction(
    put: Put,
    (cube, sphere): (MeshHandle, MeshHandle),
    p: &Prediction,
    depth: u8,
    cue_ball: usize,
    fx: &CueFx,
    simp: &mut Vec<(f64, f64)>,
    text: (FrameId, &[u8], &mut Vec<Label>),
) {
    let (root, numbers, labels) = text;
    let mut others: Vec<usize> = Vec::new();
    for (k, leg) in p.legs.iter().enumerate() {
        if leg.stage >= depth {
            continue;
        }
        let mat = if leg.stage == 0 {
            fx.paths[0]
        } else if leg.ball == cue_ball {
            fx.paths[1]
        } else {
            let i = others
                .iter()
                .position(|&b| b == leg.ball)
                .unwrap_or_else(|| {
                    others.push(leg.ball);
                    others.len() - 1
                });
            fx.paths[2 + i.min(1)]
        };
        simplify(&leg.points, 0.0006, simp);
        if let LegEnd::Contact(e) = leg.end
            && let Some(last) = simp.last_mut()
        {
            *last = p.events[e].centre;
        }
        let y = 0.0011 + 0.0002 * k as f64;
        for w in simp.windows(2) {
            line(put, cube, w[0], w[1], y, PATH_WIDTH, mat);
        }
        let mark = |put: Put, at: (f64, f64), r: f32, mat| {
            put(
                sphere,
                PVec::new(at.0, f64::from(r), at.1),
                Quat::IDENTITY,
                Vec3::splat(r),
                mat,
            );
        };
        match leg.end {
            LegEnd::Contact(e) => mark(put, p.events[e].point, 0.010, mat),
            LegEnd::Pocketed => mark(
                put,
                *leg.points.last().unwrap_or(&(0.0, 0.0)),
                0.009,
                fx.bad,
            ),
            LegEnd::Rest => mark(put, *leg.points.last().unwrap_or(&(0.0, 0.0)), 0.009, mat),
            LegEnd::Limit => {}
        }
    }
    // Each contact point is numbered and says what was touched, in the scene over the marker.
    for (i, e) in p
        .events
        .iter()
        .enumerate()
        .filter(|(_, e)| e.stage == 1 && depth >= 1)
    {
        let what = match e.with {
            Contact::Ball(b) => format!("BALL {}", numbers.get(b).copied().unwrap_or(0)),
            Contact::Cushion => "CUSHION".to_owned(),
        };
        if let Ok(at) = WorldPos::new(root, PVec::new(e.point.0, 0.03, e.point.1)) {
            let mut l = Label::world(format!("{}: {what}", i + 1), at);
            l.size = LabelSize::World {
                height_m: 0.03,
                max: 4,
            };
            l.offset = (0, -10);
            labels.push(l);
        }
    }
    for e in p.events.iter().filter(|e| e.stage == 1 && depth >= 1) {
        if matches!(e.with, Contact::Ball(_)) {
            let n = 28;
            for k in 0..n {
                let (a0, a1) = (
                    std::f64::consts::TAU * f64::from(k) / f64::from(n),
                    std::f64::consts::TAU * f64::from(k + 1) / f64::from(n),
                );
                let at = |a: f64| {
                    (
                        e.centre.0 + BALL_RADIUS * a.cos(),
                        e.centre.1 + BALL_RADIUS * a.sin(),
                    )
                };
                line(put, cube, at(a0), at(a1), 0.0016, RING_WIDTH, fx.paths[0]);
            }
        }
    }
}

/// Length of the power meter on the near rail, m.
const METER_LENGTH: f64 = 1.0;
/// Where it starts along x (right of the side pocket).
const METER_START: f64 = 0.12;

/// What the window simulates.
pub enum LiveContent {
    /// A pool game and its shot list.
    Pool(Box<PoolGame>, Vec<Shot>),
    /// Any world with one colour per body (the bouncing-balls scene).
    Bodies(Box<World>, Vec<[u8; 3]>),
    /// A pool game played with the cue (`--aim`, Phase 66): the player's shots are recorded.
    Play(Box<PlaySession>),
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
    ui: Ui,
}

/// Input state and drawing resources of the aiming window.
struct Ui {
    held: Vec<KeyCode>,
    cursor: Option<(f64, f64)>,
    window: (f64, f64),
    /// Where the session trace is written after every shot (`--save-session`).
    save: Option<std::path::PathBuf>,
    saved_shots: usize,
    title: String,
    fx: Option<CueFx>,
    /// The mouse pull-back in progress (left button held while aiming).
    drag: Option<Drag>,
    pred: PredictUi,
    /// Text in the scene (the power reading, contact labels); off only for tests that compare
    /// a frame with and without it.
    labels: bool,
}

/// The shot prediction in the window (Phase 70): the predictor and what is shown.
struct PredictUi {
    /// `F` shows or hides it.
    on: bool,
    /// Interactions shown, 1 or 2 (`X` switches).
    depth: u8,
    predictor: Predictor,
    /// Scratch for the simplified polyline of the leg being drawn.
    simp: Vec<(f64, f64)>,
}

/// Meshes and materials of the cue, the aim line and the markers.
struct CueFx {
    /// Cue segments along +x from the tip: `(mesh, material)`.
    segments: Vec<(MeshHandle, MaterialId)>,
    guide: MaterialId,
    bad: MaterialId,
    marker: MaterialId,
    /// Prediction: cue ball before and after the first contact, two object balls.
    paths: [MaterialId; 4],
    cue_ball: MaterialId,
    /// Power meter: track, tick, then the green, amber and red fill.
    meter: [MaterialId; 5],
}

/// The shaft of the cue between two distances from the tip (metres), along +x, as a cone frustum
/// with end caps; the radius grows linearly from 6.2 mm at the tip to 14.5 mm at the butt.
fn cue_mesh(a: f64, b: f64, tile: f64) -> (Vec<VertexPosNormalUv>, Vec<u32>) {
    let radius = |x: f64| 0.0062 + (0.0145 - 0.0062) * x / CUE_LENGTH;
    let n = 24_u32;
    let slope = (0.0145 - 0.0062) / CUE_LENGTH;
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for i in 0..=n {
        let th = std::f64::consts::TAU * f64::from(i) / f64::from(n);
        let (s, c) = th.sin_cos();
        let nl = (1.0 + slope * slope).sqrt();
        for x in [a, b] {
            let r = radius(x);
            v.push(VertexPosNormalUv {
                position: [x as f32, (r * c) as f32, (r * s) as f32],
                normal: [(-slope / nl) as f32, (c / nl) as f32, (s / nl) as f32],
                uv: [(x / tile) as f32, (th / std::f64::consts::TAU) as f32],
            });
        }
    }
    for i in 0..n {
        let k = i * 2;
        idx.extend([k, k + 2, k + 1, k + 1, k + 2, k + 3]);
    }
    for (x, nx) in [(a, -1.0_f32), (b, 1.0_f32)] {
        let base = v.len() as u32;
        v.push(VertexPosNormalUv {
            position: [x as f32, 0.0, 0.0],
            normal: [nx, 0.0, 0.0],
            uv: [(x / tile) as f32, 0.5],
        });
        for i in 0..=n {
            let th = std::f64::consts::TAU * f64::from(i) / f64::from(n);
            let (s, c) = th.sin_cos();
            let r = radius(x);
            v.push(VertexPosNormalUv {
                position: [x as f32, (r * c) as f32, (r * s) as f32],
                normal: [nx, 0.0, 0.0],
                uv: [(x / tile) as f32, (th / std::f64::consts::TAU) as f32],
            });
        }
        for i in 0..n {
            if nx > 0.0 {
                idx.extend([base, base + 1 + i, base + 2 + i]);
            } else {
                idx.extend([base, base + 2 + i, base + 1 + i]);
            }
        }
    }
    (v, idx)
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
        alpha_cutoff: 0.0,
        parallax: 0.0,
        sway: 0.0,
        anti_tile: 0.0,
        detail: 0.0,
        detail_metres: [1.0, 1.0],
        casts_shadow: true,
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
        emissive: [0.0; 3],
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
            LiveContent::Play(_) => None,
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
            ui: Ui {
                labels: true,
                held: Vec::new(),
                cursor: None,
                window: (1280.0, 720.0),
                save: None,
                saved_shots: 0,
                title: String::new(),
                fx: None,
                drag: None,
                pred: PredictUi {
                    on: true,
                    depth: 2,
                    predictor: Predictor::new(),
                    simp: Vec::new(),
                },
            },
        }
    }

    /// A window for playing: the table and layout of `desc` (its scripted shots are ignored), the
    /// cue and the aiming keys; with `save` the session trace is written there after every shot
    /// (`pool_demo --verify` reproduces it).
    ///
    /// # Errors
    /// The scene does not describe a valid game.
    pub fn play(
        desc: &SceneDesc,
        cam: LiveCamera,
        save: Option<std::path::PathBuf>,
    ) -> Result<Self, crate::pool::PoolError> {
        let mut app = Self::new(LiveContent::Play(Box::new(PlaySession::new(desc)?)), cam);
        app.ui.save = save;
        Ok(app)
    }

    /// The prediction to show at start: 0 hides it (`F` shows it), 1 or 2 interactions.
    pub fn set_prediction(&mut self, depth: u8) {
        self.ui.pred.on = depth > 0;
        self.ui.pred.depth = depth.clamp(1, 2);
    }

    /// Show or hide the in-scene text (default shown).
    pub fn set_labels(&mut self, on: bool) {
        self.ui.labels = on;
    }

    /// Run the prediction for the current aim to the end at once (tools and tests; the window
    /// itself does it in slices of `SLICE_STEPS` steps a frame).
    pub fn finish_prediction(&mut self) {
        if let LiveContent::Play(s) = &self.content
            && self.ui.pred.on
            && s.phase() == Phase::Aiming
        {
            let (shot, pu) = (s.next_shot(), &mut self.ui.pred);
            while !pu.predictor.update(&s.game, &shot, pu.depth, 1000) {}
        }
    }

    /// The prediction being shown (the paths of the shot that would be struck now), if any.
    pub fn prediction(&self) -> Option<&Prediction> {
        let p = &self.ui.pred;
        (p.on && self.session().is_some_and(|s| s.phase() == Phase::Aiming))
            .then(|| p.predictor.prediction())
    }

    /// The played session, when the window is one.
    pub fn session(&self) -> Option<&PlaySession> {
        match &self.content {
            LiveContent::Play(s) => Some(s),
            _ => None,
        }
    }

    /// Mutable access to the played session (tests and tools drive it directly).
    pub fn session_mut(&mut self) -> Option<&mut PlaySession> {
        match &mut self.content {
            LiveContent::Play(s) => Some(s),
            _ => None,
        }
    }

    fn world(&self) -> &World {
        match &self.content {
            LiveContent::Pool(g, _) => &g.world,
            LiveContent::Bodies(w, _) => w,
            LiveContent::Play(s) => &s.game.world,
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
            LiveContent::Play(s) => Some(&s.game),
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
        if let LiveContent::Play(s) = &mut self.content {
            if let Err(e) = s.reset() {
                engine_sdk::tracing::warn!(error = %e, "reset failed");
            }
            self.ui.saved_shots = 0;
            self.steps = 0;
            return;
        }
        if let Some(s) = &self.start {
            self.content = match s {
                LiveContent::Pool(g, sh) => LiveContent::Pool(g.clone(), sh.clone()),
                LiveContent::Bodies(w, c) => LiveContent::Bodies(w.clone(), c.clone()),
                LiveContent::Play(_) => return,
            };
        }
        self.next_shot = 0;
        self.steps = 0;
    }
}

impl PhysicsLive {
    fn fire(&mut self) {
        if let LiveContent::Play(s) = &mut self.content
            && let Err(e) = s.fire()
        {
            engine_sdk::tracing::warn!(error = %e, "not allowed");
        }
    }

    /// The cloth point under the cursor.
    fn cloth_point(&self) -> Option<(f64, f64)> {
        cursor_on_cloth(
            self.cam.eye,
            self.cam.target,
            self.cam.tan_half_fov,
            self.ui.window,
            self.ui.cursor?,
        )
    }

    fn point_at_cursor(&mut self) {
        let Some((x, z)) = self.cloth_point() else {
            return;
        };
        if let LiveContent::Play(s) = &mut self.content {
            // While the button is down the cursor sets the power, the aim stays.
            if let (Some(d), Phase::Aiming) = (&mut self.ui.drag, s.phase()) {
                d.update(&mut s.cue, (x, z));
                return;
            }
            match s.phase() {
                Phase::Aiming => {
                    let from = s.cue_position();
                    s.cue.aim_at(from, (x, z));
                }
                Phase::InHand => {
                    s.move_hand(x, z);
                }
                Phase::Rolling => {}
            }
        }
    }

    /// Keys and mouse of the aiming window: Space or the left button shoots (or puts the ball
    /// down), the mouse points the cue (or moves the ball in hand), Left and Right turn it, Up and
    /// Down and the wheel set the power, W, A, S and D move the strike point, Q and E raise and
    /// lower the butt, Z centres, P takes the ball in hand, Enter racks again, Esc quits.
    fn play_input(&mut self, event: &InputEvent) {
        match event {
            InputEvent::CloseRequested => self.quit = true,
            InputEvent::Resized { width, height } => {
                self.ui.window = (f64::from(*width), f64::from(*height));
            }
            InputEvent::KeyPressed { key, repeat } => {
                if !self.ui.held.contains(key) {
                    self.ui.held.push(*key);
                }
                if *repeat {
                    return;
                }
                match key {
                    KeyCode::Escape => self.quit = true,
                    KeyCode::Space => self.fire(),
                    KeyCode::Enter => self.reset(),
                    KeyCode::P => {
                        if let LiveContent::Play(s) = &mut self.content {
                            s.take_in_hand();
                        }
                    }
                    KeyCode::F => self.ui.pred.on = !self.ui.pred.on,
                    KeyCode::X => self.ui.pred.depth = 3 - self.ui.pred.depth,
                    KeyCode::Z => {
                        if let LiveContent::Play(s) = &mut self.content {
                            s.cue.centre();
                        }
                    }
                    _ => {}
                }
            }
            InputEvent::KeyReleased { key } => self.ui.held.retain(|k| k != key),
            InputEvent::MouseButtonPressed(MouseButton::Left) => {
                // While aiming the button starts a pull-back (a click without a pull still shoots
                // on release); in hand it puts the ball down at once.
                let at = self.cloth_point();
                match (&self.content, at) {
                    (LiveContent::Play(s), Some(at)) if s.phase() == Phase::Aiming => {
                        self.ui.drag = Some(Drag::new(at, &s.cue));
                    }
                    _ => self.fire(),
                }
            }
            InputEvent::MouseButtonReleased(MouseButton::Left) => {
                if let (Some(d), LiveContent::Play(s)) = (self.ui.drag.take(), &mut self.content)
                    && d.release(&mut s.cue)
                {
                    self.fire();
                }
            }
            InputEvent::MouseButtonPressed(MouseButton::Right) => {
                if let (Some(d), LiveContent::Play(s)) = (self.ui.drag.take(), &mut self.content) {
                    d.cancel(&mut s.cue);
                }
            }
            InputEvent::CursorMoved { x, y } => {
                self.ui.cursor = Some((*x, *y));
                self.point_at_cursor();
            }
            InputEvent::MouseWheel { lines_y, .. } => {
                let step = if self.ui.held.contains(&KeyCode::ShiftLeft) {
                    FINE_WHEEL
                } else {
                    COARSE_WHEEL
                };
                if let LiveContent::Play(s) = &mut self.content {
                    s.cue.add_power(step * f64::from(*lines_y));
                }
            }
            _ => {}
        }
    }

    /// Advance the session by the timeline's ticks, apply the held keys for `dt` seconds, write
    /// the trace after a finished shot and keep the title current.
    fn play_update(&mut self, ticks: u32, dt: f64, scene: &mut SceneState) {
        let LiveContent::Play(s) = &mut self.content else {
            return;
        };
        for _ in 0..ticks {
            if s.phase() == Phase::Rolling {
                self.steps += 1;
            }
            s.tick();
        }
        if s.phase() == Phase::Aiming {
            let down = |k: KeyCode| f64::from(u8::from(self.ui.held.contains(&k)));
            let fine = if self.ui.held.contains(&KeyCode::ShiftLeft) {
                0.2
            } else {
                1.0
            };
            let turn = (down(KeyCode::Right) - down(KeyCode::Left)) * 0.9 * fine * dt;
            if turn != 0.0 {
                s.cue.rotate(turn);
            }
            let rate = if fine < 1.0 { FINE_RATE } else { COARSE_RATE };
            s.cue
                .add_power((down(KeyCode::Up) - down(KeyCode::Down)) * rate * dt);
            s.cue.move_offset(
                (down(KeyCode::D) - down(KeyCode::A)) * 0.5 * dt,
                (down(KeyCode::W) - down(KeyCode::S)) * 0.5 * dt,
            );
            s.cue
                .add_elevation((down(KeyCode::E) - down(KeyCode::Q)) * 0.2 * dt);
        }
        let done = s.replay().scene.shots.len();
        if done != self.ui.saved_shots {
            self.ui.saved_shots = done;
            if let Some(path) = &self.ui.save {
                match std::fs::write(path, s.replay().to_ron()) {
                    Ok(()) => engine_sdk::tracing::info!(shots = done, "session saved"),
                    Err(e) => engine_sdk::tracing::warn!(error = %e, "session not saved"),
                }
            }
        }
        let pocketed = s.game.pocketed.iter().filter(|p| p.is_some()).count();
        let state = match s.phase() {
            Phase::Aiming => "aiming",
            Phase::InHand => "ball in hand",
            Phase::Rolling => "rolling",
        };
        let pred = if self.ui.pred.on {
            format!("depth {}", self.ui.pred.depth)
        } else {
            "off".to_owned()
        };
        let title = format!(
            "pool - {state} | power {:.0}% = {:.2} m/s, spin ({:+.2}, {:+.2}) elevation {:.2} | prediction {pred} (F, X) | shots {done}, pocketed {pocketed} | Space shoot, mouse aim, hold left and pull back to set power, Up/Down (Shift fine), WASD spin, Q/E raise, P hand, Enter rack, Esc quit",
            s.cue.power * 100.0,
            s.cue.speed(),
            s.cue.offset.0,
            s.cue.offset.1,
            s.cue.elevation,
        );
        if title != self.ui.title {
            scene.window_title = Some(title.clone());
            self.ui.title = title;
        }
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
        let pool_game = match &self.content {
            LiveContent::Pool(g, _) => Some(&**g),
            LiveContent::Play(s) => Some(&s.game),
            LiveContent::Bodies(..) => None,
        };
        match pool_game {
            Some(game) => {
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
                if matches!(self.content, LiveContent::Play(_)) {
                    let mut segments = Vec::new();
                    let maple = flat(res, scene, [222, 190, 140], 0.45)?;
                    let chalk = flat(res, scene, [40, 96, 170], 1.0)?;
                    let ferrule = pbr(
                        res,
                        scene,
                        "cue-ferrule",
                        &looks::flat([236, 232, 222], 0.3),
                        1.0,
                        0.5,
                        (0.6, 0.1),
                        1.0,
                    )?;
                    for (a, b, mat, tile) in [
                        (0.0, 0.004, chalk, 1.0),
                        (0.004, 0.030, ferrule, 1.0),
                        (0.030, 0.78, maple, 0.5),
                        (0.78, CUE_LENGTH, wood, 0.5),
                    ] {
                        let (v, i) = cue_mesh(a, b, tile);
                        segments.push((res.create_lit_mesh("cue", &v, &i)?, mat));
                    }
                    let guide = flat(res, scene, [235, 235, 225], 0.5)?;
                    let bad = flat(res, scene, [200, 40, 30], 0.5)?;
                    let marker = flat(res, scene, [190, 30, 30], 0.4)?;
                    let cue_ball = *mats.get(game.pieces.len()).unwrap_or(&guide);
                    let meter = [
                        flat(res, scene, [8, 8, 8], 1.0)?,
                        flat(res, scene, [235, 235, 225], 0.5)?,
                        flat(res, scene, [10, 120, 40], 1.0)?,
                        flat(res, scene, [190, 110, 0], 1.0)?,
                        flat(res, scene, [190, 15, 10], 1.0)?,
                    ];
                    self.ui.fx = Some(CueFx {
                        segments,
                        guide,
                        bad,
                        marker,
                        paths: [
                            flat(res, scene, [250, 250, 235], 0.6)?,
                            flat(res, scene, [40, 170, 255], 0.6)?,
                            flat(res, scene, [255, 150, 10], 0.6)?,
                            flat(res, scene, [235, 70, 205], 0.6)?,
                        ],
                        cue_ball,
                        meter,
                    });
                }
            }
            None => {
                let LiveContent::Bodies(w, colors) = &self.content else {
                    unreachable!("a pool game was handled above");
                };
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
        let pool = matches!(self.content, LiveContent::Pool(..) | LiveContent::Play(_));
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
        if matches!(self.content, LiveContent::Play(_)) {
            self.play_input(event);
            return;
        }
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
        let ticks = scene.timeline.last().fixed_ticks;
        if matches!(self.content, LiveContent::Play(_)) {
            self.play_update(ticks, _dt, scene);
        } else {
            for _ in 0..ticks {
                match &mut self.content {
                    LiveContent::Pool(g, _) => g.step(),
                    LiveContent::Bodies(w, _) => w.step(),
                    LiveContent::Play(_) => {}
                }
                self.steps += 1;
            }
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
        let world = self.world();
        // While the cue ball is in hand its body (in a pocket shaft) is not drawn.
        let hidden = match &self.content {
            LiveContent::Play(s) if s.phase() == Phase::InHand => {
                Some(s.game.balls[s.cue.ball].1.0 as usize)
            }
            _ => None,
        };
        for (k, (b, &mat)) in world.bodies().iter().zip(&self.body_materials).enumerate() {
            let rot = to_f32(b.orientation);
            if hidden == Some(k) {
                continue;
            }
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
        if let (LiveContent::Play(s), Some(fx)) = (&self.content, &self.ui.fx) {
            let ball = s.cue.ball;
            let numbers: Vec<u8> = s.game.balls.iter().map(|b| b.0).collect();
            let flat = |v: PVec| Vec3::new(v.x as f32, v.y as f32, v.z as f32);
            let dot = |put: &mut dyn FnMut(MeshHandle, PVec, Quat, Vec3, MaterialId),
                       x: f64,
                       z: f64,
                       mat| {
                put(
                    cube,
                    PVec::new(x, 0.0007, z),
                    Quat::IDENTITY,
                    Vec3::new(0.007, 0.0012, 0.007),
                    mat,
                );
            };
            match s.phase() {
                Phase::Rolling => {}
                Phase::InHand => {
                    let mut l = Label::screen(
                        "BALL IN HAND: MOUSE MOVES IT, SPACE PUTS IT DOWN",
                        12.0,
                        14.0,
                    );
                    l.align = LabelAlign::Left;
                    scene.labels.push(l);
                    let (x, z) = s.cue.hand;
                    put(
                        sphere,
                        PVec::new(x, BALL_RADIUS, z),
                        Quat::IDENTITY,
                        Vec3::splat(BALL_RADIUS as f32),
                        fx.cue_ball,
                    );
                    let mat = if s.game.placeable(x, z, ball) {
                        fx.guide
                    } else {
                        fx.bad
                    };
                    for k in 0..16 {
                        let a = std::f64::consts::TAU * f64::from(k) / 16.0;
                        dot(
                            &mut put,
                            x + 1.5 * BALL_RADIUS * a.cos(),
                            z + 1.5 * BALL_RADIUS * a.sin(),
                            mat,
                        );
                    }
                }
                Phase::Aiming => {
                    let center = world.bodies()[s.game.balls[ball].1.0 as usize].position;
                    let pose = s.cue.pose(center);
                    let q = Quat::from_rotation_arc(Vec3::X, flat(-pose.dir));
                    for &(mesh, mat) in &fx.segments {
                        put(mesh, pose.tip, q, Vec3::ONE, mat);
                    }
                    put(
                        sphere,
                        pose.strike - pose.dir * 0.0004,
                        Quat::IDENTITY,
                        Vec3::splat(0.0028),
                        fx.marker,
                    );
                    // Power meter on the near rail: a track with ticks every quarter and a fill.
                    let t = &s.game.table;
                    let reach = t.cushion_half * 2.0_f64.sqrt() * 2.0 + t.rail_width * 0.5;
                    let (mz, my) = (t.half_width + reach - 0.03, t.rail_height + 0.0015);
                    let x0 = METER_START;
                    let mut bar = |from: f64, to: f64, mat, w: f64, lift: f64| {
                        put(
                            cube,
                            PVec::new(x0 + 0.5 * (from + to) * METER_LENGTH, my + lift, mz),
                            Quat::IDENTITY,
                            Vec3::new(((to - from) * METER_LENGTH) as f32, 0.001, w as f32),
                            mat,
                        );
                    };
                    bar(0.0, 1.0, fx.meter[0], 0.032, 0.0);
                    for (from, to, zone) in meter_fill(s.cue.power) {
                        bar(from, to, fx.meter[2 + zone], 0.024, 0.0008);
                    }
                    for k in 0..=4 {
                        let f = f64::from(k) / 4.0;
                        bar(f - 0.003, f + 0.003, fx.meter[1], 0.04, 0.0016);
                    }
                    // The reading over the tip of the fill: percent and ball speed.
                    let tip = (
                        x0 + s.cue.power.clamp(0.1, 0.9) * METER_LENGTH,
                        my + 0.075,
                        mz,
                    );
                    if let Ok(at) = WorldPos::new(root, PVec::new(tip.0, tip.1, tip.2)) {
                        let mut l = Label::world(
                            format!("{:.0}%  {:.1} M/S", s.cue.power * 100.0, s.cue.speed()),
                            at,
                        );
                        l.size = LabelSize::World {
                            height_m: 0.06,
                            max: 4,
                        };
                        scene.labels.push(l);
                    }
                    if self.ui.pred.on {
                        let shot = s.next_shot();
                        let pu = &mut self.ui.pred;
                        pu.predictor.update(&s.game, &shot, pu.depth, SLICE_STEPS);
                        draw_prediction(
                            &mut put,
                            (cube, sphere),
                            pu.predictor.prediction(),
                            pu.depth,
                            ball,
                            fx,
                            &mut pu.simp,
                            (root, &numbers, &mut scene.labels),
                        );
                    }
                    let (end, _hit) = aim_line(&s.game, ball, s.cue.aim);
                    let len = ((end.0 - center.x).powi(2) + (end.1 - center.z).powi(2)).sqrt();
                    let mut d = 2.4 * BALL_RADIUS;
                    while !self.ui.pred.on && d < len - 0.5 * BALL_RADIUS && d < 3.2 {
                        dot(
                            &mut put,
                            center.x + s.cue.aim.0 * d,
                            center.z + s.cue.aim.1 * d,
                            fx.guide,
                        );
                        d += 0.04;
                    }
                    for k in 0..16 {
                        if self.ui.pred.on {
                            break;
                        }
                        let a = std::f64::consts::TAU * f64::from(k) / 16.0;
                        dot(
                            &mut put,
                            end.0 + BALL_RADIUS * a.cos(),
                            end.1 + BALL_RADIUS * a.sin(),
                            fx.guide,
                        );
                    }
                }
            }
        }
        if !self.ui.labels {
            scene.labels.clear();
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

/// Open the aiming window on a pool scene (blocks until it closes); `save` receives the session
/// trace after every shot; `predict` is the prediction shown at the start (0 off, 1 or 2 deep).
pub fn run_play_window(
    desc: &SceneDesc,
    cam: &crate::Camera,
    save: Option<std::path::PathBuf>,
    predict: u8,
) -> Result<(), SdkError> {
    let mut app = PhysicsLive::play(
        desc,
        LiveCamera {
            eye: cam.eye,
            target: cam.target,
            tan_half_fov: cam.tan_half_fov,
        },
        save,
    )
    .map_err(|e| SdkError::App(e.to_string()))?;
    app.set_prediction(predict);
    run_app(
        app,
        AppConfig {
            window: engine_sdk::WindowConfig {
                title: "pool".into(),
                width: 1280,
                height: 720,
            },
            ..Default::default()
        },
    )
}
