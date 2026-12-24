//! Screen-space reflections on the GPU (v1.22, ADR-0129): copies the HDR colour, then one
//! fullscreen pass writes it back with the mirror rays that hit lit pixels swapped in for the sky
//! probe (`ssr.wgsl`, twin: `engine_render::ScreenSpaceReflections::apply_image`). Built on the
//! first frame that asks for it.

use crate::frame_counters::QueueCounted as _;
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
        queue.write_buffer_counted(&self.uniform, 0, bytemuck::bytes_of(&u));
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
/// arrays feed both.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{
        H, W, colour_target, depth_view, device, read_colours, texture, upload, worst,
    };
    use engine_render::{Environment, pack_surface};
    use glam::Vec3;
    use wgpu::TextureFormat as F;
    use wgpu::TextureUsages as U;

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

    /// Run the pass on `i` and read back the colour target.
    fn run_gpu(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        i: &Inputs,
        env: &Environment,
        s: &ScreenSpaceReflections,
    ) -> Vec<[f32; 3]> {
        let target = colour_target(device, queue, &i.src);
        let target_view = target.create_view(&Default::default());
        let gbuf = texture(
            device,
            "ssr-gbuf",
            F::Rgba32Float,
            U::TEXTURE_BINDING | U::COPY_DST,
        );
        let g: Vec<f32> = i.gbuf.iter().flatten().copied().collect();
        upload(queue, &gbuf, bytemuck::cast_slice(&g), 16);
        let gbuf_view = gbuf.create_view(&Default::default());
        let ibl = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ssr-ibl"),
            size: engine_render::IBL_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer_counted(&ibl, 0, bytemuck::cast_slice(&env.gpu_words()));
        let mut enc = device.create_command_encoder(&Default::default());
        let depth = depth_view(device, queue, &mut enc, &i.depth);
        SsrState::new(device, F::Rgba32Float).record(
            device,
            queue,
            &mut enc,
            s,
            &SsrInputs {
                frame: i.frame,
                ibl_intensity: 1.0,
                depth: &depth,
                gbuf: &gbuf_view,
                ibl: &ibl,
                size: (W as u32, H as u32),
            },
            &target,
            &target_view,
            None,
        );
        read_colours(device, queue, enc, &target)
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
            let (worst, at) = worst(&got, &want);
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
