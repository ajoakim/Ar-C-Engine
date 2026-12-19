//! The atmosphere in the conventional scene on a real GPU (Phase 28, ATM-03 and ATM-05): aerial
//! perspective on scene geometry, a sky without a seam from the ground to space, the sun's colour
//! towards the horizon and the dark floor in the planet's shadow. Skips without a hardware
//! adapter. With `ARC_ATMO_PNG_DIR` set the pictures are written for inspection.
#![allow(clippy::result_large_err)]

use conventional_3d::procedural::{cube_mesh, plane_mesh};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::prelude::*;
use engine_sdk::{
    AtmosphereSettings, AtmosphereTables, Engine, EngineConfig, RenderBackend, Runtime,
};

const SIZE: (u32, u32) = (640, 360);
const BASE: DVec3 = DVec3::new(1.0e6, 0.0, 0.0);
const SUN_AZ: f32 = 0.9;

#[derive(Clone)]
struct Shot {
    elevation_deg: f32,
    cam_height: f64,
    pitch: f32,
    /// Face the sun (otherwise look along -Z).
    face_sun: bool,
    aerial_scale: f32,
    inscatter_gain: f32,
    exposure_ev: f32,
    /// Boxes (centre relative to BASE, size).
    boxes: Vec<(DVec3, Vec3)>,
    shadows: bool,
    tweak: fn(&mut SceneState),
}

fn no_tweak(_: &mut SceneState) {}

impl Shot {
    fn new(elevation_deg: f32) -> Self {
        Self {
            elevation_deg,
            cam_height: 2.0,
            pitch: 0.0,
            face_sun: false,
            aerial_scale: 1.0,
            inscatter_gain: 1.0,
            exposure_ev: 0.0,
            boxes: Vec::new(),
            shadows: false,
            tweak: no_tweak,
        }
    }

    fn atmosphere(&self) -> AtmosphereSettings {
        let h = self.cam_height as f32;
        AtmosphereSettings {
            aerial_distance_scale: self.aerial_scale,
            aerial_inscatter_gain: self.inscatter_gain,
            ..AtmosphereSettings::ground_scene(self.elevation_deg.to_radians(), SUN_AZ, h)
        }
    }
}

