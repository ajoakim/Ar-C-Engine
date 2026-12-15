//! glTF materials as engine PBR materials (Phase 86, ADR-0102): which materials take the PBR path
//! and the repacking of glTF's two linear maps (occlusion in R of one texture, roughness in G and
//! metallic in B of another) into the engine's single occlusion-roughness-metallic map.

use crate::import::{ImportedMaterial, ImportedTexture};

/// Whether `m` is shaded by the PBR path: any map, a roughness or metallic factor that differs
/// from glTF's defaults (1, 1), or emission. A material with only a base colour (and texture)
/// stays on the plain textured path, as before Phase 86.
#[must_use]
pub fn needs_pbr(m: &ImportedMaterial) -> bool {
    m.normal_texture.is_some()
        || m.metallic_roughness_texture.is_some()
        || m.occlusion_texture.is_some()
        || m.roughness != 1.0
        || m.metallic != 1.0
        || m.emissive != [0.0; 3]
}

/// One channel of `t` at normalised `(u, v)`, bilinear with clamped edges.
fn sample(t: &ImportedTexture, u: f32, v: f32, channel: usize) -> f32 {
    let (w, h) = (t.width as usize, t.height as usize);
    let fx = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let at = |x: usize, y: usize| f32::from(t.rgba8[(y * w + x) * 4 + channel]);
    let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * tx;
    let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * tx;
    top + (bottom - top) * ty
}

/// The engine's occlusion (R), roughness (G), metallic (B) map from glTF's occlusion texture (R)
/// and metallic-roughness texture (G roughness, B metallic). The result has the larger width and
/// the larger height of the two and the smaller map is resampled bilinearly. A missing occlusion
/// map is white (no occlusion); a missing metallic-roughness map is white, so the factors alone
/// decide. `None` when both are missing.
#[must_use]
pub fn repack_orm(
    occlusion: Option<&ImportedTexture>,
    metallic_roughness: Option<&ImportedTexture>,
) -> Option<ImportedTexture> {
    let sizes: Vec<(u32, u32)> = [occlusion, metallic_roughness]
        .into_iter()
        .flatten()
        .map(|t| (t.width, t.height))
        .collect();
    let width = sizes.iter().map(|s| s.0).max()?;
    let height = sizes.iter().map(|s| s.1).max()?;
    let mut rgba8 = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let (u, v) = (
                (x as f32 + 0.5) / width as f32,
                (y as f32 + 0.5) / height as f32,
            );
            let r = occlusion.map_or(255.0, |t| sample(t, u, v, 0));
            let (g, b) = metallic_roughness
                .map_or((255.0, 255.0), |t| (sample(t, u, v, 1), sample(t, u, v, 2)));
            rgba8.extend_from_slice(&[r.round() as u8, g.round() as u8, b.round() as u8, 255]);
        }
    }
    Some(ImportedTexture {
        width,
        height,
        rgba8,
    })
}

/// The maps of a material pack as the engine's PBR path takes them: base colour, normal and the
/// occlusion-roughness-metallic map (Phase 90, ADR-0105).
#[derive(Debug, Clone)]
pub struct PackMaps {
    /// Base colour (sRGB).
    pub base: ImportedTexture,
    /// Tangent-space normal (linear).
    pub normal: Option<ImportedTexture>,
    /// Occlusion (R), roughness (G), metallic (B).
    pub orm: Option<ImportedTexture>,
}

