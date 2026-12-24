//! HDR scene target, sky/space/atmosphere composite, bloom chain and tone-map composite
//! (plans 15-01 and 15-02).
//!
//! The chain owns the Rgba16Float scene target (`hdr_a`), a second target (`hdr_b`) the
//! composite pass writes, a mip-like pyramid for bloom and the precomputed atmosphere tables.
//! All passes are full-screen triangles so the chain runs on any adapter that renders (software
//! adapters included).

use crate::denoise::{BLUE_SIZE, Denoiser, blue_noise_64};
use crate::frame_counters::QueueCounted as _;
use crate::gpu_timing::Stamps;
use engine_render::{
    AtmosphereSettings, GlarePsf, MULTISCATTER_SIZE, PostSettings, TRANSMITTANCE_SIZE,
};

pub(crate) const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const SHADER_ATMOSPHERE: &str = include_str!("shaders/atmosphere.wgsl");
const SHADER_POST: &str = include_str!("shaders/post.wgsl");
const SHADER_RT_LIGHT: &str = include_str!("shaders/rt_light.wgsl");
const SHADER_LUT: &str = include_str!("shaders/atmo_lut.wgsl");
const SHADER_CLOUDS: &str = include_str!("shaders/clouds.wgsl");
pub(crate) const SHADER_CLOUD_SHAPE: &str = include_str!("shaders/cloud_shape.wgsl");
pub(crate) const SHADER_CLOUD_SHADOW: &str = include_str!("shaders/cloud_shadow.wgsl");
/// Size of the procedurally generated cloud cover map.
/// Seed of the blue-noise tile (fixed: the pattern is part of the look).
const BLUE_SEED: u64 = 0x5EED_B10E;
const CLOUD_MAP_SIZE: (u32, u32) = (4096, 2048);
const CLOUD_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Format of the ground cloud shadow mask (the forward lit shader reads it with `textureLoad`).
pub(crate) const CLOUD_SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// The window uniform of the ground cloud shadow mask for this frame: `e1`, `e2` and 1 / side
/// (`e1.w`), the axes taken from the atmosphere's sun. All zero when the atmosphere has no cloud
/// shadow.
pub(crate) fn cloud_shadow_window(post: &PostSettings) -> [f32; 8] {
    let Some((a, c)) = post
        .atmosphere
        .as_ref()
        .and_then(|a| a.clouds.as_ref().map(|c| (a, c)))
        .filter(|(_, c)| c.ground_shadow_km > 0.0)
    else {
        return [0.0; 8];
    };
    let s = a.sun_direction;
    let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1.0e-9);
    let (e1, e2) = engine_render::cloud_shadow_basis([s[0] / l, s[1] / l, s[2] / l]);
    let inv = 1.0 / (c.ground_shadow_km * 1000.0);
    [e1[0], e1[1], e1[2], inv, e2[0], e2[1], e2[2], 0.0]
}

/// The mask texture, its view and the window uniform (the texture is read only while the uniform
/// is not zero, after the mask pass has drawn it).
pub(crate) fn cloud_shadow_mask(
    device: &wgpu::Device,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::Buffer) {
    let n = engine_render::CLOUD_SHADOW_RES;
    let (t, v) = make_texture(device, "cloud-shadow-mask", n, n, CLOUD_SHADOW_FORMAT, true);
    let params = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cloud-shadow-window"),
        size: CLOUD_SHADOW_PARAM_BYTES,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    (t, v, params)
}

/// Bytes of the mask's parameter uniform: two `vec4`s, `e1` and `e2` (the window's axes), `e1.w`
/// the reciprocal of the window side in metres (0: no mask).
pub(crate) const CLOUD_SHADOW_PARAM_BYTES: u64 = 32;
/// Largest number of bloom levels (each is half the size of the previous).
const MAX_BLOOM_LEVELS: u32 = 6;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct PostUniform {
    pub inv_view_proj: [[f32; 4]; 4],
    pub p0: [f32; 4],
    pub p1: [f32; 4],
    pub screen: [f32; 4],
    pub a_planet: [f32; 4],
    pub a_radii: [f32; 4],
    pub a_ray: [f32; 4],
    pub a_mie: [f32; 4],
    pub a_ozone: [f32; 4],
    pub a_ozone2: [f32; 4],
    pub a_sun: [f32; 4],
    pub a_ground: [f32; 4],
    /// Clouds: enabled, base km, top km, steps.
    pub c0: [f32; 4],
    /// Clouds: drift angle, coverage, extinction per km, gain.
    pub c1: [f32; 4],
    /// Auto exposure: enabled, min EV, max EV, key luminance.
    pub x0: [f32; 4],
    /// Auto exposure: adaptation per frame.
    pub x1: [f32; 4],
    /// Moon: xyz unit vector towards it, w angular radius (0 radius: no moon).
    pub m0: [f32; 4],
    /// Moon: albedo, moonlight strength, sidereal angle of the star field.
    pub m1: [f32; 4],
    /// Sun glare: energy weight of level 0, ratios of the weights of levels 1 to 3.
    pub g0: [f32; 4],
    /// Sun glare: ratios of levels 4 and 5, source threshold (luminance where the glare source
    /// starts and where it is full).
    pub g1: [f32; 4],
    /// Sun glare: sun position in uv, streaks on (1), level count.
    pub g2: [f32; 4],
    /// Ray tracing: shadows, ambient occlusion, reflections flags, frame (ADR-0029).
    pub r0: [f32; 4],
    /// Ray tracing: shadow samples, ao samples, ao radius in metres, bias scale.
    pub r1: [f32; 4],
    /// Camera-relative view-projection (the inverse of `inv_view_proj`).
    pub view_proj: [[f32; 4]; 4],
    /// Ray tracing: x denoise on (blue-noise sampling), y half-resolution shadows on, z shadow
    /// distance cap in metres (0 = none), w unused.
    pub r2: [f32; 4],
    /// Clouds: map tilt in radians, then unused.
    pub c2: [f32; 4],
}

impl PostUniform {
    pub(crate) fn from_settings(p: &PostSettings, size: (u32, u32), rt_active: bool) -> Self {
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let mut u = Self {
            inv_view_proj: p.inv_view_proj.to_cols_array_2d(),
            p0: [
                p.exposure_scale(),
                p.bloom_strength,
                p.stars,
                p.tonemap.id() as f32,
            ],
            p1: [p.saturation, p.contrast, p.z_near, p.sun_size],
            screen: [w, h, 1.0 / w, 1.0 / h],
            ..bytemuck::Zeroable::zeroed()
        };
        if let Some(a) = &p.atmosphere {
            u.set_atmosphere(a);
        }
        if let Some(r) = p.ray_tracing.filter(|r| rt_active && r.any()) {
            u.r0 = [
                f32::from(u8::from(r.shadows)),
                f32::from(u8::from(r.ambient_occlusion)),
                f32::from(u8::from(r.reflections)),
                r.frame as f32,
            ];
            let bias = std::env::var("ARC_RT_BIAS")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(1.0);
            u.r1 = [
                r.shadow_samples as f32,
                r.ao_samples as f32,
                r.ao_radius_m,
                bias,
            ];
            u.view_proj = p.inv_view_proj.inverse().to_cols_array_2d();
            u.r2[0] = f32::from(u8::from(r.denoise));
            u.r2[1] = f32::from(u8::from(r.shadow_half));
            u.r2[2] = r.shadow_max_m;
        }
        if let Some(e) = &p.auto_exposure {
            u.x0 = [1.0, e.min_ev, e.max_ev, e.key];
            u.x1 = [e.adapt, 0.0, 0.0, 0.0];
        }
        u.set_glare(p, size);
        u
    }

