//! Frame baseline (Phase 22 plan 22-01): bit-exact hashes of reference views through every pass
//! family, captured BEFORE the render graph migration and re-checked after each pass moves.
//!
//! The graph migration only reorders and names passes, so on one machine and adapter the RGBA8
//! readback must stay identical; a changed hash is a regression to explain, never to regenerate.
//! Hashes are per machine (hardware adapter; WARP crashes on the HDR pipeline). Ray tracing views
//! need `--features raytracing` and a ray-query adapter, else they print SKIP.
//!
//! - `ARC_UPDATE_GOLDENS=1`: write `tests/golden/<os>/frame_baseline_hashes.txt`.
//! - `ARC_REQUIRE_GOLDENS=1`: a missing hash file fails instead of skipping.
//! - `ARC_BASELINE_DIR=<dir>`: also write every view as a PNG there.
//! - `ARC_REQUIRE_ADAPTER=1`: no adapter fails instead of skipping.

use std::path::{Path, PathBuf};

#[cfg(feature = "raytracing")]
use engine_render::RayTracingSettings;
use engine_render::{
    AtmosphereSettings, AutoExposure, BufferDesc, BufferUsage, CloudSettings, CullBound, CullFrame,
    DirectionalLight, DistanceFog, DrawCommand, FramePacket, Mat3, Mat4, MeshHandle, PassPacket,
    PipelineDesc, PostSettings, RenderBackend, ShaderId, TextureId, VertexLayout,
    VertexPosNormalUvMorphColor, encode_indices, encode_lit_morph_color_vertices,
};
use engine_render_wgpu::WgpuBackend;

const W: u32 = 128;
const H: u32 = 96;
const R_M: f32 = 6_371_000.0;

