//! Shadow level of detail (v1.41, ADR-0154): a far shadow cascade draws a bucket's proxy mesh where
//! `ShadowSettings::lod_angle` allows it. The rule's CPU twin is `engine_render::shadow_lod_choice`
//! (unit tests in `engine-render`); this renders the effect: the proxy is a half-size cube, so a
//! cascade that draws it casts a smaller shadow. The camera's own draw never uses a proxy.
//! Skips without a hardware adapter. `ARC_INSTANCE_PNG_DIR` writes the pictures.
#![allow(clippy::result_large_err)]

use engine_render_wgpu::WgpuBackend;
use engine_sdk::RenderBackend;
use engine_sdk::prelude::*;
use engine_sdk::{
    Engine, EngineConfig, InstanceBatch, InstanceTransform, MeshHandle, PostSettings, Runtime,
    ShadowLod, ShadowSettings, VertexPosNormalUv, bounding_sphere,
};

const W: u32 = 320;
const H: u32 = 240;

/// What the yard draws: proxies at all, the cascades' `lod_angle`, the shadow cull.
#[derive(Clone, Copy)]
struct Yard {
    proxies: bool,
    angle: f32,
    shadow_cull: bool,
}

fn cube(half: f32) -> (Vec<VertexPosNormalUv>, Vec<u32>) {
    let mut v = Vec::new();
    let mut ix = Vec::new();
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let mut n = [0.0; 3];
            n[axis] = sign;
            let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
            let base = v.len() as u32;
            for (a, b, uv) in [
                (-1.0, -1.0, [0.0, 1.0]),
                (1.0, -1.0, [1.0, 1.0]),
                (1.0, 1.0, [1.0, 0.0]),
                (-1.0, 1.0, [0.0, 0.0]),
            ] {
                let mut p = [0.0; 3];
                p[axis] = sign * half;
                p[u] = a * half;
                p[w] = b * half;
                v.push(VertexPosNormalUv {
                    position: p,
                    normal: n,
                    uv,
                });
            }
            let flip = (sign > 0.0) != (axis == 1);
            let q: [u32; 6] = if flip {
                [0, 1, 2, 0, 2, 3]
            } else {
                [0, 2, 1, 0, 3, 2]
            };
            ix.extend(q.iter().map(|i| base + i));
        }
    }
    (v, ix)
}

