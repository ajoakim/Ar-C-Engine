//! Material lab: a versioned sheet file and a CPU reference renderer for lit spheres (ADR-0061).
//!
//! The renderer is the CPU truth for later GPU comparison. It uses only IEEE `+ - * /` and `sqrt`
//! on `f32` (no `sin`, `exp`, `pow`, ...: angles come from a polynomial `atan2`, the sRGB curve
//! from a table built by bisection), so the same input gives the same image on every platform.
//! Shading: GGX (Schlick-Smith, Schlick Fresnel) for up to four directional lights plus a
//! two-colour sky for diffuse and specular ambient (Lazarov's analytic environment BRDF), a
//! tangent-space normal map or a normal bump-mapped from the height map (`Relief`), optional
//! parallax mapping (fixed 16-step search), then exposure, ACES (Narkowicz fit) and sRGB
//! encoding. 2x2 supersampling by default. `lab_gpu` runs the same maths in WGSL.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use engine_sdk::{JobSystem, Priority, Vec3};

use crate::error::ImportError;
use crate::import::ImportedTexture;
use crate::lab_env::{self, EnvData, EnvMode};
use crate::lab_mesh::LabMesh;
pub use crate::material_file::Depth;
use crate::material_file::{MaterialData, MaterialError, Relief, check_name};

/// Current sheet file version.
pub const SHEET_VERSION: u32 = 1;
/// Largest sheet text accepted.
pub const MAX_SHEET_BYTES: u64 = 64 * 1024;
/// Largest output edge in pixels.
pub const MAX_OUTPUT_DIMENSION: u32 = 4096;
/// Most lights in a rig.
pub const MAX_LIGHTS: usize = 4;

/// Errors from sheets and rendering.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LabError {
    /// Filesystem error.
    #[error("io error: {0}")]
    Io(String),
    /// Sheet larger than [`MAX_SHEET_BYTES`].
    #[error("sheet is {size} bytes, limit {MAX_SHEET_BYTES}")]
    FileTooLarge {
        /// Size seen.
        size: u64,
    },
    /// Syntax error, or unknown or missing field.
    #[error("sheet parse error: {0}")]
    Parse(String),
    /// Version is not [`SHEET_VERSION`].
    #[error("unsupported sheet version {found} (supported {SHEET_VERSION})")]
    UnknownVersion {
        /// Version in the file.
        found: u32,
    },
    /// A value is out of range.
    #[error("bad sheet value: {0}")]
    BadValue(&'static str),
    /// A material failed to load.
    #[error("material `{name}`: {source}")]
    Material {
        /// Material name.
        name: String,
        /// Cause.
        source: MaterialError,
    },
    /// A slot model could not be imported (unsafe path, unreadable or malformed glTF).
    #[error("model `{file}`: {source}")]
    Model {
        /// File name as written in the sheet.
        file: String,
        /// Cause.
        source: ImportError,
    },
    /// A slot model imported but cannot be rendered.
    #[error("model `{file}`: {reason}")]
    BadModel {
        /// File name as written in the sheet.
        file: String,
        /// What is wrong.
        reason: &'static str,
    },
    /// The asset graph or residency bookkeeping refused a step (a bug or a duplicate name).
    #[error("asset bookkeeping: {0}")]
    Asset(#[from] engine_sdk::AssetError),
    /// The GPU pass could not run.
    #[error("gpu error: {0}")]
    Gpu(String),
    /// Writing the image failed.
    #[error("image error: {0}")]
    Image(String),
}

/// Pinhole camera looking at the unit spheres from `+z`; each cell is rendered as its own view.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CameraSpec {
    /// Distance from the sphere centre (> 1); larger is flatter.
    pub distance: f32,
    /// Fraction of the cell's short side the sphere spans, in `(0, 1]`.
    pub fill: f32,
}

impl Default for CameraSpec {
    fn default() -> Self {
        Self {
            distance: 4.0,
            fill: 0.86,
        }
    }
}

/// Directional light.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightSpec {
    /// Direction the light travels (camera looks down -z, +x right, +y up).
    pub direction: [f32; 3],
    /// Linear RGB.
    pub color: [f32; 3],
    /// Irradiance multiplier (>= 0).
    pub intensity: f32,
}

/// Two-colour sky used for ambient light and reflections.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SkySpec {
    /// Linear RGB straight up.
    pub top: [f32; 3],
    /// Linear RGB straight down.
    pub bottom: [f32; 3],
}

impl Default for SkySpec {
    fn default() -> Self {
        Self {
            top: [0.26, 0.31, 0.42],
            bottom: [0.06, 0.055, 0.05],
        }
    }
}

fn default_lights() -> Vec<LightSpec> {
    vec![
        // Key from the upper left, mostly from the side, so the right of every sphere falls dark.
        LightSpec {
            direction: [0.9, -0.3, -0.32],
            color: [1.0, 0.95, 0.88],
            intensity: 4.6,
        },
        // Weak cool fill from the right keeps the dark side readable without flattening it.
        LightSpec {
            direction: [-0.85, 0.15, -0.5],
            color: [0.55, 0.65, 1.0],
            intensity: 0.28,
        },
    ]
}

/// Names of the built-in presets ([`Sheet::apply_preset`]).
pub const PRESETS: [&str; 3] = ["studio", "photo-rim", "overcast"];

/// Which text is drawn under every sphere (ADR-0067).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
pub enum LabelMode {
    /// No text (the default; existing sheets and goldens are unchanged).
    #[default]
    Off,
    /// The material name.
    Name,
    /// The material name and, when its folder has a `source.ron`, credit and licence.
    Source,
}

impl LabelMode {
    /// Parse `off`, `name` or `source`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "off" => Some(Self::Off),
            "name" => Some(Self::Name),
            "source" => Some(Self::Source),
            _ => None,
        }
    }
}

/// Texture filtering of the lab maps (ADR-0070).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
pub enum FilterMode {
    /// Bilinear fetch of the base level (the default; existing sheets and goldens are unchanged).
    #[default]
    Bilinear,
    /// Trilinear fetch between two mip levels chosen from the screen-space footprint of the
    /// sample (ray differentials), so minified maps average instead of aliasing.
    Trilinear,
}

impl FilterMode {
    /// Parse `bilinear` or `trilinear`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "bilinear" => Some(Self::Bilinear),
            "trilinear" => Some(Self::Trilinear),
            _ => None,
        }
    }
}

/// How the sphere's texture coordinates are laid out (ADR-0071).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
pub enum Projection {
    /// Longitude and latitude (the default, unchanged): the texture is stretched sideways towards
    /// the poles, where every texel row converges.
    #[default]
    LatLong,
    /// Sinusoidal: u is multiplied by `cos(latitude)`, so a texel keeps its width all the way to
    /// the poles (no pinching). The texture shears with the longitude instead, most at the limb at
    /// high latitudes; the seam moves to the back of the sphere. Identical to `LatLong` on the
    /// equator.
    Sinusoidal,
}

impl Projection {
    /// Parse `latlong` or `sinusoidal`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "latlong" => Some(Self::LatLong),
            "sinusoidal" => Some(Self::Sinusoidal),
            _ => None,
        }
    }
}

fn two() -> u32 {
    2
}
fn one() -> f32 {
    1.0
}
fn yes() -> bool {
    true
}

/// A GLB mesh in a sheet slot (ADR-0063).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSlot {
    /// Plain relative path of the `.glb` or `.gltf` inside the models folder.
    pub file: String,
    /// Use the glTF material of the file (its factors and maps); when `false`, or when the file
    /// has no material, the slot's named material from `materials` applies.
    #[serde(default = "yes")]
    pub file_material: bool,
}

/// A material sheet: a grid of lit spheres on black.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    /// Must equal [`SHEET_VERSION`].
    pub version: u32,
    /// Material names, row-major; fewer than `rows * columns` leaves empty black cells.
    pub materials: Vec<String>,
    /// Grid columns (1..=16).
    pub columns: u32,
    /// Grid rows (1..=16).
    pub rows: u32,
    /// Output size in pixels (width, height).
    pub resolution: (u32, u32),
    /// Camera.
    #[serde(default)]
    pub camera: CameraSpec,
    /// Light rig (1..=[`MAX_LIGHTS`]); a key and a fill light when absent.
    #[serde(default = "default_lights")]
    pub lights: Vec<LightSpec>,
    /// Sky.
    #[serde(default)]
    pub sky: SkySpec,
    /// Multiplier of the sky ambient (diffuse and specular); 0 leaves only the lights (>= 0).
    #[serde(default = "one")]
    pub ambient: f32,
    /// Samples per pixel edge (1..=4).
    #[serde(default = "two")]
    pub supersample: u32,
    /// Texture repeats around the sphere in units of 2 (u) by 1 (v) (1..=8).
    #[serde(default = "two")]
    pub tiling: u32,
    /// Linear exposure multiplier (> 0).
    #[serde(default = "one")]
    pub exposure: f32,
    /// Material folder, relative to the sheet file; the extension's starter set when absent.
    #[serde(default)]
    pub materials_dir: Option<String>,
    /// Per slot (same order as `materials`): a GLB mesh instead of the sphere; slots past the end
    /// of the list are spheres. The slot's `materials` entry is the name of its material unless
    /// the model supplies one.
    #[serde(default)]
    pub models: Vec<Option<ModelSlot>>,
    /// Model folder, relative to the sheet file; the repository's `assets/models` when absent.
    #[serde(default)]
    pub models_dir: Option<String>,
    /// Named camera and light preset ([`PRESETS`]); replaces `camera`, `lights`, `sky`, `ambient`
    /// and `exposure` when the sheet is parsed (ADR-0067).
    #[serde(default)]
    pub preset: Option<String>,
    /// Text under each sphere; off by default.
    #[serde(default)]
    pub labels: LabelMode,
    /// Texture filtering; bilinear by default.
    #[serde(default)]
    pub filter: FilterMode,
    /// Image-based lighting replacing the two-colour sky; off by default (ADR-0070). `ambient`
    /// scales it.
    #[serde(default)]
    pub environment: EnvMode,
    /// How height maps become depth for materials that do not choose (ADR-0071); `Standard`
    /// (the Phase 47 parallax) by default.
    #[serde(default)]
    pub depth: Depth,
    /// Height-field self-shadowing of the lights for materials that do not choose; off by default.
    #[serde(default)]
    pub self_shadow: bool,
    /// Texture coordinates of spheres; `LatLong` by default.
    #[serde(default)]
    pub projection: Projection,
    /// Scale `exposure` so the bright end of the picture lands just below clipping (metered on a
    /// small CPU render, the same number for the CPU and GPU images); off by default.
    #[serde(default)]
    pub auto_exposure: bool,
    /// Hex-tiled texture fetches for the materials that do not choose (the engine's anti-tiling,
    /// ADR-0150); off by default.
    #[serde(default)]
    pub anti_tile: bool,
}

