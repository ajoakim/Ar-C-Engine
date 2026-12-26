//! Clustered lights, local light shadows, ambient occlusion and probe ambient on a real GPU
//! (Phase 26). A ground plane with props, many small lights and the four features switched on and
//! off. Skips without a hardware adapter. With `ARC_LIGHT_PNG_DIR` set the pictures are written
//! for inspection.
#![allow(clippy::result_large_err)]

use conventional_3d::procedural::{cube_mesh, plane_mesh};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::prelude::*;
use engine_sdk::{
    ClusterFrame, ClusterSettings, Engine, EngineConfig, ExtractedLight, Light, LightKind,
    Occluder, ProbeVolume, RenderBackend, Runtime, assign_lights, bake_probe_volume,
    light_irradiance,
};

const SIZE: (u32, u32) = (960, 540);
const BASE: DVec3 = DVec3::new(1.0e6, 0.0, 0.0);

#[derive(Clone)]
struct Shot {
    cam: DVec3,
    pitch: f32,
    sun: DirectionalLight,
    /// (centre relative to BASE, size)
    boxes: Vec<(DVec3, Vec3)>,
    lights: Vec<Light>,
    tweak: fn(&mut SceneState),
    /// Simulate an adapter without compute (the clustering fallback).
    no_cluster_compute: bool,
}

fn no_tweak(_: &mut SceneState) {}

impl Shot {
    fn new(cam: DVec3, pitch: f32) -> Self {
        Self {
            cam,
            pitch,
            sun: DirectionalLight {
                direction: Vec3::new(-0.4, -1.0, -0.3).normalize(),
                color: [1.0, 0.97, 0.9],
                intensity: 0.25,
                ambient: [0.04, 0.04, 0.05],
                specular: 0.0,
            },
            boxes: Vec::new(),
            lights: Vec::new(),
            tweak: no_tweak,
            no_cluster_compute: false,
        }
    }
}

