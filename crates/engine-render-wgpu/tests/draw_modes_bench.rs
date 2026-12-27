//! DRAW-03 benchmark: one indirect draw per bucket against one multi-draw call over runs of
//! identical buckets, for 100k instances split into K buckets (spatial chunks of one scatter).
//! Ignored by default; run with
//! `cargo test -p engine-render-wgpu --release --test draw_modes_bench -- --ignored --nocapture`.
//! Never run through `cargo bench --benches`. Prints GPU time of the `instance-draw` pass (median
//! of the readbacks) and its CPU encode time per mode and K.

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, ExtractedBatch, FramePacket,
    InstanceSettings, Mat4, MeshHandle, PassPacket, PipelineDesc, RenderBackend, ShaderId,
    TextureId, VertexLayout, VertexPosNormalUv, encode_indices, encode_lit_vertices,
};
use engine_render_wgpu::WgpuBackend;
use glam::{Quat, Vec3};

const TOTAL: usize = 100_000;
const FRAMES: usize = 240;

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

fn main_pass() -> PassPacket {
    PassPacket {
        name: "main".into(),
        color_target: TextureId::BACKBUFFER,
        depth_target: Some(TextureId::DEPTH),
        clear_color: [0.0, 0.0, 0.0, 1.0],
        clear_depth: 0.0,
        draws: Vec::new(),
    }
}

fn run(b: &mut WgpuBackend, mesh: MeshHandle, k: usize, multi: bool) -> (f64, f64) {
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "bench",
            shader: ShaderId::LitInstanced,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .expect("pipeline");
    b.set_multi_draw(multi);
    let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 16.0 / 9.0, 0.1);
    let side = (TOTAL as f32).sqrt().ceil() as usize;
    let per = TOTAL.div_ceil(k);
    let batches: Vec<ExtractedBatch> = (0..k)
        .map(|c| ExtractedBatch {
            mesh,
            pipeline,
            base_color: [0.8, 0.6, 0.4, 1.0],
            texture: None,
            bound_center: Vec3::ZERO,
            bound_radius: 0.8,
            models: (c * per..((c + 1) * per).min(TOTAL))
                .map(|i| {
                    let (x, z) = ((i % side) as f32, (i / side) as f32);
                    Mat4::from_scale_rotation_translation(
                        Vec3::splat(0.5),
                        Quat::IDENTITY,
                        Vec3::new((x - side as f32 * 0.5) * 0.9, -6.0, -8.0 - z * 0.9),
                    )
                })
                .collect(),
            shadow_lods: Vec::new(),
        })
        .collect();
    let settings = InstanceSettings {
        view_proj: proj,
        gpu_cull: true,
        ..InstanceSettings::default()
    };
    let packet = FramePacket {
        light: DirectionalLight::default(),
        fog: DistanceFog::default(),
        passes: vec![main_pass()],
        ..Default::default()
    };
    let (mut gpu, mut cpu) = (Vec::new(), Vec::new());
    for i in 0..FRAMES {
        b.set_instances(&batches, &settings);
        b.submit(&packet).expect("submit");
        let t = b.timings();
        if i > 30 {
            cpu.push(t.cpu_passes.ms("instance-draw"));
            if let Some(g) = t.gpu {
                gpu.push(g.passes.ms("instance-draw"));
            }
        }
    }
    (median(&mut gpu), median(&mut cpu))
}

#[test]
#[ignore = "benchmark: needs a hardware adapter; see the module comment"]
fn per_bucket_indirect_against_multi_draw() {
    let mut b = WgpuBackend::new_offscreen(1280, 720).expect("adapter");
    let caps = b.capabilities();
    println!("adapter {}", b.adapter_summary());
    println!(
        "multi_draw_indirect {} indirect_first_instance {}",
        caps.multi_draw_indirect, caps.indirect_first_instance
    );
    let v = |x: f32, y: f32| VertexPosNormalUv {
        position: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
    };
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&[v(-0.5, -0.5), v(0.5, -0.5), v(0.5, 0.5), v(-0.5, 0.5)]),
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
    let mesh = MeshHandle::new(VertexLayout::PosNormalUv, vb, 4).with_indices(ib, 6);
    println!("K buckets | per-bucket gpu ms / cpu ms | multi-draw gpu ms / cpu ms");
    for k in [1usize, 8, 32, 128, 256] {
        let (g1, c1) = run(&mut b, mesh, k, false);
        let (g2, c2) = run(&mut b, mesh, k, true);
        println!("{k:>4} | {g1:.4} / {c1:.4} | {g2:.4} / {c2:.4}");
    }
}