impl Sheet {
    /// A 1x1 sheet of `size` x `size` pixels with the default camera, rig and sky.
    pub fn single(name: &str, size: u32) -> Self {
        Self {
            version: SHEET_VERSION,
            materials: vec![name.to_owned()],
            columns: 1,
            rows: 1,
            resolution: (size, size),
            camera: CameraSpec::default(),
            lights: default_lights(),
            sky: SkySpec::default(),
            ambient: 1.0,
            supersample: 2,
            tiling: 2,
            exposure: 1.0,
            materials_dir: None,
            models: Vec::new(),
            models_dir: None,
            preset: None,
            labels: LabelMode::Off,
            filter: FilterMode::Bilinear,
            environment: EnvMode::Off,
            depth: Depth::Standard,
            self_shadow: false,
            projection: Projection::LatLong,
            auto_exposure: false,
            anti_tile: false,
        }
    }

    /// Replace the camera, lights, sky, ambient and exposure by the named preset and record its
    /// name: `studio` (the default key and fill rig), `photo-rim` (a strong warm key from the
    /// upper left, a very bright white rim light from behind on the right, near-black ambient, so
    /// the front right of every sphere falls dark and a bright edge outlines it) and `overcast`
    /// (one soft top light under a bright sky). Other sheet fields are kept.
    ///
    /// # Errors
    /// [`LabError::BadValue`] for an unknown name.
    pub fn apply_preset(&mut self, name: &str) -> Result<(), LabError> {
        let light = |direction: [f32; 3], color: [f32; 3], intensity: f32| LightSpec {
            direction,
            color,
            intensity,
        };
        let (camera, lights, sky, ambient, exposure) = match name {
            "studio" => (
                CameraSpec::default(),
                default_lights(),
                SkySpec::default(),
                1.0,
                1.0,
            ),
            "photo-rim" => (
                CameraSpec {
                    distance: 5.0,
                    fill: 0.76,
                },
                vec![
                    light([0.85, -0.45, -0.25], [1.0, 0.95, 0.88], 4.0),
                    light([-0.9, -0.1, 0.42], [1.0, 1.0, 1.0], 14.0),
                ],
                SkySpec {
                    top: [0.05, 0.06, 0.08],
                    bottom: [0.01, 0.01, 0.01],
                },
                1.0,
                1.0,
            ),
            "overcast" => (
                CameraSpec {
                    distance: 5.0,
                    fill: 0.76,
                },
                vec![light([0.15, -1.0, -0.45], [1.0, 1.0, 1.0], 2.2)],
                SkySpec {
                    top: [0.55, 0.6, 0.68],
                    bottom: [0.2, 0.19, 0.18],
                },
                1.0,
                1.0,
            ),
            _ => {
                return Err(LabError::BadValue(
                    "unknown preset (studio, photo-rim, overcast)",
                ));
            }
        };
        (
            self.camera,
            self.lights,
            self.sky,
            self.ambient,
            self.exposure,
        ) = (camera, lights, sky, ambient, exposure);
        self.preset = Some(name.to_owned());
        Ok(())
    }

    /// Set one of the ADR-0071 options by its flag name: `depth` (`standard`, `deep`, `displace`),
    /// `self-shadow`, `auto-exposure` and `anti-tile` (`on`, `off`) or `projection` (`latlong`, `sinusoidal`).
    /// Used by `material_lab --<name> <value>` and the live `lab.<name>` variables.
    ///
    /// # Errors
    /// [`LabError::BadValue`] for an unknown name or value.
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), LabError> {
        let flag = |v: &str| match v {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(LabError::BadValue("expected on or off")),
        };
        match name {
            "depth" => {
                self.depth = Depth::parse(value).ok_or(LabError::BadValue(
                    "depth must be standard, deep or displace",
                ))?;
            }
            "projection" => {
                self.projection = Projection::parse(value).ok_or(LabError::BadValue(
                    "projection must be latlong or sinusoidal",
                ))?;
            }
            "self-shadow" => self.self_shadow = flag(value)?,
            "auto-exposure" => self.auto_exposure = flag(value)?,
            "anti-tile" => self.anti_tile = flag(value)?,
            _ => return Err(LabError::BadValue("unknown sheet option")),
        }
        Ok(())
    }

    /// Check every value.
    ///
    /// # Errors
    /// [`LabError::BadValue`] naming the first problem.
    pub fn validate(&self) -> Result<(), LabError> {
        let bad = |m| Err(LabError::BadValue(m));
        let (w, h) = self.resolution;
        if self.materials.is_empty() {
            return bad("no materials");
        }
        if !(1..=16).contains(&self.columns) || !(1..=16).contains(&self.rows) {
            return bad("columns and rows must be 1..=16");
        }
        if self.materials.len() > (self.columns * self.rows) as usize {
            return bad("more materials than cells");
        }
        if !(16..=MAX_OUTPUT_DIMENSION).contains(&w) || !(16..=MAX_OUTPUT_DIMENSION).contains(&h) {
            return bad("resolution must be 16..=4096 per side");
        }
        if w < self.columns || h < self.rows {
            return bad("resolution smaller than the grid");
        }
        let c = self.camera;
        if !(c.distance.is_finite() && c.distance > 1.05 && c.distance <= 100.0)
            || !(c.fill.is_finite() && c.fill > 0.05 && c.fill <= 1.0)
        {
            return bad("camera distance must be in (1.05, 100], fill in (0.05, 1]");
        }
        if self.lights.is_empty() || self.lights.len() > MAX_LIGHTS {
            return bad("lights must number 1..=4");
        }
        for l in &self.lights {
            let d = Vec3::from(l.direction);
            let ok = d.is_finite()
                && d.length() > 1e-4
                && l.color.iter().all(|c| c.is_finite() && *c >= 0.0)
                && l.intensity.is_finite()
                && l.intensity >= 0.0;
            if !ok {
                return bad("light direction, colour or intensity invalid");
            }
        }
        let sky_ok = self
            .sky
            .top
            .iter()
            .chain(&self.sky.bottom)
            .all(|c| c.is_finite() && *c >= 0.0);
        if !sky_ok {
            return bad("sky colour invalid");
        }
        if !(1..=4).contains(&self.supersample) || !(1..=8).contains(&self.tiling) {
            return bad("supersample must be 1..=4 and tiling 1..=8");
        }
        if !(self.exposure.is_finite() && self.exposure > 0.0) {
            return bad("exposure must be positive");
        }
        if !(self.ambient.is_finite() && self.ambient >= 0.0) {
            return bad("ambient must be zero or positive");
        }
        for m in &self.materials {
            check_name(m).map_err(|source| LabError::Material {
                name: m.clone(),
                source,
            })?;
        }
        if self.models.len() > self.materials.len() {
            return bad("more models than materials");
        }
        if let Some(p) = &self.preset
            && !PRESETS.contains(&p.as_str())
        {
            return bad("unknown preset (studio, photo-rim, overcast)");
        }
        Ok(())
    }
}

/// Parse and validate sheet text.
///
/// # Errors
/// Size, syntax, unknown fields, wrong version, bad values.
pub fn parse_sheet(text: &str) -> Result<Sheet, LabError> {
    if text.len() as u64 > MAX_SHEET_BYTES {
        return Err(LabError::FileTooLarge {
            size: text.len() as u64,
        });
    }
    #[derive(serde::Deserialize)]
    struct Header {
        version: u32,
    }
    let header: Header = ron::from_str(text).map_err(|e| LabError::Parse(e.to_string()))?;
    if header.version != SHEET_VERSION {
        return Err(LabError::UnknownVersion {
            found: header.version,
        });
    }
    let mut sheet: Sheet = ron::from_str(text).map_err(|e| LabError::Parse(e.to_string()))?;
    sheet.validate()?;
    if let Some(p) = sheet.preset.clone() {
        sheet.apply_preset(&p)?;
        sheet.validate()?;
    }
    Ok(sheet)
}

/// Read and parse a `*.sheet.ron` file.
///
/// # Errors
/// See [`LabError`].
pub fn load_sheet(path: &Path) -> Result<Sheet, LabError> {
    let io = |e: std::io::Error| LabError::Io(format!("{}: {e}", path.display()));
    let size = std::fs::metadata(path).map_err(io)?.len();
    if size > MAX_SHEET_BYTES {
        return Err(LabError::FileTooLarge { size });
    }
    parse_sheet(&std::fs::read_to_string(path).map_err(io)?)
}

