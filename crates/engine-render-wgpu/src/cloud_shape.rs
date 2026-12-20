//! Parity of the cumulus shaping function (v1.23, ADR-0132): `cloud_shape.wgsl` run as a compute
//! kernel over a grid of cover, height, erosion and billow values against its CPU twin
//! `engine_render::cumulus_density`. The function is `+ - * /` and `clamp` only, so the two sides
//! agree to float rounding.

use engine_render::{alto_density, cumulus_density, cumulus_shear};

const KERNEL: &str = r"
@group(0) @binding(0) var<storage, read> inp: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read_write> out: array<vec4<f32>>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
  if (gid.x < arrayLength(&inp)) {
    let v = inp[gid.x];
    out[gid.x] = vec4<f32>(cumulus_density(v.x, v.y, v.z, v.w), cumulus_shear(v.y), alto_density(v.x, v.z, v.w), 0.0);
  }
}";

fn grid() -> Vec<[f32; 4]> {
    let at = |i: usize, n: usize, hi: f32| i as f32 / (n - 1) as f32 * hi;
    let mut v = Vec::new();
    for c in 0..13 {
        for h in 0..11 {
            for e in 0..5 {
                for b in 0..5 {
                    v.push([at(c, 13, 1.6), at(h, 11, 1.0), at(e, 5, 1.0), at(b, 5, 1.0)]);
                }
            }
        }
    }
    v
}

fn run(device: &wgpu::Device, queue: &wgpu::Queue, input: &[[f32; 4]]) -> Vec<[f32; 4]> {
    run_kernel(
        device,
        queue,
        &format!("{}{KERNEL}", crate::post::SHADER_CLOUD_SHAPE),
        input,
    )
}

/// Run the compute kernel `main` of `src` (bindings: `inp` storage 0, `out` storage 1, both arrays
/// of `vec4<f32>`) over `input` and read the result back.
pub(crate) fn run_kernel(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    src: &str,
    input: &[[f32; 4]],
) -> Vec<[f32; 4]> {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cloud-shape-test"),
        source: wgpu::ShaderSource::Wgsl(src.to_owned().into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("cloud-shape-test"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let bytes = (input.len() * 16) as u64;
    let inp = wgpu::util::DeviceExt::create_buffer_init(
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("in"),
            contents: bytemuck::cast_slice(input),
            usage: wgpu::BufferUsages::STORAGE,
        },
    );
    let out = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("out"),
        size: bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: inp.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out.as_entire_binding(),
            },
        ],
    });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    {
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(input.len().div_ceil(64) as u32, 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, bytes);
    queue.submit(Some(enc.finish()));
    read.slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let v = bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("range")).to_vec();
    read.unmap();
    v
}

#[test]
fn the_cumulus_shape_matches_its_twin() {
    let input = grid();
    let mut ran = 0;
    for software in [false, true] {
        let Some((device, queue, name)) = crate::test_util::device(software) else {
            println!("SKIP cloud_shape ({software}): no adapter");
            continue;
        };
        let got = run(&device, &queue, &input);
        let mut worst = 0.0_f32;
        for (v, g) in input.iter().zip(&got) {
            let want = cumulus_density(v[0], v[1], v[2], v[3]);
            worst = worst.max((want - g[0]).abs());
            worst = worst.max((cumulus_shear(v[1]) - g[1]).abs());
            worst = worst.max((alto_density(v[0], v[2], v[3]) - g[2]).abs());
        }
        println!(
            "cloud shape on {name}: worst {worst:e} over {} points",
            input.len()
        );
        assert!(worst < 1.0e-4, "{name}: {worst}");
        ran += 1;
    }
    let _ = ran;
    // The shear: the drift at the base, a little faster with height, flat from 0.7 of the way up.
    assert_eq!(cumulus_shear(0.0), 1.0);
    assert!((cumulus_shear(0.7) - 1.4).abs() < 1e-6 && cumulus_shear(1.0) == cumulus_shear(0.7));
    assert!(cumulus_shear(0.5) > cumulus_shear(0.3));
    // The upper deck: clear sky where the cover is thin, a puff where it is strong, a thicker
    // cloud with the billow.
    assert_eq!(alto_density(0.2, 0.5, 0.5), 0.0);
    assert!(alto_density(1.2, 0.5, 0.5) > 0.99);
    assert!(alto_density(0.7, 0.5, 0.9) > alto_density(0.7, 0.5, 0.1));
    // The twin itself: flat base, a cloud only where the cover beats the rising threshold.
    assert_eq!(
        cumulus_density(0.5, 0.0, 0.5, 0.5),
        0.0,
        "no density at the very base"
    );
    assert!(
        cumulus_density(1.0, 0.1, 0.5, 0.5) > 0.9,
        "a strong cover fills the lower layer"
    );
    assert!(
        cumulus_density(0.3, 0.9, 0.5, 0.5) < 1.0e-3,
        "weak cover has no top"
    );
    assert!(
        cumulus_density(1.4, 0.8, 0.5, 0.5) > cumulus_density(0.7, 0.8, 0.5, 0.5),
        "stronger cover grows taller"
    );
}
