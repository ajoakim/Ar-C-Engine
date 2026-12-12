//! Import of scanned PBR texture packs (ambientCG style) into a lab material (Phase 52, ADR-0066).
//!
//! Input is an unpacked folder holding files named `<id>_<Map>.<png|jpg>` (`Color`, `NormalGL`,
//! `NormalDX`, `Roughness`, `AmbientOcclusion`, `Displacement`, `Metalness`; other files are
//! ignored). Output is `<out>/<name>.material.ron`, `<out>/<name>/<map>.png` and the licence
//! sidecar `<out>/<name>/source.ron`. Inputs are untrusted: every dimension and the total decoded
//! size are checked from the image headers before anything is decoded.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageReader};

use crate::material_file::{SOURCE_FILE, check_name};

/// Largest input side accepted at all, whatever the caller's cap (decoder allocation guard).
pub const HARD_INPUT_DIMENSION: u32 = 8192;
/// Largest input file read.
const MAX_INPUT_FILE_BYTES: u64 = 128 * 1024 * 1024;

/// Errors from [`import_pack`].
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PackError {
    /// Filesystem error.
    #[error("io error: {0}")]
    Io(String),
    /// The material name is not a plain name, or a text option is empty or not printable ASCII.
    #[error("bad option: {0}")]
    BadOption(String),
    /// The folder holds no recognised map.
    #[error("no texture maps found in {0}")]
    NoMaps(String),
    /// Two files fill the same slot.
    #[error("two files for the `{0}` map")]
    Duplicate(&'static str),
    /// A map could not be decoded.
    #[error("map `{map}`: {message}")]
    Decode {
        /// Slot name.
        map: &'static str,
        /// Cause.
        message: String,
    },
    /// A map is larger than the dimension cap and no downscale was asked for.
    #[error("map `{map}` is {width}x{height}, cap {max} (use a size to downscale)")]
    MapTooLarge {
        /// Slot name.
        map: &'static str,
        /// Input width.
        width: u32,
        /// Input height.
        height: u32,
        /// The cap that applied.
        max: u32,
    },
    /// The decoded maps together would exceed the memory cap.
    #[error("decoded maps need {bytes} bytes, cap {max}")]
    TotalTooLarge {
        /// Bytes needed (RGBA8, as the loader holds them).
        bytes: u64,
        /// The cap.
        max: u64,
    },
}

/// What to import and how.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportOptions {
    /// Material name (plain `[A-Za-z0-9_-]`).
    pub name: String,
    /// Where the pack came from (URL), recorded in the sidecar.
    pub source_url: String,
    /// Licence identifier, recorded in the sidecar (default `CC0-1.0`).
    pub licence: String,
    /// Attribution line (default `ambientCG.com`).
    pub credit: String,
    /// Pack id (for example `Bricks059`); defaults to the pack folder's name.
    pub pack: Option<String>,
    /// Largest accepted output side per map.
    pub max_dimension: u32,
    /// Largest total of decoded output maps in bytes (4 per texel).
    pub max_total_bytes: u64,
    /// Downscale maps whose longer side exceeds this to it (aspect kept); must be within
    /// `max_dimension`.
    pub size: Option<u32>,
}

impl ImportOptions {
    /// Options with the CC0 ambientCG defaults and the documented caps (2048 px, 128 MiB).
    pub fn new(name: &str, source_url: &str) -> Self {
        Self {
            name: name.to_owned(),
            source_url: source_url.to_owned(),
            licence: "CC0-1.0".to_owned(),
            credit: "ambientCG.com".to_owned(),
            pack: None,
            max_dimension: 2048,
            max_total_bytes: 128 * 1024 * 1024,
            size: None,
        }
    }
}

/// What an import wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// (slot, width, height) per written map.
    pub maps: Vec<(&'static str, u32, u32)>,
    /// The `.material.ron` path.
    pub material: PathBuf,
    /// Notes, for example a NormalDX fallback or a missing map's factor.
    pub notes: Vec<String>,
}

/// One output slot and the pack suffixes (lower case) that fill it.
struct Slot {
    name: &'static str,
    suffixes: &'static [&'static str],
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Colour,
    Normal,
    NormalDx,
    Scalar,
}

