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
            double_sided: false,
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
            blend: false,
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
            scene.prepare(&device, &mut enc, &refs, &buffers, false);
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

const WRITE_QUAD: &str = r#"
@group(0) @binding(0) var<storage, read_write> dst: array<f32>;
@compute @workgroup_size(4)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  let x = select(-1.0, 1.0, (i & 1u) == 1u);
  let y = select(-1.0, 1.0, (i & 2u) == 2u);
  dst[i * 3u] = x;
  dst[i * 3u + 1u] = y;
  dst[i * 3u + 2u] = 0.0;
}
"#;

/// Research assumption A1: a buffer written by a compute pass (STORAGE | BLAS_INPUT) is a valid
/// BLAS input in the same encoder, without a copy.
#[test]
fn a_compute_written_buffer_feeds_a_blas_in_the_same_encoder() {
    let Some((device, queue, name)) = rt_device() else {
        println!("skipped: no ray-query hardware adapter or no `raytracing` feature");
        return;
    };
    println!("adapter: {name}");
    let vb = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("written-vb"),
        size: 4 * 12,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::BLAS_INPUT,
        mapped_at_creation: false,
    });
    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ib"),
        contents: bytemuck::cast_slice(&[0u32, 1, 2, 1, 3, 2]),
        usage: wgpu::BufferUsages::BLAS_INPUT | wgpu::BufferUsages::INDEX,
    });
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: 4,
        index_format: Some(wgpu::IndexFormat::Uint32),
        index_count: Some(6),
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
    let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("tlas"),
        max_instances: 1,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    tlas[0] = Some(wgpu::TlasInstance::new(
        &blas,
        super::scene::transform_3x4(&engine_render::Mat4::IDENTITY),
        0,
        0xFF,
    ));
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("write-quad"),
        source: wgpu::ShaderSource::Wgsl(WRITE_QUAD.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("write-quad"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: vb.as_entire_binding(),
        }],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut p = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        p.set_pipeline(&pipeline);
        p.set_bind_group(0, &bg, &[]);
        p.dispatch_workgroups(1, 1, 1);
    }
    let entry = wgpu::BlasBuildEntry {
        blas: &blas,
        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
            size: &size,
            vertex_buffer: &vb,
            first_vertex: 0,
            vertex_stride: 12,
            index_buffer: Some(&ib),
            first_index: Some(0),
            transform_buffer: None,
            transform_buffer_offset: None,
        }]),
    };
    enc.build_acceleration_structures(std::iter::once(&entry), std::iter::once(&tlas));
    queue.submit(Some(enc.finish()));
    // Rays at x = -3 + 0.5 i from z = 3 straight down: the quad spans [-1, 1], distance 3.
    for (i, h) in trace_row(&device, &queue, &tlas, 13).iter().enumerate() {
        let x = -3.0 + 0.5 * i as f32;
        if x.abs() < 0.99 {
            assert!((h - 3.0).abs() < 1e-4, "ray {i} x {x}: {h}");
        } else if x.abs() > 1.01 {
            assert!(*h < 0.0, "ray {i} x {x} should miss: {h}");
        }
    }
}

/// Seeded morph-layout vertex bytes: every float random in +-5000 (positions are local metres up
/// to 5 km from the mesh origin; the other attributes are never read by the kernel).
fn seeded_vertices(layout: engine_render::VertexLayout, count: usize, mut seed: u64) -> Vec<u8> {
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0) * 5000.0
    };
    let floats = count * layout.stride() as usize / 4;
    (0..floats)
        .flat_map(|_| next().to_le_bytes())
        .collect::<Vec<u8>>()
}

fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, buf: &wgpu::Buffer) -> Vec<f32> {
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read"),
        size: buf.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    enc.copy_buffer_to_buffer(buf, 0, &read, 0, buf.size());
    queue.submit(Some(enc.finish()));
    let (tx, rx) = std::sync::mpsc::channel();
    read.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    rx.recv().expect("map").expect("mapped");
    let v = bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("range")).to_vec();
    read.unmap();
    v
}