    /// Sun glare block: the pyramid weights and the sun's position on screen. Left zero (the
    /// glare passes are skipped) without an atmosphere (no sun), with the glare off, or when the
    /// sun is behind the camera or well outside the frame.
    fn set_glare(&mut self, p: &PostSettings, size: (u32, u32)) {
        let Some(a) = &p.atmosphere else {
            return;
        };
        let levels = glare_levels(size.0, size.1);
        if p.sun_glare <= 0.0 || levels == 0 {
            return;
        }
        let s = a.sun_direction;
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1.0e-9);
        let m = p.inv_view_proj.inverse().to_cols_array();
        let (x, y, z) = (s[0] / l, s[1] / l, s[2] / l);
        // Clip-space position of the direction at infinity (w = 0): the first three columns.
        let at = |r: usize| m[r] * x + m[4 + r] * y + m[8 + r] * z;
        let clip = (at(0), at(1), at(3));
        if clip.2.is_nan() || clip.2 <= 1.0e-6 {
            return;
        }
        let ndc = (clip.0 / clip.2, clip.1 / clip.2);
        if ndc.0.is_nan()
            || ndc.1.is_nan()
            || ndc.0.abs() >= GLARE_FRAME_MARGIN
            || ndc.1.abs() >= GLARE_FRAME_MARGIN
        {
            return;
        }
        let w = GlarePsf::standard().level_weights(levels, p.sun_glare);
        // Each level stores its own weight times the blur of the source, so the down pass
        // multiplies by the ratio of the weights of two neighbouring levels.
        let ratio = |k: usize| if w[k - 1] > 0.0 { w[k] / w[k - 1] } else { 0.0 };
        self.g0 = [w[0], ratio(1), ratio(2), ratio(3)];
        self.g1 = [
            ratio(4),
            ratio(5),
            GLARE_SOURCE_LUMINANCE,
            GLARE_SOURCE_LEVEL,
        ];
        self.g2 = [
            0.5 * ndc.0 + 0.5,
            0.5 - 0.5 * ndc.1,
            f32::from(p.sun_streaks),
            levels as f32,
        ];
    }

    /// Whether the glare passes have anything to do this frame.
    pub(crate) fn glare_levels(&self) -> usize {
        self.g2[3] as usize
    }

    /// Atmosphere block of the uniform (lengths in km, coefficients per km).
    fn set_atmosphere(&mut self, a: &AtmosphereSettings) {
        let km = 1.0e-3;
        let per_km = 1.0e3;
        let bot = a.planet_radius_m * km;
        let top = bot + a.atmosphere_height_m * km;
        let c = a.planet_center;
        self.a_planet = [c[0] * km, c[1] * km, c[2] * km, 1.0];
        self.a_radii = [bot, top, a.sun_angular_radius, a.sun_irradiance];
        let r = a.rayleigh_scattering;
        self.a_ray = [
            r[0] * per_km,
            r[1] * per_km,
            r[2] * per_km,
            a.rayleigh_scale_height_m * km,
        ];
        self.a_mie = [
            a.mie_scattering * per_km,
            a.mie_absorption * per_km,
            a.mie_scale_height_m * km,
            a.mie_g,
        ];
        let o = a.ozone_absorption;
        self.a_ozone = [
            o[0] * per_km,
            o[1] * per_km,
            o[2] * per_km,
            a.ozone_center_m * km,
        ];
        self.a_ozone2 = [
            a.ozone_half_width_m * km,
            a.aerial_distance_scale,
            a.aerial_inscatter_gain,
            0.0,
        ];
        let s = a.sun_direction;
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1.0e-9);
        self.a_sun = [s[0] / l, s[1] / l, s[2] / l, 0.0];
        let g = a.ground_albedo;
        self.a_ground = [g[0], g[1], g[2], a.ocean_wind_mps];
        if let Some(m) = &a.moon {
            let d = m.direction;
            self.m0 = [d[0], d[1], d[2], m.angular_radius];
            self.m1[0] = m.albedo;
            self.m1[1] = m.moonlight;
        }
        self.m1[2] = a.sidereal_angle;
        if let Some(c) = &a.clouds {
            self.c0 = [1.0, c.base_m * km, c.top_m * km, c.quality.steps()];
            self.c1 = [
                c.time_s * c.drift_rad_per_s,
                c.coverage,
                c.extinction_per_km,
                c.gain,
            ];
            self.c2 = [
                c.map_tilt_rad,
                f32::from(u8::from(c.cumulus)),
                c.upper_deck,
                0.0,
            ];
        }
    }
}

type TexView = (wgpu::Texture, wgpu::TextureView);

fn make_target(device: &wgpu::Device, label: &str, w: u32, h: u32) -> TexView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// A 2D texture of `format` that can be sampled, written and read back, and rendered to when
/// `render`.
fn make_texture(
    device: &wgpu::Device,
    label: &str,
    w: u32,
    h: u32,
    format: wgpu::TextureFormat,
    render: bool,
) -> TexView {
    let mut usage = wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC
        | wgpu::TextureUsages::COPY_DST;
    if render {
        usage |= wgpu::TextureUsages::RENDER_ATTACHMENT;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// Number of bloom levels for a target size: halve until a side would drop below 8 texels.
pub(crate) fn bloom_levels(w: u32, h: u32) -> u32 {
    let mut n = 0;
    let (mut a, mut b) = (w / 2, h / 2);
    while n < MAX_BLOOM_LEVELS && a >= 8 && b >= 8 {
        n += 1;
        a /= 2;
        b /= 2;
    }
    n.max(1)
}

/// Number of glare levels for a target size: level 0 is a quarter of the size, each next one half
/// of the previous, while both sides stay at least 4 texels (at most [`GlarePsf::MAX_LEVELS`]).
pub(crate) fn glare_levels(w: u32, h: u32) -> usize {
    let (mut a, mut b) = (w / 4, h / 4);
    let mut n = 0;
    while n < GlarePsf::MAX_LEVELS && a >= 4 && b >= 4 {
        n += 1;
        a /= 2;
        b /= 2;
    }
    n
}

/// The glare runs while the sun is inside the frame grown by this factor in clip units.
const GLARE_FRAME_MARGIN: f32 = 1.5;
/// Exposed luminance (display white is about 1) where a pixel starts to feed the glare; the
/// strength rises with its logarithm over eleven octaves, so diffuse surfaces, clouds and the sky
/// never feed it and a sun disc does.
const GLARE_SOURCE_LUMINANCE: f32 = 8.0;
/// Exposed luminance the glare source reaches when it is saturated (see `fs_glare_src`).
const GLARE_SOURCE_LEVEL: f32 = 1500.0;

/// Precomputed atmosphere tables and the groups that bind them.
struct AtmoTables {
    trans: TexView,
    ms: TexView,
    /// Sky irradiance table (plan 15-03).
    irr: TexView,
    /// Group of the irradiance pass: transmittance and multiple scattering, a dummy irradiance.
    group_irr: wgpu::BindGroup,
    /// Group of the sky pass: both tables.
    group_sky: wgpu::BindGroup,
    /// Group of the sky pass when the atmosphere is off: two dummy texels.
    group_dummy: wgpu::BindGroup,
    /// Group of the multiple-scattering pass: the transmittance table and a dummy (the
    /// multiple-scattering table is that pass's own target).
    group_ms: wgpu::BindGroup,
    /// Table parameters the tables were built for.
    key: Option<Vec<f32>>,
    /// Cloud cover map and the key of its content (0 procedural, else the address of the
    /// uploaded map).
    cloud: TexView,
    cloud_key: Option<usize>,
}

/// GPU time of the post passes in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PostTimings {
    /// Sky, space and atmosphere composite pass.
    pub sky_ms: f64,
    /// Bloom chain (0 when bloom is off).
    pub bloom_ms: f64,
    /// Tone map and grade pass.
    pub composite_ms: f64,
    /// Half-resolution cloud pass (0 when clouds are off).
    pub clouds_ms: f64,
    /// Sun glare passes (0 when the glare is off or the sun is out of view).
    pub glare_ms: f64,
    /// Ray-traced visibility compute pass (0 when ray tracing is off).
    pub rt_ms: f64,
    /// Denoise pass (0 until the pass exists).
    pub denoise_ms: f64,
}

const BLACK: wgpu::LoadOp<wgpu::Color> = wgpu::LoadOp::Clear(wgpu::Color::BLACK);

/// Which post passes the settings ask for this frame (input to the frame graph flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct PostPlan {
    pub atmosphere: bool,
    pub clouds: bool,
    pub rt: bool,
    pub denoise: bool,
    pub exposure: bool,
    /// The exposure is metered by the compute histogram instead of the 16x16 grid (Phase 27).
    pub exposure_hist: bool,
    pub glare: bool,
    pub bloom: bool,
    /// The ground cloud shadow mask is drawn before the scene (v1.29).
    pub cloud_shadow: bool,
}

