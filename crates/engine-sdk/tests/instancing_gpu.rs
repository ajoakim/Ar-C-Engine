//! Instanced drawing on the GPU through the SDK (Phase 24): the instanced path matches the plain
//! per-draw path, the GPU cull matches the CPU cull, 100k instances take one draw, and occlusion
//! culling hides what a wall hides without changing the picture. Skips without an adapter.
//! `ARC_INSTANCE_PNG_DIR` writes the rendered images for inspection.
#![allow(clippy::result_large_err)]

use engine_render_wgpu::WgpuBackend;
use engine_sdk::RenderBackend;
use engine_sdk::prelude::*;
use engine_sdk::{
    Engine, EngineConfig, InstanceBatch, InstanceTransform, MeshHandle, PostSettings, Runtime,
    VertexPosNormalUv, bounding_sphere,
};

const W: u32 = 320;
const H: u32 = 240;
/// Size of the 100k instance picture.
const BIG: (u32, u32) = (960, 540);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// One `RenderItem` per cube.
    Plain,
    /// Instance buckets, CPU cull, direct draws.
    Cpu,
    /// Instance buckets, GPU cull, indirect draws.
    Gpu,
    /// GPU cull plus the depth pyramid.
    Occlusion,
}

#[derive(Clone, Copy)]
enum Layout {
    /// A grid of `n` cubes in front of the camera.
    Field(usize),
    /// A wall with a block of cubes behind it and a few beside it.
    Hidden,
}

struct Cubes {
    mode: Mode,
    layout: Layout,
    hdr: bool,
    /// The camera moves by this much: in `setup` (`late` false) or in the first `update`.
    shift: DVec3,
    late: bool,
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

fn transforms(frames_root: engine_sdk::FrameId, layout: Layout) -> Vec<(Vec3, f32, f32)> {
    let _ = frames_root;
    match layout {
        Layout::Field(n) => {
            let side = (n as f32).sqrt().ceil() as usize;
            (0..n)
                .map(|i| {
                    let (x, z) = ((i % side) as f32, (i / side) as f32);
                    let half = side as f32 * 1.5;
                    let yaw = (i as f32) * 0.37;
                    let scale = 0.6 + 0.4 * ((i * 7 % 5) as f32 / 4.0);
                    (
                        Vec3::new(x * 3.0 - half, 0.0, -z * 3.0 + 40.0 - 6.0),
                        yaw,
                        scale,
                    )
                })
                .collect()
        }
        Layout::Hidden => {
            let mut out = Vec::new();
            // Behind the wall (z from -40 to -90) and in the open beside it.
            for ix in 0..24 {
                for iz in 0..24 {
                    let x = (ix as f32 - 11.5) * 1.6;
                    out.push((
                        Vec3::new(x, 0.5, -40.0 - iz as f32 * 2.2),
                        ix as f32 * 0.5,
                        1.0,
                    ));
                }
            }
            for k in 0..12 {
                out.push((
                    Vec3::new(-30.0 + k as f32 * 5.0, 0.5, -34.0),
                    0.3 * k as f32,
                    1.2,
                ));
            }
            out
        }
    }
}

impl App for Cubes {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let (verts, idx) = cube_mesh();
        let mesh: MeshHandle = res.create_lit_mesh("cube", &verts, &idx)?;
        let (center, radius) = bounding_sphere(verts.iter().map(|v| v.position));
        let mat = scene.add_material(Material {
            base_color: [0.9, 0.55, 0.3, 1.0],
            base_color_texture: None,
            ..Material::default()
        })?;
        let root = scene.frames.root();
        let base = DVec3::new(1.0e6, 0.0, 0.0);
        let tf = transforms(root, self.layout);
        let place = |p: Vec3, yaw: f32, s: f32| -> Result<InstanceTransform, SdkError> {
            Ok(InstanceTransform {
                position: WorldPos::new(
                    root,
                    base + DVec3::new(p.x.into(), p.y.into(), p.z.into()),
                )?,
                rotation: Quat::from_rotation_y(yaw),
                scale: Vec3::splat(s),
            })
        };
        if self.mode == Mode::Plain {
            for &(p, yaw, s) in &tf {
                let t = place(p, yaw, s)?;
                let mut item = RenderItem::new(mesh, t.position).with_material(mat);
                item.rotation = t.rotation;
                item.scale = t.scale;
                scene.items.push(item);
            }
        } else {
            scene.instances.push(InstanceBatch {
                mesh,
                material: mat,
                bound_center: center,
                bound_radius: radius,
                items: tf
                    .iter()
                    .map(|&(p, y, s)| place(p, y, s))
                    .collect::<Result<_, _>>()?,
                shadow_lods: Vec::new(),
            });
            scene.instancing.gpu_cull = matches!(self.mode, Mode::Gpu | Mode::Occlusion);
            scene.instancing.occlusion = self.mode == Mode::Occlusion;
        }
        if matches!(self.layout, Layout::Hidden) {
            // The wall is an ordinary item: a flattened cube.
            let wall_pos = WorldPos::new(root, base + DVec3::new(0.0, 5.0, -25.0))?;
            let mut wall = RenderItem::new(mesh, wall_pos).with_material(mat);
            wall.scale = Vec3::new(24.0, 10.0, 1.0);
            scene.items.push(wall);
        }
        scene.light = DirectionalLight {
            direction: Vec3::new(-0.4, -1.0, -0.5).normalize(),
            color: [1.0, 0.97, 0.9],
            intensity: 1.0,
            ambient: [0.2, 0.2, 0.24],
            specular: 0.0,
        };
        scene.clear_color = [0.45, 0.6, 0.8, 1.0];
        if self.hdr {
            scene.post = Some(PostSettings::default());
        }
        let (eye, pitch) = match self.layout {
            Layout::Field(_) => (DVec3::new(0.0, 12.0, 60.0), -0.25),
            Layout::Hidden => (DVec3::new(0.0, 6.0, 8.0), -0.05),
        };
        let eye = if self.late { eye } else { eye + self.shift };
        scene.camera = Camera::new(WorldPos::new(root, base + eye)?);
        scene.camera.orientation = Quat::from_rotation_x(pitch);
        Ok(())
    }

