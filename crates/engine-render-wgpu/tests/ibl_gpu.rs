//! The lit shader's image-based lighting against its CPU twin (`engine_render::Environment`,
//! `pbr_shade_ibl`; Phase 85, ADR-0101). A quad facing +z is lit by the environment alone; its
//! pixels must equal the reference within 3 levels of 255 after sRGB encoding on any adapter
//! (hardware or software). Controls: the same frame without the environment differs, and a plain
//! texture takes only the diffuse term.

mod support;

use std::sync::Arc;

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, Environment, FramePacket,
    IblFrame, IblSettings, LightingFrame, Mat3, Mat4, MeshHandle, PassPacket, PbrMap,
    PbrMaterialDesc, PbrSurface, PipelineDesc, RenderBackend, ShaderId, SkyGradient, TextureDesc,
    TextureId, VertexLayout, VertexPosNormalUv, encode_indices, encode_lit_vertices, pbr_shade_ibl,
};
use engine_render_wgpu::WgpuBackend;
use glam::Vec3;

const N: u32 = 64;
const INTENSITY: f32 = 0.8;

fn encode_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn decode_srgb(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn quad(b: &mut WgpuBackend) -> MeshHandle {
    let v = |x: f32, y: f32| VertexPosNormalUv {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        uv: [(x + 1.0) * 0.5, (1.0 - y) * 0.5],
    };
    let verts = [v(-1.0, -1.0), v(1.0, -1.0), v(1.0, 1.0), v(-1.0, 1.0)];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&verts),
        )
        .unwrap();
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(&[0, 1, 2, 0, 2, 3]),
        )
        .unwrap();
    MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6)
}

fn sky() -> Arc<Environment> {
    let s = SkyGradient {
        zenith: Vec3::new(0.2, 0.4, 0.9),
        horizon: Vec3::new(0.8, 0.85, 0.9),
        ground: Vec3::new(0.2, 0.17, 0.12),
        sun_dir: Vec3::new(0.5, 0.3, 0.8).normalize(),
        sun: Vec3::new(3.0, 2.6, 2.0),
        sun_sharpness: 20.0,
    };
    Arc::new(Environment::from_radiance(&|d| s.radiance(d)).unwrap())
}

/// A sun that adds nothing, so the environment is the only light.
const DARK_SUN: DirectionalLight = DirectionalLight {
    direction: Vec3::new(0.0, 0.0, -1.0),
    color: [0.0, 0.0, 0.0],
    intensity: 0.0,
    ambient: [0.0, 0.0, 0.0],
    specular: 0.0,
};

fn packet(pipeline: engine_render::PipelineId, mesh: MeshHandle, tex: TextureId) -> FramePacket {
    FramePacket {
        frame_index: 0,
        light: DARK_SUN,
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".into(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws: vec![DrawCommand {
                blend: false,
                pipeline,
                mesh,
                mvp: Mat4::IDENTITY,
                model: Mat4::IDENTITY,
                normal: Mat3::IDENTITY,
                base_color: [1.0; 4],
                texture: Some(tex),
                morph: 0.0,
            }],
        }],
        ..Default::default()
    }
}

fn frame_of(env: &Arc<Environment>) -> LightingFrame {
    LightingFrame {
        ibl: Some(
            IblFrame::of(
                env,
                &IblSettings {
                    enabled: true,
                    intensity: INTENSITY,
                },
            )
            .unwrap(),
        ),
        ..Default::default()
    }
}

const PIXELS: [(u32, u32); 7] = [
    (8, 8),
    (20, 18),
    (32, 32),
    (44, 44),
    (52, 36),
    (10, 54),
    (40, 30),
];

fn view_at(px: u32, py: u32) -> Vec3 {
    let x = (px as f32 + 0.5) / N as f32 * 2.0 - 1.0;
    let y = 1.0 - (py as f32 + 0.5) / N as f32 * 2.0;
    -Vec3::new(x, y, 0.5).normalize()
}

fn constant(rgba: [u8; 4], size: u32) -> Vec<u8> {
    rgba.iter()
        .copied()
        .cycle()
        .take((size * size * 4) as usize)
        .collect()
}

struct Case {
    base: [u8; 4],
    roughness: f32,
    metallic: f32,
    clearcoat: f32,
    clearcoat_roughness: f32,
    normal: Option<[u8; 4]>,
    emissive: [f32; 3],
}

