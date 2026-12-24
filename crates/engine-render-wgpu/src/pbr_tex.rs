//! GPU side of the PBR surface materials (Phase 64, ADR-0080): mip chains, the extra bindings of
//! the texture group (normal map, occlusion-roughness-metallic map, factor uniform, anisotropic
//! sampler) and the defaults every plain texture is bound with, so one lit pipeline serves both.

use engine_render::{PbrMap, PbrMaterialDesc};
use wgpu::util::DeviceExt;

/// Bytes of the factor uniform (four `vec4<f32>`): roughness, metallic, clear coat, coat
/// roughness / reflectance, normal strength, occlusion strength, enabled / has normal, has orm /
/// alpha cutoff (0 = none) / parallax depth (0 = off).
pub(crate) const PBR_UNIFORM_BYTES: u64 = 64;

/// Defaults bound with every texture that is not a PBR material, plus the anisotropic sampler.
pub(crate) struct TexBinds {
    pub pbr_sampler: wgpu::Sampler,
    flat_normal: wgpu::TextureView,
    flat_orm: wgpu::TextureView,
    off: wgpu::Buffer,
}

fn view_1x1(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    texel: [u8; 4],
) -> wgpu::TextureView {
    let extent = wgpu::Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: 1,
    };
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        t.as_image_copy(),
        &texel,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        extent,
    );
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

impl TexBinds {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            pbr_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("pbr-sampler"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                anisotropy_clamp: 8,
                ..Default::default()
            }),
            flat_normal: view_1x1(device, queue, "flat-normal", [128, 128, 255, 255]),
            flat_orm: view_1x1(device, queue, "open-orm", [255, 255, 0, 255]),
            off: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("pbr-off"),
                contents: &[0u8; PBR_UNIFORM_BYTES as usize],
                usage: wgpu::BufferUsages::UNIFORM,
            }),
        }
    }

    /// The bind group of the texture layout: base map and sampler plus the PBR extras (the
    /// defaults when `pbr` is `None`).
    pub(crate) fn group(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        label: &str,
        base: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        pbr: Option<(&wgpu::TextureView, &wgpu::TextureView, &wgpu::Buffer)>,
    ) -> wgpu::BindGroup {
        let (normal, orm, uniform) = match pbr {
            Some((n, o, u)) => (n, o, u),
            None => (&self.flat_normal, &self.flat_orm, &self.off),
        };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(base),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(normal),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(orm),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.pbr_sampler),
                },
            ],
        })
    }
}

fn srgb_to_linear(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5) as u8
}

/// How a map is averaged when a mip level is made.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapKind {
    /// Colour: averaged in linear light, alpha plainly.
    Srgb,
    /// Linear data: averaged plainly.
    Linear,
    /// Tangent-space normals: averaged as vectors and renormalised.
    Normal,
}

/// The next mip level of a `w x h` map (a 2x2 box, clamped at the edges for odd sizes).
fn next_level(src: &[u8], w: u32, h: u32, kind: MapKind) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0.0_f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let sx = (2 * x + dx).min(w - 1);
                let sy = (2 * y + dy).min(h - 1);
                let i = ((sy * w + sx) * 4) as usize;
                for (c, a) in acc.iter_mut().enumerate() {
                    let v = src[i + c];
                    *a += match (kind, c) {
                        (MapKind::Srgb, 0..=2) => srgb_to_linear(v),
                        (MapKind::Normal, 0..=2) => f32::from(v) / 255.0 * 2.0 - 1.0,
                        _ => f32::from(v) / 255.0,
                    };
                }
            }
            for a in &mut acc {
                *a *= 0.25;
            }
            match kind {
                MapKind::Srgb => out.extend([
                    linear_to_srgb(acc[0]),
                    linear_to_srgb(acc[1]),
                    linear_to_srgb(acc[2]),
                    (acc[3] * 255.0 + 0.5) as u8,
                ]),
                MapKind::Linear => out.extend(acc.map(|a| (a * 255.0 + 0.5) as u8)),
                MapKind::Normal => {
                    let len = (acc[0] * acc[0] + acc[1] * acc[1] + acc[2] * acc[2]).sqrt();
                    let k = if len > 1.0e-6 { 1.0 / len } else { 0.0 };
                    let enc = |v: f32| (((v * k) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    let z = if k == 0.0 { 255 } else { enc(acc[2]) };
                    out.extend([enc(acc[0]), enc(acc[1]), z, 255]);
                }
            }
        }
    }
    (nw, nh, out)
}

