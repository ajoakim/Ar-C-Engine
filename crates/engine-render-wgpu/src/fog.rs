//! Froxel volumetric fog on the GPU (Phase 28, VOL-01, VOL-02, ADR-0043): three compute kernels on
//! the Phase 23 framework (`fog-inject`, `fog-light`, `fog-integrate`) over flat storage buffers
//! and the `fog-apply` fullscreen pass that blends `scene * T + L` onto the colour target. The
//! maths of the integration is `engine_render::fog_integrate_ray` (the CPU twin). Built lazily on
//! the first frame that asks for it.

use crate::frame_counters::QueueCounted as _;
use std::sync::Arc;

use engine_render::{FogSettings, MAX_FOG_LAYERS, PostSettings};

use crate::compute::{Binding, Kernel, KernelCache};

const COMMON: &str = include_str!("shaders/fog_common.wgsl");
const INJECT: &str = include_str!("shaders/fog_inject.wgsl");
const LIGHT: &str = include_str!("shaders/fog_light.wgsl");
const INTEGRATE: &str = include_str!("shaders/fog_integrate.wgsl");
const APPLY: &str = include_str!("shaders/fog_apply.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FogU {
    inv_vp: [[f32; 4]; 4],
    prev_vp: [[f32; 4]; 4],
    motion: [f32; 4],
    grid: [u32; 4],
    depth: [f32; 4],
    dens: [f32; 4],
    albedo: [f32; 4],
    up: [f32; 4],
    layers: [[f32; 4]; MAX_FOG_LAYERS],
    counts: [u32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ApplyU {
    inv_vp: [[f32; 4]; 4],
    grid: [u32; 4],
    depth: [f32; 4],
    screen: [f32; 4],
}

/// The buffers and textures the light kernel shares with the lit shader's frame group.
pub(crate) struct LightInputs<'a> {
    pub frame: &'a wgpu::Buffer,
    pub lights: &'a wgpu::Buffer,
    pub shadow: &'a wgpu::Buffer,
    pub shadow_view: &'a wgpu::TextureView,
    pub cmp: &'a wgpu::Sampler,
    pub pool: &'a wgpu::Buffer,
    pub cluster: &'a wgpu::Buffer,
    pub ext: &'a wgpu::Buffer,
}

type Timestamp<'a> = Option<(&'a wgpu::QuerySet, u32, u32)>;

pub(crate) struct FogState {
    inject: Arc<Kernel>,
    light: Arc<Kernel>,
    integrate: Arc<Kernel>,
    apply: wgpu::RenderPipeline,
    apply_layout: wgpu::BindGroupLayout,
    apply_uniform: wgpu::Buffer,
    uniform: wgpu::Buffer,
    grid: [u32; 3],
    media: wgpu::Buffer,
    lit: [wgpu::Buffer; 2],
    volume: wgpu::Buffer,
    inject_group: wgpu::BindGroup,
    integrate_groups: [wgpu::BindGroup; 2],
    /// Index of the buffer the light kernel writes this frame (the other one is the history).
    cur: usize,
    /// Whether the previous frame ran the fog with this grid and size.
    hist_ok: bool,
    /// Whether this frame reads the history.
    use_hist: bool,
    size: (u32, u32),
}

fn volume_buffer(device: &wgpu::Device, label: &str, grid: [u32; 3]) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: u64::from(grid[0]) * u64::from(grid[1]) * u64::from(grid[2]) * 16,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// Radical inverse in base 2 (Halton), in [0, 1).
fn halton2(mut i: u32) -> f32 {
    let mut f = 0.5;
    let mut r = 0.0;
    while i > 0 {
        if i & 1 == 1 {
            r += f;
        }
        f *= 0.5;
        i >>= 1;
    }
    r
}