/// Repack the maps of `m` (roughness and metallic each in the red channel of their own file) for
/// `create_pbr_material`. `None` when the pack has no albedo.
#[must_use]
pub fn pack_maps(m: &crate::material_file::MaterialData) -> Option<PackMaps> {
    let base = m.albedo.clone()?;
    // The roughness and metallic maps become one glTF-style metallic-roughness texture.
    let mr = match (&m.roughness, &m.metallic) {
        (None, None) => None,
        (r, mt) => {
            let t = r.as_ref().or(mt.as_ref())?;
            let at = |tex: &Option<ImportedTexture>, i: usize, default: u8| {
                tex.as_ref().map_or(default, |t| t.rgba8[i * 4])
            };
            let same = |tex: &Option<ImportedTexture>| {
                tex.as_ref()
                    .is_none_or(|x| x.width == t.width && x.height == t.height)
            };
            if !same(r) || !same(mt) {
                return None;
            }
            let rgba8 = (0..(t.width * t.height) as usize)
                .flat_map(|i| [0, at(r, i, 255), at(mt, i, 0), 255])
                .collect();
            Some(ImportedTexture {
                width: t.width,
                height: t.height,
                rgba8,
            })
        }
    };
    let orm = repack_orm(m.ao.as_ref(), mr.as_ref());
    Some(PackMaps {
        base,
        normal: m.normal.clone(),
        orm,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, px: [u8; 4]) -> ImportedTexture {
        ImportedTexture {
            width: w,
            height: h,
            rgba8: px
                .iter()
                .copied()
                .cycle()
                .take((w * h * 4) as usize)
                .collect(),
        }
    }

    #[test]
    fn only_materials_with_pbr_content_take_the_pbr_path() {
        let plain = ImportedMaterial::default();
        assert!(
            !needs_pbr(&plain),
            "spec-default factors and no maps stay plain"
        );
        assert!(needs_pbr(&ImportedMaterial {
            roughness: 0.4,
            ..plain.clone()
        }));
        assert!(needs_pbr(&ImportedMaterial {
            metallic: 0.0,
            ..plain.clone()
        }));
        assert!(needs_pbr(&ImportedMaterial {
            emissive: [1.0, 0.0, 0.0],
            ..plain.clone()
        }));
        assert!(needs_pbr(&ImportedMaterial {
            normal_texture: Some(0),
            ..plain.clone()
        }));
        assert!(needs_pbr(&ImportedMaterial {
            occlusion_texture: Some(0),
            ..plain.clone()
        }));
        assert!(needs_pbr(&ImportedMaterial {
            metallic_roughness_texture: Some(0),
            ..plain
        }));
    }

    #[test]
    fn channels_land_where_the_engine_reads_them() {
        let occ = flat(4, 4, [200, 1, 2, 255]);
        let mr = flat(4, 4, [9, 120, 60, 255]);
        let orm = repack_orm(Some(&occ), Some(&mr)).unwrap();
        assert_eq!((orm.width, orm.height), (4, 4));
        assert_eq!(&orm.rgba8[..4], &[200, 120, 60, 255]);
        assert!(orm.rgba8.chunks(4).all(|p| p == [200, 120, 60, 255]));
    }

    #[test]
    fn a_missing_map_is_white_and_both_missing_is_none() {
        let mr = flat(2, 2, [0, 90, 30, 255]);
        let only_mr = repack_orm(None, Some(&mr)).unwrap();
        assert_eq!(&only_mr.rgba8[..4], &[255, 90, 30, 255]);
        let occ = flat(2, 2, [64, 0, 0, 255]);
        let only_occ = repack_orm(Some(&occ), None).unwrap();
        assert_eq!(&only_occ.rgba8[..4], &[64, 255, 255, 255]);
        assert!(repack_orm(None, None).is_none());
    }

    #[test]
    fn mixed_sizes_take_the_larger_and_resample_smoothly() {
        // A 2x1 occlusion ramp (0 -> 255) against a 4x2 metallic-roughness map.
        let occ = ImportedTexture {
            width: 2,
            height: 1,
            rgba8: vec![0, 0, 0, 255, 255, 0, 0, 255],
        };
        let mr = flat(4, 2, [0, 100, 50, 255]);
        let orm = repack_orm(Some(&occ), Some(&mr)).unwrap();
        assert_eq!((orm.width, orm.height), (4, 2));
        let row: Vec<u8> = (0..4).map(|x| orm.rgba8[x * 4]).collect();
        assert!(
            row.windows(2).all(|w| w[0] <= w[1]),
            "ramp stays monotonic: {row:?}"
        );
        assert_eq!((row[0], row[3]), (0, 255));
        assert!(row[1] > 0 && row[2] < 255);
        assert!(orm.rgba8.chunks(4).all(|p| p[1] == 100 && p[2] == 50));
    }
}