const SLOTS: [Slot; 7] = [
    Slot {
        name: "albedo",
        suffixes: &["color", "albedo", "basecolor", "diffuse"],
        kind: Kind::Colour,
    },
    Slot {
        name: "normal",
        suffixes: &["normalgl", "normal"],
        kind: Kind::Normal,
    },
    // Fallback for packs without a GL normal map; the slot keeps the name `normal`.
    Slot {
        name: "normal",
        suffixes: &["normaldx"],
        kind: Kind::NormalDx,
    },
    Slot {
        name: "roughness",
        suffixes: &["roughness"],
        kind: Kind::Scalar,
    },
    Slot {
        name: "metallic",
        suffixes: &["metalness", "metallic"],
        kind: Kind::Scalar,
    },
    Slot {
        name: "ao",
        suffixes: &["ambientocclusion", "ao"],
        kind: Kind::Scalar,
    },
    Slot {
        name: "height",
        suffixes: &["displacement", "height"],
        kind: Kind::Scalar,
    },
];

fn io(p: &Path, e: impl std::fmt::Display) -> PackError {
    PackError::Io(format!("{}: {e}", p.display()))
}

fn printable(what: &str, s: &str) -> Result<(), PackError> {
    if s.is_empty() || s.len() > 200 || !s.chars().all(|c| (' '..='~').contains(&c)) {
        return Err(PackError::BadOption(format!(
            "{what} must be 1 to 200 printable ASCII characters"
        )));
    }
    Ok(())
}

/// Find the files of a pack: slot index -> path. A pack with both `NormalGL` and `NormalDX` uses
/// the GL one.
fn discover(dir: &Path) -> Result<Vec<Option<PathBuf>>, PackError> {
    let mut found: Vec<Option<PathBuf>> = vec![None; SLOTS.len()];
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| io(dir, e))?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        if !matches!(ext.as_deref(), Some("png" | "jpg" | "jpeg")) {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some((_, suffix)) = stem.rsplit_once('_') else {
            continue;
        };
        if let Some(i) = SLOTS.iter().position(|s| s.suffixes.contains(&suffix)) {
            if found[i].is_some() {
                return Err(PackError::Duplicate(SLOTS[i].name));
            }
            found[i] = Some(p);
        }
    }
    // NormalDX only when there is no GL normal map.
    if found[1].is_some() {
        found[2] = None;
    }
    Ok(found)
}

fn output_size(w: u32, h: u32, size: Option<u32>) -> (u32, u32) {
    match size {
        Some(s) if w.max(h) > s => {
            let scale =
                |v: u32| ((u64::from(v) * u64::from(s)).div_ceil(u64::from(w.max(h)))) as u32;
            (scale(w).max(1), scale(h).max(1))
        }
        _ => (w, h),
    }
}

fn save_png(path: &Path, img: &DynamicImage) -> Result<(), PackError> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
    let file = std::fs::File::create(path).map_err(|e| io(path, e))?;
    let enc = PngEncoder::new_with_quality(
        std::io::BufWriter::new(file),
        CompressionType::Best,
        PngFilter::Adaptive,
    );
    enc.write_image(
        img.as_bytes(),
        img.width(),
        img.height(),
        img.color().into(),
    )
    .map_err(|e| io(path, e))
}