/// The material folder of a sheet loaded from `sheet_path` (`materials_dir` is relative to it).
pub fn sheet_materials_dir(sheet: &Sheet, sheet_path: Option<&Path>) -> PathBuf {
    match (&sheet.materials_dir, sheet_path) {
        (Some(d), Some(p)) => p.parent().unwrap_or(Path::new(".")).join(d),
        (Some(d), None) => PathBuf::from(d),
        (None, _) => default_materials_dir(),
    }
}

/// The checked-in starter set.
pub fn default_materials_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/materials")
}

/// The model folder of a sheet loaded from `sheet_path` (`models_dir` is relative to it).
pub fn sheet_models_dir(sheet: &Sheet, sheet_path: Option<&Path>) -> PathBuf {
    match (&sheet.models_dir, sheet_path) {
        (Some(d), Some(p)) => p.parent().unwrap_or(Path::new(".")).join(d),
        (Some(d), None) => PathBuf::from(d),
        (None, _) => default_models_dir(),
    }
}

/// The repository's top-level `assets/models` (the convention in `assets/README.md`).
pub fn default_models_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models")
}

/// Load every material a sheet names from `dir`; model slots load from the default model folder.
///
/// # Errors
/// The first material or model that fails.
pub fn load_sheet_materials(sheet: &Sheet, dir: &Path) -> Result<Vec<MaterialData>, LabError> {
    load_sheet_slots(sheet, dir, &default_models_dir())
}

/// Load the content of every slot: the named material from `materials_dir`, or for a model slot
/// the mesh from `models_dir` with its own glTF material when the slot asks for it.
///
/// # Errors
/// The first material or model that fails, with its name.
pub fn load_sheet_slots(
    sheet: &Sheet,
    materials_dir: &Path,
    models_dir: &Path,
) -> Result<Vec<MaterialData>, LabError> {
    crate::lab_assets::load_sheet_assets(sheet, materials_dir, models_dir)
        .map(|l| Arc::try_unwrap(l.materials).unwrap_or_else(|shared| (*shared).clone()))
}

/// A rendered RGB8 image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Tightly packed RGB8, top row first.
    pub rgb: Vec<u8>,
}

impl RenderedImage {
    /// Write a PNG.
    ///
    /// # Errors
    /// Filesystem or encoder errors.
    pub fn write_png(&self, path: &Path) -> Result<(), LabError> {
        image::RgbImage::from_raw(self.width, self.height, self.rgb.clone())
            .ok_or_else(|| LabError::Image("buffer size mismatch".to_owned()))?
            .save_with_format(path, image::ImageFormat::Png)
            .map_err(|e| LabError::Image(format!("{}: {e}", path.display())))
    }
}

// ---------------------------------------------------------------------------------------------
// Colour tables

/// Linear value of an sRGB-encoded byte, from the table built without `powf`.
pub(crate) fn srgb_table() -> &'static [f32; 256] {
    static T: OnceLock<[f32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let c = i as f64 / 255.0;
            *v = if c <= 0.04045 {
                (c / 12.92) as f32
            } else {
                // ((c + 0.055) / 1.055)^2.4 = z^2 * w with w^5 = z^2 (w = z^0.4), found by bisection.
                let z = (c + 0.055) / 1.055;
                let (mut lo, mut hi) = (0.0f64, 1.0f64);
                for _ in 0..60 {
                    let w = 0.5 * (lo + hi);
                    if w * w * w * w * w < z * z {
                        lo = w;
                    } else {
                        hi = w;
                    }
                }
                (z * z * 0.5 * (lo + hi)) as f32
            };
        }
        t
    })
}

pub(crate) fn encode_srgb(x: f32) -> u8 {
    let t = srgb_table();
    let x = x.clamp(0.0, 1.0);
    // First entry whose midpoint to the next is above x.
    let (mut lo, mut hi) = (0usize, 255usize);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if x > 0.5 * (t[mid] + t[mid + 1]) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo as u8
}

// ---------------------------------------------------------------------------------------------
// Maths

const PI: f32 = std::f32::consts::PI;

/// Polynomial `atan2` (error about 1e-5 rad), `sqrt`-free and libm-free.
fn atan2(y: f32, x: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    let (mn, mx) = if ax < ay { (ax, ay) } else { (ay, ax) };
    if mx == 0.0 {
        return 0.0;
    }
    let a = mn / mx;
    let s = a * a;
    let mut r =
        a * (0.999_866 + s * (-0.330_299_5 + s * (0.180_141 + s * (-0.085_133 + s * 0.020_835_1))));
    if ay > ax {
        r = 0.5 * PI - r;
    }
    if x < 0.0 {
        r = PI - r;
    }
    if y < 0.0 { -r } else { r }
}

fn saturate(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn lerp3(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

// ---------------------------------------------------------------------------------------------
// Texture sampling

/// Bilinear wrapped fetch of a `w` x `h` RGBA8 level; channels in `0..=1` (no colour conversion).
fn bilerp(w: u32, h: u32, rgba8: &[u8], u: f32, v: f32) -> [f32; 3] {
    let (w, h) = (w as i32, h as i32);
    let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (xf, yf) = (x.floor(), y.floor());
    let (fx, fy) = (x - xf, y - yf);
    let (x0, y0) = (xf as i32, yf as i32);
    let px = |i: i32, j: i32| {
        let o = ((j.rem_euclid(h) * w + i.rem_euclid(w)) * 4) as usize;
        [rgba8[o], rgba8[o + 1], rgba8[o + 2]]
    };
    let (a, b, c, d) = (
        px(x0, y0),
        px(x0 + 1, y0),
        px(x0, y0 + 1),
        px(x0 + 1, y0 + 1),
    );
    let mut out = [0.0; 3];
    for k in 0..3 {
        let top = a[k] as f32 + (b[k] as f32 - a[k] as f32) * fx;
        let bot = c[k] as f32 + (d[k] as f32 - c[k] as f32) * fx;
        out[k] = (top + (bot - top) * fy) / 255.0;
    }
    out
}

/// `log2` from the float's bits and a minimax polynomial for the mantissa (error about 1e-4, no
/// libm; the GPU pass has the same function). Only used for mip selection, and only for `x > 0`.
pub(crate) fn log2_approx(x: f32) -> f32 {
    let bits = x.max(1e-30).to_bits();
    let e = ((bits >> 23) as i32 - 127) as f32;
    let t = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000) - 1.0;
    e + t * (1.438_725_7 + t * (-0.677_783_8 + t * (0.321_188_7 + t * -0.082_130_59)))
}

/// Footprint of one sample on the map in uv units: `[du/dx, dv/dx, du/dy, dv/dy]` for a step of one
/// sample in screen x and y.
type Footprint = [f32; 4];

/// A map and the levels below it.
struct Map<'a> {
    base: &'a ImportedTexture,
    mips: &'a [crate::lab_mips::Level],
    /// Hex tiling: three reads at the offsets of the hex grid corner blended (`engine_sdk::hex_tile`).
    anti: bool,
}

impl Map<'_> {
    fn level(&self, l: usize) -> (u32, u32, &[u8]) {
        match l.checked_sub(1) {
            None => (self.base.width, self.base.height, &self.base.rgba8),
            Some(i) => (self.mips[i].width, self.mips[i].height, &self.mips[i].rgba8),
        }
    }

    /// Bilinear fetch of the base level.
    fn base(&self, u: f32, v: f32) -> [f32; 3] {
        bilerp(self.base.width, self.base.height, &self.base.rgba8, u, v)
    }

    /// Fetch, anti-tiled when the material asks for it: three reads shifted by the offsets of the
    /// hex grid corners, blended by their weights (the order of the WGSL `smp`).
    fn fetch(&self, u: f32, v: f32, fp: Option<&Footprint>) -> [f32; 3] {
        if !self.anti {
            return self.fetch_one(u, v, fp);
        }
        let t = engine_sdk::hex_tile([u, v]);
        let c: [[f32; 3]; 3] =
            std::array::from_fn(|k| self.fetch_one(u + t.offsets[k][0], v + t.offsets[k][1], fp));
        std::array::from_fn(|i| {
            c[0][i] * t.weights[0] + c[1][i] * t.weights[1] + c[2][i] * t.weights[2]
        })
    }

    /// One fetch: the base level, or with `fp` trilinear between the two levels around the footprint.
    fn fetch_one(&self, u: f32, v: f32, fp: Option<&Footprint>) -> [f32; 3] {
        let Some(fp) = fp.filter(|_| !self.mips.is_empty()) else {
            return self.base(u, v);
        };
        let (w, h) = (self.base.width as f32, self.base.height as f32);
        let rx = (fp[0] * w) * (fp[0] * w) + (fp[1] * h) * (fp[1] * h);
        let ry = (fp[2] * w) * (fp[2] * w) + (fp[3] * h) * (fp[3] * h);
        let top = self.mips.len() as f32;
        let lod = (0.5 * log2_approx(rx.max(ry))).clamp(0.0, top);
        let l0 = lod.floor();
        let f = lod - l0;
        let l0 = l0 as usize;
        let at = |l: usize| {
            let (w, h, d) = self.level(l);
            bilerp(w, h, d, u, v)
        };
        let a = at(l0);
        if f == 0.0 || l0 >= self.mips.len() {
            return a;
        }
        let b = at(l0 + 1);
        [
            a[0] + (b[0] - a[0]) * f,
            a[1] + (b[1] - a[1]) * f,
            a[2] + (b[2] - a[2]) * f,
        ]
    }
}

// ---------------------------------------------------------------------------------------------
// Shading

struct Env {
    top: Vec3,
    bottom: Vec3,
}

