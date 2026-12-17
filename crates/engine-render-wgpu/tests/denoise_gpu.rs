//! Ray-traced visibility denoiser (plan 16-04c) on the plate-over-sphere scene of `rt_gpu.rs`.
//!
//! Skips cleanly unless the build has the `raytracing` feature and a hardware adapter reports ray
//! query (`cargo test -p engine-render-wgpu --features raytracing --test denoise_gpu -- --nocapture`).

use engine_render::{
    AtmosphereSettings, BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand,
    FramePacket, Mat3, Mat4, MeshHandle, PassPacket, PipelineDesc, PostSettings,
    RayTracingSettings, RenderBackend, ShaderId, TextureId, VertexLayout,
    VertexPosNormalUvMorphColor, encode_indices, encode_lit_morph_color_vertices,
};
use engine_render_wgpu::WgpuBackend;

const W: usize = 256;
const H: usize = 256;
const R_M: f32 = 6_371_000.0;

fn proj() -> Mat4 {
    glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60f32.to_radians(),
        W as f32 / H as f32,
        1.0,
    )
}

/// Sand-coloured land vertex (selector 0 = land; colour layout lit by the deferred step).
fn colour_vertex(position: [f32; 3], normal: [f32; 3]) -> VertexPosNormalUvMorphColor {
    let c = [200, 160, 100, 0];
    VertexPosNormalUvMorphColor {
        position,
        normal,
        morph_position: position,
        color_a: c,
        color_b: c,
        morph_color_a: c,
        morph_color_b: c,
        ..Default::default()
    }
}

fn lit_draw(
    b: &mut WgpuBackend,
    verts: &[VertexPosNormalUvMorphColor],
    idx: &[u32],
    model: Mat4,
) -> DrawCommand {
    let pipe = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUvMorphColor,
        })
        .expect("pipeline");
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_morph_color_vertices(verts),
        )
        .expect("vb");
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(idx),
        )
        .expect("ib");
    DrawCommand {
        blend: false,
        pipeline: pipe,
        mesh: MeshHandle::new(VertexLayout::PosNormalUvMorphColor, vb, verts.len() as u32)
            .with_indices(ib, idx.len() as u32),
        mvp: proj() * model,
        model,
        normal: Mat3::IDENTITY,
        base_color: [1.0; 4],
        texture: None,
        morph: 0.0,
    }
}

fn sphere(b: &mut WgpuBackend, centre: glam::Vec3) -> DrawCommand {
    let (nu, nv) = (96u32, 48u32);
    let mut verts = Vec::new();
    for j in 0..=nv {
        let th = std::f32::consts::PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = std::f32::consts::TAU * i as f32 / nu as f32;
            let n = glam::Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            verts.push(colour_vertex((n * R_M).into(), n.into()));
        }
    }
    let mut idx = Vec::new();
    for j in 0..nv {
        for i in 0..nu {
            let a = j * (nu + 1) + i;
            let c = a + nu + 1;
            idx.extend_from_slice(&[a, a + 1, c, a + 1, c + 1, c]);
        }
    }
    lit_draw(b, &verts, &idx, Mat4::from_translation(centre))
}

/// A square plate in the local x-y plane, `half` metres from its centre to an edge.
fn plate(b: &mut WgpuBackend, centre: glam::Vec3, half: f32) -> DrawCommand {
    let v = |x: f32, y: f32| colour_vertex([x, y, 0.0], [0.0, 0.0, 1.0]);
    let verts = [
        v(-half, -half),
        v(half, -half),
        v(half, half),
        v(-half, half),
    ];
    lit_draw(
        b,
        &verts,
        &[0, 1, 2, 0, 2, 3],
        Mat4::from_translation(centre),
    )
}

// `..Default::default()` keeps this building when 16-04d adds fields to FramePacket.
#[allow(clippy::needless_update)]
fn packet(draws: Vec<DrawCommand>, sun_to: glam::Vec3) -> FramePacket {
    FramePacket {
        frame_index: 0,
        light: DirectionalLight {
            direction: -sun_to,
            color: [1.0; 3],
            intensity: 1.0,
            ambient: [0.0; 3],
            specular: 0.0,
        },
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".to_string(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws,
        }],
        ..Default::default()
    }
}