/// Import the pack in `pack_dir` into `out_dir` (see the module text).
///
/// # Errors
/// [`PackError`]: bad options, no maps, a map over the dimension cap, decoded maps over the memory
/// cap, decode failures or filesystem errors. Nothing is written before every map passed its
/// header checks.
pub fn import_pack(
    pack_dir: &Path,
    out_dir: &Path,
    opts: &ImportOptions,
) -> Result<ImportReport, PackError> {
    check_name(&opts.name).map_err(|e| PackError::BadOption(e.to_string()))?;
    printable("source_url", &opts.source_url)?;
    printable("licence", &opts.licence)?;
    printable("credit", &opts.credit)?;
    let pack = opts.pack.clone().unwrap_or_else(|| {
        pack_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("pack")
            .to_owned()
    });
    printable("pack", &pack)?;
    let cap = opts.max_dimension.min(HARD_INPUT_DIMENSION);
    if let Some(s) = opts.size
        && !(1..=cap).contains(&s)
    {
        return Err(PackError::BadOption(format!("size must be 1..={cap}")));
    }

    let found = discover(pack_dir)?;
    if found.iter().all(Option::is_none) {
        return Err(PackError::NoMaps(pack_dir.display().to_string()));
    }

    // Header pass: every dimension and the total, before any decode.
    let mut plan: Vec<(usize, PathBuf, (u32, u32))> = Vec::new();
    let mut total = 0u64;
    for (i, path) in found.iter().enumerate() {
        let Some(path) = path else { continue };
        let slot = &SLOTS[i];
        let len = std::fs::metadata(path).map_err(|e| io(path, e))?.len();
        if len > MAX_INPUT_FILE_BYTES {
            return Err(PackError::Decode {
                map: slot.name,
                message: format!("file is {len} bytes, limit {MAX_INPUT_FILE_BYTES}"),
            });
        }
        let bytes = std::fs::read(path).map_err(|e| io(path, e))?;
        let (w, h) = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|e| io(path, e))?
            .into_dimensions()
            .map_err(|e| PackError::Decode {
                map: slot.name,
                message: e.to_string(),
            })?;
        let (ow, oh) = output_size(w, h, opts.size);
        if w == 0 || h == 0 || w.max(h) > HARD_INPUT_DIMENSION || ow.max(oh) > cap {
            return Err(PackError::MapTooLarge {
                map: slot.name,
                width: w,
                height: h,
                max: cap,
            });
        }
        total += u64::from(ow) * u64::from(oh) * 4;
        if total > opts.max_total_bytes {
            return Err(PackError::TotalTooLarge {
                bytes: total,
                max: opts.max_total_bytes,
            });
        }
        plan.push((i, path.clone(), (ow, oh)));
    }

    let folder = out_dir.join(&opts.name);
    std::fs::create_dir_all(&folder).map_err(|e| io(&folder, e))?;
    let mut notes = Vec::new();
    let mut maps = Vec::new();
    for (i, path, (ow, oh)) in plan {
        let slot = &SLOTS[i];
        let bytes = std::fs::read(path.as_path()).map_err(|e| io(&path, e))?;
        let dec = |e: image::ImageError| PackError::Decode {
            map: slot.name,
            message: e.to_string(),
        };
        let mut reader = ImageReader::new(Cursor::new(&bytes))
            .with_guessed_format()
            .map_err(|e| io(&path, e))?;
        let mut lim = image::Limits::default();
        lim.max_alloc = Some(512 * 1024 * 1024);
        reader.limits(lim);
        // 16-bit and float inputs are narrowed to 8 bit by the conversions.
        let rgb = reader.decode().map_err(dec)?.to_rgb8();
        let rgb = if (rgb.width(), rgb.height()) == (ow, oh) {
            rgb
        } else {
            imageops::resize(&rgb, ow, oh, FilterType::Lanczos3)
        };
        let out: DynamicImage = match slot.kind {
            Kind::Colour | Kind::Normal => DynamicImage::ImageRgb8(rgb),
            Kind::NormalDx => {
                notes.push("NormalDX used with the green channel flipped (no NormalGL)".to_owned());
                let mut rgb = rgb;
                for p in rgb.pixels_mut() {
                    p.0[1] = 255 - p.0[1];
                }
                DynamicImage::ImageRgb8(rgb)
            }
            Kind::Scalar => {
                // Scalar maps keep the red channel (ambientCG stores them as grey).
                let grey: Vec<u8> = rgb.pixels().map(|p| p.0[0]).collect();
                DynamicImage::ImageLuma8(image::GrayImage::from_raw(ow, oh, grey).ok_or(
                    PackError::Decode {
                        map: slot.name,
                        message: "buffer size mismatch".to_owned(),
                    },
                )?)
            }
        };
        save_png(&folder.join(format!("{}.png", slot.name)), &out)?;
        maps.push((slot.name, ow, oh));
    }
    let has = |n: &str| maps.iter().any(|(m, ..)| *m == n);

    // Missing-map fallbacks are factors in the material file.
    let (roughness, base) = (
        if has("roughness") { 1.0 } else { 0.8 },
        if has("albedo") { 1.0 } else { 0.5 },
    );
    if !has("albedo") {
        notes.push("no Color map: base_color 0.5 grey".to_owned());
    }
    if !has("roughness") {
        notes.push("no Roughness map: roughness factor 0.8".to_owned());
    }
    let metallic = if has("metallic") { 1.0 } else { 0.0 };
    let ron = format!(
        "// Imported from {pack} ({}) by import_material; maps in {}/ (ADR-0066).\n(\n    version: 1,\n    base_color: ({base:?}, {base:?}, {base:?}),\n    roughness: {roughness:?},\n    metallic: {metallic:?},\n    height_scale: 0.6,\n    normal_strength: 1.0,\n)\n",
        opts.licence, opts.name
    );
    let material = out_dir.join(format!("{}.material.ron", opts.name));
    std::fs::write(&material, ron).map_err(|e| io(&material, e))?;
    let source = format!(
        "(\n    source_url: {:?},\n    licence: {:?},\n    credit: {:?},\n    pack: {:?},\n)\n",
        opts.source_url, opts.licence, opts.credit, pack
    );
    let sidecar = folder.join(SOURCE_FILE);
    std::fs::write(&sidecar, source).map_err(|e| io(&sidecar, e))?;
    Ok(ImportReport {
        maps,
        material,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material_file::load_material_named;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arc_import_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn rgb(path: &Path, w: u32, h: u32, px: [u8; 3]) {
        image::RgbImage::from_pixel(w, h, image::Rgb(px))
            .save(path)
            .unwrap();
    }

    /// A tiny pack: Color, NormalGL, a 16-bit grey Roughness and a Displacement; no AO or
    /// Metalness; a preview PNG and a `.usdc` that must be ignored.
    fn pack(d: &Path, size: u32) {
        rgb(&d.join("T_1K_Color.png"), size, size, [200, 100, 50]);
        rgb(&d.join("T_1K_NormalGL.png"), size, size, [128, 200, 255]);
        let r16 = image::ImageBuffer::<image::Luma<u16>, _>::from_pixel(
            size,
            size,
            image::Luma([32768u16]),
        );
        r16.save(d.join("T_1K_Roughness.png")).unwrap();
        rgb(&d.join("T_1K_Displacement.png"), size, size, [90, 90, 90]);
        rgb(&d.join("T.png"), size, size, [1, 2, 3]);
        std::fs::write(d.join("T_1K.usdc"), b"x").unwrap();
    }

    #[test]
    fn imports_maps_with_the_right_slots_and_loads() {
        let (src, out) = (temp("src"), temp("out"));
        pack(&src, 8);
        let mut o = ImportOptions::new("t_brick", "https://example.invalid/T");
        o.pack = Some("T".into());
        let rep = import_pack(&src, &out, &o).unwrap();
        let names: Vec<_> = rep.maps.iter().map(|m| m.0).collect();
        assert_eq!(names, ["albedo", "normal", "roughness", "height"]);
        let m = load_material_named(&out, "t_brick").unwrap();
        // Colour kept as sRGB bytes; the 16-bit 0x8000 narrows to 128.
        assert_eq!(&m.albedo.as_ref().unwrap().rgba8[..3], &[200, 100, 50]);
        assert_eq!(m.roughness.as_ref().unwrap().rgba8[0], 128);
        assert!(m.ao.is_none() && m.metallic.is_none());
        assert_eq!(m.file.roughness, 1.0);
        let s = m.source.expect("sidecar");
        assert_eq!((s.licence.as_str(), s.pack.as_str()), ("CC0-1.0", "T"));
        assert!(rep.notes.is_empty());
    }

    #[test]
    fn missing_maps_become_factors() {
        let (src, out) = (temp("srcf"), temp("outf"));
        rgb(&src.join("X_Displacement.png"), 4, 4, [10, 10, 10]);
        let rep = import_pack(&src, &out, &ImportOptions::new("bare", "u")).unwrap();
        assert_eq!(rep.notes.len(), 2);
        let m = load_material_named(&out, "bare").unwrap();
        assert_eq!((m.file.roughness, m.file.base_color), (0.8, [0.5; 3]));
        assert!(m.albedo.is_none() && m.height.is_some());
    }

    #[test]
    fn normal_dx_is_a_flipped_fallback_and_gl_wins() {
        let (src, out) = (temp("srcn"), temp("outn"));
        rgb(&src.join("X_NormalDX.png"), 4, 4, [128, 200, 255]);
        let rep = import_pack(&src, &out, &ImportOptions::new("dx", "u")).unwrap();
        assert_eq!(rep.notes.len(), 3);
        let m = load_material_named(&out, "dx").unwrap();
        assert_eq!(m.normal.unwrap().rgba8[1], 55);
        rgb(&src.join("X_NormalGL.png"), 4, 4, [128, 200, 255]);
        let rep = import_pack(&src, &out, &ImportOptions::new("gl", "u")).unwrap();
        assert!(rep.notes.iter().all(|n| !n.contains("NormalDX")));
        assert_eq!(
            load_material_named(&out, "gl")
                .unwrap()
                .normal
                .unwrap()
                .rgba8[1],
            200
        );
    }

    #[test]
    fn caps_and_downscale_give_typed_errors() {
        let (src, out) = (temp("srcc"), temp("outc"));
        pack(&src, 64);
        let mut o = ImportOptions::new("big", "u");
        o.max_dimension = 32;
        assert!(matches!(
            import_pack(&src, &out, &o),
            Err(PackError::MapTooLarge {
                max: 32,
                width: 64,
                ..
            })
        ));
        // Downscaling under the cap makes it pass, with the maps at the target size.
        o.size = Some(16);
        let rep = import_pack(&src, &out, &o).unwrap();
        assert!(rep.maps.iter().all(|m| (m.1, m.2) == (16, 16)));
        // Total cap: four 64x64 maps need 4 * 16 KiB.
        let mut t = ImportOptions::new("tot", "u");
        t.max_total_bytes = 40_000;
        assert!(matches!(
            import_pack(&src, &out, &t),
            Err(PackError::TotalTooLarge { .. })
        ));
        assert!(
            !out.join("tot").exists(),
            "nothing written after a header failure"
        );
        o.size = Some(33);
        assert!(matches!(
            import_pack(&src, &out, &o),
            Err(PackError::BadOption(_))
        ));
    }

    #[test]
    fn bad_input_is_typed() {
        let (src, out) = (temp("srcb"), temp("outb"));
        assert!(matches!(
            import_pack(&src, &out, &ImportOptions::new("n", "u")),
            Err(PackError::NoMaps(_))
        ));
        assert!(matches!(
            import_pack(&src, &out, &ImportOptions::new("../n", "u")),
            Err(PackError::BadOption(_))
        ));
        assert!(matches!(
            import_pack(&src, &out, &ImportOptions::new("n", "")),
            Err(PackError::BadOption(_))
        ));
        std::fs::write(src.join("X_Color.png"), b"not a png").unwrap();
        assert!(matches!(
            import_pack(&src, &out, &ImportOptions::new("n", "u")),
            Err(PackError::Decode { map: "albedo", .. })
        ));
        rgb(&src.join("X_Color.jpg"), 4, 4, [1, 1, 1]);
        assert!(matches!(
            import_pack(&src, &out, &ImportOptions::new("n", "u")),
            Err(PackError::Duplicate("albedo"))
        ));
    }

    #[test]
    fn two_k_inputs_import_and_load_under_the_default_caps() {
        let (src, out) = (temp("src2k"), temp("out2k"));
        rgb(&src.join("X_Color.png"), 2048, 2048, [9, 8, 7]);
        let rep = import_pack(&src, &out, &ImportOptions::new("big2k", "u")).unwrap();
        assert_eq!(rep.maps, [("albedo", 2048, 2048)]);
        assert_eq!(
            load_material_named(&out, "big2k")
                .unwrap()
                .albedo
                .unwrap()
                .width,
            2048
        );
    }

    #[test]
    fn output_size_keeps_the_aspect() {
        assert_eq!(output_size(1024, 512, Some(256)), (256, 128));
        assert_eq!(output_size(100, 100, Some(256)), (100, 100));
        assert_eq!(output_size(1024, 1, Some(16)), (16, 1));
    }
}
