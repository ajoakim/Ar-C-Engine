//! Culling of shadow casters and scene draws (v1.36, ADR-0149): a frame with `shadow_cull` and
//! `draw_cull` on is the same picture as the frame that draws every caster into every layer
//! and every draw into the view, with fewer draw calls. The reference is the uncovered path (the
//! CPU twin of the culling is `engine_render::instance_visible`, the kernel's own CPU twin).
//! Skips without a hardware adapter. `ARC_INSTANCE_PNG_DIR` writes the pictures.
#![allow(clippy::result_large_err)]

use engine_render_wgpu::WgpuBackend;
use engine_sdk::RenderBackend;
use engine_sdk::prelude::*;
use engine_sdk::{
    Engine, EngineConfig, InstanceBatch, InstanceTransform, Light, LocalShadowSettings, MeshHandle,
    PostSettings, Runtime, ShadowSettings, VertexPosNormalUv, bounding_sphere,
};

const W: u32 = 320;
const H: u32 = 240;

struct Yard {
    shadow: bool,
    draw: bool,
    /// Cached far cascades and light tiles: `(cache_margin, max age)`.
    cache: Option<(f32, u32)>,
    /// Metres the camera moves along x each frame.
    drift: f64,
}

fn cube_mesh() -> (Vec<VertexPosNormalUv>, Vec<u32>) {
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
                p[axis] = sign * 0.5;
                p[u] = a * 0.5;
                p[w] = b * 0.5;
                v.push(VertexPosNormalUv {
                    position: p,
                    normal: n,
                    uv,
                });
            }
            // Winding so the face is counter-clockwise seen from outside.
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
        let (verts, idx) = cube_mesh();
        let mesh: MeshHandle = res.create_lit_mesh("cube", &verts, &idx)?;
        let (center, radius) = bounding_sphere(verts.iter().map(|v| v.position));
        let mat = scene.add_material(Material {
            base_color: [0.9, 0.55, 0.3, 1.0],
            ..Material::default()
        })?;
        let root = scene.frames.root();
        let base = DVec3::new(1.0e6, 0.0, 0.0);
        // A field of cubes far wider than any shadow layer, in two buckets of one mesh.
        let mut batches = Vec::new();
        for b in 0..2 {
            let mut items = Vec::new();
            for i in 0..600 {
                let (x, z) = (
                    (i % 30) as f64 * 6.0 - 90.0,
                    (i / 30) as f64 * 6.0 - 20.0 + b as f64 * 3.0,
                );
                items.push(InstanceTransform {
                    position: WorldPos::new(root, base + DVec3::new(x, 0.5, z))?,
                    rotation: Quat::from_rotation_y(i as f32 * 0.37),
                    scale: Vec3::splat(1.0 + 0.3 * (i % 3) as f32),
                });
            }
            batches.push(InstanceBatch {
                mesh,
                material: mat,
                bound_center: center,
                bound_radius: radius,
                items: items.into(),
                shadow_lods: Vec::new(),
            });
        }
        scene.instances = batches;
        scene.instancing.gpu_cull = true;
        scene.instancing.shadow_cull = self.shadow;
        scene.instancing.draw_cull = self.draw;
        // Ground and a row of walls as ordinary draws with the same mesh.
        for (at, s) in [
            (DVec3::new(0.0, -0.1, 30.0), Vec3::new(300.0, 0.2, 200.0)),
            (DVec3::new(-60.0, 3.0, 20.0), Vec3::new(1.0, 6.0, 40.0)),
            (DVec3::new(70.0, 3.0, 5.0), Vec3::new(1.0, 6.0, 40.0)),
            (DVec3::new(0.0, 3.0, 400.0), Vec3::new(40.0, 6.0, 1.0)),
        ] {
            let mut item =
                RenderItem::new(mesh, WorldPos::new(root, base + at)?).with_material(mat);
            item.scale = s;
            scene.items.push(item);
        }
        scene.light = DirectionalLight {
            direction: Vec3::new(-0.4, -1.0, -0.5).normalize(),
            color: [1.0, 0.97, 0.9],
            intensity: 1.0,
            ambient: [0.2, 0.2, 0.24],
            specular: 0.0,
        };
        scene.lights = vec![Light::Point {
            position: WorldPos::new(root, base + DVec3::new(10.0, 4.0, 10.0))?,
            color: [1.0, 0.7, 0.4],
            intensity: 30.0,
            range: 25.0,
        }];
        scene.shadows = ShadowSettings {
            enabled: true,
            resolution: 1024,
            max_distance: 120.0,
            cache_from: if self.cache.is_some() { 2 } else { 4 },
            cache_margin: self.cache.map_or(0.0, |c| c.0),
            cache_max_age: self.cache.map_or(0, |c| c.1),
            ..ShadowSettings::default()
        };
        scene.local_shadows = LocalShadowSettings {
            enabled: true,
            max_lights: 1,
            cache_max_age: self.cache.map_or(0, |c| c.1),
            ..LocalShadowSettings::default()
        };
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        scene.post = Some(PostSettings::default());
        scene.camera = Camera::new(WorldPos::new(root, base + DVec3::new(0.0, 14.0, 50.0))?);
        scene.camera.orientation = Quat::from_rotation_x(-0.3);
        Ok(())
    }

    fn update(&mut self, _dt: f64, s: &mut SceneState) -> AppControl {
        let p = s.camera.position;
        if let Ok(q) = WorldPos::new(p.frame(), p.local() + DVec3::new(self.drift, 0.0, 0.0)) {
            s.camera.position = q;
        }
        AppControl::Continue
    }
}