/// Everything a post pass reads from the frame: device, settings and targets.
#[derive(Clone, Copy)]
pub(crate) struct PostCtx<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub post: &'a PostSettings,
    pub depth: &'a wgpu::TextureView,
    pub out: &'a wgpu::TextureView,
    pub rt: Option<(&'a crate::rt::RtTrace, &'a wgpu::Tlas)>,
    /// The device runs compute kernels (negotiated capabilities, not `ARC_GPU_CAPS=none`).
    pub compute: bool,
}

/// State fixed at the first post pass of a frame and shared by the passes after it.
#[derive(Clone, Copy)]
struct PostFrame {
    pu: PostUniform,
    glare_n: usize,
    cur: usize,
    prev: usize,
    denoise: bool,
}

pub(crate) struct PostChain {
    frame: Option<PostFrame>,
    /// Whether the last recorded frame ran the bloom chain.
    bloom_on: bool,
    size: (u32, u32),
    hdr_a: TexView,
    hdr_b: TexView,
    /// Shading normal (xyz) and material id (w) of the scene pass (plan 15-03).
    gbuf: TexView,
    bloom: Vec<TexView>,
    /// Sun glare pyramid: level 0 is a quarter of the size, each next one half of the previous.
    glare: Vec<TexView>,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    layout_u: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    tables: AtmoTables,
    /// Compute build of the tables and the sky-view table, built on first use (ADR-0042).
    atmo_cs: Option<crate::atmo_compute::AtmoCompute>,
    sky: wgpu::RenderPipeline,
    clouds: wgpu::RenderPipeline,
    clouds_on: bool,
    /// Auto exposure: the pass and two 1x1 states (current, previous), swapped each frame.
    lum: wgpu::RenderPipeline,
    exposure: [TexView; 2],
    exposure_flip: bool,
    lut_trans: wgpu::RenderPipeline,
    lut_ms: wgpu::RenderPipeline,
    lut_irr: wgpu::RenderPipeline,
    cloud_gen: wgpu::RenderPipeline,
    /// The ground cloud shadow mask pass and the layout of its parameter group.
    cloud_shadow: wgpu::RenderPipeline,
    layout_cs: wgpu::BindGroupLayout,
    layout_atmo: wgpu::BindGroupLayout,
    cloud_smp: wgpu::Sampler,
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    glare_src: wgpu::RenderPipeline,
    glare_down: wgpu::RenderPipeline,
    glare_up: wgpu::RenderPipeline,
    glare_final: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    /// Group 2 of the sky pass: the ray-traced visibility and reflection textures.
    layout_rt_read: wgpu::BindGroupLayout,
    /// Group 2 with 1x1 dummies, bound when ray tracing is off.
    rt_dummy: wgpu::BindGroup,
    /// Whether the last recorded frame ran the ray-traced visibility pass.
    rt_on: bool,
    /// Whether the last recorded frame ran the denoiser.
    denoise_on: bool,
    denoiser: Option<Denoiser>,
    /// 64x64 blue-noise tile read by the trace pass; filled on the first denoise frame.
    blue: TexView,
    blue_ready: bool,
    /// Histogram metering (Phase 27), built on first use.
    hist: Option<crate::exposure_hist::HistState>,
    /// The histogram compute ran this frame: `exposure` writes the state from it.
    hist_ran: bool,
}

