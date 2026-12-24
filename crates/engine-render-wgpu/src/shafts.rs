//! Light shafts on the GPU (v1.22, ADR-0130): copies the HDR colour, then one fullscreen pass
//! writes it back with the radial sun march added (`shafts.wgsl`, twin:
//! `engine_render::LightShafts::apply_image`). Built on the first frame that asks for it.

use crate::frame_counters::QueueCounted as _;
use engine_render::LightShafts;

const SHADER: &str = include_str!("shaders/shafts.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ShaftsU {
    /// Sun pixel x, y, reach in pixels, density.
    sun: [f32; 4],
    /// Colour, intensity.
    color: [f32; 4],
    /// Decay, width, height.
    p: [f32; 4],
}

pub(crate) struct ShaftsState {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    copy: Option<((u32, u32), wgpu::Texture, wgpu::TextureView)>,
    format: wgpu::TextureFormat,
}

impl ShaftsState {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shafts"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shafts"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shafts"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shafts"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_shafts"),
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
            label: Some("shafts-uniform"),
            size: std::mem::size_of::<ShaftsU>() as u64,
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

    /// Copy `target_tex` (the HDR colour), then draw it with the shafts of `s` added onto
    /// `target`; `sun` is the sun's pixel (`LightShafts::sun_pixel`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        s: &LightShafts,
        sun: [f32; 2],
        depth: &wgpu::TextureView,
        size: (u32, u32),
        target_tex: &wgpu::Texture,
        target: &wgpu::TextureView,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        if self.copy.as_ref().is_none_or(|c| c.0 != size) {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shafts-scene-copy"),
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
        let (w, h) = (size.0 as f32, size.1 as f32);
        let u = ShaftsU {
            sun: [sun[0], sun[1], 0.75 * (w * w + h * h).sqrt(), s.density],
            color: [s.color[0], s.color[1], s.color[2], s.intensity],
            p: [s.decay, w, h, 0.0],
        };
        queue.write_buffer_counted(&self.uniform, 0, bytemuck::bytes_of(&u));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shafts"),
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
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shafts"),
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

/// Parity of the pass with its CPU twin on a synthetic frame: a sky with a row of pillars (the
/// gaps let sunlight through), the sun low and off-centre.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::{H, W, colour_target, depth_view, device, read_colours, worst};
    use engine_render::ShaftFrame;
    use glam::Vec3;
    use wgpu::TextureFormat as F;

    fn scene() -> (ShaftFrame, Vec<[f32; 3]>, Vec<f32>) {
        let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(
            std::f32::consts::FRAC_PI_2,
            1.0,
            0.1,
        );
        let (mut src, mut depth) = (vec![], vec![]);
        for y in 0..H {
            for x in 0..W {
                // Ground below row 44, pillars 5 px wide every 12 px up to row 44, sky elsewhere.
                let solid = y >= 44 || (y >= 14 && (x % 12) < 5);
                depth.push(if solid {
                    0.1 / (4.0 + (x % 7) as f32)
                } else {
                    0.0
                });
                src.push([0.05 + 0.002 * x as f32, 0.04, 0.03 + 0.002 * y as f32]);
            }
        }
        (ShaftFrame { view_proj: proj }, src, depth)
    }

    #[test]
    fn the_pass_matches_its_cpu_twin_on_hardware_and_the_software_adapter() {
        let s = LightShafts {
            intensity: 1.5,
            sun_dir: Vec3::new(0.35, 0.28, -1.0).normalize().to_array(),
            color: [1.0, 0.8, 0.55],
            ..LightShafts::default()
        };
        let (frame, src, depth) = scene();
        let sun = s.sun_pixel(&frame, W, H).expect("sun in front");
        let want = s.apply_image(&frame, &src, &depth, W, H);
        let changed = want
            .iter()
            .zip(&src)
            .filter(|(a, b)| (a[0] - b[0]).abs() > 0.02)
            .count();
        assert!(changed > 1500, "the shafts show: {changed} pixels change");
        let mut ran = 0;
        for software in [false, true] {
            let _gate = software.then(crate::backend::SoftwareGate::enter);
            let Some((device, queue, name)) = device(software) else {
                println!("SKIP shafts parity (software {software}): no adapter");
                continue;
            };
            let target = colour_target(&device, &queue, &src);
            let view = target.create_view(&Default::default());
            let mut enc = device.create_command_encoder(&Default::default());
            let depth_v = depth_view(&device, &queue, &mut enc, &depth);
            ShaftsState::new(&device, F::Rgba32Float).record(
                &device,
                &queue,
                &mut enc,
                &s,
                sun,
                &depth_v,
                (W as u32, H as u32),
                &target,
                &view,
                None,
            );
            let got = read_colours(&device, &queue, enc, &target);
            let (worst, at) = worst(&got, &want);
            println!(
                "{name}: worst difference {worst} at ({}, {}): gpu {:?} cpu {:?}; {changed} shaft pixels",
                at % W,
                at / W,
                got[at],
                want[at]
            );
            assert!(worst <= 1.0e-4, "{name}: worst difference {worst}");
            ran += 1;
        }
        if ran == 0 {
            println!("SKIP shafts parity: no adapter");
        }
    }
}
