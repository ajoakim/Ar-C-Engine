//! Compute build of the atmosphere tables (Phase 28, ATM-02, ADR-0042): transmittance,
//! multiple-scattering and sky-view kernels on the Phase 23 framework. Each kernel writes an f32
//! storage buffer (the exact input of the next kernel, and what the tests read) and an f16-packed
//! buffer that is copied into the table texture the sky pass already samples, so the sky pass is
//! the same code with either build. The maths is `engine_render::atmosphere_ref` (the CPU twin).
//! Built lazily on the first frame that asks for it.

use crate::frame_counters::QueueCounted as _;
use std::sync::Arc;

use engine_render::{AtmosphereSettings, MULTISCATTER_SIZE, SKYVIEW_SIZE, TRANSMITTANCE_SIZE};

use crate::compute::{Binding, Kernel, KernelCache};

const COMMON: &str = include_str!("shaders/atmo_cs_common.wgsl");
const TRANS_LOOKUP: &str = include_str!("shaders/atmo_cs_trans_lookup.wgsl");
const TRANS_CS: &str = include_str!("shaders/atmo_trans_cs.wgsl");
const MS_CS: &str = include_str!("shaders/atmo_ms_cs.wgsl");
const SKYVIEW_CS: &str = include_str!("shaders/atmo_skyview_cs.wgsl");

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    radii: [f32; 4],
    ray: [f32; 4],
    mie: [f32; 4],
    oz: [f32; 4],
    oz2: [f32; 4],
    sun: [f32; 4],
    ground: [f32; 4],
    view: [f32; 4],
}

impl Params {
    fn new(a: &AtmosphereSettings, view: [f32; 2]) -> Self {
        let (km, per_km) = (1.0e-3, 1.0e3);
        let bot = a.planet_radius_m * km;
        let r = a.rayleigh_scattering.map(|v| v * per_km);
        let o = a.ozone_absorption.map(|v| v * per_km);
        let g = a.ground_albedo;
        Self {
            radii: [
                bot,
                bot + a.atmosphere_height_m * km,
                a.sun_angular_radius,
                a.sun_irradiance,
            ],
            ray: [r[0], r[1], r[2], a.rayleigh_scale_height_m * km],
            mie: [
                a.mie_scattering * per_km,
                a.mie_absorption * per_km,
                a.mie_scale_height_m * km,
                a.mie_g,
            ],
            oz: [o[0], o[1], o[2], a.ozone_center_m * km],
            oz2: [a.ozone_half_width_m * km, 0.0, 0.0, 0.0],
            sun: [0.0; 4],
            ground: [g[0], g[1], g[2], 0.0],
            view: [view[0], view[1], 0.0, 0.0],
        }
    }
}

/// A table output: the f32 buffer and the f16-packed one the texture copy reads.
struct Out {
    f32: wgpu::Buffer,
    f16: wgpu::Buffer,
    size: (u32, u32),
}

impl Out {
    fn new(device: &wgpu::Device, label: &str, size: (u32, u32)) -> Self {
        let texels = u64::from(size.0) * u64::from(size.1);
        let make = |name: &str, bytes: u64, extra: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("{label}-{name}")),
                size: texels * bytes,
                usage: wgpu::BufferUsages::STORAGE | extra,
                mapped_at_creation: false,
            })
        };
        Self {
            f32: make("f32", 16, wgpu::BufferUsages::COPY_SRC),
            f16: make("f16", 8, wgpu::BufferUsages::COPY_SRC),
            size,
        }
    }

    fn copy_to(&self, encoder: &mut wgpu::CommandEncoder, texture: &wgpu::Texture) {
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &self.f16,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.size.0 * 8),
                    rows_per_image: Some(self.size.1),
                },
            },
            texture.as_image_copy(),
            wgpu::Extent3d {
                width: self.size.0,
                height: self.size.1,
                depth_or_array_layers: 1,
            },
        );
    }
}

pub(crate) struct AtmoCompute {
    trans: Arc<Kernel>,
    ms: Arc<Kernel>,
    skyview: Arc<Kernel>,
    params: wgpu::Buffer,
    sv_params: wgpu::Buffer,
    trans_out: Out,
    ms_out: Out,
    sv_out: Out,
    trans_group: wgpu::BindGroup,
    ms_group: wgpu::BindGroup,
    sv_group: wgpu::BindGroup,
    /// The sky-view table (rgb sky radiance per unit sun irradiance).
    pub(crate) skyview_texture: wgpu::Texture,
    /// Camera radius (m, quantised) and sun zenith cosine (quantised) the sky-view was built for.
    sv_key: Option<(Vec<f32>, i64, i64)>,
}