/// A mipped texture: the full chain is written, level 0 first.
pub(crate) fn upload_mipped(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    map: &PbrMap<'_>,
    kind: MapKind,
) -> wgpu::Texture {
    let levels = 32 - map.width.max(map.height).leading_zeros();
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: map.width,
            height: map.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if kind == MapKind::Srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let (mut w, mut h, mut data) = (map.width, map.height, map.rgba8.to_vec());
    for level in 0..levels {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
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
        if level + 1 < levels {
            (w, h, data) = next_level(&data, w, h, kind);
        }
    }
    texture
}

/// The factor uniform of a material (layout in the shader: `PbrParams`).
pub(crate) fn uniform_bytes(d: &PbrMaterialDesc<'_>) -> [u8; PBR_UNIFORM_BYTES as usize] {
    let f = [
        d.roughness,
        d.metallic,
        d.clearcoat,
        d.clearcoat_roughness,
        d.reflectance,
        d.normal_strength,
        d.occlusion_strength,
        1.0 + d.anti_tile.clamp(0.0, 1.0),
        if d.normal.is_some() { 1.0 } else { 0.0 },
        if d.orm.is_some() { 1.0 } else { 0.0 },
        d.alpha_cutoff,
        d.parallax,
        d.emissive[0],
        d.emissive[1],
        d.emissive[2],
        d.sway,
    ];
    let mut out = [0u8; PBR_UNIFORM_BYTES as usize];
    for (i, v) in f.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mip_levels_average_and_keep_normals_unit() {
        let src: Vec<u8> = [
            [0u8, 0, 0, 255],
            [255, 255, 255, 255],
            [255, 255, 255, 255],
            [0, 0, 0, 255],
        ]
        .concat();
        let (w, h, lin) = next_level(&src, 2, 2, MapKind::Linear);
        assert_eq!((w, h), (1, 1));
        assert_eq!(lin[0], 128);
        // Averaged in linear light, black and white give about 188 in sRGB.
        let (_, _, col) = next_level(&src, 2, 2, MapKind::Srgb);
        assert!((186..=190).contains(&col[0]), "{}", col[0]);
        // Opposite tilts cancel to the flat normal.
        let tilt = [
            [255u8, 128, 218, 255],
            [0, 128, 218, 255],
            [255, 128, 218, 255],
            [0, 128, 218, 255],
        ]
        .concat();
        let (_, _, n) = next_level(&tilt, 2, 2, MapKind::Normal);
        assert!(n[0].abs_diff(128) <= 1 && n[2] > 250, "{n:?}");
        // Odd sizes clamp at the edge.
        let odd = vec![200u8; 3 * 3 * 4];
        let (w, h, o) = next_level(&odd, 3, 3, MapKind::Linear);
        assert_eq!((w, h, o[0]), (1, 1, 200));
    }

    #[test]
    fn the_uniform_has_the_documented_layout() {
        let d = PbrMaterialDesc {
            alpha_cutoff: 0.0,
            parallax: 0.0,
            sway: 0.0,
            anti_tile: 0.0,
            label: "t",
            base: PbrMap {
                width: 1,
                height: 1,
                rgba8: &[0; 4],
            },
            normal: None,
            orm: Some(PbrMap {
                width: 1,
                height: 1,
                rgba8: &[0; 4],
            }),
            roughness: 0.25,
            metallic: 0.5,
            clearcoat: 1.0,
            clearcoat_roughness: 0.1,
            reflectance: 0.5,
            normal_strength: 1.0,
            occlusion_strength: 1.0,
            emissive: [0.5, 0.25, 0.0],
        };
        let b = uniform_bytes(&d);
        let f = |i: usize| f32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap());
        assert_eq!(
            (f(0), f(1), f(2), f(7), f(8), f(9)),
            (0.25, 0.5, 1.0, 1.0, 0.0, 1.0)
        );
        assert_eq!((f(12), f(13), f(14)), (0.5, 0.25, 0.0));
    }
}
