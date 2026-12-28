//! Cascaded sun shadows and contact shadows on a real GPU (Phase 25, SHAD-01, SHAD-03..05): a
//! ground plane with props from 10 cm to 60 m, rendered with shadows off and on. Skips without a
//! hardware adapter. With `ARC_SHADOW_PNG_DIR` set the pictures are written for inspection.
#![allow(clippy::result_large_err)]

use conventional_3d::procedural::{cube_mesh, plane_mesh};
use engine_render_wgpu::WgpuBackend;
use engine_sdk::prelude::*;
use engine_sdk::{
    ContactShadowSettings, Engine, EngineConfig, InstanceBatch, InstanceTransform, RenderBackend,
    Runtime, ShadowSettings, bounding_sphere,
};

const SIZE: (u32, u32) = (960, 540);
const BASE: DVec3 = DVec3::new(1.0e6, 0.0, 0.0);

#[derive(Clone)]
struct Shot {
    shadows: bool,
    tint: bool,
    contact: bool,
    sun: Vec3,
    cam: DVec3,
    pitch: f32,
    max_distance: f32,
    /// (centre relative to BASE, size)
    boxes: Vec<(DVec3, Vec3)>,
    /// Centres of 1 m cubes drawn as one instance bucket.
    instanced: Vec<DVec3>,
}

impl Shot {
    fn new(cam: DVec3, pitch: f32) -> Self {
        Self {
            shadows: true,
            tint: false,
            contact: false,
            sun: Vec3::new(-0.5, -1.0, 0.3).normalize(),
            cam,
            pitch,
            max_distance: 300.0,
            boxes: Vec::new(),
            instanced: Vec::new(),
        }
    }
}