impl App for Yard {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let (verts, idx) = cube(0.5);
        let mesh: MeshHandle = res.create_lit_mesh("cube", &verts, &idx)?;
        let (small_verts, small_idx) = cube(0.2);
        let small = res.create_lit_mesh("small cube", &small_verts, &small_idx)?;
        let (center, radius) = bounding_sphere(verts.iter().map(|v| v.position));
        let mat = scene.add_material(Material {
            base_color: [0.9, 0.55, 0.3, 1.0],
            ..Material::default()
        })?;
        let root = scene.frames.root();
        let base = DVec3::new(1.0e6, 0.0, 0.0);
        // Tall posts in a field: their shadows fall across the ground the far cascades serve.
        let mut items = Vec::new();
        for i in 0..400 {
            let (x, z) = ((i % 20) as f64 * 7.0 - 70.0, (i / 20) as f64 * 7.0 - 40.0);
            items.push(InstanceTransform {
                position: WorldPos::new(root, base + DVec3::new(x, 3.0, z))?,
                rotation: Quat::IDENTITY,
                scale: Vec3::new(1.0, 6.0, 1.0),
            });
        }
        scene.instances = vec![InstanceBatch {
            mesh,
            material: mat,
            bound_center: center,
            bound_radius: radius,
            items,
            // The proxy is 0.3 m smaller on every side before the scale: error 0.3.
            shadow_lods: if self.proxies {
                vec![ShadowLod {
                    mesh: small,
                    error: 0.3,
                }]
            } else {
                Vec::new()
            },
        }];
        scene.instancing.gpu_cull = true;
        scene.instancing.shadow_cull = self.shadow_cull;
        let mut ground = RenderItem::new(
            mesh,
            WorldPos::new(root, base + DVec3::new(0.0, -0.1, 0.0))?,
        )
        .with_material(mat);
        ground.scale = Vec3::new(400.0, 0.2, 400.0);
        scene.items.push(ground);
        scene.light = DirectionalLight {
            direction: Vec3::new(-0.8, -0.35, -0.3).normalize(),
            color: [1.0, 0.97, 0.9],
            intensity: 1.0,
            ambient: [0.2, 0.2, 0.24],
            specular: 0.0,
        };
        scene.shadows = ShadowSettings {
            enabled: true,
            resolution: 1024,
            max_distance: 120.0,
            lod_angle: self.angle,
            ..ShadowSettings::default()
        };
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        scene.post = Some(PostSettings::default());
        scene.camera = Camera::new(WorldPos::new(root, base + DVec3::new(0.0, 14.0, 60.0))?);
        scene.camera.orientation = Quat::from_rotation_x(-0.3);
        Ok(())
    }

    fn update(&mut self, _dt: f64, _s: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

fn render(backend: WgpuBackend, yard: Yard) -> Vec<u8> {
    let mut app = yard;
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..8 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        // Readbacks lag a few frames; pace the frames like a display (see instancing_gpu).
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    rt.backend().read_offscreen_rgba8().expect("readback")
}

fn backend() -> Option<WgpuBackend> {
    match WgpuBackend::new_offscreen(W, H) {
        Ok(b) => {
            println!("adapter: {}", b.adapter_summary());
            if b.capabilities().software
                || b.adapter_summary().to_lowercase().contains("paravirtual")
            {
                println!("SKIP: software or paravirtual adapter");
                return None;
            }
            Some(b)
        }
        Err(e) => {
            println!("SKIP: no adapter ({e})");
            None
        }
    }
}

fn save(name: &str, rgba: &[u8]) {
    let Ok(dir) = std::env::var("ARC_INSTANCE_PNG_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("dir");
    let file =
        std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("header")
        .write_image_data(rgba)
        .expect("data");
}

/// Channels that differ in the rows `rows` of two pictures.
fn differing(a: &[u8], b: &[u8], rows: std::ops::Range<u32>) -> usize {
    let (from, to) = ((rows.start * W * 4) as usize, (rows.end * W * 4) as usize);
    a[from..to]
        .iter()
        .zip(&b[from..to])
        .filter(|(x, y)| x != y)
        .count()
}

#[test]
fn a_far_cascade_draws_the_proxy_only_where_the_angle_allows_it() {
    let yard = |proxies, angle, shadow_cull| Yard {
        proxies,
        angle,
        shadow_cull,
    };
    let mut shots = Vec::new();
    for y in [
        yard(false, 0.0, true),
        // Proxies, but the angle is off: the bucket's own mesh everywhere.
        yard(true, 0.0, true),
        // Proxies, an angle too small for an error of 0.3 m from the nearest cascade that could.
        yard(true, 0.000_1, true),
        // Proxies and an angle that allows them from the second cascade on: culled and plain.
        yard(true, 0.5, true),
        yard(true, 0.5, false),
    ] {
        let Some(b) = backend() else {
            return;
        };
        shots.push(render(b, y));
    }
    let [plain, off, too_small, culled, direct] = &shots[..] else {
        unreachable!("five renders");
    };
    save("shadow_lod_plain", plain);
    save("shadow_lod_on", culled);
    assert_eq!(differing(plain, off, 0..H), 0, "proxies with the angle off");
    assert_eq!(
        differing(plain, too_small, 0..H),
        0,
        "an error larger than the angle allows is not drawn"
    );
    let changed = differing(plain, culled, 0..H);
    assert!(changed > 0, "the proxy's smaller shadows must show");
    assert_eq!(
        differing(culled, direct, 0..H),
        0,
        "the culled (indirect, patched arguments) and the plain draws take the same proxy"
    );
    // The camera's own draw and the nearest cascade never use it: the near ground at the bottom
    // of the picture is unchanged.
    assert_eq!(differing(plain, culled, H - 24..H), 0, "near ground");
}
