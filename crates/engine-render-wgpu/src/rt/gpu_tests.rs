//! Hardware tests of the ray tracing spike (ADR-0029). Every test skips cleanly (prints a line and
//! returns) when the build lacks the `raytracing` feature or no hardware adapter reports ray
//! query, so the software-adapter CI path and workspace tests are unaffected.
//! `ARC_RT_BENCH=1` additionally prints build timings and memory.

use std::time::Instant;

use wgpu::util::DeviceExt;

fn rt_device() -> Option<(wgpu::Device, wgpu::Queue, String)> {
    let token = super::experimental_token()?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = super::pick_adapter(&instance)?;
    let l = adapter.limits();
    let info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: super::rt_features()
            | (adapter.features() & wgpu::Features::TIMESTAMP_QUERY),
        required_limits: wgpu::Limits {
            max_blas_primitive_count: l.max_blas_primitive_count,
            max_blas_geometry_count: l.max_blas_geometry_count,
            max_tlas_instance_count: l.max_tlas_instance_count,
            max_acceleration_structures_per_shader_stage: 1,
            ..wgpu::Limits::default()
        },
        experimental_features: token,
        ..wgpu::DeviceDescriptor::default()
    }))
    .ok()?;
    Some((device, queue, format!("{} ({:?})", info.name, info.backend)))
}

/// A grid of `n` x `n` quads in the z = 0 plane spanning [-1, 1]^2: positions only (Float32x3),
/// stride 12, u32 indices.
fn grid(n: u32) -> (Vec<f32>, Vec<u32>) {
    let mut v = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            v.extend([
                -1.0 + 2.0 * i as f32 / n as f32,
                -1.0 + 2.0 * j as f32 / n as f32,
                0.0,
            ]);
        }
    }
    let mut idx = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            let b = a + 1;
            let c = a + n + 1;
            let d = c + 1;
            idx.extend([a, b, c, b, d, c]);
        }
    }
    (v, idx)
}

struct Built {
    blas: wgpu::Blas,
    size: wgpu::BlasTriangleGeometrySizeDescriptor,
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
}

fn make_blas(device: &wgpu::Device, n: u32) -> Built {
    let (v, i) = grid(n);
    let usage = wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::VERTEX;
    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("vb"),
        contents: bytemuck::cast_slice(&v),
        usage,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ib"),
        contents: bytemuck::cast_slice(&i),
        usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::INDEX,
    });
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: v.len() as u32 / 3,
        index_format: Some(wgpu::IndexFormat::Uint32),
        index_count: Some(i.len() as u32),
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let blas = device.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: Some("blas"),
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles {
            descriptors: vec![size.clone()],
        },
    );
    Built { blas, size, vb, ib }
}

fn entry(b: &Built) -> wgpu::BlasBuildEntry<'_> {
    wgpu::BlasBuildEntry {
        blas: &b.blas,
        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
            size: &b.size,
            vertex_buffer: &b.vb,
            first_vertex: 0,
            vertex_stride: 12,
            index_buffer: Some(&b.ib),
            first_index: Some(0),
            transform_buffer: None,
            transform_buffer_offset: None,
        }]),
    }
}

const RAYS: &str = r#"
enable wgpu_ray_query;
@group(0) @binding(0) var tlas: acceleration_structure;
@group(0) @binding(1) var<storage, read_write> out: array<f32>;
// Ray i starts at (x_i, 0, 3) and points down (0, 0, -1); out = hit distance or -1.
@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let x = -3.0 + 0.5 * f32(gid.x);
  var rq: ray_query;
  rayQueryInitialize(&rq, tlas, RayDesc(0u, 0xFFu, 0.001, 100.0, vec3<f32>(x, 0.0, 3.0), vec3<f32>(0.0, 0.0, -1.0)));
  while (rayQueryProceed(&rq)) {}
  let h = rayQueryGetCommittedIntersection(&rq);
  out[gid.x] = select(-1.0, h.t, h.kind != RAY_QUERY_INTERSECTION_NONE);
}
"#;