/// Render `case` with the environment and return the worst channel difference against the twin.
fn run(case: &Case) -> Option<f32> {
    let mut b = support::any_or_skip(N, N, "ibl_gpu")?;
    let mesh = quad(&mut b);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let base = constant(case.base, 8);
    let normal = case.normal.map(|t| constant(t, 8));
    fn map(d: &[u8]) -> PbrMap<'_> {
        PbrMap {
            width: 8,
            height: 8,
            rgba8: d,
        }
    }
    let desc = PbrMaterialDesc {
        alpha_cutoff: 0.0,
        parallax: 0.0,
        sway: 0.0,
        anti_tile: 0.0,
        detail: 0.0,
        detail_metres: [1.0, 1.0],
        casts_shadow: true,
        label: "ibl-test",
        base: map(&base),
        normal: normal.as_deref().map(map),
        orm: None,
        roughness: case.roughness,
        metallic: case.metallic,
        clearcoat: case.clearcoat,
        clearcoat_roughness: case.clearcoat_roughness,
        reflectance: 0.5,
        normal_strength: 1.0,
        occlusion_strength: 1.0,
        emissive: case.emissive,
    };
    let tex = b.create_pbr_material(&desc).unwrap();
    let env = sky();
    b.set_lighting(&frame_of(&env));
    b.submit(&packet(pipeline, mesh, tex)).unwrap();
    let lit = b.read_offscreen_rgba8().unwrap();
    b.set_lighting(&LightingFrame::default());
    b.submit(&packet(pipeline, mesh, tex)).unwrap();
    let off = b.read_offscreen_rgba8().unwrap();
    // Control: without the environment the same frame is black but for the emissive factor.
    for p in off.chunks(4) {
        for (got, e) in p.iter().zip(case.emissive) {
            let want = encode_srgb(e) * 255.0;
            assert!(
                (f32::from(*got) - want).abs() <= 2.0,
                "dark without ibl: {got} vs {want}"
            );
        }
    }

    let mut n = Vec3::Z;
    if let Some(t) = case.normal {
        let d = |v: u8| f32::from(v) / 255.0 * 2.0 - 1.0;
        n = Vec3::new(d(t[0]), d(t[1]), d(t[2])).normalize();
    }
    let surface = PbrSurface {
        albedo: Vec3::new(
            decode_srgb(case.base[0]),
            decode_srgb(case.base[1]),
            decode_srgb(case.base[2]),
        ),
        roughness: case.roughness,
        metallic: case.metallic,
        clearcoat: case.clearcoat,
        clearcoat_roughness: case.clearcoat_roughness,
        reflectance: 0.5,
        occlusion: 1.0,
    };
    let mut worst = 0.0f32;
    for (px, py) in PIXELS {
        // The emissive factor is added to the shaded colour (ADR-0102).
        let lin = pbr_shade_ibl(&surface, n, view_at(px, py), &[], &env, INTENSITY)
            + Vec3::from(case.emissive);
        for c in 0..3 {
            let want = encode_srgb(lin[c]) * 255.0;
            let got = f32::from(lit[((py * N + px) * 4) as usize + c]);
            worst = worst.max((want - got).abs());
            assert!(
                (want - got).abs() <= 3.0,
                "pixel ({px},{py}) channel {c}: gpu {got} cpu {want}"
            );
        }
    }
    Some(worst)
}

#[test]
fn a_rough_dielectric_matches_the_twin() {
    let Some(w) = run(&Case {
        base: [200, 150, 90, 255],
        roughness: 0.8,
        metallic: 0.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.1,
        normal: None,
        emissive: [0.0; 3],
    }) else {
        return;
    };
    println!("rough dielectric: worst {w:.2}");
}

#[test]
fn a_smooth_coated_metal_with_a_tilted_normal_matches_the_twin() {
    let Some(w) = run(&Case {
        base: [230, 200, 120, 255],
        roughness: 0.2,
        metallic: 1.0,
        clearcoat: 1.0,
        clearcoat_roughness: 0.35,
        // Tangent-space (0.38, 0.2, 0.9) quantised to 8 bits.
        normal: Some([176, 153, 242, 255]),
        emissive: [0.0; 3],
    }) else {
        return;
    };
    println!("smooth coated metal: worst {w:.2}");
}

#[test]
fn an_emissive_factor_is_added_to_the_lit_colour() {
    let Some(w) = run(&Case {
        base: [60, 60, 70, 255],
        roughness: 0.6,
        metallic: 0.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.1,
        normal: None,
        emissive: [0.3, 0.12, 0.04],
    }) else {
        return;
    };
    println!("emissive: worst {w:.2}");
}

#[test]
fn every_roughness_level_matches_the_twin() {
    for r in [0.0, 0.1, 0.25, 0.4, 0.6, 0.85, 1.0] {
        let Some(w) = run(&Case {
            base: [180, 180, 190, 255],
            roughness: r,
            metallic: 1.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.1,
            normal: Some([176, 153, 242, 255]),
            emissive: [0.0; 3],
        }) else {
            return;
        };
        println!("metal roughness {r}: worst {w:.2}");
    }
}

#[test]
fn a_plain_texture_takes_the_diffuse_irradiance() {
    let Some(mut b) = support::any_or_skip(N, N, "ibl_gpu") else {
        return;
    };
    let mesh = quad(&mut b);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let tex = b
        .create_texture(
            &TextureDesc {
                label: "plain",
                width: 1,
                height: 1,
            },
            &[200, 150, 90, 255],
        )
        .unwrap();
    let env = sky();
    b.set_lighting(&frame_of(&env));
    b.submit(&packet(pipeline, mesh, tex)).unwrap();
    let rgba = b.read_offscreen_rgba8().unwrap();
    let e = env.irradiance(Vec3::Z) * INTENSITY;
    for c in 0..3 {
        let albedo = decode_srgb([200, 150, 90][c]);
        let want = encode_srgb(albedo * e[c]) * 255.0;
        let got = f32::from(rgba[((32 * N + 32) * 4) as usize + c]);
        assert!((got - want).abs() <= 2.0, "channel {c}: {got} vs {want}");
    }
}