struct Shot {
    rgba: Vec<u8>,
    draw_calls: u32,
    triangles: u64,
    passes: Vec<(&'static str, f64)>,
}

fn render(backend: WgpuBackend, shadow: bool, draw: bool) -> Shot {
    render_with(backend, shadow, draw, None, 0.0)
}

fn render_with(
    backend: WgpuBackend,
    shadow: bool,
    draw: bool,
    cache: Option<(f32, u32)>,
    drift: f64,
) -> Shot {
    let mut app = Yard {
        shadow,
        draw,
        cache,
        drift,
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..8 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    // The picture readback waits for every submitted frame, so the count and timestamp readbacks
    // have landed when `timings` collects them (no wall-clock pacing).
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    let t = rt.backend_mut().timings();
    Shot {
        rgba,
        draw_calls: t.draw_calls,
        triangles: t.triangles,
        passes: t
            .gpu
            .map(|g| g.passes.as_slice().to_vec())
            .unwrap_or_default(),
    }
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

fn save(name: &str, rgba: &[u8], (w, h): (u32, u32)) {
    let Ok(dir) = std::env::var("ARC_INSTANCE_PNG_DIR") else {
        return;
    };
    std::fs::create_dir_all(&dir).expect("dir");
    let file =
        std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("header")
        .write_image_data(rgba)
        .expect("data");
}

/// (largest channel difference, share of channels differing by more than 2).
fn diff(a: &[u8], b: &[u8]) -> (u8, f64) {
    assert_eq!(a.len(), b.len());
    let mut max = 0u8;
    let mut bad = 0usize;
    for (x, y) in a.iter().zip(b) {
        let d = x.abs_diff(*y);
        max = max.max(d);
        bad += usize::from(d > 2);
    }
    (max, bad as f64 / a.len() as f64)
}

#[test]
fn culled_shadows_and_draws_leave_the_picture_unchanged() {
    let (Some(b0), Some(b1), Some(b2)) = (backend(), backend(), backend()) else {
        return;
    };
    let off = render(b0, false, false);
    let again = render(b2, false, false);
    println!("off vs off: {:?}", diff(&off.rgba, &again.rgba));
    let on = render(b1, true, true);
    if let (Some(x), Some(y)) = (backend(), backend()) {
        let so = render(x, true, false);
        let dr = render(y, false, true);
        for (what, shot) in [("shadow cull only", &so), ("draw cull only", &dr)] {
            assert_eq!(
                diff(&off.rgba, &shot.rgba),
                (0, 0.0),
                "{what} changed the picture"
            );
        }
    }
    save("shadow_cull_off", &off.rgba, (W, H));
    save("shadow_cull_on", &on.rgba, (W, H));
    let (max, bad) = diff(&off.rgba, &on.rgba);
    println!(
        "off: {} draws {} triangles; on: {} draws {} triangles; max {max} bad {bad}; passes {:?}",
        off.draw_calls, off.triangles, on.draw_calls, on.triangles, on.passes
    );
    assert!(
        off.draw_calls > 0 && off.triangles > 0,
        "the counters count"
    );
    assert!(
        on.draw_calls < off.draw_calls,
        "culling must skip draws ({} against {})",
        on.draw_calls,
        off.draw_calls
    );
    assert_eq!((max, bad), (0, 0.0), "the picture changed");
    assert_eq!(
        diff(&off.rgba, &again.rgba),
        (0, 0.0),
        "two plain renders agree"
    );
    if !on.passes.is_empty() {
        assert!(
            on.passes.iter().any(|(n, _)| *n == "shadow-cull"),
            "the cull is timed: {:?}",
            on.passes
        );
    }
}

/// A cached far cascade and light tile are a saving, not a change: with no margin and a camera that
/// stands still the picture is bit identical and the draw calls fall; with a margin and a camera
/// that moves it stays within a few texels of the picture that draws everything every frame.
#[test]
fn cached_cascades_and_tiles_keep_the_picture() {
    let (Some(b0), Some(b1), Some(b2), Some(b3)) = (backend(), backend(), backend(), backend())
    else {
        return;
    };
    let fresh = render_with(b0, true, true, None, 0.0);
    let kept = render_with(b1, true, true, Some((0.0, 100)), 0.0);
    assert_eq!(
        diff(&fresh.rgba, &kept.rgba),
        (0, 0.0),
        "a cached cascade must draw the same texels"
    );
    assert!(
        kept.draw_calls < fresh.draw_calls,
        "caching must skip draws ({} against {})",
        kept.draw_calls,
        fresh.draw_calls
    );
    let moving = render_with(b2, true, true, None, 0.25);
    let moving_cached = render_with(b3, true, true, Some((0.2, 12)), 0.25);
    save("shadow_cache_fresh", &moving.rgba, (W, H));
    save("shadow_cache_kept", &moving_cached.rgba, (W, H));
    let (max, bad) = diff(&moving.rgba, &moving_cached.rgba);
    println!(
        "moving camera: fresh {} draws, cached {} draws; max {max} bad {bad}",
        moving.draw_calls, moving_cached.draw_calls
    );
    assert!(bad < 0.02, "the cached picture drifted: {bad} of channels");
}