impl Env {
    /// Sky colour seen along `dir`, blurred towards its average as roughness grows.
    fn at(&self, dir: Vec3, rough: f32) -> Vec3 {
        let sharp = lerp3(self.bottom, self.top, 0.5 + 0.5 * dir.y);
        let blur = rough * rough;
        lerp3(sharp, (self.top + self.bottom) * 0.5, blur)
    }
}

fn pow5(x: f32) -> f32 {
    let x2 = x * x;
    x2 * x2 * x
}

fn aces(x: f32) -> f32 {
    saturate((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14))
}

pub(crate) struct Scene<'a> {
    pub(crate) sheet: &'a Sheet,
    env: Env,
    /// The image-based environment, when the sheet asks for one.
    ibl: Option<&'static EnvData>,
    /// (unit direction to the light, radiance) per light.
    pub(crate) lights: Vec<(Vec3, Vec3)>,
}

impl<'a> Scene<'a> {
    pub(crate) fn new(sheet: &'a Sheet) -> Self {
        Self {
            sheet,
            ibl: lab_env::env_data(sheet.environment),
            env: Env {
                top: Vec3::from(sheet.sky.top),
                bottom: Vec3::from(sheet.sky.bottom),
            },
            lights: sheet
                .lights
                .iter()
                .map(|l| {
                    (
                        -Vec3::from(l.direction).normalize(),
                        Vec3::from(l.color) * l.intensity,
                    )
                })
                .collect(),
        }
    }
}

/// Integer coverage test of a cell's samples (ADR-0068). The ray `(X, Y, -1)` from `(0, 0, d)` hits
/// the unit sphere exactly when `(d^2 - 1)(X^2 + Y^2) <= 1`; with `X = I / (2 ss) / scale * half`
/// for an integer `I` that is `Ix^2 + Iy^2 <= T`, a comparison of integers with the limit
/// `T = (2 ss scale / half)^2 / (d^2 - 1)`. Evaluated this way the CPU and the GPU decide the
/// silhouette identically (a float discriminant flips on a sample that sits on the edge to within
/// rounding, which the symmetric sample positions of a square cell produce: 124 levels of error on
/// one pixel). The same numbers give the discriminant without cancellation:
/// `disc = (T - S) / (T * (X^2 + Y^2 + 1))`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CellCover {
    /// `floor(T)` (clamped to `i32::MAX`).
    pub(crate) t_int: i32,
    /// `T - floor(T)`.
    pub(crate) frac: f32,
    /// `1 / T`.
    pub(crate) inv_t: f32,
}

/// The coverage limit of a `cw` x `ch` cell.
pub(crate) fn cell_cover(sheet: &Sheet, cw: u32, ch: u32) -> CellCover {
    let (d, half) = (
        f64::from(sheet.camera.distance),
        f64::from(half_extent(sheet)),
    );
    let scale = f64::from(cw.min(ch) as f32 * 0.5);
    let k = 2.0 * f64::from(sheet.supersample) * scale / half;
    let t = k * k / (d * d - 1.0);
    let t_int = t.floor().min(f64::from(i32::MAX));
    CellCover {
        t_int: t_int as i32,
        frac: (t - t_int) as f32,
        inv_t: (1.0 / t) as f32,
    }
}

impl CellCover {
    /// `T - S` (the discriminant numerator) when sample `(sx, sy)` of pixel `(px, py)` of the cell
    /// hits the sphere, `None` otherwise.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn test(
        &self,
        ss: u32,
        px: u32,
        py: u32,
        sx: u32,
        sy: u32,
        cw: u32,
        ch: u32,
    ) -> Option<f32> {
        let ss = ss as i32;
        let ix = 2 * ss * px as i32 + 2 * sx as i32 + 1 - ss * cw as i32;
        let iy = 2 * ss * py as i32 + 2 * sy as i32 + 1 - ss * ch as i32;
        let d = self.t_int - (ix * ix + iy * iy);
        (d >= 0).then_some(d as f32 + self.frac)
    }
}

/// Which relief source a material resolves to (`Relief` plus the maps it has).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Src {
    Flat,
    Map,
    Bump,
}

pub(crate) fn relief_source(m: &MaterialData) -> Src {
    match m.file.relief {
        Relief::Auto if m.normal.is_some() => Src::Map,
        Relief::Auto | Relief::Bump if m.height.is_some() => Src::Bump,
        Relief::Normal if m.normal.is_some() => Src::Map,
        _ => Src::Flat,
    }
}

/// Image-plane half extent at unit distance so the sphere (tan(rho) = 1 / sqrt(d^2 - 1)) spans
/// `fill` of a cell.
pub(crate) fn half_extent(sheet: &Sheet) -> f32 {
    let d = sheet.camera.distance;
    1.0 / (d * d - 1.0).sqrt() / sheet.camera.fill
}

/// Parallax search steps (fixed, so the GPU loop has a uniform bound).
pub(crate) const PARALLAX_STEPS: u32 = 16;
/// Smallest `n . v` used by parallax, limiting the shear at the silhouette.
pub(crate) const PARALLAX_MIN_VZ: f32 = 0.25;
/// Map width the bump slope is normalised to (the Phase 45 design size).
pub(crate) const BUMP_REF_WIDTH: f32 = 128.0;

/// What a ray hit: the shading frame (`b = n x t * w` points to decreasing `v`), the texture
/// coordinate, the parallax scale `par_num / par_den` (texture units per unit of depth scale) and,
/// for trilinear filtering, the footprint of the sample on the map.
pub(crate) struct Geo {
    n: Vec3,
    t: Vec3,
    b: Vec3,
    u: f32,
    v: f32,
    par_num: f32,
    par_den: f32,
    fp: Option<Footprint>,
    /// Half the length of the ray's chord through the unit sphere (spheres only; displacement).
    half_chord: f32,
    /// Depth of the shaded point below the top of the relief, `0..=1` of `parallax_scale`.
    depth: f32,
}

/// Footprint used where the neighbouring sample's ray runs parallel to the surface (or away from
/// it): a full texture repeat, so the coarsest level is chosen.
const FOOT_HUGE: f32 = 1.0;

/// Spherical texture coordinates of the unit-sphere point `p`: u around the y axis (east = +x at
/// the front), v from the north pole.
fn sphere_uv(tiling: u32, proj: Projection, p: Vec3) -> (f32, f32) {
    let ring = (1.0 - p.y * p.y).max(0.0).sqrt();
    let lon = atan2(p.x, p.z) / (2.0 * PI);
    let lon = if proj == Projection::Sinusoidal {
        lon * ring
    } else {
        lon
    };
    let u = (0.5 + lon) * (2 * tiling) as f32;
    let v = (0.5 - atan2(p.y, ring) / PI) * tiling as f32;
    (u, v)
}

/// The sphere point `p` seen from `origin`; `steps` are the unit directions of the rays one sample
/// to the right and one sample down, used for the footprint (`None` skips it).
fn sphere_geo(
    tiling: u32,
    proj: Projection,
    p: Vec3,
    origin: Vec3,
    steps: Option<[Vec3; 2]>,
    half_chord: f32,
) -> Geo {
    let (u, v) = sphere_uv(tiling, proj, p);
    let t_raw = Vec3::new(p.z, 0.0, -p.x);
    let t = if t_raw.length() < 1e-4 {
        Vec3::X
    } else {
        t_raw.normalize()
    };
    // Where a neighbouring ray meets the tangent plane at `p`, moved back onto the sphere.
    let period = (2 * tiling) as f32;
    let step = |d: Vec3| -> (f32, f32) {
        let nd = p.dot(d);
        if nd > -1e-3 {
            return (FOOT_HUGE, FOOT_HUGE);
        }
        let x = origin + d * (p.dot(p - origin) / nd);
        let (u2, v2) = sphere_uv(tiling, proj, x.normalize());
        let du = u2 - u;
        (du - period * (du / period + 0.5).floor(), v2 - v)
    };
    let fp = steps.map(|[dx, dy]| {
        let (a, b) = (step(dx), step(dy));
        [a.0, a.1, b.0, b.1]
    });
    Geo {
        n: p,
        t,
        b: p.cross(t),
        u,
        v,
        par_num: tiling as f32,
        par_den: PI,
        fp,
        half_chord,
        depth: 0.0,
    }
}

/// Closest triangle hit of the ray `o + s * dir` (Moller-Trumbore, `s > 1e-4`), interpolated.
/// The search runs through the mesh's BVH (ADR-0069), which returns exactly the hit of testing
/// every triangle in order. `steps` as for [`sphere_geo`]: the neighbouring rays meet the plane of
/// the same triangle.
fn mesh_geo(mesh: &LabMesh, o: Vec3, dir: Vec3, steps: Option<[Vec3; 2]>) -> Option<Geo> {
    let hit = mesh.closest(o, dir);
    let (i, bu, bv) = hit?;
    let tri = &mesh.tris[i];
    let w0 = 1.0 - bu - bv;
    let mix3 = |f: fn(&crate::lab_mesh::LabVertex) -> [f32; 3]| {
        Vec3::from(f(&tri[0])) * w0 + Vec3::from(f(&tri[1])) * bu + Vec3::from(f(&tri[2])) * bv
    };
    let n = mix3(|v| v.n).normalize();
    let t_raw = mix3(|v| [v.t[0], v.t[1], v.t[2]]);
    let t_ortho = t_raw - n * n.dot(t_raw);
    let t = if t_ortho.length() < 1e-4 {
        Vec3::X
    } else {
        t_ortho.normalize()
    };
    let (u, v) = (
        tri[0].uv[0] * w0 + tri[1].uv[0] * bu + tri[2].uv[0] * bv,
        tri[0].uv[1] * w0 + tri[1].uv[1] * bu + tri[2].uv[1] * bv,
    );
    let fp = steps.map(|[dx, dy]| {
        let step = |d: Vec3| {
            crate::lab_bvh::tri_plane_uv(tri, o, d)
                .map_or((FOOT_HUGE, FOOT_HUGE), |uv| (uv[0] - u, uv[1] - v))
        };
        let (a, b) = (step(dx), step(dy));
        [a.0, a.1, b.0, b.1]
    });
    Some(Geo {
        n,
        t,
        b: n.cross(t) * tri[0].t[3],
        u,
        v,
        par_num: 1.0,
        par_den: 1.0,
        fp,
        half_chord: 0.0,
        depth: 0.0,
    })
}