fn post(centre: glam::Vec3, sun_to: glam::Vec3, rt: Option<RayTracingSettings>) -> PostSettings {
    let mut a = AtmosphereSettings::earth_like();
    a.sun_direction = sun_to.normalize().into();
    a.planet_center = centre.into();
    PostSettings {
        exposure_ev: 0.0,
        bloom_strength: 0.0,
        stars: 0.0,
        inv_view_proj: proj().inverse(),
        z_near: 1.0,
        atmosphere: Some(a),
        ray_tracing: rt,
        ..PostSettings::default()
    }
}

fn rt(denoise: bool, frame: u32) -> RayTracingSettings {
    RayTracingSettings {
        shadows: true,
        ambient_occlusion: false,
        reflections: false,
        shadow_samples: 1,
        frame,
        denoise,
        ..RayTracingSettings::all()
    }
}

struct Scene {
    b: WgpuBackend,
    pk: FramePacket,
    centre: glam::Vec3,
    sun_to: glam::Vec3,
}

impl Scene {
    fn new() -> Option<Self> {
        let mut b = match WgpuBackend::new_offscreen_ray_tracing(W as u32, H as u32) {
            Ok(b) => b,
            Err(e) => {
                println!("skipped: {e}");
                return None;
            }
        };
        println!("adapter: {}", b.adapter_summary());
        let centre = glam::Vec3::new(0.0, 0.0, -2.0 * R_M);
        let sun_to = glam::Vec3::new(1.0, 0.0, 1.0).normalize();
        let ground = sphere(&mut b, centre);
        let roof = plate(&mut b, glam::Vec3::new(3.0e6, 0.0, -R_M + 3.0e5), 3.0e6);
        let pk = packet(vec![ground, roof], sun_to);
        Some(Self {
            b,
            pk,
            centre,
            sun_to,
        })
    }

    fn shot(&mut self, rt: RayTracingSettings, reset: bool) -> Vec<u8> {
        let mut p = post(self.centre, self.sun_to, Some(rt));
        p.history_reset = reset;
        self.b.set_post(Some(&p));
        self.b.submit(&self.pk).expect("submit");
        self.b.read_offscreen_rgba8().expect("readback")
    }
}

fn luma(buf: &[u8], i: usize) -> f32 {
    let i = i * 4;
    0.2126 * f32::from(buf[i]) + 0.7152 * f32::from(buf[i + 1]) + 0.0722 * f32::from(buf[i + 2])
}

/// Per-pixel luma over frames `warm..warm + n` of a static camera.
fn series(s: &mut Scene, denoise: bool, warm: u32, n: u32) -> Vec<Vec<f32>> {
    let mut out = Vec::new();
    for f in 0..warm + n {
        let img = s.shot(rt(denoise, f), false);
        if f >= warm {
            out.push((0..W * H).map(|i| luma(&img, i)).collect());
        }
    }
    out
}

fn std_dev(frames: &[Vec<f32>], i: usize) -> f32 {
    let n = frames.len() as f32;
    let m = frames.iter().map(|f| f[i]).sum::<f32>() / n;
    (frames.iter().map(|f| (f[i] - m).powi(2)).sum::<f32>() / n).sqrt()
}

#[test]
fn denoise_cuts_temporal_variance_of_the_shadow_penumbra_at_least_in_half() {
    let Some(mut s) = Scene::new() else { return };
    let off = series(&mut s, false, 8, 30);
    let on = series(&mut s, true, 8, 30);
    // Penumbra: the pixels that flicker without the denoiser.
    let noisy: Vec<usize> = (0..W * H).filter(|&i| std_dev(&off, i) > 2.0).collect();
    let mean = |v: &[Vec<f32>], idx: &[usize]| {
        idx.iter().map(|&i| std_dev(v, i)).sum::<f32>() / idx.len() as f32
    };
    let (s_off, s_on) = (mean(&off, &noisy), mean(&on, &noisy));
    let avg = |v: &[Vec<f32>]| v.iter().flatten().sum::<f32>() / (v.len() * W * H) as f32;
    let (m_off, m_on) = (avg(&off), avg(&on));
    println!(
        "penumbra pixels {} temporal std off {s_off:.3} on {s_on:.3} (factor {:.2}); mean luma off {m_off:.2} on {m_on:.2}",
        noisy.len(),
        s_on / s_off
    );
    assert!(noisy.len() >= 10, "scene has a flickering penumbra");
    assert!(s_on <= 0.5 * s_off, "std on {s_on} off {s_off}");
    assert!((m_on - m_off).abs() <= 2.0, "mean luma {m_on} vs {m_off}");
}