impl App for Shot {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let root = scene.frames.root();
        let plane = plane_mesh(500.0);
        let ground = res.create_lit_mesh("ground", &plane.vertices, &plane.indices)?;
        let ground_mat = scene.add_material(Material {
            base_color: [0.5, 0.5, 0.5, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        scene
            .items
            .push(RenderItem::new(ground, WorldPos::new(root, BASE)?).with_material(ground_mat));
        let cube = cube_mesh(1.0);
        let mesh = res.create_lit_mesh("cube", &cube.vertices, &cube.indices)?;
        let mat = scene.add_material(Material {
            base_color: [0.85, 0.5, 0.3, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        for (c, s) in &self.boxes {
            let mut item =
                RenderItem::new(mesh, WorldPos::new(root, BASE + *c)?).with_material(mat);
            item.scale = *s;
            scene.items.push(item);
        }
        if !self.instanced.is_empty() {
            let (bound_center, bound_radius) =
                bounding_sphere(cube.vertices.iter().map(|v| v.position));
            let items = self
                .instanced
                .iter()
                .map(|c| {
                    Ok(InstanceTransform {
                        position: WorldPos::new(root, BASE + *c)?,
                        rotation: Quat::IDENTITY,
                        scale: Vec3::ONE,
                    })
                })
                .collect::<Result<Vec<_>, SdkError>>()?;
            scene.instances.push(InstanceBatch {
                mesh,
                material: mat,
                bound_center,
                bound_radius,
                items: items.into(),
                shadow_lods: Vec::new(),
            });
        }
        scene.light = DirectionalLight {
            direction: self.sun,
            color: [1.0, 0.97, 0.9],
            intensity: 1.0,
            ambient: [0.12, 0.12, 0.15],
            specular: 0.0,
        };
        scene.shadows = ShadowSettings {
            enabled: self.shadows,
            max_distance: self.max_distance,
            debug_tint: self.tint,
            ..ShadowSettings::default()
        };
        scene.contact_shadows = ContactShadowSettings {
            enabled: self.contact,
            ..ContactShadowSettings::default()
        };
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        scene.camera = Camera::new(WorldPos::new(root, BASE + self.cam)?);
        scene.camera.orientation = Quat::from_rotation_x(self.pitch);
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

    /// Mean luminance (0..255) of the 5x5 patch around a world point.
    fn luma(&self, p: DVec3) -> f32 {
        let (px, py) = self
            .project(p)
            .unwrap_or_else(|| panic!("{p:?} is not on screen"));
        patch_luma(&self.rgba, px, py)
    }
}

fn patch_luma(rgba: &[u8], px: i32, py: i32) -> f32 {
    let mut sum = 0.0;
    for dy in -2..=2 {
        for dx in -2..=2 {
            let i = (((py + dy) as u32 * SIZE.0 + (px + dx) as u32) * 4) as usize;
            sum += 0.2126 * f32::from(rgba[i])
                + 0.7152 * f32::from(rgba[i + 1])
                + 0.0722 * f32::from(rgba[i + 2]);
        }
    }
    sum / 25.0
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
    for _ in 0..16 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    let t = rt.backend_mut().timings();
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    if let Ok(dir) = std::env::var("ARC_SHADOW_PNG_DIR") {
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

fn far_scene() -> Shot {
    let mut s = Shot::new(DVec3::new(0.0, 6.0, 12.0), -0.2);
    s.boxes = vec![
        // 1 m cube resting on the ground.
        (DVec3::new(0.0, 0.5, 0.0), Vec3::ONE),
        // 40 m tower, 3 m square.
        (DVec3::new(-14.0, 20.0, -30.0), Vec3::new(3.0, 40.0, 3.0)),
        // 80 m high, 200 m wide wall 100 m away.
        (DVec3::new(0.0, 40.0, -100.0), Vec3::new(200.0, 80.0, 4.0)),
    ];
    s.instanced = vec![DVec3::new(9.0, 0.5, -6.0)];
    s
}

#[test]
fn shadows_fall_behind_casters_from_prop_to_wall_and_nothing_else_changes() {
    let Some(on) = render(&far_scene(), "far_on") else {
        return;
    };
    let mut off_shot = far_scene();
    off_shot.shadows = false;
    let off = render(&off_shot, "far_off").expect("same adapter");
    // The sun travels (-0.5, -1, 0.3): a caster's shadow falls toward -x and +z (the camera).
    let cases = [
        ("cube", DVec3::new(-0.8, 0.0, 0.5)),
        ("tower", DVec3::new(-22.0, 0.0, -25.2)),
        ("wall", DVec3::new(-16.0, 0.0, -90.4)),
        ("instanced cube", DVec3::new(8.2, 0.0, -5.5)),
    ];
    for (name, p) in cases {
        let (a, b) = (on.luma(p), off.luma(p));
        println!("{name}: lit {b:.1} shadowed {a:.1}");
        assert!(a < 0.7 * b, "{name}: {a} is not clearly darker than {b}");
    }
    // Lit ground in front of everything is untouched, bit for bit.
    for p in [DVec3::new(-6.0, 0.0, 2.0), DVec3::new(25.0, 0.0, -20.0)] {
        assert_eq!(on.luma(p), off.luma(p), "{p:?}");
    }
    let shadow_ms = on
        .gpu_ms
        .iter()
        .find(|(n, _)| n == "shadow-cascades")
        .map(|(_, ms)| *ms);
    println!("pass times: {:?}", on.gpu_ms);
    if !on.gpu_ms.is_empty() {
        assert!(
            shadow_ms.is_some_and(|ms| ms >= 0.0),
            "no shadow-cascades time"
        );
    }
}

#[test]
fn flat_ground_does_not_shadow_itself_at_steep_or_grazing_sun() {
    for (label, sun) in [
        ("steep", Vec3::new(-0.3, -1.0, -0.2)),
        ("grazing", Vec3::new(-1.0, -0.22, -0.3)),
    ] {
        let mut s = Shot::new(DVec3::new(0.0, 4.0, 8.0), -0.35);
        s.sun = sun.normalize();
        let Some(on) = render(&s, &format!("acne_{label}_on")) else {
            return;
        };
        s.shadows = false;
        let off = render(&s, &format!("acne_{label}_off")).expect("same adapter");
        // No casters: shadow sampling must leave every pixel exactly as without shadows.
        let diff = on
            .rgba
            .iter()
            .zip(&off.rgba)
            .filter(|(a, b)| a != b)
            .count();
        println!("{label}: {diff} of {} channels differ", on.rgba.len());
        assert_eq!(diff, 0, "{label}: self-shadowing (acne) on flat ground");
    }
}

#[test]
fn a_hand_sized_prop_casts_a_shadow_that_touches_its_base() {
    // Camera 1.7 m from a 10 cm cube and a 1 m cube.
    let mut s = Shot::new(DVec3::new(0.0, 0.9, 1.6), -0.5);
    s.boxes = vec![
        (DVec3::new(-0.6, 0.05, 0.0), Vec3::splat(0.1)),
        (DVec3::new(0.7, 0.5, -0.5), Vec3::ONE),
    ];
    let Some(on) = render(&s, "near_on") else {
        return;
    };
    s.shadows = false;
    let off = render(&s, "near_off").expect("same adapter");
    // The small cube's shadow: 3 cm beyond its -x face, inside the sheared top face.
    let small = DVec3::new(-0.68, 0.0, 0.04);
    let (a, b) = (on.luma(small), off.luma(small));
    println!("prop shadow {a:.1} vs lit {b:.1}");
    assert!(a < 0.85 * b, "the 10 cm prop casts no shadow");
    // Peter-panning: the ground 8 cm from the big cube's base on the shadow side is already
    // dark, so the shadow joins the cube.
    let contact = DVec3::new(0.12, 0.0, -0.5);
    let (a, b) = (on.luma(contact), off.luma(contact));
    println!("base contact {a:.1} vs lit {b:.1}");
    assert!(a < 0.7 * b, "shadow detached from the cube base");
}

#[test]
fn a_shadow_crossing_cascade_boundaries_has_no_seam() {
    // Seen from 30 m up, the wall's shadow runs from 110 m to 93 m along the view axis and
    // crosses the 96 m split of the default cascades. Inside the shadow the ground is flat and fully shadowed, so a seam would
    // show as a step in luminance along a line through it. The tinted picture is written for
    // inspection (each cascade in its own colour).
    let mut s = far_scene();
    s.cam = DVec3::new(0.0, 30.0, 10.0);
    s.pitch = -0.4;
    s.tint = true;
    if render(&s, "cascades_tint").is_none() {
        return;
    }
    s.tint = false;
    let img = render(&s, "cascades_plain").expect("same adapter");
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    let mut z = -96.0;
    while z < -80.0 {
        let l = img.luma(DVec3::new(-16.0, 0.0, z));
        lo = lo.min(l);
        hi = hi.max(l);
        z += 0.5;
    }
    println!("luminance along the wall shadow: {lo:.1} .. {hi:.1}");
    assert!(hi - lo < 6.0, "seam in the shadow: {lo} .. {hi}");
}

#[test]
fn contact_shadows_darken_the_base_of_a_prop_and_do_nothing_when_off() {
    let mut s = Shot::new(DVec3::new(0.0, 1.2, 2.2), -0.4);
    s.shadows = false;
    // A thin pole with the sun low and behind it.
    s.boxes = vec![(DVec3::new(0.0, 0.5, 0.0), Vec3::new(0.12, 1.0, 0.12))];
    s.sun = Vec3::new(-0.6, -0.45, -0.4).normalize();
    let Some(off) = render(&s, "contact_off") else {
        return;
    };
    s.contact = true;
    let on = render(&s, "contact_on").expect("same adapter");
    // Ground just on the shadow side of the pole's base.
    let p = DVec3::new(-0.15, 0.0, -0.1);
    let (a, b) = (on.luma(p), off.luma(p));
    println!("contact shadow {a:.1} vs off {b:.1}");
    assert!(a < 0.85 * b, "no contact shadow at the base");
    // Far from any caster nothing changes.
    let far = DVec3::new(-3.0, 0.0, -2.0);
    assert_eq!(on.luma(far), off.luma(far));
}