fn trace_row(device: &wgpu::Device, queue: &wgpu::Queue, tlas: &wgpu::Tlas, n: u32) -> Vec<f32> {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("rays"),
        source: wgpu::ShaderSource::Wgsl(RAYS.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("rays"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let out = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("out"),
        size: u64::from(n) * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read"),
        size: u64::from(n) * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: tlas.as_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out.as_entire_binding(),
            },
        ],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut p = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        p.set_pipeline(&pipeline);
        p.set_bind_group(0, &bg, &[]);
        p.dispatch_workgroups(n, 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, u64::from(n) * 4);
    queue.submit(Some(enc.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    rx.recv().expect("map").expect("mapped");
    let v: Vec<f32> =
        bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("range")).to_vec();
    read.unmap();
    v
}

#[test]
fn ray_queries_hit_an_instanced_quad_with_translation() {
    let Some((device, queue, name)) = rt_device() else {
        println!("skipped: no ray-query hardware adapter or no `raytracing` feature");
        return;
    };
    println!("adapter: {name}");
    let b = make_blas(&device, 4);
    let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("tlas"),
        max_instances: 4,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    // Quad spans x in [-1, 1] at z = 0; the instance is moved to x + 2 (range [1, 3]) and z - 1.
    let m = engine_render::Mat4::from_translation(glam::Vec3::new(2.0, 0.0, -1.0));
    tlas[0] = Some(wgpu::TlasInstance::new(
        &b.blas,
        super::scene::transform_3x4(&m),
        0,
        0xFF,
    ));
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.build_acceleration_structures(std::iter::once(&entry(&b)), std::iter::once(&tlas));
    queue.submit(Some(enc.finish()));
    let hits = trace_row(&device, &queue, &tlas, 13);
    // Ray i is at x = -3 + 0.5 i: i = 7..=11 (x = 0.5..2.5 -> inside [1, 3] for x in 1.0..=2.5).
    for (i, h) in hits.iter().enumerate() {
        let x = -3.0 + 0.5 * i as f32;
        let inside = x > 1.01 && x < 2.99;
        if inside {
            assert!((h - 4.0).abs() < 1e-3, "ray {i} x {x}: {h}");
        } else if !(0.99..=1.01).contains(&x) && !(2.99..=3.01).contains(&x) {
            assert!(*h < 0.0, "ray {i} x {x} should miss: {h}");
        }
    }
}

#[test]
fn acceleration_structure_build_cost_and_memory() {
    let Some((device, queue, name)) = rt_device() else {
        println!("skipped: no ray-query hardware adapter or no `raytracing` feature");
        return;
    };
    let bench = std::env::var("ARC_RT_BENCH").is_ok_and(|v| v == "1");
    println!("adapter: {name}");
    // 64 quads per side = 8192 triangles per BLAS, like a settled terrain cell mesh.
    for (count, n) in [(64usize, 32u32), (256, 32), (1024, 32), (256, 128)] {
        let before = device
            .generate_allocator_report()
            .map_or(0, |r| r.total_allocated_bytes);
        let built: Vec<Built> = (0..count).map(|_| make_blas(&device, n)).collect();
        let mid = device
            .generate_allocator_report()
            .map_or(0, |r| r.total_allocated_bytes);
        let t0 = Instant::now();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let entries: Vec<_> = built.iter().map(entry).collect();
        enc.build_acceleration_structures(entries.iter(), std::iter::empty::<&wgpu::Tlas>());
        queue.submit(Some(enc.finish()));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let blas_ms = t0.elapsed().as_secs_f64() * 1e3;
        let after = device
            .generate_allocator_report()
            .map_or(0, |r| r.total_allocated_bytes);
        let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some("tlas"),
            max_instances: count as u32,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        });
        for (i, b) in built.iter().enumerate() {
            tlas[i] = Some(wgpu::TlasInstance::new(
                &b.blas,
                [1., 0., 0., i as f32 * 3.0, 0., 1., 0., 0., 0., 0., 1., 0.],
                0,
                0xFF,
            ));
        }
        let t1 = Instant::now();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.build_acceleration_structures(
            std::iter::empty::<&wgpu::BlasBuildEntry<'_>>(),
            std::iter::once(&tlas),
        );
        queue.submit(Some(enc.finish()));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let tlas_ms = t1.elapsed().as_secs_f64() * 1e3;
        let tris = u64::from(2 * n * n) * count as u64;
        if bench {
            println!(
                "{count} BLAS x {} tris ({} Mtri): BLAS build {blas_ms:.2} ms ({:.1} Mtri/s), TLAS build {tlas_ms:.3} ms ({count} instances), resources {:.1} MiB, with AS {:.1} MiB",
                2 * n * n,
                tris as f64 * 1e-6,
                tris as f64 * 1e-6 / (blas_ms * 1e-3),
                (mid - before) as f64 / 1048576.0,
                (after - before) as f64 / 1048576.0,
            );
        }
        drop(tlas);
    }
}

