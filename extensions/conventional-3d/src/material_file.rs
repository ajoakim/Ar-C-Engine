//! PBR material files: `<name>.material.ron` plus an optional folder of PNG maps (ADR-0060).
//!
//! The format is unstable. Maps are decoded on the CPU and kept as RGBA8; the lab renderer samples
//! them directly and a GPU pass uploads them later. Colour-space rule, fixed per map:
//! `albedo` is sRGB, every other map (`normal`, `roughness`, `metallic`, `ao`, `height`) is linear.

use std::path::Path;

use engine_sdk::Material;

use crate::error::ImportError;
use crate::import::{ImportLimits, ImportedTexture, check_uri, decode_image};

/// Current material file version.
pub const MATERIAL_VERSION: u32 = 1;
/// Largest `.material.ron` accepted.
pub const MAX_MATERIAL_FILE_BYTES: u64 = 64 * 1024;
/// Largest map width or height accepted.
pub const MAX_MAP_DIMENSION: u32 = 4096;
/// Largest single map file accepted.
pub const MAX_MAP_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Largest total of one material's decoded maps (RGBA8, 4 bytes per texel).
pub const MAX_MATERIAL_BYTES: u64 = 256 * 1024 * 1024;
/// Name of the licence sidecar inside a material's map folder (ADR-0066).
pub const SOURCE_FILE: &str = "source.ron";

/// Errors from loading a material.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum MaterialError {
    /// Filesystem error.
    #[error("io error: {0}")]
    Io(String),
    /// The `.material.ron` is larger than [`MAX_MATERIAL_FILE_BYTES`].
    #[error("material file is {size} bytes, limit {max}")]
    FileTooLarge {
        /// Size seen.
        size: u64,
        /// Limit.
        max: u64,
    },
    /// Syntax error, or unknown or missing field.
    #[error("material parse error: {0}")]
    Parse(String),
    /// File version is not [`MATERIAL_VERSION`].
    #[error("unsupported material version {found} (supported {MATERIAL_VERSION})")]
    UnknownVersion {
        /// Version in the file.
        found: u32,
    },
    /// A factor is non-finite or out of range.
    #[error("bad material value: {0}")]
    BadValue(&'static str),
    /// A material or folder name is not a plain `[A-Za-z0-9_-]` name.
    #[error("bad material name {0:?}")]
    BadName(String),
    /// The decoded maps of one material together exceed [`MAX_MATERIAL_BYTES`].
    #[error("material maps need {bytes} bytes, limit {max}")]
    MaterialTooLarge {
        /// Bytes after the map that crossed the limit.
        bytes: u64,
        /// Limit.
        max: u64,
    },
    /// A map file is present but could not be decoded within the limits.
    #[error("map `{map}`: {source}")]
    Map {
        /// Map name (`albedo`, `normal`, ...).
        map: &'static str,
        /// Cause.
        source: ImportError,
    },
}

/// Where the shading normal comes from (ADR-0062).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
pub enum Relief {
    /// The normal map when the material has one, else bump mapping from the height map.
    #[default]
    Auto,
    /// The geometric normal; maps are ignored for shading (the baseline of a comparison).
    Flat,
    /// The tangent-space normal map, scaled by `normal_strength`; flat without one.
    Normal,
    /// Bump mapping: the normal is tilted by the height-map gradient, scaled by `height_scale`;
    /// flat without a height map.
    Bump,
}

/// How a height map becomes depth (ADR-0071). The sheet sets the default, a material can override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
pub enum Depth {
    /// The Phase 47 parallax: 16 linear layers with one interpolation (the default; every older
    /// picture and golden is unchanged).
    #[default]
    Standard,
    /// Relief-safe parallax: 32 layers, then 6 bisection steps on the crossing, and the shear is
    /// capped at `n . v >= 0.1` instead of 0.25.
    Deep,
    /// True displacement of a sphere: the surface is pushed in by `parallax_scale * (1 - height)`
    /// of the radius and ray-marched (48 steps and 8 bisection steps through the shell), so the
    /// silhouette changes. Spheres only (a mesh slot falls back to `Deep`).
    Displace,
}

