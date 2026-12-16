//! Weighted blended order-independent transparency on the GPU (Phase 27, ADR-0040): the
//! accumulation and revealage targets, the per-source-pipeline `fs_oit` pipelines and the resolve
//! onto the composited HDR image. The maths is `engine_render::oit_weight` / `oit_resolve`. Built
//! lazily on the first frame with transparent draws.

use std::collections::HashMap;

use engine_render::{PipelineDesc, PipelineId, RenderError};

use crate::pipeline::{BindGroupLayouts, create_oit_pipeline};

const SHADER_RESOLVE: &str = include_str!("shaders/oit_resolve.wgsl");
/// Accumulation and revealage formats. Blending overlapping fragments in half precision leaves
/// order-dependent rounding that a run-to-run change of the hardware's blend order turns into
/// one-level differences between identical renders (village smoke, ADR-0113), so a device that
/// can blend 32-bit floats accumulates in them; the rest fall back to half precision.
const ACCUM_HALF: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const REVEAL_HALF: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const ACCUM_WIDE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const REVEAL_WIDE: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

struct Target {
    size: (u32, u32),
    accum: wgpu::TextureView,
    reveal: wgpu::TextureView,
}

pub(crate) struct OitState {
    target: Option<Target>,
    pipelines: HashMap<PipelineId, wgpu::RenderPipeline>,
    layout: wgpu::BindGroupLayout,
    resolve: wgpu::RenderPipeline,
    formats: (wgpu::TextureFormat, wgpu::TextureFormat),
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

impl OitState {
    pub(crate) fn new(device: &wgpu::Device, hdr: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("oit-resolve"),
            source: wgpu::ShaderSource::Wgsl(SHADER_RESOLVE.into()),
        });
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("oit-resolve"),
            entries: &[tex(0), tex(1)],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("oit-resolve"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        // out = src.rgb * 1 + dst * src.a: the average colour by coverage over the image.
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::SrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let resolve = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("oit-resolve"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_resolve"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let formats = if device
            .features()
            .contains(wgpu::Features::FLOAT32_BLENDABLE)
        {
            (ACCUM_WIDE, REVEAL_WIDE)
        } else {
            (ACCUM_HALF, REVEAL_HALF)
        };
        Self {
            formats,
            target: None,
            pipelines: HashMap::new(),
            layout,
            resolve,
        }
    }

    pub(crate) fn describe_formats(&self) -> String {
        format!("{:?} and {:?}", self.formats.0, self.formats.1)
    }

    /// Targets of `size` (recreated on a change).
    pub(crate) fn ensure(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.target.as_ref().map(|t| t.size) != Some(size) {
            self.target = Some(Target {
                size,
                accum: texture(device, "oit-accum", size, self.formats.0),
                reveal: texture(device, "oit-reveal", size, self.formats.1),
            });
        }
    }

    /// The `fs_oit` pipeline of source pipeline `id`, built on first use.
    pub(crate) fn pipeline(
        &mut self,
        device: &wgpu::Device,
        id: PipelineId,
        desc: &PipelineDesc,
        layouts: &BindGroupLayouts,
    ) -> Result<(), RenderError> {
        if let std::collections::hash_map::Entry::Vacant(v) = self.pipelines.entry(id) {
            v.insert(create_oit_pipeline(device, desc, layouts, self.formats)?);
        }
        Ok(())
    }

    pub(crate) fn pipeline_of(&self, id: PipelineId) -> Option<&wgpu::RenderPipeline> {
        self.pipelines.get(&id)
    }

    pub(crate) fn views(&self) -> Option<(&wgpu::TextureView, &wgpu::TextureView)> {
        self.target.as_ref().map(|t| (&t.accum, &t.reveal))
    }

    /// Blend the resolved transparent layer over `image`.
    pub(crate) fn record_resolve(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        image: &wgpu::TextureView,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let Some(t) = self.target.as_ref() else {
            return;
        };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("oit-resolve"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&t.accum),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&t.reveal),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("oit-resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: image,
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
        rp.set_pipeline(&self.resolve);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
}