/// Steps of the deep parallax search and of its bisection refinement (ADR-0071).
pub(crate) const DEEP_STEPS: u32 = 32;
pub(crate) const DEEP_REFINE: u32 = 6;
/// Smallest `n . v` of the deep parallax (the standard one uses [`PARALLAX_MIN_VZ`]).
pub(crate) const DEEP_MIN_VZ: f32 = 0.1;
/// Steps of the displacement march through the shell and of its bisection.
pub(crate) const DISPLACE_STEPS: u32 = 48;
pub(crate) const DISPLACE_REFINE: u32 = 8;
/// Samples of the self-shadow ray, penumbra gain and smallest `n . l` of its slope.
pub(crate) const SHADOW_STEPS: u32 = 16;
pub(crate) const SHADOW_GAIN: f32 = 6.0;
pub(crate) const SHADOW_MIN_LZ: f32 = 0.1;

/// The depth mode and self-shadow switch of a material: its own choice, else the sheet's.
/// Hex-tiled fetches for this material: its own choice, else the sheet's.
pub(crate) fn anti_tile(sheet: &Sheet, m: &MaterialData) -> bool {
    m.file.anti_tile.unwrap_or(sheet.anti_tile)
}

pub(crate) fn relief_mode(sheet: &Sheet, m: &MaterialData) -> (Depth, bool) {
    (
        m.file.depth.unwrap_or(sheet.depth),
        m.file.self_shadow.unwrap_or(sheet.self_shadow),
    )
}

/// Height-field shadow of one light at the point `(u, v)` lying `depth0` (0..1 of the depth scale)
/// below the top of the relief: the ray towards the light rises by `depth0` while its texture
/// coordinate moves by `k` per unit of rise over `n . l`; every sample below the height field
/// counts by how far below it is relative to its distance from the point, so the edge is soft
/// (`SHADOW_GAIN`). Returns the light's visibility, 1 = unshadowed.
#[allow(clippy::too_many_arguments)]
fn self_shadow(
    ht: &Map,
    fp: Option<&Footprint>,
    (u, v): (f32, f32),
    depth0: f32,
    l: Vec3,
    (t, b, n): (Vec3, Vec3, Vec3),
    k: f32,
) -> f32 {
    if depth0 < 1e-3 {
        return 1.0;
    }
    let lz = l.dot(n).max(SHADOW_MIN_LZ);
    let (su, sv) = (l.dot(t) / lz * k, -l.dot(b) / lz * k);
    let mut worst = 0.0f32;
    for i in 1..=SHADOW_STEPS {
        let rise = depth0 * (i as f32 / SHADOW_STEPS as f32);
        let surf = 1.0 - ht.fetch(u + su * rise, v + sv * rise, fp)[0];
        worst = worst.max((depth0 - rise - surf) / rise);
    }
    1.0 - saturate(worst * SHADOW_GAIN)
}

