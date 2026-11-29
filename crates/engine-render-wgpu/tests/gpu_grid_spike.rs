//! G-03 spike (plan 16-03): vertex generation of a heightfield tile on the GPU.
//!
//! The dataset arm of the planetary generator samples a pyramid height tile with a bicubic rule
//! and derives normals from neighbouring samples. This spike ports exactly those two stages to a
//! compute kernel (Catmull-Rom bicubic fetch from an `R32Float` texture, central-difference
//! normals) and compares it with the same arithmetic on the CPU in `f32`: parity (tolerance
//! stated below) and throughput over a batch of tiles. It does NOT port the cube-face and hex
//! lattice mapping, geomorph targets, colour or skirts (see ADR-0028 and 16-03-SUMMARY for what
//! remains and why the verdict is "not the default path").
//!
//! The CPU function stays the truth: the GPU output is for rendering only and is never read back
//! for collision (readback below is for the parity test only).
//!
//! Ignored by default (benchmark, needs a hardware adapter):
//! `cargo test --release -p engine-render-wgpu --test gpu_grid_spike -- --ignored --nocapture`

use std::time::Instant;

const SIDE: u32 = 17; // vertices per tile edge (n = 16 cells, as the hex sector side)
const TILE: u32 = 64; // height texels per tile edge
const SHADER: &str = r#"
struct P { tiles: u32, side: u32, tile: u32, spacing: f32 };
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var heights: texture_2d_array<f32>;
@group(0) @binding(2) var<storage, read_write> out: array<vec4<f32>>;

fn cr(t: f32) -> vec4<f32> {
  // Catmull-Rom weights for taps -1, 0, 1, 2.
  let t2 = t * t; let t3 = t2 * t;
  return vec4<f32>(
    -0.5 * t3 + t2 - 0.5 * t,
    1.5 * t3 - 2.5 * t2 + 1.0,
    -1.5 * t3 + 2.0 * t2 + 0.5 * t,
    0.5 * t3 - 0.5 * t2);
}
fn texel(layer: i32, x: i32, y: i32) -> f32 {
  let m = i32(p.tile) - 1;
  return textureLoad(heights, vec2<i32>(clamp(x, 0, m), clamp(y, 0, m)), layer, 0).x;
}
fn bicubic(layer: i32, u: f32, v: f32) -> f32 {
  let x = floor(u); let y = floor(v);
  let wx = cr(u - x); let wy = cr(v - y);
  var acc = 0.0;
  for (var j = 0; j < 4; j = j + 1) {
    var row = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
      row = row + wx[i] * texel(layer, i32(x) + i - 1, i32(y) + j - 1);
    }
    acc = acc + wy[j] * row;
  }
  return acc;
}
fn h(layer: i32, i: i32, j: i32) -> f32 {
  let s = f32(p.tile - 1) / f32(p.side - 1);
  return bicubic(layer, f32(i) * s, f32(j) * s);
}
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let per = p.side * p.side;
  let id = g.x;
  if (id >= p.tiles * per) { return; }
  let layer = i32(id / per);
  let k = id % per;
  let i = i32(k % p.side); let j = i32(k / p.side);
  let c = h(layer, i, j);
  let dx = h(layer, min(i + 1, i32(p.side) - 1), j) - h(layer, max(i - 1, 0), j);
  let dy = h(layer, i, min(j + 1, i32(p.side) - 1)) - h(layer, i, max(j - 1, 0));
  let sx = f32(min(i + 1, i32(p.side) - 1) - max(i - 1, 0)) * p.spacing;
  let sy = f32(min(j + 1, i32(p.side) - 1) - max(j - 1, 0)) * p.spacing;
  let n = normalize(vec3<f32>(-dx / sx, 1.0, -dy / sy));
  // Two vec4 per vertex: position (x, height, z, 1) and normal.
  out[id * 2u] = vec4<f32>(f32(i) * p.spacing, c, f32(j) * p.spacing, 1.0);
  out[id * 2u + 1u] = vec4<f32>(n, 0.0);
}
"#;

fn weights(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    ]
}

fn texel(tile: &[f32], x: i32, y: i32) -> f32 {
    let m = TILE as i32 - 1;
    tile[(y.clamp(0, m) as u32 * TILE + x.clamp(0, m) as u32) as usize]
}

#[allow(clippy::needless_range_loop)]
fn bicubic(tile: &[f32], u: f32, v: f32) -> f32 {
    let (x, y) = (u.floor(), v.floor());
    let (wx, wy) = (weights(u - x), weights(v - y));
    let mut acc = 0.0;
    for j in 0..4 {
        let mut row = 0.0;
        for i in 0..4 {
            row += wx[i] * texel(tile, x as i32 + i as i32 - 1, y as i32 + j as i32 - 1);
        }
        acc += wy[j] * row;
    }
    acc
}

fn cpu_tile(tile: &[f32], spacing: f32, out: &mut Vec<[f32; 4]>) {
    let s = (TILE - 1) as f32 / (SIDE - 1) as f32;
    let hh = |i: i32, j: i32| bicubic(tile, i as f32 * s, j as f32 * s);
    let last = SIDE as i32 - 1;
    for j in 0..SIDE as i32 {
        for i in 0..SIDE as i32 {
            let c = hh(i, j);
            let (i0, i1, j0, j1) = (
                (i - 1).max(0),
                (i + 1).min(last),
                (j - 1).max(0),
                (j + 1).min(last),
            );
            let dx = hh(i1, j) - hh(i0, j);
            let dy = hh(i, j1) - hh(i, j0);
            let (sx, sy) = ((i1 - i0) as f32 * spacing, (j1 - j0) as f32 * spacing);
            let n = [-dx / sx, 1.0, -dy / sy];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            out.push([i as f32 * spacing, c, j as f32 * spacing, 1.0]);
            out.push([n[0] / l, n[1] / l, n[2] / l, 0.0]);
        }
    }
}

