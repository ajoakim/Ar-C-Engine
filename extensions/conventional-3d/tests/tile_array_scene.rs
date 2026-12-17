//! Phase 31 (COL-05): the generic tile array in a conventional scene. A checker kernel (nothing
//! planetary) writes tiles through the core API, a layer becomes a draw texture on the GPU, and a
//! textured quad shows it; the same tile uploaded from the CPU twin draws the same picture.
//! Skips without an adapter. The array API: `WgpuBackend::tile_array_*` (see docs/sdk-usage.md).
#![allow(clippy::result_large_err)]

use engine_render::RenderBackend;
use engine_render::{
    BufferDesc, BufferUsage, ComputeProgram, DirectionalLight, DistanceFog, DrawCommand,
    FramePacket, Mat3, Mat4, MeshHandle, PassPacket, PipelineDesc, ProgramBinding, ProgramBuffer,
    ProgramPass, ShaderId, TextureId, TileArrayDesc, VertexLayout, VertexPosNormalUv,
    encode_indices, encode_lit_vertices,
};
use engine_render_wgpu::WgpuBackend;

const SRC: &str = "
@group(0) @binding(0) var<storage, read> params: array<u32>;
@group(0) @binding(1) var<storage, read_write> out_buf: array<u32>;
@compute @workgroup_size(64)
fn checker(@builtin(global_invocation_id) g: vec3<u32>) {
    let t = g.x;
    if t >= 4096u { return; }
    let on = ((t % 64u) / 8u + (t / 64u) / 8u + params[0]) % 2u == 0u;
    var c = 40u | (120u << 8u) | (200u << 16u);
    if on { c = 230u | (210u << 8u) | (60u << 16u); }
    out_buf[g.y * 4096u + t] = c | (255u << 24u);
}
";
const BINDINGS: [ProgramBinding; 2] = [ProgramBinding::ReadOnly, ProgramBinding::ReadWrite];
static CHECKER: ComputeProgram = ComputeProgram {
    name: "scene_checker",
    wgsl: SRC,
    entry: "checker",
    bindings: &BINDINGS,
};

fn cpu_checker(phase: u32) -> Vec<u8> {
    let mut v = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let on = (x / 8 + y / 8 + phase).is_multiple_of(2);
            v.extend_from_slice(if on {
                &[230, 210, 60, 255]
            } else {
                &[40, 120, 200, 255]
            });
        }
    }
    v
}

fn quad(b: &mut WgpuBackend) -> MeshHandle {
    let v = |x: f32, y: f32, u: f32, w: f32| VertexPosNormalUv {
        position: [x, y, 0.5],
        normal: [0.0, 0.0, 1.0],
        uv: [u, w],
    };
    let verts = [
        v(-0.9, -0.9, 0.0, 1.0),
        v(0.9, -0.9, 1.0, 1.0),
        v(0.9, 0.9, 1.0, 0.0),
        v(-0.9, 0.9, 0.0, 0.0),
    ];
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&verts),
        )
        .expect("vb");
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(&[0, 1, 2, 0, 2, 3]),
        )
        .expect("ib");
    MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6)
}

fn draw(b: &mut WgpuBackend, tex: TextureId) -> Vec<u8> {
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .expect("pipeline");
    let mesh = quad(b);
    let packet = FramePacket {
        light: DirectionalLight {
            direction: engine_sdk::Vec3::new(0.0, 0.0, -1.0),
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
            clear_color: [0.0; 4],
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
    };
    b.submit(&packet).expect("submit");
    b.read_offscreen_rgba8().expect("readback")
}

#[test]
fn a_synthesised_tile_array_layer_draws_like_the_uploaded_cpu_twin() {
    let Ok(mut b) = WgpuBackend::new_offscreen(128, 128) else {
        println!("SKIP tile_array_scene: no adapter");
        return;
    };
    if !b.program_supported(2) || b.adapter_summary().to_lowercase().contains("paravirtual") {
        return;
    }
    let desc = TileArrayDesc {
        size: 64,
        layers: 2,
    };
    b.tile_array_create(1, desc).expect("array");
    let phase = 1u32.to_le_bytes();
    b.submit_program_resident(
        5,
        &[
            ProgramBuffer::Input(&phase),
            ProgramBuffer::Output(2 * 16384),
        ],
        &[ProgramPass {
            program: &CHECKER,
            buffers: vec![0, 1],
            groups: [64, 2, 1],
        }],
        &[1],
    )
    .expect("checker kernel");
    b.tile_array_copy_from_resident(1, 0, 2, 5, 1)
        .expect("copy");
    // layer 1 holds the kernel's output; layer 0 gets the CPU twin of the same tile
    let cpu = cpu_checker(1);
    b.tile_array_upload(1, 0, &cpu).expect("upload");
    let mut got = b.tile_array_read(1, 1).expect("read");
    for _ in 0..20 {
        if got == cpu {
            break;
        }
        got = b.tile_array_read(1, 1).expect("read");
    }
    assert!(got == cpu, "kernel tile differs from the CPU twin");
    let gpu_tex = b.tile_array_texture(1, 1, "synth").expect("texture");
    let cpu_tex = b.tile_array_texture(1, 0, "uploaded").expect("texture");
    let a = draw(&mut b, gpu_tex);
    let c = draw(&mut b, cpu_tex);
    let diff = a
        .iter()
        .zip(&c)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0);
    assert!(diff <= 1, "pictures differ by {diff}");
    // the picture shows both checker colours
    let distinct = a
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 150 && p[2] < 120)
        .count();
    let blue = a
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[2] > 120 && p[0] < 100)
        .count();
    assert!(
        distinct > 500 && blue > 500,
        "checker not visible: {distinct} {blue}"
    );
}