/// True displacement of a sphere (ADR-0071): the surface lies at `1 - shell * (1 - height)` of the
/// radius. The ray is marched through the shell between the unit sphere and the part of it
/// ending at the inner sphere of radius `1 - shell` (or at the far side of the unit sphere for a
/// ray that misses the inner one) in `DISPLACE_STEPS` steps, then refined by bisection. `geo` is
/// the hit of the unit sphere; `dir` the unit view ray. `None` when the ray leaves the shell
/// without touching the surface: the silhouette follows the height map.
fn displace(scene: &Scene, ht: &Map, shell: f32, geo: &Geo, dir: Vec3) -> Option<Geo> {
    let sheet = scene.sheet;
    let o = Vec3::new(0.0, 0.0, sheet.camera.distance);
    let bq = o.dot(dir);
    let s_in = -bq - geo.half_chord;
    let ri = 1.0 - shell;
    let disc = bq * bq - (o.dot(o) - ri * ri);
    let s_end = if disc > 0.0 {
        -bq - disc.sqrt()
    } else {
        -bq + geo.half_chord
    };
    let fp = geo.fp.as_ref();
    let height = |s: f32| {
        let q = o + dir * s;
        let len = q.length();
        let (u, v) = sphere_uv(sheet.tiling, sheet.projection, q / len);
        len - (1.0 - shell * (1.0 - ht.fetch(u, v, fp)[0]))
    };
    let (mut lo, mut hi, mut found) = (s_in, s_in, false);
    for i in 1..=DISPLACE_STEPS {
        if !found {
            let s = s_in + (s_end - s_in) * (i as f32 / DISPLACE_STEPS as f32);
            if height(s) <= 0.0 {
                (hi, found) = (s, true);
            } else {
                lo = s;
            }
        }
    }
    if !found {
        return None;
    }
    for _ in 0..DISPLACE_REFINE {
        let mid = (lo + hi) * 0.5;
        if height(mid) <= 0.0 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let q = o + dir * hi;
    let len = q.length();
    let mut g = sphere_geo(
        sheet.tiling,
        sheet.projection,
        q / len,
        o,
        None,
        geo.half_chord,
    );
    g.fp = geo.fp;
    g.depth = saturate((1.0 - len) / shell);
    Some(g)
}

fn shade(scene: &Scene, m: &MaterialData, geo: &Geo, view: Vec3) -> Option<Vec3> {
    let table = srgb_table();
    let f = &m.file;
    let anti = anti_tile(scene.sheet, m);
    // Maps in the order albedo, normal, roughness, metallic, ao, height with their mip levels.
    let chains = geo.fp.is_some().then(|| m.mips.get(m));
    let maps = [
        &m.albedo,
        &m.normal,
        &m.roughness,
        &m.metallic,
        &m.ao,
        &m.height,
    ];
    let map = |k: usize| {
        maps[k].as_ref().map(|base| Map {
            base,
            mips: chains
                .and_then(|c| c.maps[k].as_ref())
                .map_or(&[][..], |c| &c.levels[..]),
            anti,
        })
    };
    let (albedo_map, normal_map, rough_map, metal_map, ao_map, height_map) =
        (map(0), map(1), map(2), map(3), map(4), map(5));
    let fp = geo.fp.as_ref();
    let (mode, shadow) = relief_mode(scene.sheet, m);
    let deep = f.parallax_scale > 0.0 && height_map.is_some();
    let mode = if m.mesh.is_some() && mode == Depth::Displace {
        Depth::Deep
    } else {
        mode
    };
    let displaced;
    let geo = match &height_map {
        Some(ht) if deep && mode == Depth::Displace => {
            displaced = displace(scene, ht, f.parallax_scale, geo, -view)?;
            &displaced
        }
        _ => geo,
    };
    let (n_geo, t, b, u, v) = (geo.n, geo.t, geo.b, geo.u, geo.v);
    let (mut u, mut v) = (u, v);
    let mut depth0 = geo.depth;
    if deep
        && mode == Depth::Deep
        && let Some(ht) = &height_map
    {
        // Relief-safe parallax: 32 layers, then bisection on the crossing of the ray and the
        // height field (depth = 1 - height).
        let vz = view.dot(n_geo).max(DEEP_MIN_VZ);
        let k = f.parallax_scale * geo.par_num / geo.par_den;
        let (du, dv) = (-view.dot(t) / vz * k, view.dot(b) / vz * k);
        let below = |d: f32| d >= 1.0 - ht.fetch(u + du * d, v + dv * d, fp)[0];
        let (mut lo, mut hi, mut found) = (0.0f32, 1.0f32, false);
        for i in 1..=DEEP_STEPS {
            if !found {
                let d = i as f32 / DEEP_STEPS as f32;
                if below(d) {
                    (hi, found) = (d, true);
                } else {
                    lo = d;
                }
            }
        }
        for _ in 0..DEEP_REFINE {
            let mid = (lo + hi) * 0.5;
            if below(mid) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        (u, v, depth0) = (u + du * hi, v + dv * hi, hi);
    } else if deep
        && mode == Depth::Standard
        && let Some(ht) = &height_map
    {
        // Steep parallax with a linear refinement: march the view ray through the height field in
        // 16 layers (depth = 1 - height) and interpolate the texture coordinate at the crossing.
        let vz = view.dot(n_geo).max(PARALLAX_MIN_VZ);
        let k = f.parallax_scale * geo.par_num / geo.par_den;
        let (du, dv) = (-view.dot(t) / vz * k, view.dot(b) / vz * k);
        let layer = 1.0 / PARALLAX_STEPS as f32;
        let (mut cu, mut cv, mut depth) = (u, v, 0.0f32);
        let mut surf = 1.0 - ht.fetch(cu, cv, fp)[0];
        let (mut pu, mut pv, mut pdepth, mut psurf) = (cu, cv, depth, surf);
        for _ in 0..PARALLAX_STEPS {
            if depth < surf {
                (pu, pv, pdepth, psurf) = (cu, cv, depth, surf);
                cu += du * layer;
                cv += dv * layer;
                depth += layer;
                surf = 1.0 - ht.fetch(cu, cv, fp)[0];
            }
        }
        let (after, before) = (surf - depth, psurf - pdepth);
        let den = after - before;
        let w = if den.abs() > 1e-6 {
            saturate(after / den)
        } else {
            0.0
        };
        u = pu * w + cu * (1.0 - w);
        v = pv * w + cv * (1.0 - w);
        depth0 = pdepth * w + depth * (1.0 - w);
    }
    let mut albedo = Vec3::from(f.base_color);
    if let Some(tex) = &albedo_map {
        let c = tex.fetch(u, v, fp);
        albedo *= Vec3::new(
            table[(c[0] * 255.0 + 0.5) as usize],
            table[(c[1] * 255.0 + 0.5) as usize],
            table[(c[2] * 255.0 + 0.5) as usize],
        );
    }
    let scalar = |tex: &Option<Map>, factor: f32| {
        factor * tex.as_ref().map_or(1.0, |t| t.fetch(u, v, fp)[0])
    };
    let rough = scalar(&rough_map, f.roughness).clamp(0.045, 1.0);
    let metallic = scalar(&metal_map, f.metallic).clamp(0.0, 1.0);
    let ao = if f.use_ao {
        ao_map.as_ref().map_or(1.0, |t| t.fetch(u, v, fp)[0])
    } else {
        1.0
    };

    // Tangent-space normal: the normal map, a bump from the height-map gradient, or flat.
    let src = relief_source(m);
    let n_ts = if let (Src::Map, Some(tex)) = (&src, &normal_map) {
        let c = tex.fetch(u, v, fp);
        let (x, y) = (
            (c[0] * 2.0 - 1.0) * f.normal_strength,
            (c[1] * 2.0 - 1.0) * f.normal_strength,
        );
        let z = (c[2] * 2.0 - 1.0).max(0.05);
        Vec3::new(x, y, z).normalize()
    } else if let (Src::Bump, Some(tex)) = (&src, &height_map) {
        let (du, dv) = (1.0 / tex.base.width as f32, 1.0 / tex.base.height as f32);
        let k = f.height_scale * 8.0 * tex.base.width as f32 / BUMP_REF_WIDTH;
        let dx = tex.fetch(u + du, v, fp)[0] - tex.fetch(u - du, v, fp)[0];
        let dy_up = tex.fetch(u, v - dv, fp)[0] - tex.fetch(u, v + dv, fp)[0];
        Vec3::new(-dx * k, -dy_up * k, 1.0).normalize()
    } else {
        Vec3::Z
    };
    let n = (t * n_ts.x + b * n_ts.y + n_geo * n_ts.z).normalize();

    let nv = n.dot(view).max(1e-3);
    // A partial metal is the linear mix of a dielectric and a metal, each lobe with its own
    // multiple-scattering factor, so the mix keeps both furnace albedos at 1 (ADR-0155).
    let f0_d = Vec3::splat(0.04);
    let f0_m = albedo;
    let diffuse_color = albedo * (1.0 - metallic);
    let a = rough * rough;
    let a2 = a * a;
    // Directional albedo of the specular lobe, and the energy a single-scattering microfacet
    // model loses to light that bounces twice (Kulla and Conty): the lobe is scaled by
    // `1 + F0 (1 / (A + B) - 1)` so a white metal reflects all the light it receives (ADR-0155).
    let (ab_x, ab_y) = engine_sdk::dfg(nv, rough);
    let ms_k = 1.0 / (ab_x + ab_y).max(0.05) - 1.0;
    let (ms_d, ms_m) = (Vec3::ONE + f0_d * ms_k, Vec3::ONE + f0_m * ms_k);

    let shadow_map = height_map.as_ref().filter(|_| shadow && deep);
    let shadow_k = f.parallax_scale * geo.par_num / geo.par_den;
    let mut lo = Vec3::ZERO;
    for &(l, radiance) in &scene.lights {
        let nl = n.dot(l);
        if nl <= 0.0 || n_geo.dot(l) < -0.1 {
            continue;
        }
        let vis = shadow_map.map_or(1.0, |ht| {
            self_shadow(ht, fp, (u, v), depth0, l, (t, b, n_geo), shadow_k)
        });
        let h = (l + view).normalize();
        let (nh, vh) = (n.dot(h).max(0.0), view.dot(h).max(0.0));
        let d = nh * nh * (a2 - 1.0) + 1.0;
        let dist = a2 / (PI * d * d);
        let p5 = pow5(1.0 - vh);
        let fres_d = f0_d + (Vec3::ONE - f0_d) * p5;
        let fres_m = f0_m + (Vec3::ONE - f0_m) * p5;
        // Height-correlated Smith visibility (it already holds the 1 / (4 n.l n.v)).
        let vis_g = 0.5
            / (nl * (nv * nv * (1.0 - a2) + a2).sqrt() + nv * (nl * nl * (1.0 - a2) + a2).sqrt());
        let spec = (fres_d * ms_d * (1.0 - metallic) + fres_m * ms_m * metallic) * (dist * vis_g);
        let diff = (Vec3::ONE - fres_d) * diffuse_color / PI;
        lo += (diff + spec) * radiance * (nl * vis);
    }

    // Ambient: diffuse from the blurred sky, specular from the sky along the reflection (`engine_sdk::dfg`).
    let refl = n * (2.0 * n.dot(view)) - view;
    let spec_d = (f0_d * ab_x + Vec3::splat(ab_y)) * ms_d;
    let spec_m = (f0_m * ab_x + Vec3::splat(ab_y)) * ms_m;
    let spec_amb = spec_d * (1.0 - metallic) + spec_m * metallic;
    // The diffuse part gets what the specular part did not take (energy conservation).
    let diffuse_amb = diffuse_color * (Vec3::ONE - spec_d).max(Vec3::ZERO);
    let amb = if let Some(ibl) = scene.ibl {
        // Image-based: SH irradiance for the diffuse part, the prefiltered environment for the
        // specular part, each with its own occlusion (ADR-0070).
        let diff = lab_env::irradiance(&ibl.sh, n) * diffuse_amb * (1.0 / PI);
        let spec = lab_env::specular(ibl, refl, rough) * spec_amb;
        (diff * ao + spec * spec_occlusion(ao, nv, rough)) * scene.sheet.ambient
    } else {
        (scene.env.at(n, 1.0) * diffuse_amb + scene.env.at(refl, rough) * spec_amb)
            * (ao * scene.sheet.ambient)
    };

    Some(lo + amb + Vec3::from(f.emissive))
}

/// Specular occlusion from the ambient occlusion `ao`: Lagarde's `(nv + ao)^k - 1 + ao` with the
/// exponent `k = 2^(-16 rough - 1)` replaced by its two ends (`k = 0.5` at roughness 0, `k = 0`
/// from 0.25 up, where it is `ao`), blended linearly: no `pow`, `exp2` or `log2` (ADR-0070).
pub(crate) fn spec_occlusion(ao: f32, nv: f32, rough: f32) -> f32 {
    let smooth = saturate((nv + ao).sqrt() - 1.0 + ao);
    smooth + (ao - smooth) * saturate(rough * 4.0)
}

/// Rows of one cell rendered by one job; `render_sheet` and `render_sheet_jobs` cut the image into
/// the same bands and every pixel depends on nothing but its own rays, so the two agree byte for
/// byte whatever the thread count.
const BAND_ROWS: u32 = 16;

/// One horizontal strip (rows `y0..y1` of the image) of cell `cell`.
#[derive(Debug, Clone, Copy)]
struct Band {
    cell: usize,
    y0: u32,
    y1: u32,
}

/// Pixel rectangle `(x0, x1, y0, y1)` of cell `i`.
fn cell_rect(sheet: &Sheet, i: usize) -> (u32, u32, u32, u32) {
    let (w, h) = sheet.resolution;
    let (col, row) = (i as u32 % sheet.columns, i as u32 / sheet.columns);
    (
        col * w / sheet.columns,
        (col + 1) * w / sheet.columns,
        row * h / sheet.rows,
        (row + 1) * h / sheet.rows,
    )
}

fn bands(sheet: &Sheet, cells: usize) -> Vec<Band> {
    let mut out = Vec::new();
    for cell in 0..cells {
        let (_, _, y0, y1) = cell_rect(sheet, cell);
        let mut y = y0;
        while y < y1 {
            out.push(Band {
                cell,
                y0: y,
                y1: (y + BAND_ROWS).min(y1),
            });
            y += BAND_ROWS;
        }
    }
    out
}

/// Render one band to tightly packed RGB8 (`(x1 - x0) * rows * 3` bytes, top row first).
fn render_band(sheet: &Sheet, scene: &Scene, m: &MaterialData, band: Band) -> Vec<u8> {
    let (x0, x1, _, _) = cell_rect(sheet, band.cell);
    let mut rgb = Vec::with_capacity(((x1 - x0) * (band.y1 - band.y0) * 3) as usize);
    band_linear(sheet, scene, m, band, |c| {
        for c in [c.x, c.y, c.z] {
            rgb.push(encode_srgb(aces(c)));
        }
    });
    rgb
}

/// Run one band and hand every pixel's exposed linear colour (before the tone curve) to `emit`,
/// row by row.
fn band_linear(
    sheet: &Sheet,
    scene: &Scene,
    m: &MaterialData,
    band: Band,
    mut emit: impl FnMut(Vec3),
) {
    let d = sheet.camera.distance;
    let half = half_extent(sheet);
    let origin = Vec3::new(0.0, 0.0, d);
    let ss = sheet.supersample;
    let trilinear = sheet.filter == FilterMode::Trilinear;
    let (x0, x1, cy0, cy1) = cell_rect(sheet, band.cell);
    let (cw, ch) = ((x1 - x0) as f32, (cy1 - cy0) as f32);
    let (cx, cy, scale) = (cw * 0.5, ch * 0.5, cw.min(ch) * 0.5);
    let cover = cell_cover(sheet, x1 - x0, cy1 - cy0);
    for y in band.y0..band.y1 {
        for x in x0..x1 {
            let (px, py) = (x - x0, y - cy0);
            let mut acc = Vec3::ZERO;
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = px as f32 + (sx as f32 + 0.5) / ss as f32;
                    let fy = py as f32 + (sy as f32 + 0.5) / ss as f32;
                    let Some(disc_num) = cover.test(ss, px, py, sx, sy, x1 - x0, cy1 - cy0) else {
                        continue;
                    };
                    let ray = |dx: f32, dy: f32| {
                        Vec3::new(
                            (fx + dx - cx) / scale * half,
                            (cy - (fy + dy)) / scale * half,
                            -1.0,
                        )
                    };
                    let v = ray(0.0, 0.0);
                    let dir = v.normalize();
                    let bq = origin.dot(dir);
                    // Neighbouring rays one sample to the right and down, for the mip footprint.
                    let step = 1.0 / ss as f32;
                    let steps =
                        trilinear.then(|| [ray(step, 0.0).normalize(), ray(0.0, step).normalize()]);
                    let geo = match &m.mesh {
                        Some(mesh) => mesh_geo(mesh, origin, dir, steps),
                        None => {
                            let disc = (disc_num * cover.inv_t / v.dot(v)).sqrt();
                            let p = origin + dir * (-bq - disc);
                            Some(sphere_geo(
                                sheet.tiling,
                                sheet.projection,
                                p,
                                origin,
                                steps,
                                disc,
                            ))
                        }
                    };
                    if let Some(c) = geo.and_then(|geo| shade(scene, m, &geo, -dir)) {
                        acc += c * sheet.exposure;
                    }
                }
            }
            acc /= (ss * ss) as f32;
            emit(acc);
        }
    }
}