    fn update(&mut self, _dt: f64, s: &mut SceneState) -> AppControl {
        if self.late && self.shift != DVec3::ZERO {
            if let Ok(p) = s.camera.position.translated(self.shift) {
                s.camera.position = p;
            }
            self.shift = DVec3::ZERO;
        }
        AppControl::Continue
    }
}

struct Shot {
    rgba: Vec<u8>,
    total: u32,
    drawn: u32,
    draws: u32,
    passes: Vec<(&'static str, f64)>,
}

fn render(backend: WgpuBackend, mode: Mode, layout: Layout, hdr: bool, frames: u32) -> Shot {
    let mut app = Cubes {
        mode,
        layout,
        hdr,
        shift: DVec3::ZERO,
        late: false,
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..frames {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    // The picture readback waits for every submitted frame, so the count and timestamp readbacks
    // have landed when `timings` collects them (no wall-clock pacing).
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    let t = rt.backend_mut().timings();
    Shot {
        rgba,
        total: t.instances_total,
        drawn: t.instances_visible,
        draws: t.instance_draws,
        passes: t
            .gpu
            .map(|g| g.passes.as_slice().to_vec())
            .unwrap_or_default(),
    }
}

/// Like `render` with the camera moved by `shift` (a metre of walking and a step to the side, the
/// way a walk moves it): at the start, or after the frames drawn from where it began.
fn render_moved(backend: WgpuBackend, shift: DVec3, late: bool) -> Shot {
    let mut app = Cubes {
        mode: Mode::Gpu,
        layout: Layout::Field(900),
        hdr: false,
        shift,
        late,
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    for _ in 0..8 {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
    }
    let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
    let t = rt.backend_mut().timings();
    Shot {
        rgba,
        total: t.instances_total,
        drawn: t.instances_visible,
        draws: t.instance_draws,
        passes: Vec::new(),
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

fn covered(rgba: &[u8]) -> usize {
    rgba.chunks(4).filter(|p| p[..3] != [115, 153, 204]).count()
}

#[test]
fn instanced_paths_match_the_plain_per_draw_path() {
    let (Some(b0), Some(b1), Some(b2)) = (backend(), backend(), backend()) else {
        return;
    };
    let layout = Layout::Field(900);
    let plain = render(b0, Mode::Plain, layout, false, 6);
    let cpu = render(b1, Mode::Cpu, layout, false, 6);
    let gpu = render(b2, Mode::Gpu, layout, false, 8);
    save("parity_plain", &plain.rgba, (W, H));
    save("parity_cpu", &cpu.rgba, (W, H));
    save("parity_gpu", &gpu.rgba, (W, H));
    assert!(covered(&plain.rgba) > 2000, "the scene shows cubes");
    let (m1, f1) = diff(&plain.rgba, &cpu.rgba);
    let (m2, f2) = diff(&plain.rgba, &gpu.rgba);
    let (m3, f3) = diff(&cpu.rgba, &gpu.rgba);
    println!(
        "plain vs cpu: max {m1} bad {f1}; plain vs gpu: max {m2} bad {f2}; cpu vs gpu: max {m3} bad {f3}"
    );
    for (m, f) in [(m1, f1), (m2, f2), (m3, f3)] {
        assert!(f < 0.002, "images differ in {f} of the channels (max {m})");
    }
    assert_eq!(cpu.total, 900);
    assert_eq!(cpu.draws, 1, "one bucket, one draw");
    assert!(cpu.drawn <= 900);
    assert_eq!(
        gpu.drawn, cpu.drawn,
        "the GPU and CPU culls keep the same instances"
    );
}

/// The models stay on the GPU relative to where the camera first was and the rebase kernel moves
/// them to the camera (ADR-0162): a camera that walked there draws the picture of one that began
/// there (the models differ by the rounding of an f32 translation, 1e-5 m), a million metres from the
/// origin.
#[test]
fn a_camera_that_walked_draws_the_picture_of_one_that_started_there() {
    let (Some(b0), Some(b1)) = (backend(), backend()) else {
        return;
    };
    let shift = DVec3::new(7.3, 0.4, -5.1);
    let fresh = render_moved(b0, shift, false);
    let walked = render_moved(b1, shift, true);
    save("rebase_fresh", &fresh.rgba, (W, H));
    save("rebase_walked", &walked.rgba, (W, H));
    assert!(covered(&fresh.rgba) > 2000, "the scene shows cubes");
    let (m, f) = diff(&fresh.rgba, &walked.rgba);
    println!("fresh vs walked: max {m} bad {f}");
    assert!(f < 0.0005, "images differ in {f} of the channels (max {m})");
    assert_eq!(fresh.drawn, walked.drawn, "the same instances are kept");
}

/// The all-off device (no first instance, no multi-draw, no timestamps) draws the same picture:
/// the slot base travels in the bucket uniform instead of the indirect first instance.
#[test]
fn the_gpu_path_needs_no_optional_feature() {
    let (Ok(b0), Ok(b1), Ok(b2)) = (
        WgpuBackend::new_offscreen_no_optional(W, H),
        WgpuBackend::new_offscreen_no_optional(W, H),
        WgpuBackend::new_offscreen_no_optional(W, H),
    ) else {
        return;
    };
    let layout = Layout::Field(900);
    let plain = render(b0, Mode::Plain, layout, false, 6);
    let gpu = render(b1, Mode::Gpu, layout, false, 8);
    assert!(
        !gpu.passes.iter().any(|_| true),
        "no GPU timestamps on this device"
    );
    let (m, f) = diff(&plain.rgba, &gpu.rgba);
    println!("all-off gpu vs plain: max {m} bad {f}");
    assert!(f < 0.002);
    let off = render(b2, Mode::Occlusion, Layout::Hidden, false, 10);
    assert!(
        off.drawn < 588,
        "occlusion works on the all-off device too: {}",
        off.drawn
    );
}

#[test]
fn a_hundred_thousand_instances_take_one_draw() {
    let Ok(b) = WgpuBackend::new_offscreen(BIG.0, BIG.1) else {
        return;
    };
    let Ok(b_hdr) = WgpuBackend::new_offscreen(BIG.0, BIG.1) else {
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP: software or paravirtual adapter");
        return;
    }
    let shot = render(b, Mode::Gpu, Layout::Field(100_000), false, 12);
    save("instances_100k_gpu", &shot.rgba, BIG);
    let hdr = render(b_hdr, Mode::Gpu, Layout::Field(100_000), true, 12);
    save("instances_100k_gpu_hdr", &hdr.rgba, BIG);
    // The CPU path (flag off) draws the same picture from the same 100k instances.
    let Ok(b_cpu) = WgpuBackend::new_offscreen(BIG.0, BIG.1) else {
        return;
    };
    let cpu = render(b_cpu, Mode::Cpu, Layout::Field(100_000), false, 12);
    save("instances_100k_cpu", &cpu.rgba, BIG);
    let (m, f) = diff(&shot.rgba, &cpu.rgba);
    println!(
        "100k gpu vs cpu: max {m} bad {f}; drawn {} vs {}",
        shot.drawn, cpu.drawn
    );
    assert!(
        f < 0.002,
        "GPU and CPU paths differ in {f} of the channels (max {m})"
    );
    assert_eq!(shot.drawn, cpu.drawn);
    assert_eq!(hdr.draws, 1);
    assert!(covered(&hdr.rgba) > 5000);
    println!(
        "100k: total {} drawn {} draws {} passes {:?}",
        shot.total, shot.drawn, shot.draws, shot.passes
    );
    assert_eq!(shot.total, 100_000);
    assert_eq!(shot.draws, 1);
    assert!(
        shot.drawn > 0 && shot.drawn < 100_000,
        "the cull culls some"
    );
    assert!(covered(&shot.rgba) > 5000);
}

#[test]
fn occlusion_hides_what_the_wall_hides_without_changing_the_picture() {
    let (Some(b0), Some(b1)) = (backend(), backend()) else {
        return;
    };
    let off = render(b0, Mode::Gpu, Layout::Hidden, false, 10);
    let on = render(b1, Mode::Occlusion, Layout::Hidden, false, 10);
    save("hzb_off", &off.rgba, (W, H));
    save("hzb_on", &on.rgba, (W, H));
    let (m, f) = diff(&off.rgba, &on.rgba);
    println!(
        "hzb: off drawn {} on drawn {} ({} draws); max diff {m}, bad {f}",
        off.drawn, on.drawn, on.draws
    );
    assert!(
        f < 0.0005,
        "occlusion culling changed the picture ({f}, max {m})"
    );
    assert!(
        on.drawn < off.drawn,
        "the wall hides instances: {} vs {}",
        on.drawn,
        off.drawn
    );
    assert_eq!(on.draws, 2, "phase 1 and phase 2 draw the one bucket each");
}

/// DRAW-05: the overlay snapshot lists the GPU time of the cull, the depth pyramid and the draw
/// next to the instance counters; with `ARC_INSTANCE_PNG_DIR` the overlay is drawn over the
/// 100k-instance scene and saved.
#[cfg(feature = "egui-overlay")]
#[test]
fn the_overlay_shows_cull_pyramid_and_draw_times() {
    use engine_sdk::{OverlayHost, gpu_report};

    struct Shown {
        cubes: Cubes,
        report: Option<engine_sdk::DiagnosticsSnapshot>,
    }
    impl App for Shown {
        fn setup(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
            self.cubes.setup(r, s)
        }
        fn update(&mut self, _dt: f64, s: &mut SceneState) -> AppControl {
            self.report = Some(gpu_report(&s.caps, &s.timings.backend));
            AppControl::Continue
        }
        fn overlay_frame(&mut self) -> Option<engine_sdk::DiagnosticsSnapshot> {
            self.report.clone()
        }
    }
    let Ok(backend) = WgpuBackend::new_offscreen(BIG.0, BIG.1) else {
        return;
    };
    if backend.capabilities().software
        || backend
            .adapter_summary()
            .to_lowercase()
            .contains("paravirtual")
    {
        return;
    }
    let mut app = Shown {
        cubes: Cubes {
            mode: Mode::Occlusion,
            layout: Layout::Field(100_000),
            hdr: false,
            shift: DVec3::ZERO,
            late: false,
        },
        report: None,
    };
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend).expect("runtime");
    rt.setup(&mut app).expect("setup");
    let mut host = OverlayHost::default();
    for _ in 0..40 {
        rt.frame_with(&mut app, 1.0 / 60.0, |b, a| {
            host.stage(b, a, 1.0, 1.0 / 60.0)
        })
        .expect("frame");
    }
    let snap = app.report.clone().expect("snapshot");
    let names: Vec<&str> = snap.pass_ms.iter().map(|(n, _)| n.as_str()).collect();
    println!("overlay rows: {:?} gauges {:?}", snap.pass_ms, snap.gauges);
    if snap.pass_clock == engine_sdk::PassClock::Gpu {
        for want in ["instance-cull", "depth-pyramid", "instance-draw"] {
            assert!(names.contains(&want), "overlay lacks {want}: {names:?}");
        }
        assert!(snap.pass_ms.iter().all(|(_, ms)| *ms >= 0.0));
    }
    if let Ok(dir) = std::env::var("ARC_INSTANCE_PNG_DIR") {
        let rgba = rt.backend().read_offscreen_rgba8().expect("readback");
        save("instances_overlay", &rgba, BIG);
        let _ = dir;
    }
}
