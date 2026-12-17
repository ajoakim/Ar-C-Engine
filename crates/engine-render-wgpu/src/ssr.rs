//! Screen-space reflections on the GPU (v1.22, ADR-0129): copies the HDR colour, then one
//! fullscreen pass writes it back with the mirror rays that hit lit pixels swapped in for the sky
//! probe (`ssr.wgsl`, twin: `engine_render::ScreenSpaceReflections::apply_image`). Built on the
//! first frame that asks for it.

use engine_render::{ScreenSpaceReflections, SsrFrame};

const SHADER: &str = include_str!("shaders/ssr.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SsrU {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    /// Width, height, z_near, intensity of the sky probe.
    screen: [f32; 4],
    /// Intensity, max distance, thickness, max roughness.
    p: [f32; 4],
}

pub(crate) struct SsrState {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    copy: Option<((u32, u32), wgpu::Texture, wgpu::TextureView)>,
    format: wgpu::TextureFormat,
}

/// What the pass reads besides its own settings.
pub(crate) struct SsrInputs<'a> {
    pub frame: SsrFrame,
    /// Intensity the lit pass scaled the sky probe by.
    pub ibl_intensity: f32,
    pub depth: &'a wgpu::TextureView,
    pub gbuf: &'a wgpu::TextureView,
    pub ibl: &'a wgpu::Buffer,
    pub size: (u32, u32),
}