#[test]
fn history_reset_gives_a_single_frame_result() {
    let Some(mut a) = Scene::new() else { return };
    let Some(mut b) = Scene::new() else { return };
    for f in 0..12 {
        a.shot(rt(true, f), false);
    }
    let kept = a.shot(rt(true, 12), false);
    let reset = a.shot(rt(true, 12), true);
    let fresh = b.shot(rt(true, 12), false);
    assert_eq!(reset, fresh, "reset equals a first frame");
    assert_ne!(kept, fresh, "without reset the history is used");
}

#[test]
fn without_the_token_the_render_is_reproducible_and_differs_from_denoised() {
    let Some(mut s) = Scene::new() else { return };
    let a = s.shot(rt(false, 3), false);
    let b = s.shot(rt(false, 3), false);
    assert_eq!(a, b, "denoise off is deterministic");
    let c = s.shot(rt(true, 3), false);
    assert_ne!(a, c, "denoise changes the image");
}

/// Camera slide: the scene moves by `-offset` (camera-relative) while `camera_motion_m` reports the
/// step, as the runtime does. With 16 samples the single-frame result is nearly noise free, so a
/// ghost trail (history lagging the moving shadow) shows as pixels where the accumulated image
/// differs from the same frame rendered with a history reset.
fn ghost_pixels(report_motion: bool) -> usize {
    let Some(mut s) = Scene::new() else { return 0 };
    let base: Vec<_> = s.pk.passes[0].draws.clone();
    let step = 60_000.0_f32; // 60 km per frame, about 2 pixels
    let mut worst = 0;
    for k in 0..30u32 {
        let off = glam::Vec3::new(step * k as f32, 0.0, 0.0);
        let t = glam::Mat4::from_translation(-off);
        for (d, b) in s.pk.passes[0].draws.iter_mut().zip(&base) {
            d.model = t * b.model;
            d.mvp = proj() * d.model;
        }
        let r = RayTracingSettings {
            shadow_samples: 16,
            ..rt(true, k)
        };
        let mut p = post(s.centre - off, s.sun_to, Some(r));
        if k > 0 && report_motion {
            p.camera_motion_m = [step, 0.0, 0.0];
        }
        s.b.set_post(Some(&p));
        s.b.submit(&s.pk).expect("submit");
        let acc = s.b.read_offscreen_rgba8().expect("readback");
        p.history_reset = true;
        s.b.set_post(Some(&p));
        s.b.submit(&s.pk).expect("submit");
        let fresh = s.b.read_offscreen_rgba8().expect("readback");
        if k >= 10 {
            let n = (0..W * H)
                .filter(|&i| (luma(&acc, i) - luma(&fresh, i)).abs() > 8.0)
                .count();
            worst = worst.max(n);
        }
    }
    worst
}

#[test]
fn a_moving_camera_leaves_no_ghost_trail() {
    // Without ray tracing there is no scene to denoise; `ghost_pixels` would return 0 for both runs.
    if !cfg!(feature = "raytracing") {
        return;
    }
    let with = ghost_pixels(true);
    let without = ghost_pixels(false);
    println!(
        "pixels where history differs from a fresh frame by >8: with motion {with}, motion ignored {without}"
    );
    assert!(with <= 60, "ghosting with correct motion: {with}");
    assert!(
        without > 2 * with.max(5),
        "the test detects ghosting: {without} vs {with}"
    );
}