impl Depth {
    /// Parse `standard`, `deep` or `displace`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "standard" => Some(Self::Standard),
            "deep" => Some(Self::Deep),
            "displace" => Some(Self::Displace),
            _ => None,
        }
    }

    /// Lower-case name, the inverse of [`Depth::parse`].
    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Deep => "deep",
            Self::Displace => "displace",
        }
    }
}

/// On-disk material description. All fields have defaults except `version`.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialFile {
    /// Must equal [`MATERIAL_VERSION`].
    pub version: u32,
    /// Linear RGB multiplier of the albedo map (or the colour itself without a map).
    #[serde(default = "one3")]
    pub base_color: [f32; 3],
    /// Roughness factor in `[0, 1]`, multiplies the roughness map.
    #[serde(default = "one")]
    pub roughness: f32,
    /// Metallic factor in `[0, 1]`, multiplies the metallic map.
    #[serde(default)]
    pub metallic: f32,
    /// Linear emissive RGB (>= 0).
    #[serde(default)]
    pub emissive: [f32; 3],
    /// Bump strength: how far the height-map gradient tilts the normal, in `[0, 1]`. Used when
    /// `relief` selects bump mapping (`Auto` without a normal map). The slope is taken per unit of
    /// texture coordinate, so it does not change with the map resolution.
    #[serde(default = "default_height_scale")]
    pub height_scale: f32,
    /// Normal-map strength in `[0, 4]` (1 = as authored).
    #[serde(default = "one")]
    pub normal_strength: f32,
    /// Which normal the shading uses; `Auto` keeps the Phase 45 behaviour.
    #[serde(default)]
    pub relief: Relief,
    /// Parallax mapping depth as a fraction of the sphere radius for a full-depth (height 0)
    /// texel, in `[0, 0.25]`; 0 (the default) switches parallax off. Needs a height map; the
    /// texture coordinate is shifted along the view ray by a fixed 16-step search (ADR-0062).
    #[serde(default)]
    pub parallax_scale: f32,
    /// Apply the ambient occlusion map (to the ambient light; with an environment also as specular
    /// occlusion). `false` ignores the map. Default `true`.
    #[serde(default = "yes")]
    pub use_ao: bool,
    /// How the height map is turned into depth for this material; `None` (the default) takes the
    /// sheet's `depth`. Needs `parallax_scale > 0` and a height map.
    #[serde(default)]
    pub depth: Option<Depth>,
    /// Height-field self-shadowing of the lights for this material; `None` takes the sheet's
    /// `self_shadow`. Needs `parallax_scale > 0` and a height map.
    #[serde(default)]
    pub self_shadow: Option<bool>,
    /// Hex-tiled texture fetches (three offset reads blended, the engine's anti-tiling, ADR-0150)
    /// for this material; `None` (the default) takes the sheet's `anti_tile`.
    #[serde(default)]
    pub anti_tile: Option<bool>,
    /// Map folder relative to the file; default is the file stem.
    #[serde(default)]
    pub maps: Option<String>,
}

fn yes() -> bool {
    true
}
fn one() -> f32 {
    1.0
}
fn one3() -> [f32; 3] {
    [1.0; 3]
}
fn default_height_scale() -> f32 {
    0.3
}

/// Where a material's maps came from and under which licence (`source.ron`, ADR-0066).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialSource {
    /// URL of the pack or the origin of the data.
    pub source_url: String,
    /// Licence identifier, for example `CC0-1.0` or `MIT OR Apache-2.0`.
    pub licence: String,
    /// Attribution or credit line (shown as the second label line of a sheet).
    pub credit: String,
    /// Pack id at the source (for example `Bricks059`).
    pub pack: String,
}