/// 64 small meshes, `prepare` every frame: the cap defers builds, deferred meshes stay out of
/// the TLAS, and the settled scene traces exactly like an uncapped one.
#[test]
fn capped_blas_builds_settle_to_the_uncapped_scene() {
    use engine_render::{
        BufferDesc, BufferUsage, DrawCommand, MeshHandle, PipelineDesc, ResourceTable, ShaderId,
        VertexLayout,
    };
    use std::collections::HashMap;
    let Some((device, queue, name)) = rt_device() else {
        println!("skipped: no ray-query hardware adapter or no `raytracing` feature");
        return;
    };
    println!("adapter: {name}");
    let (pos, idx) = grid(2);
    // PosNormalUv stride is 32: position then 20 bytes of padding.
    let verts: Vec<f32> = pos
        .chunks(3)
        .flat_map(|p| [p[0], p[1], p[2], 0., 0., 1., 0., 0.])
        .collect();
    let mut table = ResourceTable::new();
    let mut buffers = HashMap::new();
    let pipeline = table
        .alloc_pipeline(&PipelineDesc {
            label: "t",
            shader: ShaderId::UnlitVertexColor,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let mut make = |bytes: &[u8], usage: BufferUsage, bu: wgpu::BufferUsages| {
        let id = table
            .alloc_buffer(&BufferDesc { label: "t", usage }, bytes)
            .unwrap();
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("t"),
            contents: bytes,
            usage: bu | wgpu::BufferUsages::BLAS_INPUT,
        });
        (id, buf)
    };
    let ib = make(
        bytemuck::cast_slice(&idx),
        BufferUsage::Index,
        wgpu::BufferUsages::INDEX,
    );
    let ibid = ib.0;
    buffers.insert(ib.0, ib.1);
    let mut draws = Vec::new();
    for i in 0..64u32 {
        let (vb, buf) = make(
            bytemuck::cast_slice(&verts),
            BufferUsage::Vertex,
            wgpu::BufferUsages::VERTEX,
        );
        buffers.insert(vb, buf);
        let model = engine_render::Mat4::from_translation(glam::Vec3::new(
            -2.5 + 0.08 * i as f32,
            0.0,
            -0.02 * i as f32,
        ));
        draws.push(DrawCommand {
            pipeline,
            mesh: MeshHandle::new(VertexLayout::PosNormalUv, vb, verts.len() as u32 / 8)
                .with_indices(ibid, idx.len() as u32),
            mvp: glam::Mat4::IDENTITY,
            model,
            normal: glam::Mat3::IDENTITY,
            base_color: [1.0; 4],
            texture: None,
            morph: 0.0,
        });
    }
    let refs: Vec<&DrawCommand> = draws.iter().collect();
    let run = |cap: usize, frames: usize| {
        let mut scene = super::scene::RtScene::default();
        scene.set_blas_cap(cap);
        let mut first = None;
        for _ in 0..frames {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            scene.prepare(&device, &mut enc, &refs, &buffers);
            queue.submit(Some(enc.finish()));
            first.get_or_insert(scene.stats());
        }
        let hits = trace_row(&device, &queue, scene.tlas().expect("tlas"), 13);
        (first.unwrap(), scene.stats(), hits)
    };
    let (f1, last, capped) = run(8, 8);
    assert_eq!((f1.blas_built, f1.blas_deferred, f1.instances), (8, 56, 8));
    assert_eq!(
        (last.blas_deferred, last.instances, last.blas_count),
        (0, 64, 64)
    );
    let (u1, _, uncapped) = run(0, 1);
    assert_eq!((u1.blas_built, u1.blas_deferred), (64, 0));
    assert_eq!(capped, uncapped);
    assert!(
        capped.iter().any(|h| *h > 0.0),
        "rays must hit something: {capped:?}"
    );
}