impl App for Shot {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let plane = plane_mesh(300.0);
        let ground = res.create_lit_mesh("ground", &plane.vertices, &plane.indices)?;
        let ground_mat = scene.add_material(Material {
            base_color: [0.6, 0.6, 0.6, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        scene
            .items
            .push(RenderItem::new(ground, WorldPos::new(root, BASE)?).with_material(ground_mat));
        let cube = cube_mesh(1.0);
        let mesh = res.create_lit_mesh("cube", &cube.vertices, &cube.indices)?;
        let mat = scene.add_material(Material {
            base_color: [0.8, 0.5, 0.35, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        for (c, s) in &self.boxes {
            let mut item =
                RenderItem::new(mesh, WorldPos::new(root, BASE + *c)?).with_material(mat);
            item.scale = *s;
            scene.items.push(item);
        }
        scene.light = self.sun;
        scene.lights.clone_from(&self.lights);
        scene.clear_color = [0.05, 0.06, 0.09, 1.0];
        scene.camera = Camera::new(WorldPos::new(root, BASE + self.cam)?);
        scene.camera.orientation = Quat::from_rotation_x(self.pitch);
        (self.tweak)(scene);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

struct Image {
    rgba: Vec<u8>,
    shot: Shot,
    gpu_ms: Vec<(String, f64)>,
}

impl Image {
    /// Pixel of a world point (relative to BASE), `None` behind the camera or off screen.
    fn project(&self, p: DVec3) -> Option<(i32, i32)> {
        let root = engine_sdk::FrameRegistry::new().root();
        let mut cam = Camera::new(WorldPos::new(root, BASE + self.shot.cam).ok()?);
        cam.orientation = Quat::from_rotation_x(self.shot.pitch);
        let vp = cam.projection(SIZE.0 as f32 / SIZE.1 as f32).ok()? * cam.view();
        let rel = (p - self.shot.cam).as_vec3();
        let c = vp * rel.extend(1.0);
        if c.w <= 0.0 {
            return None;
        }
        let (x, y) = (c.x / c.w, c.y / c.w);
        let (px, py) = (
            ((x * 0.5 + 0.5) * SIZE.0 as f32) as i32,
            ((0.5 - y * 0.5) * SIZE.1 as f32) as i32,
        );
        (px >= 3 && py >= 3 && px < SIZE.0 as i32 - 3 && py < SIZE.1 as i32 - 3).then_some((px, py))
    }

    fn pixel(&self, px: i32, py: i32) -> [u8; 3] {
        let i = ((py as u32 * SIZE.0 + px as u32) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }

    fn luma_at(&self, px: i32, py: i32) -> f32 {
        let [r, g, b] = self.pixel(px, py);
        0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
    }

    /// Mean luminance (0..255) of the 5x5 patch around a world point.
    fn luma(&self, p: DVec3) -> f32 {
        let (px, py) = self
            .project(p)
            .unwrap_or_else(|| panic!("{p:?} is not on screen"));
        let mut sum = 0.0;
        for dy in -2..=2 {
            for dx in -2..=2 {
                sum += self.luma_at(px + dx, py + dy);
            }
        }
        sum / 25.0
    }
}

fn hardware(b: &WgpuBackend) -> bool {
    !(b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual"))
}

fn write_png(name: &str, rgba: &[u8]) {
    if let Ok(dir) = std::env::var("ARC_LIGHT_PNG_DIR") {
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
    if !hardware(&backend) {
        println!("SKIP: software or paravirtual adapter");
        return None;
    }
    render_on(backend, shot, name)
}

fn render_on(mut backend: WgpuBackend, shot: &Shot, name: &str) -> Option<Image> {
    if shot.no_cluster_compute {
        backend.disable_cluster_compute();
    }
    let mut app = shot.clone();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..16 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    let t = rt.backend_mut().timings();
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    write_png(name, &rgba);
    let gpu_ms = t
        .gpu
        .map(|g| {
            g.passes
                .as_slice()
                .iter()
                .map(|(n, ms)| ((*n).to_string(), *ms))
                .collect()
        })
        .unwrap_or_default();
    Some(Image {
        rgba,
        shot: shot.clone(),
        gpu_ms,
    })
}

fn max_diff(a: &Image, b: &Image) -> u8 {
    a.rgba
        .iter()
        .zip(&b.rgba)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / 16_777_216.0
    }
}

/// `n` coloured point lights scattered over a 90 x 70 m patch of the ground, 1 to 2.5 m up.
fn many_lights(n: usize) -> Vec<Light> {
    let mut g = Lcg(42);
    let root = engine_sdk::FrameRegistry::new().root();
    (0..n)
        .map(|_| {
            let (x, z) = (
                -75.0 + g.next() as f64 * 150.0,
                -80.0 + g.next() as f64 * 110.0,
            );
            let hue = g.next();
            let color = [
                0.4 + 0.6 * (hue * std::f32::consts::TAU).sin().abs(),
                0.4 + 0.6 * ((hue + 0.33) * std::f32::consts::TAU).sin().abs(),
                0.4 + 0.6 * ((hue + 0.66) * std::f32::consts::TAU).sin().abs(),
            ];
            Light::Point {
                position: WorldPos::new(root, BASE + DVec3::new(x, 1.0 + g.next() as f64 * 1.5, z))
                    .unwrap(),
                color,
                intensity: 1.5,
                range: 5.0 + g.next() * 4.0,
            }
        })
        .collect()
}

fn lights_scene(n: usize) -> Shot {
    let mut s = Shot::new(DVec3::new(0.0, 7.0, 24.0), -0.38);
    s.boxes = vec![
        (DVec3::new(-6.0, 1.5, -8.0), Vec3::new(3.0, 3.0, 3.0)),
        (DVec3::new(9.0, 2.0, -20.0), Vec3::new(4.0, 4.0, 4.0)),
    ];
    s.lights = many_lights(n);
    s
}

fn clustered(s: &mut SceneState) {
    s.clusters = ClusterSettings {
        enabled: true,
        ..ClusterSettings::default()
    };
}

fn encode_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn extracted(shot: &Shot) -> Vec<ExtractedLight> {
    shot.lights
        .iter()
        .filter_map(|l| match *l {
            Light::Point {
                position,
                color,
                intensity,
                range,
            } => Some(ExtractedLight {
                kind: LightKind::Point,
                position: (position.local() - BASE - shot.cam).as_vec3(),
                direction: Vec3::NEG_Y,
                color: [
                    color[0] * intensity,
                    color[1] * intensity,
                    color[2] * intensity,
                ],
                range,
                cos_inner: 1.0,
                cos_outer: 1.0,
            }),
            _ => None,
        })
        .collect()
}

/// CPU twin of one ground pixel: albedo times (ambient + sun + every light), sRGB encoded.
fn expected_ground(shot: &Shot, p: DVec3) -> [f32; 3] {
    let rel = (p - shot.cam).as_vec3();
    let ndl = shot.sun.direction.normalize().dot(Vec3::NEG_Y).max(0.0);
    let mut lin: [f32; 3] =
        std::array::from_fn(|c| shot.sun.ambient[c] + shot.sun.color[c] * shot.sun.intensity * ndl);
    for e in &extracted(shot) {
        let w = light_irradiance(e, rel, Vec3::Y);
        lin.iter_mut().zip(w).for_each(|(l, w)| *l += w);
    }
    lin.map(|l| encode_srgb(0.6 * l) * 255.0)
}

#[test]
fn a_thousand_lights_clustered_loop_and_cpu_twin_agree() {
    let mut s = lights_scene(1000);
    s.tweak = clustered;
    let Some(cl) = render(&s, "lights_clustered") else {
        return;
    };
    let mut loop_shot = lights_scene(1000);
    loop_shot.tweak = no_tweak;
    let lp = render(&loop_shot, "lights_loop").expect("same adapter");
    let mut nocompute = s.clone();
    nocompute.no_cluster_compute = true;
    let nc = render(&nocompute, "lights_fallback").expect("same adapter");
    // No cluster of this scene overflows (the cap is 128 lights per cluster).
    let root = engine_sdk::FrameRegistry::new().root();
    let mut cam = Camera::new(WorldPos::from_xyz(root, 0.0, 0.0, 0.0).unwrap());
    cam.orientation = Quat::from_rotation_x(s.pitch);
    let aspect = SIZE.0 as f32 / SIZE.1 as f32;
    let frame = ClusterFrame::of(&cam, aspect, &ClusterSettings::default()).unwrap();
    let lists = assign_lights(&frame, &extracted(&s));
    let busiest = lists.counts.iter().max().copied().unwrap_or(0);
    println!(
        "busiest cluster lists {busiest} lights, overflow {}",
        lists.overflow
    );
    assert_eq!(lists.overflow, 0);
    let d_loop = max_diff(&cl, &lp);
    let d_nc = max_diff(&cl, &nc);
    println!("clustered vs loop: max channel difference {d_loop}; vs no-compute fallback {d_nc}");
    assert!(
        d_loop <= 2,
        "clustered differs from the loop by {d_loop}/255"
    );
    assert_eq!(
        lp.rgba, nc.rgba,
        "no-compute fallback must be the loop path"
    );
    // CPU twin at ground points on screen.
    let mut g = Lcg(9);
    let mut worst = 0.0f32;
    let mut checked = 0;
    while checked < 40 {
        let p = DVec3::new(
            -30.0 + g.next() as f64 * 60.0,
            0.0,
            -4.0 + g.next() as f64 * 16.0,
        );
        let Some((px, py)) = cl.project(p) else {
            continue;
        };
        // Skip pixels covered by a prop.
        if cl.shot.boxes.iter().any(|(c, sz)| {
            (p.x - c.x).abs() < f64::from(sz.x) * 0.7 && (p.z - c.z).abs() < f64::from(sz.z) * 0.7
        }) {
            continue;
        }
        let want = expected_ground(&cl.shot, p);
        let got = cl.pixel(px, py);
        for (w, g) in want.iter().zip(got) {
            worst = worst.max((w - f32::from(g)).abs());
        }
        checked += 1;
    }
    println!(
        "clustered vs CPU twin: worst channel difference {worst:.2}/255 over {checked} pixels"
    );
    assert!(
        worst <= 4.0,
        "clustered render differs from the CPU twin by {worst}"
    );
    // The cull pass is its own timed pass.
    println!("pass times: {:?}", cl.gpu_ms);
    if !cl.gpu_ms.is_empty() {
        assert!(
            cl.gpu_ms.iter().any(|(n, _)| n == "cluster-cull"),
            "no cluster-cull time"
        );
        assert!(!lp.gpu_ms.iter().any(|(n, _)| n == "cluster-cull"));
    }
}

fn point_at(x: f64, y: f64, z: f64, intensity: f32, range: f32) -> Light {
    let root = engine_sdk::FrameRegistry::new().root();
    Light::Point {
        position: WorldPos::new(root, BASE + DVec3::new(x, y, z)).unwrap(),
        color: [1.0; 3],
        intensity,
        range,
    }
}

fn local_scene(lights: Vec<Light>) -> Shot {
    let mut s = Shot::new(DVec3::new(0.0, 5.0, 9.0), -0.5);
    s.sun.intensity = 0.0;
    s.sun.ambient = [0.03; 3];
    s.boxes = vec![(DVec3::new(0.0, 0.5, 0.0), Vec3::ONE)];
    s.lights = lights;
    s
}

fn local_on(s: &mut SceneState) {
    s.local_shadows.enabled = true;
}

fn local_one(s: &mut SceneState) {
    s.local_shadows.enabled = true;
    s.local_shadows.max_lights = 1;
}

#[test]
fn point_and_spot_lights_cast_shadows_from_the_atlas_within_the_budget() {
    // Two cubes, each lit by its own light (the ranges do not overlap): the light at -3 is the
    // more important one.
    let two = vec![
        point_at(-3.0, 2.0, 0.0, 6.0, 7.0),
        point_at(9.0, 2.0, 0.0, 3.0, 7.0),
    ];
    let mut s = local_scene(two);
    s.cam = DVec3::new(5.0, 7.0, 12.0);
    s.boxes.push((DVec3::new(12.0, 0.5, 0.0), Vec3::ONE));
    let Some(off) = render(&s, "local_off") else {
        return;
    };
    s.tweak = local_on;
    let on = render(&s, "local_point_on").expect("same adapter");
    s.tweak = local_one;
    let one = render(&s, "local_budget_one").expect("same adapter");
    let (first, second) = (DVec3::new(1.7, 0.0, 0.0), DVec3::new(13.7, 0.0, 0.0));
    let lit = DVec3::new(-2.0, 0.0, -3.0);
    for (name, p) in [("first", first), ("second", second)] {
        let (a, b) = (on.luma(p), off.luma(p));
        println!("{name} light shadow {a:.1} vs unshadowed {b:.1}");
        assert!(a < 0.75 * b, "no shadow behind the {name} cube");
    }
    let (a, b) = (on.luma(lit), off.luma(lit));
    println!("lit ground {a:.1} vs {b:.1}");
    assert!((a - b).abs() <= 1.5, "shadowed frame changed a lit point");
    // With a budget of one only the more important light casts.
    let (a, b) = (one.luma(first), off.luma(first));
    println!("budget one: first {a:.1} vs {b:.1}");
    assert!(a < 0.75 * b);
    let (a, b) = (one.luma(second), off.luma(second));
    println!("budget one: second {a:.1} vs {b:.1}");
    assert!(
        a > 0.97 * b,
        "the second light cast a shadow beyond the budget"
    );
    // Spot light from the upper left onto the cube.
    let root = engine_sdk::FrameRegistry::new().root();
    let spot = Light::Spot {
        position: WorldPos::new(root, BASE + DVec3::new(-4.0, 5.0, 0.0)).unwrap(),
        direction: Vec3::new(4.0, -4.5, 0.0),
        color: [1.0; 3],
        intensity: 40.0,
        range: 20.0,
        inner_angle: 0.3,
        outer_angle: 0.6,
    };
    let mut sp = local_scene(vec![spot]);
    let spot_off = render(&sp, "local_spot_off").expect("same adapter");
    sp.tweak = local_on;
    let spot_on = render(&sp, "local_spot_on").expect("same adapter");
    let p = DVec3::new(1.1, 0.0, 0.0);
    let (a, b) = (spot_on.luma(p), spot_off.luma(p));
    println!("spot shadow {a:.1} vs unshadowed {b:.1}");
    assert!(a < 0.75 * b, "no spot shadow behind the cube");
    println!("pass times: {:?}", on.gpu_ms);
    if !on.gpu_ms.is_empty() {
        assert!(on.gpu_ms.iter().any(|(n, _)| n == "local-shadows"));
    }
}

#[test]
fn a_thousand_lights_with_clusters_still_shadow_the_most_important_one() {
    let mut s = lights_scene(1000);
    s.lights.push(point_at(0.0, 1.8, 15.0, 6.0, 9.0));
    s.boxes.push((DVec3::new(0.0, 0.5, 12.0), Vec3::ONE));
    s.tweak = |s| {
        clustered(s);
        s.local_shadows.enabled = true;
    };
    let Some(on) = render(&s, "lights_clustered_local_shadow") else {
        return;
    };
    let mut off = s.clone();
    off.tweak = clustered;
    let Some(off) = render(&off, "lights_clustered_no_local_shadow") else {
        return;
    };
    let changed = on
        .rgba
        .chunks(4)
        .zip(off.rgba.chunks(4))
        .filter(|(a, b)| a[0].abs_diff(b[0]) > 8 || a[1].abs_diff(b[1]) > 8)
        .count();
    println!("{changed} pixels differ with the shadowed local light");
    assert!(changed > 300, "no visible local shadow among 1001 lights");
}

fn ao_scene() -> Shot {
    let mut s = Shot::new(DVec3::new(0.0, 4.0, 8.0), -0.45);
    s.sun.intensity = 0.8;
    s.sun.ambient = [0.25, 0.27, 0.32];
    s.boxes = vec![
        (DVec3::new(0.0, 0.5, 0.0), Vec3::ONE),
        (DVec3::new(2.5, 1.0, 0.0), Vec3::new(1.0, 2.0, 2.0)),
    ];
    s
}

#[test]
fn ambient_occlusion_darkens_contacts_and_leaves_open_ground_alone() {
    let base = ao_scene();
    let Some(off) = render(&base, "ao_off") else {
        return;
    };
    let mut on_shot = base.clone();
    on_shot.tweak = |s| {
        s.ao.enabled = true;
        s.ao.radius = 1.0;
        s.ao.intensity = 1.5;
    };
    let on = render(&on_shot, "ao_on").expect("adapter");
    // The default (AO off) is the same picture as a scene that never mentions AO.
    let again = render(&base, "ao_off_again").expect("adapter");
    assert_eq!(
        max_diff(&off, &again),
        0,
        "AO off is not the default picture"
    );
    // Ground right in front of the box foot, in the crease between the two boxes, and open ground.
    let foot = DVec3::new(0.0, 0.0, 0.62);
    let crease = DVec3::new(1.8, 0.0, 0.0);
    let open = DVec3::new(-6.0, 0.0, 3.0);
    let ratio = |p| on.luma(p) / off.luma(p);
    println!(
        "AO luma ratio on/off: foot {:.3}, crease {:.3}, open {:.3}",
        ratio(foot),
        ratio(crease),
        ratio(open)
    );
    assert!(ratio(foot) < 0.9, "box foot not darkened: {}", ratio(foot));
    assert!(
        ratio(crease) < 0.95,
        "crease not darkened: {}",
        ratio(crease)
    );
    assert!(ratio(open) > 0.97, "open ground darkened: {}", ratio(open));
    if !on.gpu_ms.is_empty() {
        assert!(
            on.gpu_ms.iter().any(|(n, _)| n == "ao"),
            "the ao pass is not timed: {:?}",
            on.gpu_ms
        );
    }
}

fn probe_scene() -> Shot {
    let mut s = Shot::new(DVec3::new(0.0, 5.0, 9.0), -0.5);
    s.sun.intensity = 0.0;
    s.sun.ambient = [0.3; 3];
    s.boxes = vec![(DVec3::new(0.0, 3.2, 0.0), Vec3::new(6.0, 0.4, 6.0))];
    s
}

fn roof_volume() -> ProbeVolume {
    let sky = |v: Vec3| {
        if v.y > 0.0 {
            [0.55, 0.65, 0.85]
        } else {
            [0.15, 0.12, 0.1]
        }
    };
    let roof = Occluder {
        min: BASE + DVec3::new(-3.0, 3.0, -3.0),
        max: BASE + DVec3::new(3.0, 3.4, 3.0),
    };
    bake_probe_volume(
        BASE + DVec3::new(-10.0, 0.5, -10.0),
        2.0,
        [11, 2, 11],
        256,
        &sky,
        &[roof],
    )
    .expect("volume")
}

#[test]
fn a_baked_probe_volume_replaces_the_constant_ambient_and_matches_its_cpu_twin() {
    let mut on_shot = probe_scene();
    on_shot.tweak = |s| {
        s.probes = Some(roof_volume());
        s.probe_settings.enabled = true;
    };
    let Some(off) = render(&probe_scene(), "probes_off") else {
        return;
    };
    let on = render(&on_shot, "probes_on").expect("adapter");
    let under = DVec3::new(0.0, 0.0, 1.0);
    let open = DVec3::new(-7.0, 0.0, 3.0);
    // The constant ambient lights both places alike; the volume shades the one under the roof.
    let (off_u, off_o) = (off.luma(under), off.luma(open));
    let (on_u, on_o) = (on.luma(under), on.luma(open));
    println!(
        "ground luma: constant under {off_u:.1} open {off_o:.1}; probes under {on_u:.1} open {on_o:.1}"
    );
    assert!(
        (off_u - off_o).abs() < 1.5,
        "constant ambient is not uniform"
    );
    assert!(
        on_u < 0.8 * on_o,
        "no shade under the roof: {on_u} vs {on_o}"
    );
    // CPU twin of the ground pixel: albedo 0.6 times the volume's ambient, sRGB encoded.
    let vol = roof_volume();
    let mut worst = 0.0f32;
    for p in [under, open, DVec3::new(5.0, 0.0, 5.0)] {
        let (px, py) = on.project(p).expect("on screen");
        let got = on.pixel(px, py);
        let amb = vol.evaluate((BASE + p - vol.origin).as_vec3(), Vec3::Y);
        for c in 0..3 {
            worst = worst.max((encode_srgb(0.6 * amb[c]) * 255.0 - f32::from(got[c])).abs());
        }
    }
    println!("probe ambient vs CPU twin: worst channel difference {worst:.2}/255");
    assert!(
        worst < 3.0,
        "GPU probe ambient differs from the CPU twin by {worst}"
    );
}

fn bounce_volume() -> ProbeVolume {
    let mut sh = [[0.0f32; 3]; 4];
    sh[0] = [0.3, 0.1, 0.0];
    sh[2] = [0.0, 0.05, 0.1];
    ProbeVolume::new(
        BASE + DVec3::new(-1.0, 0.5, 0.0),
        2.0,
        [2, 2, 2],
        vec![sh; 8],
    )
    .expect("volume")
}

#[test]
fn an_added_probe_volume_fades_out_and_matches_its_cpu_twin() {
    let mut shot = probe_scene();
    shot.boxes.clear();
    shot.tweak = |s| {
        s.probes = Some(bounce_volume());
        s.probe_settings.enabled = true;
        s.probe_settings.fade = 4.0;
    };
    let Some(off) = render(&probe_scene_open(), "bounce_off") else {
        return;
    };
    let on = render(&shot, "bounce_on").expect("adapter");
    let vol = bounce_volume();
    let mut worst = 0.0f32;
    // Inside the grid, half way through the fade, and far outside (the constant ambient only).
    for p in [
        DVec3::new(0.0, 0.0, 1.0),
        DVec3::new(3.0, 0.0, 1.0),
        DVec3::new(-7.0, 0.0, 3.0),
    ] {
        let (px, py) = on.project(p).expect("on screen");
        let got = on.pixel(px, py);
        let amb = vol.evaluate_added((BASE + p - vol.origin).as_vec3(), Vec3::Y, 4.0);
        for c in 0..3 {
            let want = encode_srgb(0.6 * (0.3 + amb[c])) * 255.0;
            worst = worst.max((want - f32::from(got[c])).abs());
        }
    }
    println!("added probe volume vs CPU twin: worst channel difference {worst:.2}/255");
    assert!(
        worst < 3.0,
        "GPU additive probe differs from the CPU twin by {worst}"
    );
    // The far point is the same with and without the volume; the point inside is brighter.
    let (far, near) = (DVec3::new(-7.0, 0.0, 3.0), DVec3::new(0.0, 0.0, 1.0));
    assert!(
        (on.luma(far) - off.luma(far)).abs() < 1.0,
        "the volume leaks outside its fade"
    );
    assert!(
        on.luma(near) > off.luma(near) + 8.0,
        "the volume adds nothing inside"
    );
}

fn probe_scene_open() -> Shot {
    let mut s = probe_scene();
    s.boxes.clear();
    s
}