/// A loaded material: factors plus decoded maps. Missing maps are `None` and the factors apply.
#[derive(Debug, Clone)]
pub struct MaterialData {
    /// File stem.
    pub name: String,
    /// The parsed file.
    pub file: MaterialFile,
    /// sRGB colour (alpha ignored).
    pub albedo: Option<ImportedTexture>,
    /// Linear tangent-space normals, +Y up (OpenGL convention).
    pub normal: Option<ImportedTexture>,
    /// Linear roughness in the red channel.
    pub roughness: Option<ImportedTexture>,
    /// Linear metallic in the red channel.
    pub metallic: Option<ImportedTexture>,
    /// Linear ambient occlusion in the red channel (1 = open).
    pub ao: Option<ImportedTexture>,
    /// Linear height in the red channel (1 = high).
    pub height: Option<ImportedTexture>,
    /// The licence sidecar of the map folder, when it has one.
    pub source: Option<MaterialSource>,
    /// A lab slot that shows this mesh instead of the sphere (ADR-0063); `None` for sphere slots.
    pub mesh: Option<std::sync::Arc<crate::lab_mesh::LabMesh>>,
    /// Mip chains of the maps, built on the first trilinear render (ADR-0070).
    pub mips: crate::lab_mips::MipCache,
}

impl MaterialData {
    /// Engine [`Material`] with the factors and no texture ids (upload fills those in later).
    pub fn factors_material(&self) -> Material {
        let c = self.file.base_color;
        Material {
            base_color: [c[0], c[1], c[2], 1.0],
            roughness: self.file.roughness,
            metallic: self.file.metallic,
            emissive: self.file.emissive,
            ..Material::default()
        }
    }
}

/// Plain names only: no separators, dots or empty strings.
pub fn check_name(name: &str) -> Result<(), MaterialError> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if ok {
        Ok(())
    } else {
        Err(MaterialError::BadName(name.to_owned()))
    }
}

/// Parse and validate material text.
///
/// # Errors
/// Parse errors (including unknown fields), wrong version, out-of-range values.
pub fn parse_material(text: &str) -> Result<MaterialFile, MaterialError> {
    if text.len() as u64 > MAX_MATERIAL_FILE_BYTES {
        return Err(MaterialError::FileTooLarge {
            size: text.len() as u64,
            max: MAX_MATERIAL_FILE_BYTES,
        });
    }
    // Header-only parse first so a future version reports as such, not as unknown fields.
    #[derive(serde::Deserialize)]
    struct Header {
        version: u32,
    }
    let header: Header = ron::from_str(text).map_err(|e| MaterialError::Parse(e.to_string()))?;
    if header.version != MATERIAL_VERSION {
        return Err(MaterialError::UnknownVersion {
            found: header.version,
        });
    }
    let f: MaterialFile = ron::from_str(text).map_err(|e| MaterialError::Parse(e.to_string()))?;
    let unit = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
    if !unit(f.roughness) || !unit(f.metallic) || !unit(f.height_scale) {
        return Err(MaterialError::BadValue(
            "roughness, metallic or height_scale outside 0..1",
        ));
    }
    if !(f.parallax_scale.is_finite() && (0.0..=0.25).contains(&f.parallax_scale)) {
        return Err(MaterialError::BadValue("parallax_scale outside 0..0.25"));
    }
    if !(f.normal_strength.is_finite() && (0.0..=4.0).contains(&f.normal_strength)) {
        return Err(MaterialError::BadValue("normal_strength outside 0..4"));
    }
    if !f
        .base_color
        .iter()
        .chain(&f.emissive)
        .all(|c| c.is_finite() && *c >= 0.0)
    {
        return Err(MaterialError::BadValue(
            "base_color or emissive negative or non-finite",
        ));
    }
    if let Some(m) = &f.maps {
        check_uri(m, Some(Path::new("."))).map_err(|_| MaterialError::BadName(m.clone()))?;
    }
    Ok(f)
}

