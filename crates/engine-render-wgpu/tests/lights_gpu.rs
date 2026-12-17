//! Extra lights on a real GPU against their CPU twin (Phase 25, LIGHT-02). A full-screen quad at
//! z = 0.5 facing +z is lit by a dim sun, a point light and a spot light; the pixels equal
//! `albedo * (ambient + sun + sum of light_irradiance)`, sRGB encoded. Skips without a hardware
//! adapter (software, paravirtual and missing adapters print SKIP).

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, ExtractedLight,
    FramePacket, LightKind, Mat3, Mat4, MeshHandle, PassPacket, PipelineDesc, RenderBackend,
    ShaderId, TextureId, VertexLayout, VertexPosNormalUv, encode_indices, encode_lit_vertices,
    light_irradiance,
};
use engine_render_wgpu::WgpuBackend;
use glam::Vec3;

const N: u32 = 64;

fn hardware_backend() -> Option<WgpuBackend> {
    let b = WgpuBackend::new_offscreen(N, N).ok()?;
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP: software or paravirtual adapter");
        return None;
    }
    Some(b)
}

fn encode_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[test]
fn point_and_spot_lights_match_the_cpu_twin() {
    let Some(mut b) = hardware_backend() else {
        return;
    };
    let v = |x: f32, y: f32| VertexPosNormalUv {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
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
    let mesh = MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let sun = DirectionalLight {
        direction: Vec3::new(0.0, 0.0, -1.0),
        color: [1.0, 1.0, 1.0],
        intensity: 0.2,
        ambient: [0.04; 3],
        specular: 0.0,
    };
    let spot_dir = (Vec3::new(0.3, -0.2, 0.5) - Vec3::new(0.5, -0.4, 0.8)).normalize();
    let lights = [
        ExtractedLight {
            kind: LightKind::Point,
            position: Vec3::new(-0.4, 0.3, 0.7),
            direction: Vec3::NEG_Y,
            color: [0.06, 0.05, 0.03],
            range: 3.0,
            cos_inner: 1.0,
            cos_outer: 1.0,
        },
        ExtractedLight {
            kind: LightKind::Spot,
            position: Vec3::new(0.5, -0.4, 0.8),
            direction: spot_dir,
            color: [0.03, 0.05, 0.08],
            range: 4.0,
            cos_inner: 0.15f32.cos(),
            cos_outer: 0.6f32.cos(),
        },
    ];
    let packet = FramePacket {
        frame_index: 0,
        light: sun,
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
                base_color: [0.8, 0.8, 0.8, 1.0],
                texture: None,
                morph: 0.0,
            }],
        }],
        ..Default::default()
    };
    b.set_lights(&lights);
    b.submit(&packet).unwrap();
    let rgba = b.read_offscreen_rgba8().unwrap();
    let mut worst = 0.0f32;
    for (px, py) in [
        (8, 8),
        (20, 18),
        (32, 32),
        (44, 44),
        (52, 36),
        (10, 54),
        (40, 30),
    ] {
        let x = (px as f32 + 0.5) / N as f32 * 2.0 - 1.0;
        let y = 1.0 - (py as f32 + 0.5) / N as f32 * 2.0;
        let p = Vec3::new(x, y, 0.5);
        let mut lin = [0.0f32; 3];
        for (c, l) in lin.iter_mut().enumerate() {
            let mut e = sun.ambient[c] + sun.color[c] * sun.intensity;
            for light in &lights {
                e += light_irradiance(light, p, Vec3::Z)[c];
            }
            *l = 0.8 * e;
        }
        for c in 0..3 {
            let want = encode_srgb(lin[c]) * 255.0;
            let got = f32::from(rgba[((py * N + px) * 4) as usize + c]);
            worst = worst.max((want - got).abs());
            assert!(
                (want - got).abs() <= 3.0,
                "pixel ({px},{py}) channel {c}: gpu {got} cpu {want}"
            );
        }
    }
    println!("lights parity: worst channel difference {worst:.2} of 255");
    // The lights are one-shot: the next submit without `set_lights` is the plain sun image.
    b.submit(&packet).unwrap();
    let plain = b.read_offscreen_rgba8().unwrap();
    assert_ne!(plain, rgba);
}