#[test]
fn morph_kernel_matches_the_cpu_formula() {
    use engine_render::VertexLayout;
    let Some((device, queue, name)) = rt_device() else {
        println!("skipped: no ray-query hardware adapter or no `raytracing` feature");
        return;
    };
    println!("adapter: {name}");
    let kernel = super::morph::MorphKernel::new(&device);
    let mut worst = 0.0f32;
    for (n, layout) in [
        VertexLayout::PosNormalUvMorph,
        VertexLayout::PosNormalUvMorphColor,
    ]
    .into_iter()
    .enumerate()
    {
        let count = 1000u32;
        let bytes = seeded_vertices(layout, count as usize, 7 + n as u64);
        let src = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("src"),
            contents: &bytes,
            usage: wgpu::BufferUsages::STORAGE,
        });
        for t in [0.0f32, 0.37, 1.0] {
            let dst = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("dst"),
                size: 12 * u64::from(count),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            {
                let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                assert!(kernel.dispatch(&device, &mut pass, &src, &dst, layout, count, t));
            }
            queue.submit(Some(enc.finish()));
            let gpu = read_back(&device, &queue, &dst);
            let cpu = super::morph::morph_positions(&bytes, layout, t);
            for (i, c) in cpu.iter().enumerate() {
                for k in 0..3 {
                    worst = worst.max((gpu[i * 3 + k] - c[k]).abs());
                }
            }
        }
    }
    println!("kernel vs CPU twin, worst abs error {worst:e} m");
    // 1e-4 m is below one f32 ulp for operands beyond 1 km (4.9e-4 m at 5 km, where mix(a, b, t)
    // of operands of opposite sign loses a bit to the GPU's operation order): allow 1 ulp of 5 km.
    assert!(worst <= 5.0e-4, "worst {worst}");
    // Size checks: a source smaller than the vertex count is refused, nothing recorded.
    let small = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("small"),
        size: 60,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let dst = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("dst"),
        size: 24,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
    assert!(!kernel.dispatch(
        &device,
        &mut pass,
        &small,
        &dst,
        VertexLayout::PosNormalUvMorph,
        2,
        0.5
    ));
}

/// `morph_blas`: a quad whose morph position is one metre above its position is traced at the
/// draw's blend; small blend changes do not rebuild, large ones do; without the flag the blend-0
/// mesh is traced.
#[test]
fn morph_blas_traces_the_blended_surface_and_rebuilds_past_the_threshold() {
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
    // PosNormalUvMorph, 15 floats: position, normal, uv, morph_position (word 8), rest zero.
    let verts: Vec<f32> = pos
        .chunks(3)
        .flat_map(|p| {
            [
                p[0],
                p[1],
                p[2],
                0.,
                0.,
                1.,
                0.,
                0.,
                p[0],
                p[1],
                p[2] + 1.0,
                0.,
                0.,
                0.,
                0.,
            ]
        })
        .collect();
    let mut table = ResourceTable::new();
    let pipeline = table
        .alloc_pipeline(&PipelineDesc {
            double_sided: false,
            label: "t",
            shader: ShaderId::UnlitVertexColor,
            vertex_layout: VertexLayout::PosNormalUvMorph,
        })
        .unwrap();
    let mut buffers = HashMap::new();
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
    let (ib, ibuf) = make(
        bytemuck::cast_slice(&idx),
        BufferUsage::Index,
        wgpu::BufferUsages::INDEX,
    );
    buffers.insert(ib, ibuf);
    let (vb, vbuf) = make(
        bytemuck::cast_slice(&verts),
        BufferUsage::Vertex,
        wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE,
    );
    buffers.insert(vb, vbuf);
    let draw = |morph: f32| DrawCommand {
        blend: false,
        pipeline,
        mesh: MeshHandle::new(VertexLayout::PosNormalUvMorph, vb, verts.len() as u32 / 15)
            .with_indices(ib, idx.len() as u32),
        mvp: glam::Mat4::IDENTITY,
        model: glam::Mat4::IDENTITY,
        normal: glam::Mat3::IDENTITY,
        base_color: [1.0; 4],
        texture: None,
        morph,
    };
    // Frame: prepare with this blend, return stats and the hit distance of the centre ray
    // (x = 0, from z = 3 down: distance 3 - surface height).
    let frame = |scene: &mut super::scene::RtScene, morph: f32, flag: bool| {
        let d = draw(morph);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        scene.prepare(&device, &mut enc, &[&d], &buffers, flag);
        queue.submit(Some(enc.finish()));
        let hits = trace_row(&device, &queue, scene.tlas().expect("tlas"), 13);
        (scene.stats(), hits[6])
    };
    let mut scene = super::scene::RtScene::default();
    scene.set_blas_cap(0);
    let (s, h) = frame(&mut scene, 0.6, true);
    assert_eq!((s.blas_built, s.blas_rebuilt), (1, 0));
    assert!((h - 2.4).abs() < 1e-3, "blend 0.6: {h}");
    let (s, h) = frame(&mut scene, 0.62, true);
    assert_eq!(
        (s.blas_built, s.blas_rebuilt),
        (0, 0),
        "below the threshold"
    );
    assert!((h - 2.4).abs() < 1e-3, "stale BLAS stays: {h}");
    let (s, h) = frame(&mut scene, 0.9, true);
    assert_eq!((s.blas_built, s.blas_rebuilt), (0, 1), "past the threshold");
    assert!((h - 2.1).abs() < 1e-3, "blend 0.9: {h}");
    // Flag off: the blend-0 mesh, whatever the draw's blend.
    let mut plain = super::scene::RtScene::default();
    let (s, h) = frame(&mut plain, 0.6, false);
    assert_eq!(s.blas_rebuilt, 0);
    assert!((h - 3.0).abs() < 1e-3, "blend-0 mesh: {h}");
    // Destroying the vertex buffer drops its position buffer and BLASes.
    scene.forget_buffer(vb);
    assert!(scene.stats().blas_count == 1 && scene.morph_pos_len() == 0);
}
