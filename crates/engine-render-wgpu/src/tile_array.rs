//! Tile arrays on the GPU (Phase 31, ADR-0046): a stack of equally sized `Rgba8Unorm` tiles that
//! an application uploads, fills from a compute program (a storage texture write or a buffer
//! copy, see `engine_render::choose_tile_output`), samples in compute and binds as a draw texture.
//! Nothing here knows what the tiles hold.

use std::collections::HashMap;

use engine_render::{ComputeProgram, ProgramBinding, RenderError, TileArrayDesc};

use crate::program::{err, map_wait};

/// The sampling kernel (`tile_array_sample.wgsl`).
pub const SAMPLE_WGSL: &str = include_str!("shaders/tile_array_sample.wgsl");

struct Array {
    desc: TileArrayDesc,
    texture: wgpu::Texture,
}

struct TexPipeline {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

/// All tile arrays of a backend and the pipelines that fill or sample them.
#[derive(Default)]
pub(crate) struct TileArrays {
    arrays: HashMap<u64, Array>,
    fill: HashMap<&'static str, TexPipeline>,
    sample: Option<TexPipeline>,
}

fn layer_extent(desc: TileArrayDesc, layers: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: desc.size,
        height: desc.size,
        depth_or_array_layers: layers,
    }
}

impl TileArrays {
    pub(crate) fn create(
        &mut self,
        device: &wgpu::Device,
        storage: bool,
        key: u64,
        desc: TileArrayDesc,
    ) -> Result<(), RenderError> {
        desc.validate()
            .map_err(|e| RenderError::Backend(e.to_string()))?;
        let max = device.limits();
        if desc.size > max.max_texture_dimension_2d || desc.layers > max.max_texture_array_layers {
            return Err(err("tile array exceeds the device texture limits"));
        }
        let mut usage = wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC;
        if storage {
            usage |= wgpu::TextureUsages::STORAGE_BINDING;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tile-array"),
            size: layer_extent(desc, desc.layers),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
        });
        if let Some(old) = self.arrays.insert(key, Array { desc, texture }) {
            old.texture.destroy();
        }
        Ok(())
    }

    pub(crate) fn release(&mut self, key: u64) -> bool {
        match self.arrays.remove(&key) {
            Some(a) => {
                a.texture.destroy();
                true
            }
            None => false,
        }
    }

    pub(crate) fn desc(&self, key: u64) -> Option<TileArrayDesc> {
        self.arrays.get(&key).map(|a| a.desc)
    }

    fn get(&self, key: u64) -> Result<&Array, RenderError> {
        self.arrays
            .get(&key)
            .ok_or_else(|| err("no tile array under this key"))
    }

    pub(crate) fn upload(
        &self,
        queue: &wgpu::Queue,
        key: u64,
        layer: u32,
        rgba8: &[u8],
    ) -> Result<(), RenderError> {
        let a = self.get(key)?;
        if layer >= a.desc.layers || rgba8.len() != a.desc.layer_bytes() {
            return Err(err("tile upload has a bad layer or size"));
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &a.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            rgba8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(a.desc.size * 4),
                rows_per_image: Some(a.desc.size),
            },
            layer_extent(a.desc, 1),
        );
        Ok(())
    }

    /// Copies `count` consecutive tiles of packed RGBA8 words from `src` (starting at byte 0) into layers `first..first + count`; GPU side, no readback.
    pub(crate) fn copy_from_buffer(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
        first: u32,
        count: u32,
        src: &wgpu::Buffer,
    ) -> Result<(), RenderError> {
        let a = self.get(key)?;
        let bytes = a.desc.layer_bytes() as u64 * u64::from(count);
        if first + count > a.desc.layers || bytes > src.size() {
            return Err(err("tile buffer copy is out of range"));
        }
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("tile-array-copy"),
        });
        enc.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: src,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(a.desc.size * 4),
                    rows_per_image: Some(a.desc.size),
                },
            },
            wgpu::TexelCopyTextureInfo {
                texture: &a.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: first,
                },
                aspect: wgpu::TextureAspect::All,
            },
            layer_extent(a.desc, count),
        );
        queue.submit(Some(enc.finish()));
        Ok(())
    }

    /// Blocking readback of one layer (tests, dumps and tools).
    pub(crate) fn read(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
        layer: u32,
    ) -> Result<Vec<u8>, RenderError> {
        let a = self.get(key)?;
        if layer >= a.desc.layers {
            return Err(err("layer out of range"));
        }
        let rd = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tile-array-read"),
            size: a.desc.layer_bytes() as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("tile-array-read"),
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &a.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &rd,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(a.desc.size * 4),
                    rows_per_image: Some(a.desc.size),
                },
            },
            layer_extent(a.desc, 1),
        );
        queue.submit(Some(enc.finish()));
        map_wait(device, &rd)
    }

    /// Copies one layer into a new `Rgba8UnormSrgb` draw texture (GPU side) and returns it, so a
    /// synthesised tile can be bound to a draw without a readback. The bytes are reinterpreted as
    /// sRGB, the convention of every engine texture.
    pub(crate) fn copy_layer_to_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
        layer: u32,
        label: &str,
    ) -> Result<wgpu::Texture, RenderError> {
        let a = self.get(key)?;
        if layer >= a.desc.layers {
            return Err(err("layer out of range"));
        }
        let dst = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: layer_extent(a.desc, 1),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("tile-array-to-texture"),
        });
        enc.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &a.texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            dst.as_image_copy(),
            layer_extent(a.desc, 1),
        );
        queue.submit(Some(enc.finish()));
        Ok(dst)
    }

    fn array_view(a: &Array) -> wgpu::TextureView {
        a.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    }

    /// Bilinear samples `(layer, u, v)` through the WGSL sampling kernel (blocking).
    pub(crate) fn sample(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
        queries: &[[f32; 3]],
    ) -> Result<Vec<[f32; 4]>, RenderError> {
        if queries.is_empty() {
            return Ok(Vec::new());
        }
        if self.sample.is_none() {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("tile-array-sample"),
                source: wgpu::ShaderSource::Wgsl(SAMPLE_WGSL.into()),
            });
            let buf = |i: u32, ro: bool| wgpu::BindGroupLayoutEntry {
                binding: i,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: ro },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            };
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("tile-array-sample"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    buf(1, true),
                    buf(2, false),
                ],
            });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("tile-array-sample"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("tile-array-sample"),
                layout: Some(&pl),
                module: &module,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
            self.sample = Some(TexPipeline { pipeline, layout });
        }
        let a = self.get(key)?;
        let view = Self::array_view(a);
        let p = self
            .sample
            .as_ref()
            .ok_or_else(|| err("no sample pipeline"))?;
        let q: Vec<f32> = queries
            .iter()
            .flat_map(|q| [q[0], q[1], q[2], 0.0])
            .collect();
        let qb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tile-array-queries"),
            size: (q.len() * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &qb,
            0,
            &q.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>(),
        );
        let size = (queries.len() * 16) as u64;
        let out = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tile-array-results"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let rd = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tile-array-results-rd"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tile-array-sample"),
            layout: &p.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: qb.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: out.as_entire_binding(),
                },
            ],
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("tile-array-sample"),
        });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("tile-array-sample"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((queries.len() as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&out, 0, &rd, 0, size);
        queue.submit(Some(enc.finish()));
        let raw = map_wait(device, &rd)?;
        Ok(raw
            .as_chunks::<16>()
            .0
            .iter()
            .map(|c| {
                let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
                [f(0), f(4), f(8), f(12)]
            })
            .collect())
    }

    /// Runs `program` once with `inputs` bound read-only at bindings `0..inputs.len()` and layer
    /// `0..layers` of the array written as a storage texture (`texture_storage_2d_array<rgba8unorm,
    /// write>`) at binding `inputs.len()`: the storage-texture output of a synthesising kernel.
    /// `program.bindings` must list `inputs.len()` read-only bindings.
    pub(crate) fn dispatch_into(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
        program: &'static ComputeProgram,
        inputs: &[&[u8]],
        groups: [u32; 3],
    ) -> Result<(), RenderError> {
        if program.bindings.len() != inputs.len()
            || program
                .bindings
                .iter()
                .any(|b| *b != ProgramBinding::ReadOnly)
        {
            return Err(err("texture programs take read-only storage inputs only"));
        }
        if inputs.iter().any(|d| d.is_empty() || d.len() % 4 != 0) {
            return Err(err("program input is empty or not a multiple of 4"));
        }
        self.get(key)?;
        if !self.fill.contains_key(program.name) {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(program.name),
                source: wgpu::ShaderSource::Wgsl(program.wgsl.into()),
            });
            let mut entries: Vec<wgpu::BindGroupLayoutEntry> = (0..inputs.len() as u32)
                .map(|i| wgpu::BindGroupLayoutEntry {
                    binding: i,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                })
                .collect();
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: inputs.len() as u32,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                },
                count: None,
            });
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(program.name),
                entries: &entries,
            });
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(program.name),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(program.name),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(program.entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });
            self.fill
                .insert(program.name, TexPipeline { pipeline, layout });
        }
        let p = &self.fill[program.name];
        let a = self.get(key)?;
        let view = Self::array_view(a);
        let bufs: Vec<wgpu::Buffer> = inputs
            .iter()
            .map(|d| {
                let b = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("tile-program-in"),
                    size: d.len() as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&b, 0, d);
                b
            })
            .collect();
        let mut entries: Vec<wgpu::BindGroupEntry> = bufs
            .iter()
            .enumerate()
            .map(|(i, b)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: inputs.len() as u32,
            resource: wgpu::BindingResource::TextureView(&view),
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(program.name),
            layout: &p.layout,
            entries: &entries,
        });
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some(program.name),
        });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(program.name),
                timestamp_writes: None,
            });
            pass.set_pipeline(&p.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        }
        queue.submit(Some(enc.finish()));
        Ok(())
    }
}