/// Pixels per cell edge of the metering render of `auto_exposure`.
const METER_SIZE: u32 = 64;
/// The metered brightness: the 99th percentile of the luminance of the lit pixels is scaled to
/// this (the tone curve gives 0.88 there, so detail in bright materials survives).
const METER_TARGET: f32 = 1.5;
/// Range of the automatic exposure factor.
const METER_RANGE: (f32, f32) = (0.1, 4.0);

/// The sheet to render: itself, or with `auto_exposure` a copy whose `exposure` is scaled so that
/// the 99th percentile of the luminance of the lit pixels (metered on a `METER_SIZE` render with
/// one sample per pixel, on the calling thread, the same on every platform) reaches
/// `METER_TARGET`. The CPU and the GPU pass both call this, so both use the same number.
pub(crate) fn metered<'a>(
    sheet: &'a Sheet,
    materials: &[MaterialData],
) -> std::borrow::Cow<'a, Sheet> {
    use std::borrow::Cow;
    if !sheet.auto_exposure {
        return Cow::Borrowed(sheet);
    }
    let mut small = sheet.clone();
    small.auto_exposure = false;
    small.labels = LabelMode::Off;
    small.supersample = 1;
    small.resolution = (METER_SIZE * sheet.columns, METER_SIZE * sheet.rows);
    let scene = Scene::new(&small);
    let mut lum = Vec::new();
    for b in bands(&small, materials.len()) {
        band_linear(&small, &scene, &materials[b.cell], b, |c| {
            let l = 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z;
            if l > 0.0 {
                lum.push(l);
            }
        });
    }
    if lum.is_empty() {
        return Cow::Borrowed(sheet);
    }
    lum.sort_by(f32::total_cmp);
    let p = lum[(lum.len() - 1) * 99 / 100];
    let mut out = sheet.clone();
    out.exposure *= (METER_TARGET / p).clamp(METER_RANGE.0, METER_RANGE.1);
    Cow::Owned(out)
}

/// Put the bands (in `bands` order) into an image and draw the labels.
fn assemble(
    sheet: &Sheet,
    materials: &[MaterialData],
    bands: &[Band],
    parts: &[Vec<u8>],
) -> RenderedImage {
    let (w, h) = sheet.resolution;
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    for (band, part) in bands.iter().zip(parts) {
        let (x0, x1, _, _) = cell_rect(sheet, band.cell);
        let row_bytes = ((x1 - x0) * 3) as usize;
        for (r, row) in part.chunks_exact(row_bytes).enumerate() {
            let o = (((band.y0 + r as u32) * w + x0) * 3) as usize;
            rgb[o..o + row_bytes].copy_from_slice(row);
        }
    }
    let mut img = RenderedImage {
        width: w,
        height: h,
        rgb,
    };
    crate::lab_label::draw_labels(
        &mut img,
        sheet.columns,
        sheet.rows,
        &crate::lab_label::label_lines(sheet, materials),
    );
    img
}

fn check_inputs(sheet: &Sheet, materials: &[MaterialData]) -> Result<(), LabError> {
    sheet.validate()?;
    if materials.len() != sheet.materials.len() {
        return Err(LabError::BadValue(
            "material count does not match the sheet",
        ));
    }
    Ok(())
}

/// Render a sheet on the calling thread: `materials[i]` fills cell `i` (row-major); other cells
/// stay black.
///
/// # Errors
/// An invalid sheet, or a material count different from `sheet.materials`.
pub fn render_sheet(sheet: &Sheet, materials: &[MaterialData]) -> Result<RenderedImage, LabError> {
    check_inputs(sheet, materials)?;
    let sheet = &*metered(sheet, materials);
    let scene = Scene::new(sheet);
    let bands = bands(sheet, materials.len());
    let parts: Vec<Vec<u8>> = bands
        .iter()
        .map(|b| render_band(sheet, &scene, &materials[b.cell], *b))
        .collect();
    Ok(assemble(sheet, materials, &bands, &parts))
}

/// [`render_sheet`] over the engine's job system: one job per band of [`BAND_ROWS`] rows. The image
/// is byte-identical to the single-thread one for any worker count (ADR-0069); the calling thread
/// helps while it waits, so a system with one worker still works. Jobs need `'static` data, hence
/// the `Arc`s (the maps are shared, not copied).
///
/// # Errors
/// As [`render_sheet`], or `BadValue` if a render job panicked.
pub fn render_sheet_jobs(
    jobs: &JobSystem,
    sheet: &Arc<Sheet>,
    materials: &Arc<Vec<MaterialData>>,
) -> Result<RenderedImage, LabError> {
    check_inputs(sheet, materials)?;
    let sheet = &match metered(sheet, materials) {
        std::borrow::Cow::Borrowed(_) => Arc::clone(sheet),
        std::borrow::Cow::Owned(s) => Arc::new(s),
    };
    let bands = bands(sheet, materials.len());
    let (s, m) = (Arc::clone(sheet), Arc::clone(materials));
    let parts = jobs.map(Priority::Normal, bands.clone(), move |b| {
        render_band(&s, &Scene::new(&s), &m[b.cell], b)
    });
    let parts: Option<Vec<Vec<u8>>> = parts.into_iter().collect();
    let parts = parts.ok_or(LabError::BadValue("a render job failed"))?;
    Ok(assemble(sheet, materials, &bands, &parts))
}