/// Deterministic rolling terrain in metres (a few octaves of sines; stands in for pack tiles).
fn make_tile(seed: u32) -> Vec<f32> {
    let mut t = Vec::with_capacity((TILE * TILE) as usize);
    let s = seed as f32 * 0.37;
    for y in 0..TILE {
        for x in 0..TILE {
            let (fx, fy) = (x as f32 / TILE as f32, y as f32 / TILE as f32);
            let h = 900.0 * (6.0 * fx + s).sin() * (5.0 * fy - s).cos()
                + 220.0 * (23.0 * fx + 3.0 * fy + s).sin()
                + 40.0 * (71.0 * fx - 59.0 * fy).sin();
            t.push(h);
        }
    }
    t
}

#[test]
#[ignore = "benchmark and parity spike: needs a hardware adapter"]
fn gpu_tile_generation_spike() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let Ok(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
    else {
        eprintln!("SKIP: no adapter");
        return;
    };
    let info = adapter.get_info();
    if info.device_type == wgpu::DeviceType::Cpu {
        eprintln!("SKIP: {} is a software adapter", info.name);
        return;
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
        ..Default::default()
    }))
    .expect("device");
    println!("adapter {} ({:?})", info.name, info.backend);
    let spacing = 100.0f32;
    println!(
        "tiles | CPU 1 thread ms/tile | GPU kernel ms/tile | GPU wall ms (upload+run+wait) | max |dh| m | max |dn|"
    );
    for tiles in [1u32, 16, 128, 256] {
        let data: Vec<Vec<f32>> = (0..tiles).map(make_tile).collect();
        // CPU reference.
        let t = Instant::now();
        let mut cpu: Vec<[f32; 4]> = Vec::new();
        for d in &data {
            cpu_tile(d, spacing, &mut cpu);
        }
        let cpu_ms = t.elapsed().as_secs_f64() * 1e3;
        // GPU.
        let wall = Instant::now();
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tiles"),
            size: wgpu::Extent3d {
                width: TILE,
                height: TILE,
                depth_or_array_layers: tiles,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let flat: Vec<f32> = data.iter().flatten().copied().collect();
        queue.write_texture(
            tex.as_image_copy(),
            bytemuck::cast_slice(&flat),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(TILE * 4),
                rows_per_image: Some(TILE),
            },
            wgpu::Extent3d {
                width: TILE,
                height: TILE,
                depth_or_array_layers: tiles,
            },
        );
        let verts = u64::from(tiles) * u64::from(SIDE * SIDE);
        let out_bytes = verts * 32;
        let out = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("out"),
            size: out_bytes,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("read"),
            size: out_bytes,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let params: [u32; 4] = [tiles, SIDE, TILE, spacing.to_bits()];
        let ub = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ub, 0, bytemuck::cast_slice(&params));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("grid"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("grid"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("grid"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: ub.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: out.as_entire_binding(),
                },
            ],
        });
        let timed = device.features().contains(wgpu::Features::TIMESTAMP_QUERY);
        let qs = timed.then(|| {
            device.create_query_set(&wgpu::QuerySetDescriptor {
                label: None,
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            })
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let ts_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: None,
                timestamp_writes: qs.as_ref().map(|q| wgpu::ComputePassTimestampWrites {
                    query_set: q,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups((verts as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&out, 0, &read, 0, out_bytes);
        if let Some(q) = &qs {
            enc.resolve_query_set(q, 0..2, &resolve, 0);
            enc.copy_buffer_to_buffer(&resolve, 0, &ts_read, 0, 16);
        }
        queue.submit(Some(enc.finish()));
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        ts_read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let wall_ms = wall.elapsed().as_secs_f64() * 1e3;
        let gpu: Vec<[f32; 4]> =
            bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("map")).to_vec();
        let gpu_ms = if timed {
            let v = ts_read.slice(..).get_mapped_range().expect("map");
            let t: &[u64] = bytemuck::cast_slice(&v);
            (t[1] - t[0]) as f64 * f64::from(queue.get_timestamp_period()) * 1e-6
        } else {
            f64::NAN
        };
        let (mut dh, mut dn) = (0.0f32, 0.0f32);
        for (k, (a, b)) in cpu.iter().zip(&gpu).enumerate() {
            if k % 2 == 0 {
                dh = dh.max((a[1] - b[1]).abs());
            } else {
                for c in 0..3 {
                    dn = dn.max((a[c] - b[c]).abs());
                }
            }
        }
        println!(
            "{tiles} | {:.3} | {:.4} | {:.2} | {dh:.4} | {dn:.5}",
            cpu_ms / f64::from(tiles),
            gpu_ms / f64::from(tiles),
            wall_ms
        );
        // Parity: same arithmetic in f32; fused multiply-add and 16 taps of rounding only.
        assert!(dh < 0.05, "height differs by {dh} m");
        assert!(dn < 1.0e-3, "normal differs by {dn}");
    }
}
