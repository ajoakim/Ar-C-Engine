//! Temporal denoiser for the ray-traced visibility (plan 16-04c).
//!
//! The trace pass takes few rays per pixel with a blue-noise rotation that changes every frame.
//! Two compute passes turn that into a stable image:
//!
//! 1. temporal: the previous frame's accumulated visibility is fetched at the reprojected pixel
//!    (positions are camera-relative and reprojected with the f64-derived camera motion, never
//!    with planet-centred f32), rejected on an off-screen or depth-mismatched hit and clamped to
//!    the 3x3 range of the new samples, then blended with a fixed alpha;
//! 2. spatial: a 5x5 depth- and normal-aware filter, plus a hole fill of the mirror-ray hits.
//!
//! The reflection hit texture is never accumulated over time (a hit distance cannot be averaged).
//! Blue noise: void-and-cluster (Ulichney 1993), generated once in code.

use crate::frame_counters::QueueCounted as _;
use crate::post::PostUniform;
use crate::rt::{REFL_FORMAT, RtTrace};
use engine_render::PostSettings;

const SHADER_ATMOSPHERE: &str = include_str!("shaders/atmosphere.wgsl");
const SHADER_DENOISE: &str = include_str!("shaders/rt_denoise.wgsl");

/// Side of the blue-noise tile.
pub(crate) const BLUE_SIZE: usize = 64;
const CELLS: usize = BLUE_SIZE * BLUE_SIZE;
const KERNEL_R: i32 = 6;
const SIGMA: f32 = 1.5;
/// Temporal blend weight of the new sample.
const ALPHA: f32 = 0.1;
/// Blend weight right after the sun or moon moved: history is a different light.
const ALPHA_LIGHT_CHANGE: f32 = 0.5;
/// Light direction change (sine of the angle, 0.05 degrees) that counts as a change.
const LIGHT_CHANGE_SIN: f32 = 8.7e-4;

/// Gaussian energy field of the points of a toroidal binary pattern.
struct Field {
    on: Vec<bool>,
    energy: Vec<f32>,
    kernel: Vec<f32>,
}

impl Field {
    fn new() -> Self {
        let w = (2 * KERNEL_R + 1) as usize;
        let mut kernel = vec![0.0; w * w];
        for dy in -KERNEL_R..=KERNEL_R {
            for dx in -KERNEL_R..=KERNEL_R {
                let d2 = (dx * dx + dy * dy) as f32;
                kernel[(dy + KERNEL_R) as usize * w + (dx + KERNEL_R) as usize] =
                    (-d2 / (2.0 * SIGMA * SIGMA)).exp();
            }
        }
        Self {
            on: vec![false; CELLS],
            energy: vec![0.0; CELLS],
            kernel,
        }
    }

    fn set(&mut self, i: usize, on: bool) {
        self.on[i] = on;
        let sign = if on { 1.0 } else { -1.0 };
        let (x, y) = ((i % BLUE_SIZE) as i32, (i / BLUE_SIZE) as i32);
        let w = (2 * KERNEL_R + 1) as usize;
        let n = BLUE_SIZE as i32;
        for dy in -KERNEL_R..=KERNEL_R {
            for dx in -KERNEL_R..=KERNEL_R {
                let j =
                    (y + dy).rem_euclid(n) as usize * BLUE_SIZE + (x + dx).rem_euclid(n) as usize;
                self.energy[j] +=
                    sign * self.kernel[(dy + KERNEL_R) as usize * w + (dx + KERNEL_R) as usize];
            }
        }
    }

    /// Set point with the highest energy (the tightest cluster).
    fn tightest(&self) -> usize {
        let mut best = (usize::MAX, f32::MIN);
        for i in (0..CELLS).filter(|&i| self.on[i]) {
            if self.energy[i] > best.1 {
                best = (i, self.energy[i]);
            }
        }
        best.0
    }