fn env_flag(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn proj() -> Mat4 {
    glam::camera::rh::proj::directx::perspective_infinite_reverse(
        60f32.to_radians(),
        W as f32 / H as f32,
        1.0,
    )
}

fn vertex(position: [f32; 3], normal: [f32; 3]) -> VertexPosNormalUvMorphColor {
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
            verts.push(vertex((n * R_M).into(), n.into()));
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

#[cfg(feature = "raytracing")]
fn plate(b: &mut WgpuBackend, centre: glam::Vec3, half: f32) -> DrawCommand {
    let v = |x: f32, y: f32| vertex([x, y, 0.0], [0.0, 0.0, 1.0]);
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

fn post(centre: glam::Vec3, sun_to: glam::Vec3) -> PostSettings {
    let mut a = AtmosphereSettings::earth_like();
    a.sun_direction = sun_to.normalize().into();
    a.planet_center = centre.into();
    PostSettings {
        exposure_ev: 0.0,
        bloom_strength: 0.04,
        stars: 0.0,
        inv_view_proj: proj().inverse(),
        z_near: 1.0,
        atmosphere: Some(a),
        ..PostSettings::default()
    }
}

/// One view: a name and a closure that renders it on a fresh-or-shared backend.
type View = (&'static str, fn(&mut WgpuBackend) -> Vec<u8>);

fn shot(b: &mut WgpuBackend, pk: &FramePacket, p: Option<&PostSettings>) -> Vec<u8> {
    b.set_post(p);
    b.submit(pk).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

fn orbit() -> (glam::Vec3, glam::Vec3) {
    (
        glam::Vec3::new(0.0, 0.0, -2.0 * R_M),
        glam::Vec3::new(1.0, 0.0, 1.0).normalize(),
    )
}

fn view_ldr(b: &mut WgpuBackend) -> Vec<u8> {
    let (c, s) = orbit();
    let pk = packet(vec![sphere(b, c)], s);
    shot(b, &pk, None)
}

fn view_plain_bloom(b: &mut WgpuBackend) -> Vec<u8> {
    let (c, s) = orbit();
    let pk = packet(vec![sphere(b, c)], s);
    let mut p = post(c, s);
    p.atmosphere = None;
    p.bloom_strength = 0.2;
    p.stars = 1.0;
    shot(b, &pk, Some(&p))
}

fn view_atmo_orbit(b: &mut WgpuBackend) -> Vec<u8> {
    let (c, s) = orbit();
    let pk = packet(vec![sphere(b, c)], s);
    shot(b, &pk, Some(&post(c, s)))
}

fn view_atmo_no_bloom(b: &mut WgpuBackend) -> Vec<u8> {
    let (c, s) = orbit();
    let pk = packet(vec![sphere(b, c)], s);
    let mut p = post(c, s);
    p.bloom_strength = 0.0;
    shot(b, &pk, Some(&p))
}

fn view_atmo_clouds(b: &mut WgpuBackend) -> Vec<u8> {
    let (c, s) = orbit();
    let pk = packet(vec![sphere(b, c)], s);
    let mut p = post(c, s);
    if let Some(a) = &mut p.atmosphere {
        a.clouds = Some(CloudSettings::earth_like());
    }
    shot(b, &pk, Some(&p))
}

fn view_atmo_auto_exposure(b: &mut WgpuBackend) -> Vec<u8> {
    let (c, s) = orbit();
    let pk = packet(vec![sphere(b, c)], s);
    let mut p = post(c, s);
    p.auto_exposure = Some(AutoExposure::earth_like());
    // Exposure adapts over frames: render a few and keep the last.
    let mut last = Vec::new();
    for _ in 0..4 {
        last = shot(b, &pk, Some(&p));
    }
    last
}

fn view_glare(b: &mut WgpuBackend) -> Vec<u8> {
    let centre = glam::Vec3::new(0.0, -R_M - 2.0, 0.0);
    let el = 3.0_f32.to_radians();
    let sun = glam::Vec3::new(0.0, el.sin(), -el.cos());
    let pk = packet(vec![], sun);
    let mut p = post(centre, sun);
    p.sun_glare = 1.0;
    shot(b, &pk, Some(&p))
}

/// A longitude sector of the planet sphere as its own indexed mesh (a cullable cell).
fn sector(b: &mut WgpuBackend, centre: glam::Vec3, k: u32, n: u32) -> DrawCommand {
    let (nu, nv) = (12u32, 24u32);
    let mut verts = Vec::new();
    for j in 0..=nv {
        let th = std::f32::consts::PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = std::f32::consts::TAU * (k as f32 + i as f32 / nu as f32) / n as f32;
            let nrm = glam::Vec3::new(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            verts.push(vertex((nrm * R_M).into(), nrm.into()));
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

/// In-frame GPU culling: 8 cells with conservative cone bounds, horizon test on, no frustum.
/// Skips (returns the plain view hash input) when the adapter cannot cull.
fn view_gpu_cull(b: &mut WgpuBackend) -> Vec<u8> {
    let (c, s) = orbit();
    let n = 8u32;
    let draws: Vec<DrawCommand> = (0..n).map(|k| sector(b, c, k, n)).collect();
    let bounds: Vec<CullBound> = (0..n)
        .map(|k| {
            let ph = std::f32::consts::TAU * (k as f32 + 0.5) / n as f32;
            let half = 1.7f32;
            CullBound {
                dir: [ph.cos(), 0.0, ph.sin()],
                cos_delta: half.cos(),
                sin_delta: half.sin(),
                mid_radius: R_M,
                max_radius: R_M,
                bound_radius: 1.2 * R_M,
            }
        })
        .collect();
    let frame = CullFrame {
        planes: None,
        eye: [0.0, 0.0, 2.0 * R_M],
        eye_radius: 2.0 * R_M,
        occluder_radius: R_M,
    };
    let pk = packet(draws, s);
    b.set_cull(Some(&frame), &bounds);
    let out = shot(b, &pk, Some(&post(c, s)));
    b.set_cull(None, &[]);
    out
}

fn views() -> Vec<View> {
    vec![
        ("ldr_sphere", view_ldr),
        ("post_plain_bloom_stars", view_plain_bloom),
        ("atmo_orbit", view_atmo_orbit),
        ("atmo_no_bloom", view_atmo_no_bloom),
        ("atmo_clouds", view_atmo_clouds),
        ("atmo_auto_exposure", view_atmo_auto_exposure),
        ("atmo_glare", view_glare),
        ("atmo_gpu_cull", view_gpu_cull),
    ]
}

#[cfg(feature = "raytracing")]
fn rt_views(out: &mut Vec<(String, Vec<u8>, Vec<u8>)>) {
    let mut b = match WgpuBackend::new_offscreen_ray_tracing(W, H) {
        Ok(b) => b,
        Err(e) => {
            println!("SKIP rt views: {e}");
            return;
        }
    };
    let (centre, sun_to) = (
        glam::Vec3::new(0.0, 0.0, -2.0 * R_M),
        glam::Vec3::new(1.0, 0.0, 1.0).normalize(),
    );
    let ground = sphere(&mut b, centre);
    let roof = plate(&mut b, glam::Vec3::new(3.0e6, 0.0, -R_M + 3.0e5), 3.0e6);
    let pk = packet(vec![ground, roof], sun_to);
    for (name, denoise) in [("rt_shadow", false), ("rt_shadow_denoise", true)] {
        let mut p = post(centre, sun_to);
        p.bloom_strength = 0.0;
        p.ray_tracing = Some(RayTracingSettings {
            shadows: true,
            ambient_occlusion: denoise,
            reflections: false,
            denoise,
            ..RayTracingSettings::all()
        });
        let a: Vec<Vec<u8>> = (0..2)
            .map(|_| (0..3).fold(Vec::new(), |_, _| shot(&mut b, &pk, Some(&p))))
            .collect();
        out.push((name.to_owned(), a[0].clone(), a[1].clone()));
    }
    // Denoise on x3, off x1, on x1: guards the history invalidate path.
    let toggle = |b: &mut WgpuBackend| {
        let mut p = post(centre, sun_to);
        p.bloom_strength = 0.0;
        let mut rt = RayTracingSettings {
            shadows: true,
            ambient_occlusion: true,
            reflections: false,
            denoise: true,
            ..RayTracingSettings::all()
        };
        let mut last = Vec::new();
        for on in [true, true, true, false, true] {
            rt.denoise = on;
            p.ray_tracing = Some(rt);
            last = shot(b, &pk, Some(&p));
        }
        last
    };
    out.push((
        "rt_denoise_toggle".to_owned(),
        toggle(&mut b),
        toggle(&mut b),
    ));
}

fn write_png(path: &Path, rgba: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    let file = std::fs::File::create(path).expect("png file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("header")
        .write_image_data(rgba)
        .expect("data");
}

fn hash_file() -> PathBuf {
    let os = if cfg!(windows) { "windows" } else { "linux" };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(os)
        .join("frame_baseline_hashes.txt")
}

#[test]
fn frame_baseline_hashes_are_unchanged() {
    let mut b = match WgpuBackend::new_offscreen(W, H) {
        Ok(b) => b,
        Err(e) => {
            assert!(!env_flag("ARC_REQUIRE_ADAPTER"), "no adapter: {e}");
            println!("SKIP frame_baseline: no adapter: {e}");
            return;
        }
    };
    println!("adapter: {}", b.adapter_summary());
    if b.capabilities().software {
        println!("SKIP frame_baseline: software adapter");
        return;
    }
    // (name, first render, second render): the second proves the view is deterministic.
    let mut results: Vec<(String, Vec<u8>, Vec<u8>)> = views()
        .into_iter()
        .map(|(n, f)| (n.to_owned(), f(&mut b), f(&mut b)))
        .collect();
    drop(b);
    #[cfg(feature = "raytracing")]
    rt_views(&mut results);
    let dir = std::env::var("ARC_BASELINE_DIR").ok().map(PathBuf::from);
    let mut lines = Vec::new();
    for (name, first, second) in &mut results {
        assert_eq!(fnv(first), fnv(second), "{name} is not deterministic");
        assert!(
            first.chunks(4).any(|p| p[..3] != [0, 0, 0]),
            "{name} rendered black"
        );
        if let Some(d) = &dir {
            write_png(&d.join(format!("{name}.png")), first);
        }
        lines.push(format!("{name} {:016x}", fnv(first)));
    }
    let text = lines.join("\n") + "\n";
    let path = hash_file();
    if env_flag("ARC_UPDATE_GOLDENS") {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(&path, &text).expect("write hashes");
        println!("wrote {}", path.display());
        return;
    }
    let Ok(golden) = std::fs::read_to_string(&path) else {
        assert!(
            !env_flag("ARC_REQUIRE_GOLDENS"),
            "no hashes at {}",
            path.display()
        );
        println!("SKIP no hashes at {}", path.display());
        return;
    };
    // Compare only the views this run produced (RT views exist with the feature and adapter).
    for line in text.lines() {
        let name = line.split(' ').next().unwrap_or("");
        let want = golden.lines().find(|l| l.starts_with(&format!("{name} ")));
        assert_eq!(Some(line), want, "view {name} changed against the baseline");
    }
}