impl PostChain {
    pub(crate) fn new(
        device: &wgpu::Device,
        size: (u32, u32),
        out_format: wgpu::TextureFormat,
    ) -> Self {
        let (w, h) = size;
        let hdr_a = make_target(device, "hdr-scene", w, h);
        let hdr_b = make_target(device, "hdr-composite", w, h);
        let gbuf = make_target(device, "hdr-gbuffer", w, h);
        let n = bloom_levels(w, h);
        let bloom: Vec<TexView> = (1..=n)
            .map(|k| make_target(device, "bloom", w >> k, h >> k))
            .collect();
        // Glare levels that the frame graph plan lets share a bloom chain texture reuse it (the
        // glare pass is done before the bloom chain starts).
        let sharing = crate::frame_graph::glare_bloom_sharing(size);
        let glare: Vec<TexView> = (0..glare_levels(w, h))
            .map(
                |k| match sharing.get(k).copied().flatten().and_then(|j| bloom.get(j)) {
                    Some((t, v)) => (t.clone(), v.clone()),
                    None => make_target(device, "glare", w >> (k + 2), h >> (k + 2)),
                },
            )
            .collect();
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post-uniform"),
            size: std::mem::size_of::<PostUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<PostUniform>() as u64),
            },
            count: None,
        };
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let smp_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post-layout"),
            entries: &[
                uniform_entry,
                tex(1),
                tex(2),
                smp_entry(3),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                tex(5),
            ],
        });
        let layout_u = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post-uniform-layout"),
            entries: &[uniform_entry],
        });
        let layout_atmo = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atmosphere-layout"),
            entries: &[tex(0), tex(1), smp_entry(2), tex(3), tex(4), smp_entry(5)],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let post_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{SHADER_ATMOSPHERE}{SHADER_CLOUD_SHAPE}{SHADER_CLOUD_SHADOW}{SHADER_CLOUDS}{SHADER_RT_LIGHT}{SHADER_POST}").into(),
            ),
        });
        let lut_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmosphere-tables"),
            source: wgpu::ShaderSource::Wgsl(format!("{SHADER_ATMOSPHERE}{SHADER_LUT}").into()),
        });
        let pl = |label: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        // Passes that do not read the tables need only group 0 in their layout (the shader
        // module declares group 1 but only the entry points that use it need it).
        let layout_rt_read = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rt-read-layout"),
            entries: &[0, 1].map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }),
        });
        let pl_sky = pl(
            "post-sky-layout",
            &[Some(&layout), Some(&layout_atmo), Some(&layout_rt_read)],
        );
        let pl_plain = pl("post-plain-layout", &[Some(&layout)]);
        let pl_trans = pl("atmosphere-trans-layout", &[Some(&layout_u)]);
        let pl_ms = pl(
            "atmosphere-ms-layout",
            &[Some(&layout_u), Some(&layout_atmo)],
        );
        let pl_irr = pl(
            "atmosphere-irr-layout",
            &[Some(&layout_u), Some(&layout_atmo)],
        );
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let make = |label: &str,
                    module: &wgpu::ShaderModule,
                    layout: &wgpu::PipelineLayout,
                    fs: &str,
                    format: wgpu::TextureFormat,
                    blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs_full"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let sky = make(
            "post-sky",
            &post_module,
            &pl_sky,
            "fs_sky",
            HDR_FORMAT,
            None,
        );
        let clouds = make(
            "post-clouds",
            &post_module,
            &pl_sky,
            "fs_clouds",
            HDR_FORMAT,
            None,
        );
        let lum = make(
            "post-exposure",
            &post_module,
            &pl_plain,
            "fs_lum",
            HDR_FORMAT,
            None,
        );
        let exposure = [
            make_target(device, "exposure-a", 1, 1),
            make_target(device, "exposure-b", 1, 1),
        ];
        let down_first = make(
            "post-down-first",
            &post_module,
            &pl_plain,
            "fs_down_first",
            HDR_FORMAT,
            None,
        );
        let down = make(
            "post-down",
            &post_module,
            &pl_plain,
            "fs_down",
            HDR_FORMAT,
            None,
        );
        let up = make(
            "post-up",
            &post_module,
            &pl_plain,
            "fs_up",
            HDR_FORMAT,
            Some(wgpu::BlendState {
                color: add,
                alpha: add,
            }),
        );
        let glare_src = make(
            "post-glare-source",
            &post_module,
            &pl_plain,
            "fs_glare_src",
            HDR_FORMAT,
            None,
        );
        let glare_down = make(
            "post-glare-down",
            &post_module,
            &pl_plain,
            "fs_glare_down",
            HDR_FORMAT,
            None,
        );
        let glare_up = make(
            "post-glare-up",
            &post_module,
            &pl_plain,
            "fs_glare_up",
            HDR_FORMAT,
            Some(wgpu::BlendState {
                color: add,
                alpha: add,
            }),
        );
        let glare_final = make(
            "post-glare-final",
            &post_module,
            &pl_plain,
            "fs_glare_final",
            HDR_FORMAT,
            Some(wgpu::BlendState {
                color: add,
                alpha: add,
            }),
        );
        let composite = make(
            "post-composite",
            &post_module,
            &pl_plain,
            "fs_composite",
            out_format,
            None,
        );
        let lut_trans = make(
            "atmosphere-trans",
            &lut_module,
            &pl_trans,
            "fs_trans",
            HDR_FORMAT,
            None,
        );
        let lut_ms = make(
            "atmosphere-ms",
            &lut_module,
            &pl_ms,
            "fs_ms",
            HDR_FORMAT,
            None,
        );
        let cloud_gen = make(
            "cloud-gen",
            &post_module,
            &pl_trans,
            "fs_cloud_gen",
            CLOUD_FORMAT,
            None,
        );
        let layout_cs = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cloud-shadow-params-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(CLOUD_SHADOW_PARAM_BYTES),
                },
                count: None,
            }],
        });
        // Groups 0 (the uniform), 1 (the tables and the cover map) and 3 (the window); the rt
        // group of the module is not used by this entry point.
        let pl_cs = pl(
            "cloud-shadow-layout",
            &[Some(&layout_u), Some(&layout_atmo), None, Some(&layout_cs)],
        );
        let cloud_shadow = make(
            "cloud-shadow",
            &post_module,
            &pl_cs,
            "fs_cloud_shadow",
            CLOUD_SHADOW_FORMAT,
            None,
        );
        let cloud_smp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let dummy_cloud = make_texture(device, "cloud-dummy", 1, 1, CLOUD_FORMAT, false);
        let cloud = make_texture(
            device,
            "cloud-map",
            CLOUD_MAP_SIZE.0,
            CLOUD_MAP_SIZE.1,
            CLOUD_FORMAT,
            true,
        );
        let lut_irr = make(
            "atmosphere-irradiance",
            &lut_module,
            &pl_irr,
            "fs_irr",
            HDR_FORMAT,
            None,
        );
        let irr = make_target(
            device,
            "atmosphere-irradiance",
            MULTISCATTER_SIZE.0,
            MULTISCATTER_SIZE.1,
        );
        let trans = make_target(
            device,
            "atmosphere-transmittance",
            TRANSMITTANCE_SIZE.0,
            TRANSMITTANCE_SIZE.1,
        );
        let ms = make_target(
            device,
            "atmosphere-multiscatter",
            MULTISCATTER_SIZE.0,
            MULTISCATTER_SIZE.1,
        );
        let dummy = make_target(device, "atmosphere-dummy", 1, 1);
        let atmo_group = |a: &wgpu::TextureView,
                          b: &wgpu::TextureView,
                          c: &wgpu::TextureView,
                          cl: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("atmosphere-group"),
                layout: &layout_atmo,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(c),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(cl),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&cloud_smp),
                    },
                ],
            })
        };
        let rt_dummy_vis = make_texture(device, "rt-dummy-vis", 1, 1, crate::rt::VIS_FORMAT, false);
        let rt_dummy_refl =
            make_texture(device, "rt-dummy-refl", 1, 1, crate::rt::REFL_FORMAT, false);
        let rt_dummy = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rt-dummy-group"),
            layout: &layout_rt_read,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&rt_dummy_vis.1),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&rt_dummy_refl.1),
                },
            ],
        });
        let tables = AtmoTables {
            group_sky: atmo_group(&trans.1, &ms.1, &irr.1, &cloud.1),
            group_dummy: atmo_group(&dummy.1, &dummy.1, &dummy.1, &dummy_cloud.1),
            group_ms: atmo_group(&trans.1, &dummy.1, &dummy.1, &dummy_cloud.1),
            group_irr: atmo_group(&trans.1, &ms.1, &dummy.1, &dummy_cloud.1),
            trans,
            ms,
            irr,
            key: None,
            cloud,
            cloud_key: None,
        };
        Self {
            frame: None,
            bloom_on: false,
            size,
            hdr_a,
            hdr_b,
            gbuf,
            bloom,
            glare,
            uniform,
            layout,
            layout_u,
            sampler,
            tables,
            atmo_cs: None,
            sky,
            lut_trans,
            lut_ms,
            lut_irr,
            cloud_gen,
            cloud_shadow,
            layout_cs,
            clouds,
            clouds_on: false,
            lum,
            exposure,
            exposure_flip: false,
            layout_atmo,
            cloud_smp,
            down_first,
            down,
            up,
            glare_src,
            glare_down,
            glare_up,
            glare_final,
            composite,
            layout_rt_read,
            rt_dummy,
            rt_on: false,
            denoise_on: false,
            denoiser: None,
            blue: make_texture(
                device,
                "rt-blue-noise",
                BLUE_SIZE as u32,
                BLUE_SIZE as u32,
                wgpu::TextureFormat::R8Unorm,
                false,
            ),
            blue_ready: false,
            hist: None,
            hist_ran: false,
        }
    }

    /// The composited image the sky pass writes (the transparent layer is blended onto it).
    pub(crate) fn composite_texture(&self) -> &wgpu::Texture {
        &self.hdr_b.0
    }

    pub(crate) fn composite_view(&self) -> &wgpu::TextureView {
        &self.hdr_b.1
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The target the scene passes render into.
    pub(crate) fn scene_view(&self) -> &wgpu::TextureView {
        &self.hdr_a.1
    }

    /// The second scene target: shading normal and material id.
    pub(crate) fn gbuf_view(&self) -> &wgpu::TextureView {
        &self.gbuf.1
    }

    /// The cloud cover map (for tests).
    pub(crate) fn cloud_texture(&self) -> &wgpu::Texture {
        &self.tables.cloud.0
    }

    /// The compute-built sky-view table, once built (for tests).
    pub(crate) fn skyview_texture(&self) -> Option<&wgpu::Texture> {
        self.atmo_cs.as_ref().map(|c| &c.skyview_texture)
    }

    /// The sky irradiance table (for tests).
    pub(crate) fn irradiance_texture(&self) -> &wgpu::Texture {
        &self.tables.irr.0
    }

    /// The transmittance and multiple-scattering tables (for tests).
    pub(crate) fn table_textures(&self) -> (&wgpu::Texture, &wgpu::Texture) {
        (&self.tables.trans.0, &self.tables.ms.0)
    }

    fn group(
        &self,
        device: &wgpu::Device,
        src: &wgpu::TextureView,
        aux: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        self.group5(device, src, aux, depth, &self.gbuf.1)
    }

    /// Like `group` with an explicit texture at binding 5 (the g-buffer by default, the
    /// exposure state for the exposure and composite passes).
    fn group5(
        &self,
        device: &wgpu::Device,
        src: &wgpu::TextureView,
        aux: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        five: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post-group"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(aux),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(five),
                },
            ],
        })
    }

    /// Group 0 of the table passes: the uniform only.
    fn uniform_group(&self, device: &wgpu::Device) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmosphere-uniform-group"),
            layout: &self.layout_u,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.uniform.as_entire_binding(),
            }],
        })
    }

    fn pass(
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        target: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
        pipeline: &wgpu::RenderPipeline,
        groups: &[&wgpu::BindGroup],
    ) {
        Self::pass_timed(encoder, label, target, load, pipeline, groups, None);
    }

    /// Like `pass`, writing a begin and/or end timestamp (`(set, begin, end)`) when given.
    fn pass_timed(
        encoder: &mut wgpu::CommandEncoder,
        label: &str,
        target: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
        pipeline: &wgpu::RenderPipeline,
        groups: &[&wgpu::BindGroup],
        ts: Option<(&wgpu::QuerySet, Option<u32>, Option<u32>)>,
    ) {
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: ts.map(|(set, b, e)| wgpu::RenderPassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: b,
                end_of_pass_write_index: e,
            }),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(pipeline);
        for (i, g) in groups.iter().enumerate() {
            rp.set_bind_group(i as u32, *g, &[]);
        }
        rp.draw(0..3, 0..1);
    }

    /// Rebuild the transmittance and multiple-scattering tables when the atmosphere's table
    /// parameters changed since they were last built.
    fn ensure_tables(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        a: &AtmosphereSettings,
        compute: bool,
    ) {
        let key = a.table_key();
        let use_cs = a.compute_tables && compute;
        if self.tables.key.as_ref() == Some(&key) {
            if use_cs && let Some(cs) = self.atmo_cs.as_mut() {
                // The sky-view table follows the camera radius and the sun (cheap, rarely rebuilt).
                cs.ensure_skyview(queue, encoder, a, &key);
            }
            return;
        }
        let ug = self.uniform_group(device);
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        if use_cs {
            let cs = self
                .atmo_cs
                .get_or_insert_with(|| crate::atmo_compute::AtmoCompute::new(device));
            cs.build_tables(queue, encoder, a, &self.tables.trans.0, &self.tables.ms.0);
            cs.ensure_skyview(queue, encoder, a, &key);
        } else {
            Self::pass(
                encoder,
                "atmosphere-transmittance",
                &self.tables.trans.1,
                clear,
                &self.lut_trans,
                &[&ug],
            );
            Self::pass(
                encoder,
                "atmosphere-multiscatter",
                &self.tables.ms.1,
                clear,
                &self.lut_ms,
                &[&ug, &self.tables.group_ms],
            );
        }
        Self::pass(
            encoder,
            "atmosphere-irradiance",
            &self.tables.irr.1,
            clear,
            &self.lut_irr,
            &[&ug, &self.tables.group_irr],
        );
        self.tables.key = Some(key);
    }

    /// Make the cloud cover map hold the uploaded map or the procedural one; rebuilt only when
    /// that choice changes.
    fn ensure_clouds(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        c: &engine_render::CloudSettings,
    ) {
        let key = c
            .map
            .as_ref()
            .map_or(0, |m| std::sync::Arc::as_ptr(m) as usize);
        if self.tables.cloud_key == Some(key) {
            return;
        }
        let (w, h) = c
            .map
            .as_ref()
            .map_or(CLOUD_MAP_SIZE, |m| (m.width, m.height));
        let tex = make_texture(device, "cloud-map", w, h, CLOUD_FORMAT, true);
        if let Some(m) = &c.map {
            let rgba: Vec<u8> = m.data.iter().flat_map(|v| [*v, 128, 0, 255]).collect();
            queue.write_texture(
                tex.0.as_image_copy(),
                &rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * w),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        } else {
            let ug = self.uniform_group(device);
            Self::pass(
                encoder,
                "cloud-map-generate",
                &tex.1,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                &self.cloud_gen,
                &[&ug],
            );
        }
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let t = &self.tables;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmosphere-group"),
            layout: &self.layout_atmo,
            entries: &[
                entry(0, wgpu::BindingResource::TextureView(&t.trans.1)),
                entry(1, wgpu::BindingResource::TextureView(&t.ms.1)),
                entry(2, wgpu::BindingResource::Sampler(&self.sampler)),
                entry(3, wgpu::BindingResource::TextureView(&t.irr.1)),
                entry(4, wgpu::BindingResource::TextureView(&tex.1)),
                entry(5, wgpu::BindingResource::Sampler(&self.cloud_smp)),
            ],
        });
        self.tables.group_sky = group;
        self.tables.cloud = tex;
        self.tables.cloud_key = Some(key);
    }

    /// Which post passes the settings ask for; `rt` says ray tracing can run this frame (the
    /// build exists). Decided before the frame graph is compiled and clears last frame's state.
    pub(crate) fn plan(&mut self, post: &PostSettings, rt: bool, compute: bool) -> PostPlan {
        self.frame = None;
        self.hist_ran = false;
        let any_rt = rt && post.ray_tracing.is_some_and(|r| r.any());
        let glare_n = PostUniform::from_settings(post, self.size, false)
            .glare_levels()
            .min(self.glare.len());
        PostPlan {
            atmosphere: post.atmosphere.is_some(),
            clouds: post.atmosphere.as_ref().is_some_and(|a| a.clouds.is_some()),
            rt: any_rt,
            denoise: any_rt && post.ray_tracing.is_some_and(|r| r.denoise),
            exposure: post.auto_exposure.is_some(),
            exposure_hist: compute && post.auto_exposure.is_some_and(|a| a.histogram),
            glare: glare_n > 0,
            bloom: post.bloom_strength > 0.0,
            cloud_shadow: post
                .atmosphere
                .as_ref()
                .and_then(|a| a.clouds.as_ref())
                .is_some_and(|c| c.ground_shadow_km > 0.0),
        }
    }

    /// Per-frame state shared by the passes: the uniform, the exposure state indices and the
    /// resets that must happen whether or not a pass runs. Runs once, at the first post pass,
    /// because the uniform depends on whether the acceleration structure was built (the
    /// `as-build` pass runs before this).
    fn begin_frame(&mut self, ctx: &PostCtx<'_>) {
        if self.frame.is_some() {
            return;
        }
        let post = ctx.post;
        let pu = PostUniform::from_settings(post, self.size, ctx.rt.is_some());
        let glare_n = pu.glare_levels().min(self.glare.len());
        ctx.queue
            .write_buffer_counted(&self.uniform, 0, bytemuck::bytes_of(&pu));
        self.bloom_on = post.bloom_strength > 0.0;
        self.clouds_on = post.atmosphere.as_ref().is_some_and(|a| a.clouds.is_some());
        let denoise = ctx.rt.is_some() && post.ray_tracing.is_some_and(|r| r.any() && r.denoise);
        if !denoise && let Some(d) = self.denoiser.as_mut() {
            d.invalidate();
        }
        self.denoise_on = denoise;
        if denoise && !self.blue_ready {
            ctx.queue.write_texture(
                self.blue.0.as_image_copy(),
                &blue_noise_64(BLUE_SEED),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(BLUE_SIZE as u32),
                    rows_per_image: Some(BLUE_SIZE as u32),
                },
                wgpu::Extent3d {
                    width: BLUE_SIZE as u32,
                    height: BLUE_SIZE as u32,
                    depth_or_array_layers: 1,
                },
            );
            self.blue_ready = true;
        }
        // Read and written by several passes: fixed here, before the exposure pass flips it.
        let (cur, prev) = if self.exposure_flip { (1, 0) } else { (0, 1) };
        self.rt_on = false;
        self.frame = Some(PostFrame {
            pu,
            glare_n,
            cur,
            prev,
            denoise,
        });
    }

    fn frame(&self) -> PostFrame {
        self.frame.expect("begin_frame ran before every post pass")
    }

    /// Pass `atmosphere-luts`: rebuild the transmittance, multiple-scattering and irradiance
    /// tables and the cloud map when their parameters changed (most frames: no GPU work).
    pub(crate) fn luts(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let Some(a) = &ctx.post.atmosphere else {
            return;
        };
        let cloud_key = |c: &engine_render::CloudSettings| {
            c.map
                .as_ref()
                .map_or(0, |m| std::sync::Arc::as_ptr(m) as usize)
        };
        let rebuild = self.tables.key.as_ref() != Some(&a.table_key())
            || a.clouds
                .as_ref()
                .is_some_and(|c| self.tables.cloud_key != Some(cloud_key(c)));
        // Empty compute passes bracket the rebuild (pass-boundary stamps on render passes would
        // need a stamp on each sub-pass).
        let ts = rebuild.then(|| stamps.pass("atmosphere-luts")).flatten();
        if let Some(t) = &ts {
            t.stamp_begin(encoder);
        }
        self.ensure_tables(ctx.device, ctx.queue, encoder, a, ctx.compute);
        if let Some(c) = &a.clouds {
            self.ensure_clouds(ctx.device, ctx.queue, encoder, c);
        }
        if let Some(t) = &ts {
            t.stamp_end(encoder);
        }
    }

    /// Pass `clouds`: half resolution into bloom level 0 (premultiplied: rgb added over the
    /// attenuated scene, a = transmittance); the sky pass upsamples it bilinearly.
    pub(crate) fn clouds(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let t = stamps.pass("clouds");
        let gc = self.group(ctx.device, &self.hdr_a.1, &self.hdr_b.1, ctx.depth);
        Self::pass_timed(
            encoder,
            "post-clouds",
            &self.bloom[0].1,
            BLACK,
            &self.clouds,
            &[&gc, &self.tables.group_sky, &self.rt_dummy],
            t.as_ref().and_then(|t| t.writes(true, true)),
        );
    }

    /// Pass `cloud-shadow` (v1.29, ADR-0142): the share of the sun that gets through the cloud
    /// layer, over a window seen along the sun, into `mask`. It runs before the scene, so it makes
    /// the cover map itself and writes the post uniform (the first post pass of the frame writes
    /// it again, with the ray tracing flags the acceleration structure decides; the passes all
    /// run after both writes, so they see that one).
    pub(crate) fn cloud_shadow(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        _stamps: &mut Stamps,
        mask: &wgpu::TextureView,
        params: &wgpu::Buffer,
    ) {
        let Some(c) = ctx.post.atmosphere.as_ref().and_then(|a| a.clouds.as_ref()) else {
            return;
        };
        let pu = PostUniform::from_settings(ctx.post, self.size, false);
        ctx.queue
            .write_buffer_counted(&self.uniform, 0, bytemuck::bytes_of(&pu));
        self.ensure_clouds(ctx.device, ctx.queue, encoder, c);
        let ug = self.uniform_group(ctx.device);
        let pg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cloud-shadow-params"),
            layout: &self.layout_cs,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            }],
        });
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cloud-shadow"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: mask,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.cloud_shadow);
        rp.set_bind_group(0, &ug, &[]);
        rp.set_bind_group(1, &self.tables.group_sky, &[]);
        rp.set_bind_group(3, &pg, &[]);
        rp.draw(0..3, 0..1);
    }

    /// Pass `rt-trace` (ADR-0029): shadows, sky visibility and mirror-ray hits from the depth and
    /// g-buffer, read by the sky pass. Does nothing when no acceleration structure was built.
    pub(crate) fn rt_trace(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let (Some((trace, tlas)), true) = (ctx.rt, ctx.post.ray_tracing.is_some_and(|r| r.any()))
        else {
            return;
        };
        let ts = stamps.pass("rt-trace");
        trace.record(
            ctx.device,
            encoder,
            &self.uniform,
            ctx.depth,
            &self.gbuf.1,
            &self.blue.1,
            tlas,
            ts.as_ref().map(|t| (&t.set, t.begin, t.end)),
            ctx.post
                .ray_tracing
                .is_some_and(|r| r.shadows && r.shadow_half),
        );
    }

    /// Pass `denoise`: temporal and spatial filter of the traced visibility.
    pub(crate) fn denoise(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let frame = self.frame();
        let (Some((trace, _)), true) = (ctx.rt, frame.denoise) else {
            return;
        };
        let ts = stamps.pass("denoise");
        if self
            .denoiser
            .as_ref()
            .is_none_or(|d| d.size() != trace.size())
        {
            self.denoiser = Some(Denoiser::new(ctx.device, trace.size()));
        }
        let d = self.denoiser.as_mut().expect("denoiser was just created");
        d.record(
            ctx.device,
            ctx.queue,
            encoder,
            &self.uniform,
            &frame.pu,
            ctx.post,
            ctx.depth,
            &self.gbuf.1,
            trace,
            ts.as_ref().map(|t| (&t.set, t.begin, t.end)),
        );
    }

    /// Pass `sky`: sky, space and atmosphere composite, hdr_a (+ depth) -> hdr_b.
    pub(crate) fn sky(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let (device, post, depth) = (ctx.device, ctx.post, ctx.depth);
        let denoise = self.frame().denoise;
        let rt_group = match (ctx.rt, post.ray_tracing.is_some_and(|r| r.any())) {
            (Some((trace, _)), true) => {
                let (vis, refl) = match (denoise, self.denoiser.as_ref()) {
                    (true, Some(d)) => d.views(),
                    _ => trace.views(),
                };
                Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("rt-read-group"),
                    layout: &self.layout_rt_read,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(vis),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(refl),
                        },
                    ],
                }))
            }
            _ => None,
        };
        self.rt_on = rt_group.is_some();
        let g = self.group(device, &self.hdr_a.1, &self.bloom[0].1, depth);
        let atmo = if post.atmosphere.is_some() {
            &self.tables.group_sky
        } else {
            &self.tables.group_dummy
        };
        let sky_ts = stamps.pass("sky");
        Self::pass_timed(
            encoder,
            "post-sky",
            &self.hdr_b.1,
            BLACK,
            &self.sky,
            &[&g, atmo, rt_group.as_ref().unwrap_or(&self.rt_dummy)],
            sky_ts.as_ref().and_then(|t| t.writes(true, true)),
        );
    }

    /// Pass `exposure-histogram`: count the luminance of hdr_b into a 64-bin histogram and reduce
    /// it (compute; the `exposure` pass then turns it into the adapted exposure).
    pub(crate) fn exposure_histogram(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let hist = self
            .hist
            .get_or_insert_with(|| crate::exposure_hist::HistState::new(ctx.device, HDR_FORMAT));
        let t = stamps.pass("exposure-histogram");
        hist.record_compute(
            ctx.device,
            ctx.queue,
            encoder,
            &self.hdr_b.1,
            self.size,
            t.as_ref().map(|t| (&t.set, t.begin, t.end)),
        );
        self.hist_ran = true;
    }

    /// Pass `exposure`: mean log luminance of hdr_b and the adapted exposure (1x1 states).
    pub(crate) fn exposure(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let PostFrame { cur, prev, .. } = self.frame();
        if let (true, Some(hist), Some(auto)) = (
            self.hist_ran,
            self.hist.as_ref(),
            ctx.post.auto_exposure.as_ref(),
        ) {
            let t = stamps.pass("exposure");
            hist.record_state(
                ctx.device,
                ctx.queue,
                encoder,
                &self.exposure[prev].1,
                &self.exposure[cur].1,
                auto,
                t.as_ref().and_then(|t| t.writes(true, true)),
            );
            self.exposure_flip = !self.exposure_flip;
            self.hist_ran = false;
            return;
        }
        let gl = self.group5(
            ctx.device,
            &self.hdr_b.1,
            &self.hdr_a.1,
            ctx.depth,
            &self.exposure[prev].1,
        );
        let t = stamps.pass("exposure");
        Self::pass_timed(
            encoder,
            "post-exposure",
            &self.exposure[cur].1,
            BLACK,
            &self.lum,
            &[&gl],
            t.as_ref().and_then(|t| t.writes(true, true)),
        );
        self.exposure_flip = !self.exposure_flip;
    }

    /// Pass `glare`: the energy above the source threshold of hdr_b is blurred down the glare
    /// pyramid (each level stores its energy weight times its blur, see `GlarePsf`), summed back
    /// up with a tent filter and added to hdr_b, before the bloom reads it.
    pub(crate) fn glare(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let PostFrame {
            glare_n: n, cur, ..
        } = self.frame();
        if n == 0 {
            return;
        }
        let (device, depth) = (ctx.device, ctx.depth);
        let glare_ts = stamps.pass("glare");
        let g = self.group5(
            device,
            &self.hdr_b.1,
            &self.hdr_a.1,
            depth,
            &self.exposure[cur].1,
        );
        Self::pass_timed(
            encoder,
            "post-glare-source",
            &self.glare[0].1,
            BLACK,
            &self.glare_src,
            &[&g],
            glare_ts.as_ref().and_then(|t| t.writes(true, false)),
        );
        for k in 1..n {
            let g = self.group(device, &self.glare[k - 1].1, &self.hdr_a.1, depth);
            Self::pass(
                encoder,
                "post-glare-down",
                &self.glare[k].1,
                BLACK,
                &self.glare_down,
                &[&g],
            );
        }
        for k in (1..n).rev() {
            let g = self.group(device, &self.glare[k].1, &self.hdr_a.1, depth);
            Self::pass(
                encoder,
                "post-glare-up",
                &self.glare[k - 1].1,
                wgpu::LoadOp::Load,
                &self.glare_up,
                &[&g],
            );
        }
        // The streaks read the coarsest level for the visible flux of the sun.
        let g = self.group(device, &self.glare[0].1, &self.glare[n - 1].1, depth);
        Self::pass_timed(
            encoder,
            "post-glare-final",
            &self.hdr_b.1,
            wgpu::LoadOp::Load,
            &self.glare_final,
            &[&g],
            glare_ts.as_ref().and_then(|t| t.writes(false, true)),
        );
    }

    /// Pass `bloom`: hdr_b -> level 0 -> ... -> last, then back up with a tent filter.
    pub(crate) fn bloom(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let (device, depth) = (ctx.device, ctx.depth);
        let n = self.bloom.len();
        let bloom_ts = stamps.pass("bloom");
        for k in 0..n {
            let src = if k == 0 {
                &self.hdr_b.1
            } else {
                &self.bloom[k - 1].1
            };
            let g = self.group(device, src, &self.hdr_a.1, depth);
            let pipe = if k == 0 { &self.down_first } else { &self.down };
            // With a single level the down pass is also the last pass of the chain.
            let (begin, end) = (k == 0, n == 1);
            Self::pass_timed(
                encoder,
                "post-down",
                &self.bloom[k].1,
                BLACK,
                pipe,
                &[&g],
                bloom_ts.as_ref().and_then(|t| t.writes(begin, end)),
            );
        }
        for k in (1..n).rev() {
            let g = self.group(device, &self.bloom[k].1, &self.hdr_a.1, depth);
            let end = k == 1;
            Self::pass_timed(
                encoder,
                "post-up",
                &self.bloom[k - 1].1,
                wgpu::LoadOp::Load,
                &self.up,
                &[&g],
                bloom_ts.as_ref().and_then(|t| t.writes(false, end)),
            );
        }
    }

    /// Pass `composite`: tone map and grade into the display target.
    pub(crate) fn composite(
        &mut self,
        ctx: &PostCtx<'_>,
        encoder: &mut wgpu::CommandEncoder,
        stamps: &mut Stamps,
    ) {
        self.begin_frame(ctx);
        let PostFrame { cur, .. } = self.frame();
        let g = self.group5(
            ctx.device,
            &self.hdr_b.1,
            &self.bloom[0].1,
            ctx.depth,
            &self.exposure[cur].1,
        );
        let comp_ts = stamps.pass("composite");
        Self::pass_timed(
            encoder,
            "post-composite",
            ctx.out,
            BLACK,
            &self.composite,
            &[&g],
            comp_ts.as_ref().and_then(|t| t.writes(true, true)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_level_counts() {
        assert_eq!(bloom_levels(1920, 1080), 6);
        assert_eq!(bloom_levels(64, 64), 3);
        assert_eq!(bloom_levels(8, 8), 1);
        assert_eq!(bloom_levels(1, 1), 1);
    }

    #[test]
    fn post_uniform_size_is_a_multiple_of_16() {
        assert_eq!(std::mem::size_of::<PostUniform>(), 512);
        let u = PostUniform::from_settings(&PostSettings::photographic(), (100, 50), false);
        assert_eq!(u.screen, [100.0, 50.0, 0.01, 0.02]);
        assert_eq!(u.p0[0], 1.0);
        assert_eq!(u.p0[3], 0.0);
        assert_eq!(u.a_planet[3], 0.0, "no atmosphere unless set");
    }

    #[test]
    fn glare_levels_follow_the_size() {
        assert_eq!(glare_levels(1920, 1080), 6);
        assert_eq!(glare_levels(1280, 720), 6);
        assert_eq!(glare_levels(256, 128), 4);
        assert_eq!(glare_levels(100, 50), 2);
        assert_eq!(glare_levels(8, 8), 0);
    }

    #[test]
    fn glare_uniform_is_set_only_for_a_visible_sun() {
        let proj =
            glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 16.0 / 9.0, 0.1);
        let mut p = PostSettings::photographic();
        p.inv_view_proj = proj.inverse();
        let mut a = AtmosphereSettings::earth_like();
        // Straight ahead (-Z): at the centre of the frame.
        a.sun_direction = [0.0, 0.0, -1.0];
        p.atmosphere = Some(a.clone());
        let u = PostUniform::from_settings(&p, (1920, 1080), false);
        assert_eq!(u.glare_levels(), 6);
        assert!(
            (u.g2[0] - 0.5).abs() < 1e-4 && (u.g2[1] - 0.5).abs() < 1e-4,
            "{:?}",
            u.g2
        );
        // Energy weights: level 0 weight times the running ratios sums to total * scale.
        let mut w = u.g0[0];
        let mut sum = w;
        for r in [u.g0[1], u.g0[2], u.g0[3], u.g1[0], u.g1[1]] {
            w *= r;
            sum += w;
        }
        assert!((sum - GlarePsf::standard().total).abs() < 1e-5, "{sum}");
        // Behind the camera, far off to the side, glare off, no atmosphere: nothing to do.
        a.sun_direction = [0.0, 0.0, 1.0];
        p.atmosphere = Some(a.clone());
        assert_eq!(
            PostUniform::from_settings(&p, (1920, 1080), false).glare_levels(),
            0
        );
        a.sun_direction = [1.0, 0.0, -0.1];
        p.atmosphere = Some(a.clone());
        assert_eq!(
            PostUniform::from_settings(&p, (1920, 1080), false).glare_levels(),
            0
        );
        a.sun_direction = [0.0, 0.0, -1.0];
        p.atmosphere = Some(a);
        p.sun_glare = 0.0;
        assert_eq!(
            PostUniform::from_settings(&p, (1920, 1080), false).glare_levels(),
            0
        );
        p.sun_glare = 1.0;
        p.atmosphere = None;
        assert_eq!(
            PostUniform::from_settings(&p, (1920, 1080), false).glare_levels(),
            0
        );
        // The disc size scale reaches the shader.
        p.sun_size = 2.5;
        assert_eq!(PostUniform::from_settings(&p, (10, 10), false).p1[3], 2.5);
    }

    #[test]
    fn atmosphere_uniform_is_in_kilometres() {
        let mut p = PostSettings::photographic();
        p.atmosphere = Some(AtmosphereSettings::earth_like());
        let u = PostUniform::from_settings(&p, (10, 10), false);
        assert_eq!(u.a_planet[3], 1.0);
        assert!((u.a_planet[1] + 6371.0).abs() < 1e-3);
        assert!((u.a_radii[0] - 6371.0).abs() < 1e-3 && (u.a_radii[1] - 6471.0).abs() < 1e-3);
        assert!((u.a_ray[2] - 0.0331).abs() < 1e-6, "per km: {:?}", u.a_ray);
        assert!((u.a_ray[3] - 8.0).abs() < 1e-6);
        assert!((u.a_mie[2] - 1.2).abs() < 1e-6);
    }

    #[test]
    fn shader_has_entry_points() {
        let src = format!(
            "{SHADER_ATMOSPHERE}{SHADER_CLOUD_SHAPE}{SHADER_CLOUD_SHADOW}{SHADER_CLOUDS}{SHADER_POST}{SHADER_LUT}"
        );
        for e in [
            "fn vs_full",
            "fn fs_trans",
            "fn fs_ms",
            "fn fs_irr",
            "fn fs_cloud_gen",
            "fn fs_cloud_shadow",
            "fn fs_sky",
            "fn fs_down_first",
            "fn fs_down",
            "fn fs_up",
            "fn fs_composite",
            "fn fs_lum",
            "fn fs_clouds",
            "fn fs_glare_src",
            "fn fs_glare_down",
            "fn fs_glare_up",
            "fn fs_glare_final",
        ] {
            assert!(src.contains(e), "{e}");
        }
    }

    /// The village's cloud layer (cumulus and upper deck, 38 degrees of sun) over a camera 100 m
    /// above the ground, with a 6 km mask: the pass fills the mask with shade where a cloud stands
    /// in the sun's way and with full sun where it does not, and is repeatable; off, it draws nothing.
    #[test]
    fn the_cloud_shadow_pass_shades_part_of_the_window_and_repeats() {
        let mut shot = None;
        for software in [false, true] {
            let Some((device, queue, name)) = crate::test_util::device(software) else {
                println!("SKIP cloud shadow pass ({software}): no adapter");
                continue;
            };
            let mut post = PostSettings::photographic();
            let mut a = AtmosphereSettings::ground_scene(38f32.to_radians(), 1.6, 100.0);
            a.clouds = Some(engine_render::CloudSettings {
                map_tilt_rad: 1.4,
                coverage: 1.8,
                cumulus: true,
                upper_deck: 0.9,
                base_m: 1_300.0,
                top_m: 4_600.0,
                extinction_per_km: 12.0,
                ground_shadow_km: 6.0,
                ..engine_render::CloudSettings::earth_like()
            });
            post.atmosphere = Some(a);
            let mut chain = PostChain::new(&device, (64, 64), wgpu::TextureFormat::Rgba8Unorm);
            let (tex, view, params) = cloud_shadow_mask(&device);
            queue.write_buffer_counted(
                &params,
                0,
                bytemuck::cast_slice(&cloud_shadow_window(&post)),
            );
            let depth = crate::test_util::texture(
                &device,
                "test-depth",
                wgpu::TextureFormat::Depth32Float,
                wgpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default());
            let out = depth.clone();
            let mut read = || {
                let mut enc = device.create_command_encoder(&Default::default());
                let ctx = PostCtx {
                    device: &device,
                    queue: &queue,
                    post: &post,
                    depth: &depth,
                    out: &out,
                    rt: None,
                    compute: false,
                };
                chain.plan(&post, false, false);
                chain.cloud_shadow(&ctx, &mut enc, &mut Stamps::none(), &view, &params);
                let n = engine_render::CLOUD_SHADOW_RES as u64;
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("mask-read"),
                    size: n * n,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                enc.copy_texture_to_buffer(
                    tex.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buf,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(n as u32),
                            rows_per_image: Some(n as u32),
                        },
                    },
                    wgpu::Extent3d {
                        width: n as u32,
                        height: n as u32,
                        depth_or_array_layers: 1,
                    },
                );
                queue.submit([enc.finish()]);
                buf.slice(..)
                    .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
                device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .expect("poll");
                let v = buf.slice(..).get_mapped_range().expect("range").to_vec();
                buf.unmap();
                v
            };
            let first = read();
            let second = read();
            assert_eq!(first, second, "{name}: the mask repeats");
            let lit = first.iter().filter(|v| **v > 240).count();
            let shaded = first.iter().filter(|v| **v < 200).count();
            let darkest = *first.iter().min().expect("texels");
            println!(
                "cloud shadow mask on {name}: {lit} lit, {shaded} shaded, darkest {darkest} of {}",
                first.len()
            );
            assert!(
                lit > 2_000 && shaded > 2_000,
                "{name}: {lit} lit, {shaded} shaded"
            );
            assert!(
                darkest as f32 >= engine_render::CLOUD_SHADOW_FLOOR * 255.0 - 1.0,
                "{name}: a cloud never blackens the ground ({darkest})"
            );
            shot = Some(first);
        }
        let _ = shot;
    }
}
