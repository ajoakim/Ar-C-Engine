//! Helpers of the in-crate GPU parity tests (ssr, shafts): a device on the hardware or the software
//! adapter, `W` x `H` textures written from CPU arrays, a depth buffer filled through a
//! `frag_depth` pass (`Depth32Float` cannot be a copy destination) and a readback of a
//! `Rgba32Float` target.

use wgpu::TextureFormat as F;
use wgpu::TextureUsages as U;

pub(crate) const W: usize = 64;
pub(crate) const H: usize = 64;

const DEPTH_WGSL: &str = r"
@group(0) @binding(0) var d: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @builtin(frag_depth) f32 {
  return textureLoad(d, vec2<i32>(pos.xy), 0).x;
}";

/// A device on the hardware adapter, or on the software one when `software`; `None` for none or a
/// paravirtual one.
pub(crate) fn device(software: bool) -> Option<(wgpu::Device, wgpu::Queue, String)> {
    let instance = wgpu::Instance::new(crate::backend::instance_descriptor(software));
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        force_fallback_adapter: software,
        ..Default::default()
    }))
    .ok()?;
    let info = adapter.get_info();
    if info.name.to_lowercase().contains("paravirtual") {
        return None;
    }
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some((device, queue, format!("{} ({:?})", info.name, info.backend)))
}

pub(crate) fn texture(device: &wgpu::Device, label: &str, format: F, usage: U) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

pub(crate) fn upload(queue: &wgpu::Queue, t: &wgpu::Texture, bytes: &[u8], bpp: usize) {
    queue.write_texture(
        t.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some((W * bpp) as u32),
            rows_per_image: Some(H as u32),
        },
        wgpu::Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
    );
}

/// The `Rgba32Float` colour target holding `rgb` (alpha 1).
pub(crate) fn colour_target(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    rgb: &[[f32; 3]],
) -> wgpu::Texture {
    let t = texture(
        device,
        "test-target",
        F::Rgba32Float,
        U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST,
    );
    let data: Vec<f32> = rgb.iter().flat_map(|c| [c[0], c[1], c[2], 1.0]).collect();
    upload(queue, &t, bytemuck::cast_slice(&data), 16);
    t
}

/// A `Depth32Float` texture holding `depth` exactly (through a `frag_depth` pass into `enc`).
pub(crate) fn depth_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    enc: &mut wgpu::CommandEncoder,
    depth: &[f32],
) -> wgpu::TextureView {
    let src = texture(
        device,
        "test-depth-src",
        F::R32Float,
        U::TEXTURE_BINDING | U::COPY_DST,
    );
    upload(queue, &src, bytemuck::cast_slice(depth), 4);
    let tex = texture(
        device,
        "test-depth",
        F::Depth32Float,
        U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
    );
    let view = tex.create_view(&Default::default());
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("test-depth-fill"),
        source: wgpu::ShaderSource::Wgsl(DEPTH_WGSL.into()),
    });
    let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("test-depth-fill"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: F::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&src.create_view(&Default::default())),
        }],
    });
    let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("test-depth-fill"),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: &view,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    rp.set_pipeline(&pipe);
    rp.set_bind_group(0, &group, &[]);
    rp.draw(0..3, 0..1);
    drop(rp);
    view
}

/// Submit `enc` and read the `Rgba32Float` `target` back as colours.
pub(crate) fn read_colours(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut enc: wgpu::CommandEncoder,
    target: &wgpu::Texture,
) -> Vec<[f32; 3]> {
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("test-readback"),
        size: (W * H * 16) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((W * 16) as u32),
                rows_per_image: Some(H as u32),
            },
        },
        wgpu::Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([enc.finish()]);
    buf.slice(..)
        .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let data = buf.slice(..).get_mapped_range().expect("range");
    let px: &[f32] = bytemuck::cast_slice(&data);
    px.chunks(4).map(|c| [c[0], c[1], c[2]]).collect()
}

/// The worst per-channel difference and where it is.
pub(crate) fn worst(got: &[[f32; 3]], want: &[[f32; 3]]) -> (f32, usize) {
    let (mut worst, mut at) = (0.0_f32, 0);
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        let d = (0..3).map(|c| (g[c] - w[c]).abs()).fold(0.0, f32::max);
        if d > worst {
            (worst, at) = (d, k);
        }
    }
    (worst, at)
}