impl FogState {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, grid: [u32; 3]) -> Self {
        let mut cache = KernelCache::default();
        let src = |k: &str| format!("{COMMON}{k}");
        let inject = cache.get(
            device,
            "fog-inject",
            &src(INJECT),
            &[Binding::Uniform, Binding::StorageReadWrite],
        );
        let light = cache.get(
            device,
            "fog-light",
            &src(LIGHT),
            &[
                Binding::Uniform,
                Binding::Uniform,
                Binding::Uniform,
                Binding::Uniform,
                Binding::DepthArray,
                Binding::SamplerComparison,
                Binding::StorageRead,
                Binding::StorageRead,
                Binding::Uniform,
                Binding::StorageRead,
                Binding::StorageRead,
                Binding::StorageReadWrite,
            ],
        );
        let integrate = cache.get(
            device,
            "fog-integrate",
            &src(INTEGRATE),
            &[
                Binding::Uniform,
                Binding::StorageRead,
                Binding::StorageReadWrite,
            ],
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fog-uniform"),
            size: std::mem::size_of::<FogU>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let apply_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fog-apply-uniform"),
            size: std::mem::size_of::<ApplyU>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let apply_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("fog-apply"),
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
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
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
            label: Some("fog-apply"),
            source: wgpu::ShaderSource::Wgsl(APPLY.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fog-apply"),
            bind_group_layouts: &[Some(&apply_layout)],
            immediate_size: 0,
        });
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
        let apply = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fog-apply"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_full"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_apply"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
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
        let media = volume_buffer(device, "fog-media", grid);
        let lit = [
            volume_buffer(device, "fog-light-a", grid),
            volume_buffer(device, "fog-light-b", grid),
        ];
        let volume = volume_buffer(device, "fog-volume", grid);
        let inject_group = inject.bind(device, &[&uniform, &media]);
        let integrate_groups = [
            integrate.bind(device, &[&uniform, &lit[0], &volume]),
            integrate.bind(device, &[&uniform, &lit[1], &volume]),
        ];
        Self {
            inject,
            light,
            integrate,
            apply,
            apply_layout,
            apply_uniform,
            uniform,
            grid,
            media,
            lit,
            volume,
            inject_group,
            integrate_groups,
            cur: 0,
            hist_ok: false,
            use_hist: false,
            size: (0, 0),
        }
    }

    /// The grid the buffers were built for.
    pub(crate) fn grid(&self) -> [u32; 3] {
        self.grid
    }

    /// The integrated volume buffer (for tests).
    pub(crate) fn volume(&self) -> &wgpu::Buffer {
        &self.volume
    }

    /// The previous frame did not run the fog (or something incomparable happened).
    pub(crate) fn invalidate(&mut self) {
        self.hist_ok = false;
    }

    /// Write this frame's uniform and decide whether the history may be read.
    pub(crate) fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        fog: &FogSettings,
        post: &PostSettings,
        size: (u32, u32),
    ) {
        self.use_hist =
            self.hist_ok && !post.history_reset && fog.history_weight > 0.0 && size == self.size;
        self.size = size;
        let jitter = if fog.history_weight > 0.0 {
            halton2((post.frame_index % 16) as u32 + 1)
        } else {
            0.5
        };
        let mut layers = [[0.0f32; 4]; MAX_FOG_LAYERS];
        for (slot, l) in layers.iter_mut().zip(&fog.layers) {
            *slot = [
                l.density_per_m,
                l.base_m,
                l.falloff_per_m,
                l.top_m.min(1.0e30),
            ];
        }
        let m = post.camera_motion_m;
        let u = FogU {
            inv_vp: post.inv_view_proj.to_cols_array_2d(),
            prev_vp: post.prev_view_proj.to_cols_array_2d(),
            motion: [m[0], m[1], m[2], f32::from(u8::from(self.use_hist))],
            grid: [fog.grid[0], fog.grid[1], fog.grid[2], 0],
            depth: [
                fog.near_m,
                fog.max_distance_m,
                (fog.max_distance_m / fog.near_m).ln(),
                fog.history_weight,
            ],
            dens: [
                fog.density,
                fog.anisotropy,
                fog.camera_height_m,
                fog.ambient,
            ],
            albedo: [fog.albedo[0], fog.albedo[1], fog.albedo[2], jitter],
            up: [fog.up[0], fog.up[1], fog.up[2], 0.0],
            layers,
            counts: [fog.layers.len() as u32, 0, 0, 0],
        };
        queue.write_buffer_counted(&self.uniform, 0, bytemuck::bytes_of(&u));
        queue.write_buffer_counted(
            &self.apply_uniform,
            0,
            bytemuck::bytes_of(&ApplyU {
                inv_vp: u.inv_vp,
                grid: u.grid,
                depth: [u.depth[0], u.depth[1], u.depth[2], 0.0],
                screen: [1.0 / size.0 as f32, 1.0 / size.1 as f32, 0.0, 0.0],
            }),
        );
    }

    fn groups(&self) -> [u32; 3] {
        [
            self.grid[0].div_ceil(4),
            self.grid[1].div_ceil(4),
            self.grid[2].div_ceil(4),
        ]
    }

    pub(crate) fn record_inject(&self, encoder: &mut wgpu::CommandEncoder, ts: Timestamp<'_>) {
        self.inject
            .dispatch(encoder, &self.inject_group, self.groups(), ts);
    }

    pub(crate) fn record_light(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        r: &LightInputs<'_>,
        ts: Timestamp<'_>,
    ) {
        let group = self.light.bind_resources(
            device,
            &[
                self.uniform.as_entire_binding(),
                r.frame.as_entire_binding(),
                r.lights.as_entire_binding(),
                r.shadow.as_entire_binding(),
                wgpu::BindingResource::TextureView(r.shadow_view),
                wgpu::BindingResource::Sampler(r.cmp),
                r.pool.as_entire_binding(),
                r.cluster.as_entire_binding(),
                r.ext.as_entire_binding(),
                self.media.as_entire_binding(),
                self.lit[1 - self.cur].as_entire_binding(),
                self.lit[self.cur].as_entire_binding(),
            ],
        );
        self.light.dispatch(encoder, &group, self.groups(), ts);
    }

    pub(crate) fn record_integrate(&self, encoder: &mut wgpu::CommandEncoder, ts: Timestamp<'_>) {
        self.integrate.dispatch(
            encoder,
            &self.integrate_groups[self.cur],
            [self.grid[0].div_ceil(8), self.grid[1].div_ceil(8), 1],
            ts,
        );
    }

    /// The frame's volume is done: it becomes the history of the next one.
    pub(crate) fn finish_frame(&mut self) {
        self.cur = 1 - self.cur;
        self.hist_ok = true;
    }

    /// Blend the volume onto `target` (which holds the sky and scene colour).
    pub(crate) fn record_apply(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        ts: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fog-apply"),
            layout: &self.apply_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.apply_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.volume.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("fog-apply"),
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
        rp.set_pipeline(&self.apply);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
}