impl SsrState {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let tex = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let float = || tex(wgpu::TextureSampleType::Float { filterable: false });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssr"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, float()),
                entry(2, tex(wgpu::TextureSampleType::Depth)),
                entry(3, float()),
                entry(
                    4,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssr"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssr"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssr"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_ssr"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssr-uniform"),
            size: std::mem::size_of::<SsrU>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            uniform,
            copy: None,
            format,
        }
    }

    /// Copy `target_tex` (the HDR colour), then draw the reflected image onto `target`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        s: &ScreenSpaceReflections,
        inputs: &SsrInputs<'_>,
        target_tex: &wgpu::Texture,
        target: &wgpu::TextureView,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let size = inputs.size;
        if self.copy.as_ref().is_none_or(|c| c.0 != size) {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("ssr-scene-copy"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let v = t.create_view(&wgpu::TextureViewDescriptor::default());
            self.copy = Some((size, t, v));
        }
        let Some((_, tex, view)) = self.copy.as_ref() else {
            return;
        };
        encoder.copy_texture_to_texture(
            target_tex.as_image_copy(),
            tex.as_image_copy(),
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
        let u = SsrU {
            view_proj: inputs.frame.view_proj.to_cols_array_2d(),
            inv_view_proj: inputs.frame.inv_view_proj.to_cols_array_2d(),
            screen: [
                size.0 as f32,
                size.1 as f32,
                inputs.frame.z_near,
                inputs.ibl_intensity,
            ],
            p: [
                s.intensity,
                s.max_distance_m,
                s.thickness_m,
                s.max_roughness,
            ],
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ssr"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(inputs.depth),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(inputs.gbuf),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: inputs.ibl.as_entire_binding(),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ssr"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
}

/// Parity of the pass with its CPU twin on a synthetic frame (a glossy floor in front of a striped
/// wall, the floor's roughness rising across the picture): the same colour, depth and G-buffer
/// arrays feed both. The depth reaches the GPU through a `frag_depth` pass (`Depth32Float` cannot
/// be a copy destination).
#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::{Environment, pack_surface};
    use glam::Vec3;

    const W: usize = 64;
    const H: usize = 64;

    const DEPTH_WGSL: &str = r"
@group(0) @binding(0) var d: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) pos: vec4<f32>) -> @builtin(frag_depth) f32 {
  return textureLoad(d, vec2<i32>(pos.xy), 0).x;
}";

    struct Inputs {
        frame: SsrFrame,
        src: Vec<[f32; 3]>,
        depth: Vec<f32>,
        gbuf: Vec<[f32; 4]>,
    }

    fn scene() -> Inputs {
        let z_near = 0.1;
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(
            std::f32::consts::FRAC_PI_2,
            1.0,
            z_near,
        );
        let (mut src, mut depth, mut gbuf) = (vec![], vec![], vec![]);
        for y in 0..H {
            for x in 0..W {
                let ndc = (
                    (x as f32 + 0.5) / W as f32 * 2.0 - 1.0,
                    1.0 - (y as f32 + 0.5) / H as f32 * 2.0,
                );
                let dir = Vec3::new(ndc.0, ndc.1, -1.0);
                let t_floor = if dir.y < 0.0 { -1.0 / dir.y } else { f32::MAX };
                if t_floor < 6.0 {
                    depth.push(z_near / t_floor);
                    src.push([0.08, 0.09, 0.1]);
                    let rough = 0.08 + 0.4 * (x as f32 / W as f32);
                    gbuf.push([0.0, 1.0, 0.0, pack_surface(rough, 0.12)]);
                } else {
                    depth.push(z_near / 6.0);
                    let stripe = if (x / 6) % 2 == 0 { 1.0 } else { 0.25 };
                    src.push([stripe, 0.3 * stripe, 0.1 + 0.8 * (y as f32 / H as f32)]);
                    gbuf.push([0.0, 0.0, 1.0, 0.0]);
                }
            }
        }
        Inputs {
            frame: SsrFrame {
                view_proj: proj,
                inv_view_proj: proj.inverse(),
                z_near,
            },
            src,
            depth,
            gbuf,
        }
    }

    fn device(software: bool) -> Option<(wgpu::Device, wgpu::Queue, String)> {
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

    fn texture(
        device: &wgpu::Device,
        label: &str,
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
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

    fn upload(queue: &wgpu::Queue, t: &wgpu::Texture, bytes: &[u8], bpp: usize) {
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

    /// Run the pass on `i` and read back the colour target.
    fn run_gpu(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        i: &Inputs,
        env: &Environment,
        s: &ScreenSpaceReflections,
    ) -> Vec<[f32; 3]> {
        use wgpu::TextureFormat as F;
        use wgpu::TextureUsages as U;
        let f32s = |v: &[f32]| bytemuck::cast_slice::<f32, u8>(v).to_vec();
        let rgba: Vec<f32> = i.src.iter().flat_map(|c| [c[0], c[1], c[2], 1.0]).collect();
        let target = texture(
            device,
            "ssr-target",
            F::Rgba32Float,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST,
        );
        upload(queue, &target, &f32s(&rgba), 16);
        let target_view = target.create_view(&Default::default());
        let gbuf = texture(
            device,
            "ssr-gbuf",
            F::Rgba32Float,
            U::TEXTURE_BINDING | U::COPY_DST,
        );
        upload(
            queue,
            &gbuf,
            &f32s(&i.gbuf.iter().flatten().copied().collect::<Vec<_>>()),
            16,
        );
        let gbuf_view = gbuf.create_view(&Default::default());
        // Depth through a frag_depth pass from an R32Float copy.
        let dsrc = texture(
            device,
            "ssr-depth-src",
            F::R32Float,
            U::TEXTURE_BINDING | U::COPY_DST,
        );
        upload(queue, &dsrc, &f32s(&i.depth), 4);
        let depth = texture(
            device,
            "ssr-depth",
            F::Depth32Float,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
        );
        let depth_view = depth.create_view(&Default::default());
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssr-depth-fill"),
            source: wgpu::ShaderSource::Wgsl(DEPTH_WGSL.into()),
        });
        let dpipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssr-depth-fill"),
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
        let dgroup = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &dpipe.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &dsrc.create_view(&Default::default()),
                ),
            }],
        });
        let ibl = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssr-ibl"),
            size: engine_render::IBL_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ibl, 0, bytemuck::cast_slice(&env.gpu_words()));
        let mut state = SsrState::new(device, F::Rgba32Float);
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ssr-depth-fill"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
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
            rp.set_pipeline(&dpipe);
            rp.set_bind_group(0, &dgroup, &[]);
            rp.draw(0..3, 0..1);
        }
        state.record(
            device,
            queue,
            &mut enc,
            s,
            &SsrInputs {
                frame: i.frame,
                ibl_intensity: 1.0,
                depth: &depth_view,
                gbuf: &gbuf_view,
                ibl: &ibl,
                size: (W as u32, H as u32),
            },
            &target,
            &target_view,
            None,
        );
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssr-readback"),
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

    #[test]
    fn the_pass_matches_its_cpu_twin_on_hardware_and_the_software_adapter() {
        let env = Environment::from_radiance(&|d| {
            Vec3::new(0.15, 0.25, 0.45) + Vec3::new(0.3, 0.2, 0.1) * d.y.max(0.0)
        })
        .expect("environment");
        let s = ScreenSpaceReflections::default();
        let i = scene();
        let want = s.apply_image(&i.frame, &i.src, &i.depth, &i.gbuf, W, H, &env, 1.0);
        let changed = want
            .iter()
            .zip(&i.src)
            .filter(|(a, b)| (a[0] - b[0]).abs() + (a[2] - b[2]).abs() > 0.01)
            .count();
        assert!(changed > 200, "the scene reflects: {changed} pixels change");
        let mut ran = 0;
        for software in [false, true] {
            let _gate = software.then(crate::backend::SoftwareGate::enter);
            let Some((device, queue, name)) = device(software) else {
                println!("SKIP ssr parity (software {software}): no adapter");
                continue;
            };
            let got = run_gpu(&device, &queue, &i, &env, &s);
            let (mut worst, mut at) = (0.0_f32, 0);
            for (k, (g, w)) in got.iter().zip(&want).enumerate() {
                let d = (0..3).map(|c| (g[c] - w[c]).abs()).fold(0.0, f32::max);
                if d > worst {
                    (worst, at) = (d, k);
                }
            }
            println!(
                "{name}: worst difference {worst} at ({}, {}): gpu {:?} cpu {:?}; {changed} reflected pixels",
                at % W,
                at / W,
                got[at],
                want[at]
            );
            assert!(worst <= 1.0e-4, "{name}: worst difference {worst}");
            ran += 1;
        }
        if ran == 0 {
            println!("SKIP ssr parity: no adapter");
        }
    }
}
