//! Photographic PBR texture sets (v1.19, ADR-0114): `<root>/<name>/{albedo.jpg, normal.png,
//! orm.jpg, height.jpg, source.ron}`, CC0 scans fetched by `scripts/fetch_polyhaven.py`. The
//! `orm` map is glTF-style (R occlusion, G roughness, B metallic) and goes to
//! `create_pbr_material` as it is; the albedo is sRGB, the others linear.

use std::path::Path;

use crate::import::{ImportLimits, ImportedTexture, decode_image};
use crate::material_file::check_name;

/// Where a set came from (`source.ron`); the asset test requires every field.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhotoSource {
    /// Page of the set at its library.
    pub source_url: String,
    /// SPDX id; only `CC0-1.0` is accepted by the test.
    pub licence: String,
    /// Photographer or scanner.
    pub author: String,
    /// Date of retrieval, `YYYY-MM-DD`.
    pub retrieved: String,
    /// Id of the set at the library.
    pub pack: String,
    /// Real-world size of one tile as the library states it (may be empty).
    pub scale_m: String,
}

/// One loaded set.
#[derive(Debug, Clone)]
pub struct PhotoSet {
    /// sRGB colour.
    pub albedo: ImportedTexture,
    /// Linear tangent-space normals, +Y up.
    pub normal: ImportedTexture,
    /// Occlusion, roughness, metallic.
    pub orm: ImportedTexture,
    /// Height in the red channel (1 = high), when the library has one.
    pub height: Option<ImportedTexture>,
    /// Origin and licence.
    pub source: PhotoSource,
}

/// Load `<root>/<name>`.
///
/// # Errors
/// A missing or undecodable file, a bad name or a bad `source.ron`, as text.
pub fn load_photo_set(root: &Path, name: &str) -> Result<PhotoSet, String> {
    check_name(name).map_err(|e| e.to_string())?;
    let dir = root.join(name);
    let limits = ImportLimits {
        max_file_bytes: 16 * 1024 * 1024,
        max_texture_dimension: 2048,
        max_image_alloc: 64 * 1024 * 1024,
        ..ImportLimits::default()
    };
    let read = |file: &str| -> Result<Option<ImportedTexture>, String> {
        match std::fs::read(dir.join(file)) {
            Ok(b) => decode_image(&b, &limits)
                .map(Some)
                .map_err(|e| format!("{name}/{file}: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{name}/{file}: {e}")),
        }
    };
    let need =
        |f: &str, o: Option<ImportedTexture>| o.ok_or_else(|| format!("{name}/{f}: missing"));
    let text = std::fs::read_to_string(dir.join("source.ron"))
        .map_err(|e| format!("{name}/source.ron: {e}"))?;
    let source = ron::from_str(&text).map_err(|e| format!("{name}/source.ron: {e}"))?;
    Ok(PhotoSet {
        albedo: need("albedo.jpg", read("albedo.jpg")?)?,
        normal: need("normal.png", read("normal.png")?)?,
        orm: need("orm.jpg", read("orm.jpg")?)?,
        height: read("height.jpg")?,
        source,
    })
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Darken and tint the crevices of `albedo` toward `grime` (sRGB bytes): where the occlusion map
/// (and the height map, when given and the same size) is low the colour moves toward `grime` by up
/// to `amount` (0..1). Dirt in the joints of cobbles, moss in the low parts of a wall. The maps
/// must be the same size as the albedo or the albedo is left alone.
pub fn blend_crevices(
    albedo: &mut ImportedTexture,
    orm: &ImportedTexture,
    height: Option<&ImportedTexture>,
    grime: [u8; 3],
    amount: f32,
) {
    if orm.width != albedo.width || orm.height != albedo.height {
        return;
    }
    let h = height.filter(|h| h.width == albedo.width && h.height == albedo.height);
    for (i, px) in albedo.rgba8.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let ao = f32::from(orm.rgba8[i * 4]) / 255.0;
        let low = h.map_or(1.0, |h| 1.0 - f32::from(h.rgba8[i * 4]) / 255.0);
        let w = smoothstep(0.35, 0.9, (1.0 - ao) * 0.7 + low * 0.3 * (1.0 - ao + 0.3)) * amount;
        for c in 0..3 {
            let v = f32::from(px[c]);
            px[c] = (v + (f32::from(grime[c]) - v) * w)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(v: u8) -> ImportedTexture {
        ImportedTexture {
            width: 2,
            height: 1,
            rgba8: vec![v, v, v, 255, 255, 255, 255, 255],
        }
    }

    #[test]
    fn crevices_take_the_grime_and_open_texels_do_not() {
        let mut a = flat(200);
        // First texel fully occluded, second open.
        let orm = ImportedTexture {
            width: 2,
            height: 1,
            rgba8: vec![0, 200, 0, 255, 255, 200, 0, 255],
        };
        blend_crevices(&mut a, &orm, None, [40, 60, 20], 1.0);
        assert_eq!(&a.rgba8[..3], &[40, 60, 20]);
        assert_eq!(&a.rgba8[4..7], &[255, 255, 255]);
    }

    #[test]
    fn a_wrong_size_map_leaves_the_albedo_alone() {
        let mut a = flat(100);
        let orm = ImportedTexture {
            width: 1,
            height: 1,
            rgba8: vec![0, 0, 0, 255],
        };
        blend_crevices(&mut a, &orm, None, [0; 3], 1.0);
        assert_eq!(a.rgba8, flat(100).rgba8);
    }

    #[test]
    fn bad_names_are_refused() {
        assert!(load_photo_set(Path::new("."), "../x").is_err());
    }
}