impl App for Shot {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let plane = plane_mesh(30_000.0);
        let ground = res.create_lit_mesh("ground", &plane.vertices, &plane.indices)?;
        let gm = scene.add_material(Material {
            base_color: [0.35, 0.4, 0.3, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        scene
            .items
            .push(RenderItem::new(ground, WorldPos::new(root, BASE)?).with_material(gm));
        let cube = cube_mesh(1.0);
        let mesh = res.create_lit_mesh("cube", &cube.vertices, &cube.indices)?;
        let mat = scene.add_material(Material {
            base_color: [0.55, 0.22, 0.15, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        for (c, s) in &self.boxes {
            let mut item =
                RenderItem::new(mesh, WorldPos::new(root, BASE + *c)?).with_material(mat);
            item.scale = *s;
            scene.items.push(item);
        }
        let a = self.atmosphere();
        let tables = AtmosphereTables::build(&a);
        let sun = tables.sun_light(&a, self.cam_height.min(1.0e3) as f32);
        scene.light = DirectionalLight {
            direction: -Vec3::from(a.sun_direction),
            color: sun.color,
            intensity: 1.0,
            ambient: sun.ambient,
            specular: 0.0,
        };
        scene.post = Some(engine_sdk::PostSettings {
            exposure_ev: self.exposure_ev,
            atmosphere: Some(a),
            ..engine_sdk::PostSettings::default()
        });
        if self.shadows {
            scene.shadows = engine_sdk::ShadowSettings {
                enabled: true,
                max_distance: 400.0,
                caster_distance: 200.0,
                ..engine_sdk::ShadowSettings::default()
            };
        }
        scene.camera = Camera::new(WorldPos::new(
            root,
            BASE + DVec3::new(0.0, self.cam_height, 0.0),
        )?);
        let yaw = if self.face_sun {
            (-SUN_AZ.cos()).atan2(-SUN_AZ.sin())
        } else {
            0.0
        };
        scene.camera.orientation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(self.pitch);
        (self.tweak)(scene);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

struct Image {
    rgba: Vec<u8>,
}

impl Image {
    fn px(&self, x: u32, y: u32) -> [f32; 3] {
        let i = ((y * SIZE.0 + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]].map(f32::from)
    }

    /// Mean colour of a 9x9 patch.
    fn patch(&self, x: u32, y: u32) -> [f32; 3] {
        let mut s = [0.0; 3];
        for dy in 0..9 {
            for dx in 0..9 {
                let p = self.px(x + dx - 4, y + dy - 4);
                for k in 0..3 {
                    s[k] += p[k] / 81.0;
                }
            }
        }
        s
    }
}

fn luma(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn write_png(name: &str, rgba: &[u8]) {
    if let Ok(dir) = std::env::var("ARC_ATMO_PNG_DIR") {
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

fn render(shot: &Shot, name: &str) -> Option<Image> {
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
    let mut app = shot.clone();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..4 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    write_png(name, &rgba);
    Some(Image { rgba })
}

/// Box distances and the angles (degrees, left negative) they stand at: each box is 5 degrees
/// wide and every one lands at a different place of the picture.
const FAR: [(f32, f32); 6] = [
    (100.0, -22.0),
    (300.0, -13.0),
    (1_000.0, -4.0),
    (2_500.0, 5.0),
    (6_000.0, 14.0),
    (12_000.0, 23.0),
];

fn far_boxes() -> Vec<(DVec3, Vec3)> {
    FAR.iter()
        .map(|&(d, deg)| {
            let s = d * 0.09;
            let x = d * deg.to_radians().tan();
            (
                DVec3::new(f64::from(x), f64::from(s) * 0.5, -f64::from(d)),
                Vec3::splat(s),
            )
        })
        .collect()
}

/// Screen position of the centre of the box `i` for a camera at 2 m looking along -Z.
fn far_pixel(i: usize) -> (u32, u32) {
    let (d, deg) = FAR[i];
    let focal = SIZE.1 as f32 * 0.5 / (Camera::DEFAULT_FOV_Y * 0.5).tan();
    (
        (SIZE.0 as f32 * 0.5 + focal * deg.to_radians().tan()) as u32,
        (SIZE.1 as f32 * 0.5 - focal * (d * 0.045 - 2.0) / d) as u32,
    )
}

#[test]
fn aerial_perspective_pulls_distant_geometry_towards_the_sky() {
    let mut shot = Shot::new(35.0);
    shot.boxes = far_boxes();
    shot.aerial_scale = 0.0;
    let Some(clear) = render(&shot, "aerial_off") else {
        return;
    };
    shot.aerial_scale = 30.0;
    let hazy = render(&shot, "aerial_on").expect("second render");
    let at = |img: &Image, i: usize| {
        let (x, y) = far_pixel(i);
        img.patch(x, y)
    };
    let sky = hazy.patch(SIZE.0 / 2, SIZE.1 / 2 - 25);
    let d = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>();
    // Distance from the sky colour: shrinks with distance when the haze is on, and the nearest box
    // keeps (almost) its clear colour.
    let gap: Vec<f32> = (0..FAR.len()).map(|i| d(at(&hazy, i), sky)).collect();
    println!("hazy distance to the sky by box: {gap:?}");
    for i in 0..FAR.len() {
        println!("box {i}: clear {:?} hazy {:?}", at(&clear, i), at(&hazy, i));
    }
    assert!(gap[5] < 0.5 * gap[0], "{gap:?}");
    assert!(
        gap.windows(2).all(|w| w[1] <= w[0] + 6.0),
        "monotone haze: {gap:?}"
    );
    assert!(d(at(&hazy, 0), at(&clear, 0)) < 0.25 * d(at(&hazy, 5), at(&clear, 5)));
}

#[test]
fn the_in_scatter_gain_scales_the_haze_over_geometry_only() {
    let mut shot = Shot::new(35.0);
    shot.boxes = far_boxes();
    shot.aerial_scale = 30.0;
    let Some(full) = render(&shot, "gain_1") else {
        return;
    };
    shot.inscatter_gain = 0.0;
    let none = render(&shot, "gain_0").expect("second render");
    let (x, y) = far_pixel(5);
    // With no in-scatter the far box is only dimmed by the air, so it is darker than with it;
    // the sky overhead (no geometry there) is the same.
    assert!(luma(none.patch(x, y)) < 0.8 * luma(full.patch(x, y)));
    let (sx, sy) = (SIZE.0 / 2, 20);
    assert_eq!(none.patch(sx, sy), full.patch(sx, sy));
}

#[test]
fn the_sky_has_no_seam_from_the_ground_to_space() {
    // Looking along the horizon from 40 to 160 km: the picture changes smoothly through the top
    // of the atmosphere at 100 km (no step in the mean colour between neighbouring heights).
    let heights = [
        90.0e3_f64, 96.0e3, 99.0e3, 100.0e3, 101.0e3, 104.0e3, 110.0e3,
    ];
    let mut imgs = Vec::new();
    for (i, h) in heights.iter().enumerate() {
        let mut s = Shot::new(40.0);
        s.cam_height = *h;
        s.pitch = -0.02;
        s.face_sun = true;
        let Some(img) = render(&s, &format!("sky_h{i}")) else {
            return;
        };
        imgs.push(img);
    }
    // Mean absolute pixel difference per kilometre between neighbouring heights.
    let steps: Vec<f32> = imgs
        .windows(2)
        .zip(heights.windows(2))
        .map(|(w, h)| {
            let d: f32 = w[0]
                .rgba
                .iter()
                .zip(&w[1].rgba)
                .map(|(a, b)| f32::from(a.abs_diff(*b)))
                .sum::<f32>()
                / w[0].rgba.len() as f32;
            d / ((h[1] - h[0]) / 1.0e3) as f32
        })
        .collect();
    println!("pixel change per km by height step: {steps:?}");
    // The step across the atmosphere top (100 to 101 km) is no larger than its neighbours'.
    let across = steps[3];
    let around = steps[2].max(steps[4]).max(0.05);
    assert!(across <= 2.0 * around, "seam: {steps:?}");
}

#[test]
fn the_floor_in_the_planets_shadow_is_dark() {
    let mut day = Shot::new(50.0);
    day.pitch = -0.6;
    let Some(d) = render(&day, "floor_day") else {
        return;
    };
    let mut night = Shot::new(-15.0);
    night.pitch = -0.6;
    let n = render(&night, "floor_night").expect("night render");
    let (pd, pn) = (
        luma(d.patch(SIZE.0 / 2, SIZE.1 - 40)),
        luma(n.patch(SIZE.0 / 2, SIZE.1 - 40)),
    );
    println!("floor luma: day {pd}, planet shadow {pn}");
    assert!(pd > 40.0, "{pd}");
    assert!(
        pn < 0.15 * pd,
        "no sky-lit floor in the planet's shadow: {pn} vs {pd}"
    );
}

#[test]
fn the_sun_reddens_towards_the_horizon_in_the_sunset_set() {
    let mut ratios = Vec::new();
    for (i, elev) in [20.0f32, 8.0, 3.0, 0.0, -3.0].iter().enumerate() {
        let mut s = Shot::new(*elev);
        s.face_sun = true;
        s.pitch = (elev.to_radians() * 0.9).max(-0.05);
        s.exposure_ev = 0.0;
        s.boxes = far_boxes();
        let Some(img) = render(&s, &format!("sunset_{i}_{elev}")) else {
            return;
        };
        // The brightest 5x5 patch near the sun's direction: its colour is the sun's.
        let mut best = ([0.0f32; 3], 0.0f32);
        for y in (20..SIZE.1 - 20).step_by(4) {
            for x in (20..SIZE.0 - 20).step_by(4) {
                let p = img.patch(x, y);
                if luma(p) > best.1 {
                    best = (p, luma(p));
                }
            }
        }
        println!("elevation {elev}: brightest {:?}", best.0);
        ratios.push(best.0[0] / best.0[2].max(1.0));
    }
    assert!(
        ratios[2] > ratios[0],
        "redder at 3 degrees than at 20: {ratios:?}"
    );
    assert!(ratios[3] >= ratios[2] * 0.9, "{ratios:?}");
}