    /// Unset cell with the lowest energy (the largest void).
    fn void(&self) -> usize {
        let mut best = (usize::MAX, f32::MAX);
        for i in (0..CELLS).filter(|&i| !self.on[i]) {
            if self.energy[i] < best.1 {
                best = (i, self.energy[i]);
            }
        }
        best.0
    }
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Void-and-cluster ranks: a permutation of `0..4096` over a 64x64 toroidal tile.
pub(crate) fn blue_noise_ranks(seed: u64) -> Vec<u16> {
    let mut rng = seed;
    let mut f = Field::new();
    let n0 = CELLS / 10;
    let mut placed = 0;
    while placed < n0 {
        let i = (splitmix(&mut rng) % CELLS as u64) as usize;
        if !f.on[i] {
            f.set(i, true);
            placed += 1;
        }
    }
    // Relax the prototype pattern until the tightest cluster is also the largest void.
    for _ in 0..CELLS * 4 {
        let c = f.tightest();
        f.set(c, false);
        let v = f.void();
        f.set(v, true);
        if v == c {
            break;
        }
    }
    let mut ranks = vec![0u16; CELLS];
    // Phase 1: remove points from the prototype, the last removed gets rank 0.
    let mut g = Field::new();
    g.on.clone_from(&f.on);
    g.energy.clone_from(&f.energy);
    for r in (0..n0).rev() {
        let c = g.tightest();
        g.set(c, false);
        ranks[c] = r as u16;
    }
    // Phases 2 and 3: insert at the largest void until the tile is full.
    for r in n0..CELLS {
        let v = f.void();
        f.set(v, true);
        ranks[v] = r as u16;
    }
    ranks
}

/// The 64x64 blue-noise tile as bytes (rank / 16).
pub(crate) fn blue_noise_64(seed: u64) -> Vec<u8> {
    blue_noise_ranks(seed)
        .iter()
        .map(|&r| (r >> 4) as u8)
        .collect()
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DenoiseUniform {
    /// Camera-relative view-projection of the previous frame.
    prev_view_proj: [[f32; 4]; 4],
    /// Camera motion since the previous frame (xyz, metres) and the blend weight of new samples.
    motion: [f32; 4],
    /// x: history unusable (1), yzw unused.
    params: [f32; 4],
}

const HIST_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DIST_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

type TexView = (wgpu::Texture, wgpu::TextureView);

fn target(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> TexView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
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
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn read_tex(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn write_tex(binding: u32, format: wgpu::TextureFormat) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

fn entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

/// A graph `History` resource: two copies of a texture that swap roles every time the pass that
/// owns it runs, so the previous result is readable while the new one is written. Which copy is
/// read and written comes from the graph's `history_parity`.
struct HistoryPair {
    tex: [TexView; 2],
    writes: u64,
}

impl HistoryPair {
    fn new(a: TexView, b: TexView) -> Self {
        Self {
            tex: [a, b],
            writes: 0,
        }
    }

    /// `(read, write)` copy indices for the next write.
    fn parity(&self) -> (usize, usize) {
        engine_render::CompiledGraph::history_parity(self.writes)
    }

    fn advance(&mut self) {
        self.writes += 1;
    }
}

/// History textures, the two filter passes and the previous frame's camera state.
pub(crate) struct Denoiser {
    size: (u32, u32),
    pipe_temporal: wgpu::ComputePipeline,
    pipe_spatial: wgpu::ComputePipeline,
    layout0: wgpu::BindGroupLayout,
    layout_t: wgpu::BindGroupLayout,
    layout_s: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    /// Accumulated visibility and the view distance of each pixel, ping-pong.
    hist: HistoryPair,
    dist: HistoryPair,
    vis_out: TexView,
    refl_out: TexView,
    prev_view_proj: Option<[[f32; 4]; 4]>,
    prev_lights: Option<([f32; 3], [f32; 3])>,
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1.0e-9 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        v
    }
}

/// Sine of the angle between two unit vectors.
fn sin_between(a: [f32; 3], b: [f32; 3]) -> f32 {
    let c = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt()
}

impl Denoiser {
    pub(crate) fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let compute = wgpu::ShaderStages::COMPUTE;
        let layout0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("denoise-layout0"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: compute,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<PostUniform>() as u64
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                read_tex(5),
            ],
        });
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: compute,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(
                    std::mem::size_of::<DenoiseUniform>() as u64
                ),
            },
            count: None,
        };
        let layout_t = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("denoise-layout-temporal"),
            entries: &[
                uniform_entry,
                read_tex(1),
                read_tex(2),
                read_tex(3),
                write_tex(4, HIST_FORMAT),
                write_tex(5, DIST_FORMAT),
            ],
        });
        let layout_s = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("denoise-layout-spatial"),
            entries: &[
                uniform_entry,
                read_tex(6),
                read_tex(7),
                read_tex(8),
                write_tex(9, HIST_FORMAT),
                write_tex(10, REFL_FORMAT),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rt-denoise"),
            source: wgpu::ShaderSource::Wgsl(format!("{SHADER_ATMOSPHERE}{SHADER_DENOISE}").into()),
        });
        let pipeline = |label: &str, entry: &str, l2: &wgpu::BindGroupLayout| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(&layout0), None, Some(l2)],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
        };
        Self {
            size,
            pipe_temporal: pipeline("rt-denoise-temporal", "cs_temporal", &layout_t),
            pipe_spatial: pipeline("rt-denoise-spatial", "cs_spatial", &layout_s),
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("rt-denoise-uniform"),
                size: std::mem::size_of::<DenoiseUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            hist: HistoryPair::new(
                target(device, "rt-history-a", size, HIST_FORMAT),
                target(device, "rt-history-b", size, HIST_FORMAT),
            ),
            dist: HistoryPair::new(
                target(device, "rt-distance-a", size, DIST_FORMAT),
                target(device, "rt-distance-b", size, DIST_FORMAT),
            ),
            vis_out: target(device, "rt-visibility-denoised", size, HIST_FORMAT),
            refl_out: target(device, "rt-reflection-filled", size, REFL_FORMAT),
            layout0,
            layout_t,
            layout_s,
            prev_view_proj: None,
            prev_lights: None,
        }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Drop the history (the next frame is a single-frame result).
    pub(crate) fn invalidate(&mut self) {
        self.prev_view_proj = None;
    }

    /// Denoised visibility and filled reflection hits, valid after `record`.
    pub(crate) fn views(&self) -> (&wgpu::TextureView, &wgpu::TextureView) {
        (&self.vis_out.1, &self.refl_out.1)
    }

    /// Record both passes over the trace output. `ts` is an optional `(set, begin, end)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        post_uniform: &wgpu::Buffer,
        pu: &PostUniform,
        post: &PostSettings,
        depth: &wgpu::TextureView,
        gbuf: &wgpu::TextureView,
        trace: &RtTrace,
        ts: Option<(&wgpu::QuerySet, u32, u32)>,
    ) {
        let lights = (
            unit([pu.a_sun[0], pu.a_sun[1], pu.a_sun[2]]),
            unit([pu.m0[0], pu.m0[1], pu.m0[2]]),
        );
        let light_moved = self.prev_lights.is_some_and(|(s, m)| {
            sin_between(s, lights.0) > LIGHT_CHANGE_SIN
                || sin_between(m, lights.1) > LIGHT_CHANGE_SIN
        });
        let reset = post.history_reset || self.prev_view_proj.is_none();
        let m = post.camera_motion_m;
        let u = DenoiseUniform {
            prev_view_proj: self.prev_view_proj.unwrap_or(pu.view_proj),
            motion: [
                m[0],
                m[1],
                m[2],
                if light_moved {
                    ALPHA_LIGHT_CHANGE
                } else {
                    ALPHA
                },
            ],
            params: [f32::from(u8::from(reset)), 0.0, 0.0, 0.0],
        };
        queue.write_buffer_counted(&self.uniform, 0, bytemuck::bytes_of(&u));
        self.prev_view_proj = Some(pu.view_proj);
        self.prev_lights = Some(lights);
        let (prev, cur) = self.hist.parity();
        self.hist.advance();
        self.dist.advance();
        let (vis_raw, refl_raw) = trace.views();
        let g0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt-denoise-group0"),
            layout: &self.layout0,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: post_uniform.as_entire_binding(),
                },
                entry(4, depth),
                entry(5, gbuf),
            ],
        });
        let ub = wgpu::BindGroupEntry {
            binding: 0,
            resource: self.uniform.as_entire_binding(),
        };
        let gt = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt-denoise-temporal"),
            layout: &self.layout_t,
            entries: &[
                ub.clone(),
                entry(1, vis_raw),
                entry(2, &self.hist.tex[prev].1),
                entry(3, &self.dist.tex[prev].1),
                entry(4, &self.hist.tex[cur].1),
                entry(5, &self.dist.tex[cur].1),
            ],
        });
        let gs = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt-denoise-spatial"),
            layout: &self.layout_s,
            entries: &[
                ub,
                entry(6, &self.hist.tex[cur].1),
                entry(7, &self.dist.tex[cur].1),
                entry(8, refl_raw),
                entry(9, &self.vis_out.1),
                entry(10, &self.refl_out.1),
            ],
        });
        let groups = (self.size.0.div_ceil(8), self.size.1.div_ceil(8));
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("rt-denoise-temporal"),
                timestamp_writes: ts.map(|(set, b, _)| wgpu::ComputePassTimestampWrites {
                    query_set: set,
                    beginning_of_pass_write_index: Some(b),
                    end_of_pass_write_index: None,
                }),
            });
            pass.set_pipeline(&self.pipe_temporal);
            pass.set_bind_group(0, &g0, &[]);
            pass.set_bind_group(2, &gt, &[]);
            pass.dispatch_workgroups(groups.0, groups.1, 1);
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("rt-denoise-spatial"),
            timestamp_writes: ts.map(|(set, _, e)| wgpu::ComputePassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: None,
                end_of_pass_write_index: Some(e),
            }),
        });
        pass.set_pipeline(&self.pipe_spatial);
        pass.set_bind_group(0, &g0, &[]);
        pass.set_bind_group(2, &gs, &[]);
        pass.dispatch_workgroups(groups.0, groups.1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean_neighbour_diff(v: &[u8]) -> f32 {
        let n = BLUE_SIZE;
        let mut sum = 0.0;
        for y in 0..n {
            for x in 0..n {
                let a = f32::from(v[y * n + x]);
                sum += (a - f32::from(v[y * n + (x + 1) % n])).abs();
                sum += (a - f32::from(v[((y + 1) % n) * n + x])).abs();
            }
        }
        sum / (2 * CELLS) as f32
    }

    #[test]
    fn blue_noise_is_a_deterministic_rank_permutation_with_high_frequency_energy() {
        let ranks = blue_noise_ranks(7);
        let mut seen = vec![false; CELLS];
        for &r in &ranks {
            assert!(!seen[r as usize], "rank {r} twice");
            seen[r as usize] = true;
        }
        assert_eq!(blue_noise_64(7), blue_noise_64(7));
        // White noise: the same ranks shuffled with a seeded generator.
        let mut white: Vec<u8> = (0..CELLS).map(|r| (r >> 4) as u8).collect();
        let mut s = 99u64;
        for i in (1..CELLS).rev() {
            white.swap(i, (splitmix(&mut s) % (i as u64 + 1)) as usize);
        }
        let (b, w) = (
            mean_neighbour_diff(&blue_noise_64(7)),
            mean_neighbour_diff(&white),
        );
        assert!(b > w * 1.1, "blue {b} white {w}");
    }

    #[test]
    fn light_change_threshold_is_about_a_twentieth_of_a_degree() {
        let a = [0.0, 0.0, 1.0];
        let t = 0.1_f32.to_radians();
        assert!(sin_between(a, [t.sin(), 0.0, t.cos()]) > LIGHT_CHANGE_SIN);
        let t = 0.01_f32.to_radians();
        assert!(sin_between(a, [t.sin(), 0.0, t.cos()]) < LIGHT_CHANGE_SIN);
    }
}