/// Load `<dir>/<name>.material.ron` and its maps from `<dir>/<stem>/` (or the file's `maps`).
///
/// # Errors
/// See [`MaterialError`]; a missing map file is not an error, a bad one is.
pub fn load_material_named(dir: &Path, name: &str) -> Result<MaterialData, MaterialError> {
    check_name(name)?;
    load_material(&dir.join(format!("{name}.material.ron")))
}

/// Load a `*.material.ron` file and its maps.
///
/// # Errors
/// See [`MaterialError`].
pub fn load_material(path: &Path) -> Result<MaterialData, MaterialError> {
    let io = |e: std::io::Error| MaterialError::Io(format!("{}: {e}", path.display()));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let name = file_name
        .strip_suffix(".material.ron")
        .ok_or_else(|| MaterialError::BadName(file_name.to_owned()))?;
    check_name(name)?;
    let size = std::fs::metadata(path).map_err(io)?.len();
    if size > MAX_MATERIAL_FILE_BYTES {
        return Err(MaterialError::FileTooLarge {
            size,
            max: MAX_MATERIAL_FILE_BYTES,
        });
    }
    let bytes = std::fs::read(path).map_err(io)?;
    let text = std::str::from_utf8(&bytes).map_err(|e| MaterialError::Parse(e.to_string()))?;
    let file = parse_material(text)?;
    let folder = path
        .parent()
        .unwrap_or(Path::new("."))
        .join(file.maps.as_deref().unwrap_or(name));
    let limits = ImportLimits {
        max_file_bytes: MAX_MAP_FILE_BYTES,
        max_texture_dimension: MAX_MAP_DIMENSION,
        max_image_alloc: 128 * 1024 * 1024,
        ..ImportLimits::default()
    };
    let used = std::cell::Cell::new(0u64);
    let map = |stem: &'static str| -> Result<Option<ImportedTexture>, MaterialError> {
        let p = folder.join(format!("{stem}.png"));
        match std::fs::metadata(&p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(MaterialError::Io(format!("{}: {e}", p.display()))),
            Ok(m) if m.len() > MAX_MAP_FILE_BYTES => {
                return Err(MaterialError::Map {
                    map: stem,
                    source: ImportError::FileTooLarge {
                        size: m.len(),
                        max: MAX_MAP_FILE_BYTES,
                    },
                });
            }
            Ok(_) => {}
        }
        let bytes =
            std::fs::read(&p).map_err(|e| MaterialError::Io(format!("{}: {e}", p.display())))?;
        let tex = decode_image(&bytes, &limits)
            .map_err(|source| MaterialError::Map { map: stem, source })?;
        used.set(used.get() + tex.rgba8.len() as u64);
        if used.get() > MAX_MATERIAL_BYTES {
            return Err(MaterialError::MaterialTooLarge {
                bytes: used.get(),
                max: MAX_MATERIAL_BYTES,
            });
        }
        Ok(Some(tex))
    };
    let source = match std::fs::read_to_string(folder.join(SOURCE_FILE)) {
        Ok(text) if text.len() as u64 <= MAX_MATERIAL_FILE_BYTES => Some(
            ron::from_str(&text)
                .map_err(|e| MaterialError::Parse(format!("{SOURCE_FILE}: {e}")))?,
        ),
        Ok(text) => {
            return Err(MaterialError::FileTooLarge {
                size: text.len() as u64,
                max: MAX_MATERIAL_FILE_BYTES,
            });
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(MaterialError::Io(format!("{SOURCE_FILE}: {e}"))),
    };
    Ok(MaterialData {
        name: name.to_owned(),
        albedo: map("albedo")?,
        normal: map("normal")?,
        roughness: map("roughness")?,
        metallic: map("metallic")?,
        ao: map("ao")?,
        height: map("height")?,
        source,
        mesh: None,
        mips: Default::default(),
        file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimal_file_uses_defaults() {
        let f = parse_material("(version: 1)").unwrap();
        assert_eq!(f.roughness, 1.0);
        assert_eq!(f.base_color, [1.0; 3]);
        assert_eq!(f.maps, None);
    }

    #[test]
    fn relief_and_parallax_default_to_the_old_behaviour() {
        let f = parse_material("(version: 1)").unwrap();
        assert_eq!((f.relief, f.parallax_scale), (Relief::Auto, 0.0));
        let f = parse_material("(version: 1, relief: Bump, parallax_scale: 0.1)").unwrap();
        assert_eq!((f.relief, f.parallax_scale), (Relief::Bump, 0.1));
        for bad in [
            "(version: 1, relief: Sideways)",
            "(version: 1, parallax_scale: 0.5)",
            "(version: 1, parallax_scale: -0.1)",
        ] {
            assert!(parse_material(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn bad_input_is_typed() {
        assert!(matches!(
            parse_material("(version: 2)"),
            Err(MaterialError::UnknownVersion { found: 2 })
        ));
        assert!(matches!(
            parse_material("(version: 1, bogus: 3)"),
            Err(MaterialError::Parse(_))
        ));
        assert!(matches!(
            parse_material("(version: 1, roughness: 2.0)"),
            Err(MaterialError::BadValue(_))
        ));
        assert!(matches!(
            parse_material("(version: 1, emissive: (-1.0, 0.0, 0.0))"),
            Err(MaterialError::BadValue(_))
        ));
        assert!(matches!(
            parse_material("(version: 1, maps: Some(\"../x\"))"),
            Err(MaterialError::BadName(_))
        ));
        assert!(matches!(
            parse_material("garbage"),
            Err(MaterialError::Parse(_))
        ));
        let big = format!("(version: 1) // {}", "x".repeat(70_000));
        assert!(matches!(
            parse_material(&big),
            Err(MaterialError::FileTooLarge { .. })
        ));
    }

    #[test]
    fn names_are_plain() {
        assert!(check_name("stone_2").is_ok());
        for bad in ["", "../x", "a/b", "a.b", "a b"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("arc_mat_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn png(w: u32, h: u32, path: &Path) {
        image::GrayImage::from_pixel(w, h, image::Luma([128]))
            .save(path)
            .unwrap();
    }

    #[test]
    fn loads_present_maps_and_falls_back_for_missing() {
        let d = temp_dir("load");
        std::fs::write(d.join("t.material.ron"), "(version: 1, roughness: 0.5)").unwrap();
        std::fs::create_dir(d.join("t")).unwrap();
        png(4, 2, &d.join("t").join("roughness.png"));
        let m = load_material_named(&d, "t").unwrap();
        assert_eq!(
            (
                m.roughness.as_ref().unwrap().width,
                m.roughness.as_ref().unwrap().height
            ),
            (4, 2)
        );
        assert!(m.albedo.is_none() && m.normal.is_none() && m.height.is_none());
        assert_eq!(m.factors_material().roughness, 0.5);
        // No folder at all is fine too.
        std::fs::write(d.join("u.material.ron"), "(version: 1)").unwrap();
        assert!(load_material_named(&d, "u").unwrap().albedo.is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn bad_maps_and_files_are_errors_not_panics() {
        let d = temp_dir("bad");
        std::fs::write(d.join("t.material.ron"), "(version: 1)").unwrap();
        std::fs::create_dir(d.join("t")).unwrap();
        std::fs::write(d.join("t").join("albedo.png"), b"not a png").unwrap();
        assert!(matches!(
            load_material_named(&d, "t"),
            Err(MaterialError::Map { map: "albedo", .. })
        ));
        std::fs::remove_file(d.join("t").join("albedo.png")).unwrap();
        png(MAX_MAP_DIMENSION + 1, 1, &d.join("t").join("height.png"));
        assert!(matches!(
            load_material_named(&d, "t"),
            Err(MaterialError::Map {
                map: "height",
                source: ImportError::TextureTooLarge { .. }
            })
        ));
        assert!(matches!(
            load_material_named(&d, "missing"),
            Err(MaterialError::Io(_))
        ));
        assert!(matches!(
            load_material_named(&d, "../t"),
            Err(MaterialError::BadName(_))
        ));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