/// A job system for rendering with `threads` threads in total (0 = all cores); the caller's thread
/// is one of them, so `threads - 1` workers start (at least one).
///
/// # Errors
/// `BadValue` when a thread could not start.
pub fn render_jobs(threads: usize) -> Result<JobSystem, LabError> {
    let n = if threads == 0 {
        std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
    } else {
        threads
    };
    JobSystem::builder()
        .workers(n.saturating_sub(1).max(1))
        .thread_name("lab-render")
        .build()
        .map_err(|_| LabError::BadValue("render threads could not start"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(rough: f32, metallic: f32) -> MaterialData {
        MaterialData {
            name: "flat".into(),
            file: crate::material_file::parse_material(&format!(
                "(version: 1, base_color: (0.8, 0.5, 0.3), roughness: {rough}, metallic: {metallic})"
            ))
            .unwrap(),
            albedo: None,
            normal: None,
            roughness: None,
            metallic: None,
            ao: None,
            height: None,
            source: None,
            mesh: None,
            mips: Default::default(),
        }
    }

    fn small(rows: u32, cols: u32, n: usize) -> Sheet {
        let mut s = Sheet::single("x", 32 * cols.max(1));
        s.columns = cols;
        s.rows = rows;
        s.resolution = (32 * cols, 32 * rows);
        s.materials = vec!["x".into(); n];
        s
    }

    #[test]
    fn srgb_table_matches_the_curve() {
        let t = srgb_table();
        assert_eq!(t[0], 0.0);
        assert!((t[255] - 1.0).abs() < 1e-6);
        assert!((t[128] - 0.2158605).abs() < 1e-5);
        for v in [0u8, 1, 17, 128, 254, 255] {
            assert_eq!(encode_srgb(t[v as usize]), v);
        }
    }

    #[test]
    fn atan2_is_close() {
        for (y, x) in [
            (1.0f32, 1.0f32),
            (-2.0, 0.5),
            (0.3, -1.0),
            (-0.1, -3.0),
            (0.0, -1.0),
            (2.0, 0.0),
        ] {
            assert!((atan2(y, x) - y.atan2(x)).abs() < 2e-5, "{y} {x}");
        }
    }

    #[test]
    fn sphere_is_lit_on_black_and_deterministic() {
        let s = small(1, 1, 1);
        let m = [flat(0.4, 0.0)];
        let a = render_sheet(&s, &m).unwrap();
        assert_eq!(a, render_sheet(&s, &m).unwrap());
        let px = |x: u32, y: u32| {
            let o = ((y * 32 + x) * 3) as usize;
            a.rgb[o] as u32 + a.rgb[o + 1] as u32 + a.rgb[o + 2] as u32
        };
        assert_eq!(px(0, 0), 0, "corner is background");
        assert!(px(16, 16) > 100, "centre is lit");
        // Key light comes from upper left of the camera (travels right and down): left side is brighter.
        assert!(px(10, 12) > px(22, 20));
    }

    #[test]
    fn metal_and_roughness_change_the_picture() {
        let s = small(1, 1, 1);
        let dielectric = render_sheet(&s, &[flat(0.4, 0.0)]).unwrap();
        let metal = render_sheet(&s, &[flat(0.4, 1.0)]).unwrap();
        let rough = render_sheet(&s, &[flat(1.0, 0.0)]).unwrap();
        assert_ne!(dielectric, metal);
        assert_ne!(dielectric, rough);
    }

    #[test]
    fn empty_cells_stay_black_and_counts_are_checked() {
        let s = small(1, 2, 1);
        let img = render_sheet(&s, &[flat(0.5, 0.0)]).unwrap();
        assert!(
            img.rgb[(32 * 3 * 16 + 48 * 3) as usize..][..3]
                .iter()
                .all(|v| *v == 0)
        );
        assert!(render_sheet(&s, &[]).is_err());
    }

    #[test]
    fn height_map_gives_relief() {
        let (w, h) = (8u32, 8u32);
        let mut rgba = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                let v = (x * 32) as u8;
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let mut bumpy = flat(0.5, 0.0);
        bumpy.height = Some(ImportedTexture {
            width: w,
            height: h,
            rgba8: rgba,
        });
        let s = small(1, 1, 1);
        assert_ne!(
            render_sheet(&s, &[bumpy]).unwrap(),
            render_sheet(&s, &[flat(0.5, 0.0)]).unwrap()
        );
    }

    fn relief_material(relief: &str, parallax: f32) -> MaterialData {
        let (w, h) = (16u32, 16u32);
        let mut height = Vec::new();
        let mut normal = Vec::new();
        for y in 0..h {
            for x in 0..w {
                // Bricks: a raised block with a groove, the normal map tilted to match.
                let (hv, nx) = if (x / 4 + y / 4) % 2 == 0 {
                    (230u8, 150u8)
                } else {
                    (40, 100)
                };
                height.extend_from_slice(&[hv, hv, hv, 255]);
                normal.extend_from_slice(&[nx, 128, 230, 255]);
            }
        }
        let tex = |rgba8| {
            Some(ImportedTexture {
                width: w,
                height: h,
                rgba8,
            })
        };
        MaterialData {
            file: crate::material_file::parse_material(&format!(
                "(version: 1, roughness: 0.5, relief: {relief}, parallax_scale: {parallax})"
            ))
            .unwrap(),
            height: tex(height),
            normal: tex(normal),
            ..flat(0.5, 0.0)
        }
    }

    #[test]
    fn relief_modes_and_parallax_change_the_picture() {
        let s = small(1, 1, 1);
        let img =
            |relief, parallax| render_sheet(&s, &[relief_material(relief, parallax)]).unwrap();
        let (flat_i, normal_i, bump_i) = (img("Flat", 0.0), img("Normal", 0.0), img("Bump", 0.0));
        assert_ne!(flat_i, normal_i);
        assert_ne!(flat_i, bump_i);
        assert_ne!(normal_i, bump_i);
        // Auto resolves to the normal map when there is one.
        assert_eq!(img("Auto", 0.0), normal_i);
        assert_ne!(img("Normal", 0.12), normal_i, "parallax shifts the texture");
        // Without a height map parallax and bump do nothing.
        let mut no_height = relief_material("Bump", 0.12);
        no_height.height = None;
        assert_eq!(render_sheet(&s, &[no_height]).unwrap(), flat_i);
    }

    #[test]
    fn ambient_scales_the_sky_light() {
        let mut dark = small(1, 1, 1);
        dark.ambient = 0.0;
        dark.lights[0].intensity = 0.0;
        dark.lights[1].intensity = 0.0;
        // No lights and no ambient: the sphere is black. With the default ambient it is not.
        let img = render_sheet(&dark, &[flat(0.5, 0.0)]).unwrap();
        assert!(img.rgb.iter().all(|v| *v == 0));
        dark.ambient = 1.0;
        let lit = render_sheet(&dark, &[flat(0.5, 0.0)]).unwrap();
        assert!(lit.rgb.iter().any(|v| *v > 0));
        let mut bad = small(1, 1, 1);
        bad.ambient = -1.0;
        assert!(bad.validate().is_err());
    }

    #[test]
    fn sheets_parse_and_reject_bad_input() {
        let ok = "(version: 1, materials: [\"stone\"], columns: 1, rows: 1, resolution: (64, 64))";
        assert_eq!(parse_sheet(ok).unwrap().supersample, 2);
        let cases = [
            (
                "(version: 9, materials: [], columns: 1, rows: 1, resolution: (64, 64))",
                "version",
            ),
            (
                "(version: 1, materials: [], columns: 1, rows: 1, resolution: (64, 64))",
                "value",
            ),
            (
                "(version: 1, materials: [\"a\", \"b\"], columns: 1, rows: 1, resolution: (64, 64))",
                "value",
            ),
            (
                "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (9000, 64))",
                "value",
            ),
            (
                "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64), lights: [])",
                "value",
            ),
            (
                "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64), camera: (distance: 0.5))",
                "value",
            ),
            (
                "(version: 1, materials: [\"../a\"], columns: 1, rows: 1, resolution: (64, 64))",
                "material",
            ),
            (
                "(version: 1, materials: [\"a\"], columns: 1, rows: 1, resolution: (64, 64), extra: 1)",
                "parse",
            ),
            ("nonsense", "parse"),
        ];
        for (text, kind) in cases {
            let e = parse_sheet(text).unwrap_err();
            let got = match e {
                LabError::UnknownVersion { .. } => "version",
                LabError::BadValue(_) => "value",
                LabError::Material { .. } => "material",
                LabError::Parse(_) => "parse",
                other => panic!("{other}"),
            };
            assert_eq!(got, kind, "{text}");
        }
    }

    #[test]
    fn starter_sheet_file_loads_with_all_materials() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sheets/starter.sheet.ron");
        let sheet = load_sheet(&path).unwrap();
        let mats = load_sheet_materials(&sheet, &sheet_materials_dir(&sheet, Some(&path))).unwrap();
        assert_eq!(mats.len(), 6);
    }

    /// White furnace (ADR-0155): a white surface in a uniform white sky with no lights must come
    /// out white at every roughness and every view angle, metal or not, because what it does not
    /// reflect it scatters. A single-scattering GGX loses the energy that bounces twice between the
    /// microfacets (69 percent of it at roughness 1), and a diffuse term that ignores the specular
    /// one adds light at grazing angles. At F0 = 1 the ambient specular term is exactly white by
    /// construction; the dielectric and half-metal cases are what test the albedo fit and the
    /// linear mix of the two lobes (a half metal is half dielectric, half metal: also 1).
    #[test]
    fn white_metal_in_a_white_furnace_stays_white() {
        let mut sheet = Sheet::single("x", 64);
        sheet.supersample = 1;
        sheet.sky = SkySpec {
            top: [1.0; 3],
            bottom: [1.0; 3],
        };
        sheet.lights = vec![LightSpec {
            direction: [0.0, 0.0, -1.0],
            color: [1.0; 3],
            intensity: 0.0,
        }];
        let scene = Scene::new(&sheet);
        for (rough, metallic) in [0.0, 0.25, 0.5, 0.75, 1.0]
            .into_iter()
            .flat_map(|r| [0.0, 0.5, 1.0].map(|m| (r, m)))
        {
            let mut m = flat(rough, metallic);
            m.file.base_color = [1.0; 3];
            let band = Band {
                cell: 0,
                y0: 32,
                y1: 33,
            };
            let mut row = Vec::new();
            band_linear(&sheet, &scene, &m, band, |c| row.push(c));
            // The centre (view along the normal) and two angles towards the limb.
            for x in [32, 44, 52] {
                let c = row[x];
                for v in [c.x, c.y, c.z] {
                    let (lo, hi) = (0.97, 1.03);
                    assert!(
                        (lo..=hi).contains(&v),
                        "roughness {rough}, metallic {metallic}, x {x}: {v} instead of 1"
                    );
                }
            }
        }
    }

    /// Anti-tiling (ADR-0155) changes what a map shows, leaves a factor-only material alone, and a
    /// material's own choice wins over the sheet's.
    #[test]
    fn anti_tiling_changes_textured_materials_only() {
        let render = |sheet_on: bool, own: Option<bool>, textured: bool| {
            let mut s = small(1, 1, 1);
            s.anti_tile = sheet_on;
            let mut m = if textured {
                relief_material("Normal", 0.0)
            } else {
                flat(0.5, 0.0)
            };
            m.file.anti_tile = own;
            render_sheet(&s, &[m]).unwrap()
        };
        let plain = render(false, None, true);
        assert_ne!(render(true, None, true), plain, "the sheet turns it on");
        assert_ne!(
            render(false, Some(true), true),
            plain,
            "the material turns it on"
        );
        assert_eq!(
            render(true, Some(false), true),
            plain,
            "the material turns it off"
        );
        assert_eq!(
            render(true, None, false),
            render(false, None, false),
            "no maps, no change"
        );
    }
}