impl AtmoCompute {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let mut cache = KernelCache::default();
        let src = |parts: &[&str]| parts.concat();
        let trans = cache.get(
            device,
            "atmosphere-trans-cs",
            &src(&[COMMON, TRANS_CS]),
            &[
                Binding::Uniform,
                Binding::StorageReadWrite,
                Binding::StorageReadWrite,
            ],
        );
        let ms = cache.get(
            device,
            "atmosphere-ms-cs",
            &src(&[COMMON, TRANS_LOOKUP, MS_CS]),
            &[
                Binding::Uniform,
                Binding::StorageRead,
                Binding::StorageReadWrite,
                Binding::StorageReadWrite,
            ],
        );
        let skyview = cache.get(
            device,
            "atmosphere-skyview-cs",
            &src(&[COMMON, TRANS_LOOKUP, SKYVIEW_CS]),
            &[
                Binding::Uniform,
                Binding::StorageRead,
                Binding::StorageRead,
                Binding::StorageReadWrite,
                Binding::StorageReadWrite,
            ],
        );
        let uniform = |label: &str| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: std::mem::size_of::<Params>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = uniform("atmosphere-cs-params");
        let sv_params = uniform("atmosphere-skyview-params");
        let trans_out = Out::new(device, "atmo-trans", TRANSMITTANCE_SIZE);
        let ms_out = Out::new(device, "atmo-ms", MULTISCATTER_SIZE);
        let sv_out = Out::new(device, "atmo-skyview", SKYVIEW_SIZE);
        let trans_group = trans.bind(device, &[&params, &trans_out.f32, &trans_out.f16]);
        let ms_group = ms.bind(device, &[&params, &trans_out.f32, &ms_out.f32, &ms_out.f16]);
        let sv_group = skyview.bind(
            device,
            &[
                &sv_params,
                &trans_out.f32,
                &ms_out.f32,
                &sv_out.f32,
                &sv_out.f16,
            ],
        );
        let skyview_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atmosphere-skyview"),
            size: wgpu::Extent3d {
                width: SKYVIEW_SIZE.0,
                height: SKYVIEW_SIZE.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Self {
            trans,
            ms,
            skyview,
            params,
            sv_params,
            trans_out,
            ms_out,
            sv_out,
            trans_group,
            ms_group,
            sv_group,
            skyview_texture,
            sv_key: None,
        }
    }

    /// Dispatch the transmittance and multiple-scattering kernels and copy them into the table
    /// textures. `ts` stamps the first dispatch (the whole build is a few dispatches).
    pub(crate) fn build_tables(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        a: &AtmosphereSettings,
        trans_tex: &wgpu::Texture,
        ms_tex: &wgpu::Texture,
    ) {
        queue.write_buffer_counted(
            &self.params,
            0,
            bytemuck::bytes_of(&Params::new(a, [0.0; 2])),
        );
        self.trans.dispatch(
            encoder,
            &self.trans_group,
            [
                TRANSMITTANCE_SIZE.0.div_ceil(8),
                TRANSMITTANCE_SIZE.1.div_ceil(8),
                1,
            ],
            None,
        );
        self.ms.dispatch(
            encoder,
            &self.ms_group,
            [
                MULTISCATTER_SIZE.0.div_ceil(8),
                MULTISCATTER_SIZE.1.div_ceil(8),
                1,
            ],
            None,
        );
        self.trans_out.copy_to(encoder, trans_tex);
        self.ms_out.copy_to(encoder, ms_tex);
    }

    /// Rebuild the sky-view table for the camera radius and sun zenith cosine when they moved
    /// (quantised to 10 m and 0.001) or the tables changed; returns whether it was rebuilt.
    pub(crate) fn ensure_skyview(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        a: &AtmosphereSettings,
        table_key: &[f32],
    ) -> bool {
        let c = a.planet_center;
        let r_km = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() * 1.0e-3;
        let bot = a.planet_radius_m * 1.0e-3;
        let r_km = r_km.clamp(bot, bot + a.atmosphere_height_m * 1.0e-3);
        let up = if r_km > 0.0 {
            [
                -c[0] / (r_km * 1.0e3),
                -c[1] / (r_km * 1.0e3),
                -c[2] / (r_km * 1.0e3),
            ]
        } else {
            [0.0, 1.0, 0.0]
        };
        let s = a.sun_direction;
        let sl = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(1.0e-9);
        let mu_s = ((s[0] * up[0] + s[1] * up[1] + s[2] * up[2]) / sl).clamp(-1.0, 1.0);
        let key = (
            table_key.to_vec(),
            (r_km * 100.0).round() as i64,
            (mu_s * 1000.0).round() as i64,
        );
        if self.sv_key.as_ref() == Some(&key) {
            return false;
        }
        queue.write_buffer_counted(
            &self.sv_params,
            0,
            bytemuck::bytes_of(&Params::new(a, [r_km, mu_s])),
        );
        self.skyview.dispatch(
            encoder,
            &self.sv_group,
            [SKYVIEW_SIZE.0.div_ceil(8), SKYVIEW_SIZE.1.div_ceil(8), 1],
            None,
        );
        self.sv_out.copy_to(encoder, &self.skyview_texture);
        self.sv_key = Some(key);
        true
    }
}
