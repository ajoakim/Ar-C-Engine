//! The `bake-colour` command: global RGB8 imagery -> colour sidecar of an existing pack.
//!
//! The source (one global GeoTIFF or a mosaic of several, see [`TiffMosaic`]) is never held
//! whole: every finest colour tile asks a [`PixelSource`] for the pixel window its node
//! footprints touch (plus a margin), classifies the window's pixels as water or land with the
//! pack's own heights, builds the land and the water image of the window and averages the
//! footprints. The classification and the dilation that spreads the nearest-surface colour are
//! local (radius 10 pixels), so a window with that margin gives exactly the pixels a whole-image
//! run would give, and the output does not depend on the tiling, the worker count or the cache.
//!
//! Each node value is the average over the node's footprint, a square of side equal to the
//! nominal node spacing in the tangent plane at the node direction, sampled on an `m x m` grid
//! with bilinear interpolation between pixel centres, averaged in gamma-2 linear light
//! (`lin = c * c`, see `planetary_dataset::colour`) and re-encoded to an sRGB byte. The footprint
//! depends only on the node direction and level, so shared nodes agree bit for bit on both sides,
//! and the polar caps need no special case.

use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use engine_sdk::DVec3;
use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::colour::{
    COLOUR_INDEX_FILE, COLOUR_PACK_FILE, COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE,
    ColourBuildConfig, ColourTile, ColourTileSource, LayeredColourSource, from_lin, to_lin,
    write_colour_layers,
};
use planetary_dataset::{Dataset, DatasetError, HeightProvider, INDEX_FILE, Index};
use tiff::decoder::{ChunkType, Decoder, DecodingResult};
use tiff::tags::Tag;

use crate::error::BakeError;
use crate::hash::sha256_file;
use crate::raster::GridExtent;
use crate::reproject::{dir_to_lat_lon, lat_lon_to_dir, tangent_basis};

/// Colour written into pixels that have no pixel of the wanted surface within the dilation radius
/// (the deep-ocean fill of the Blue Marble base map).
const FILL: [u8; 3] = [2, 5, 20];

/// Pixels the nearest-surface colour is spread (each pass moves it one pixel, 8-connected).
const DILATE_PASSES: usize = 8;

/// Pixels around a window's samples whose classification and dilation still matter: one for the
/// erosion of the coast ring, [`DILATE_PASSES`] for the spread, one for bilinear taps.
const WINDOW_MARGIN: i64 = DILATE_PASSES as i64 + 3;

/// Colour of inland water that the base map renders almost black (all channels at or below
/// [`DARK_LAKE_MAX`]): a dark teal, so lakes read as water and not as holes.
const LAKE: [u8; 3] = [22, 50, 70];
const DARK_LAKE_MAX: u8 = 14;

// ---------------------------------------------------------------------------------------------
// Pixel windows
// ---------------------------------------------------------------------------------------------

/// A rectangle of an equirectangular RGB8 image, possibly wrapping in longitude.
///
/// `row0` and `col0` are global pixel coordinates of the window's first pixel (`col0` may be
/// negative or beyond the image width: columns are taken modulo `full_w`). A window as wide as the
/// image wraps in longitude; a narrower one has no neighbours beyond its edges.
#[derive(Clone, Debug)]
pub struct Win {
    pub row0: i64,
    pub col0: i64,
    pub w: usize,
    pub h: usize,
    pub full_w: usize,
    /// Row-major RGB.
    pub data: Vec<u8>,
}

impl Win {
    fn wraps(&self) -> bool {
        self.w == self.full_w
    }

    fn at(&self, r: usize, c: usize) -> [u8; 3] {
        let i = (r * self.w + c) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }

    /// Pixel at global `(row, col)`; coordinates outside the window clamp to its edge.
    fn pixel(&self, row: i64, col: i64) -> [u8; 3] {
        let r = (row - self.row0).clamp(0, self.h as i64 - 1) as usize;
        let c = ((col - self.col0).rem_euclid(self.full_w as i64) as usize).min(self.w - 1);
        self.at(r, c)
    }
}

/// Global image geometry shared by all windows of one source.
#[derive(Clone, Copy, Debug)]
pub struct Geo {
    pub width: usize,
    pub height: usize,
    pub extent: GridExtent,
}

impl Geo {
    fn dlon(&self) -> f64 {
        (self.extent.east - self.extent.west) / self.width as f64
    }

    fn dlat(&self) -> f64 {
        (self.extent.north - self.extent.south) / self.height as f64
    }

    fn check_global(&self) -> Result<(), BakeError> {
        let span = self.extent.east - self.extent.west;
        let lat_span = self.extent.north - self.extent.south;
        if (span - 360.0).abs() > self.dlon() * 0.01
            || (lat_span - 180.0).abs() > self.dlat() * 0.01
        {
            return Err(BakeError::Config(format!(
                "the colour image must cover the whole globe (it spans {span} x {lat_span} degrees)"
            )));
        }
        Ok(())
    }
}

/// Source of pixel windows of a global image. Implementations must be cheap to call from many
/// threads (no shared mutable decoder) and never hold the whole image.
pub trait PixelSource: Send + Sync {
    fn geo(&self) -> Geo;
    fn info(&self) -> String;
    /// RGB bytes of rows `r0..r1` and global columns `c0..c1` (`c1 <= width`), row-major.
    fn read(&self, r0: usize, r1: usize, c0: usize, c1: usize) -> Result<Vec<u8>, BakeError>;
}

/// Reads `w` columns starting at (possibly negative or wrapping) column `c0`, rows `r0..r1`.
fn read_wrapped(
    src: &dyn PixelSource,
    r0: usize,
    r1: usize,
    c0: i64,
    w: usize,
) -> Result<Win, BakeError> {
    let geo = src.geo();
    let full = geo.width as i64;
    let h = r1 - r0;
    let mut data = vec![0u8; h * w * 3];
    let mut done = 0usize;
    while done < w {
        let start = (c0 + done as i64).rem_euclid(full) as usize;
        let take = (w - done).min(geo.width - start);
        let part = src.read(r0, r1, start, start + take)?;
        for r in 0..h {
            let dst = (r * w + done) * 3;
            data[dst..dst + take * 3].copy_from_slice(&part[r * take * 3..(r + 1) * take * 3]);
        }
        done += take;
    }
    Ok(Win {
        row0: r0 as i64,
        col0: c0,
        w,
        h,
        full_w: geo.width,
        data,
    })
}

/// A global image held in memory (tests, synthetic sources, small files).
pub struct RgbImage {
    pub width: usize,
    pub height: usize,
    pub extent: GridExtent,
    /// Row-major, north row first, 3 bytes per pixel.
    data: Vec<u8>,
    pub info: String,
}

/// Georeferencing of one 8-bit RGB GeoTIFF: `(width, height, extent)`.
fn read_geo<R: Read + Seek>(
    dec: &mut Decoder<R>,
    path: &Path,
    extent_override: Option<GridExtent>,
) -> Result<(usize, usize, GridExtent), BakeError> {
    let (w, h) = dec.dimensions()?;
    let (width, height) = (w as usize, h as usize);
    let ct = format!("{:?}", dec.colortype()?);
    if ct != "RGB(8)" {
        return Err(BakeError::Tiff(format!(
            "{}: expected an 8-bit RGB image, found {ct}",
            path.display()
        )));
    }
    let extent = if let Some(e) = extent_override {
        e
    } else {
        let scale = dec.get_tag_f64_vec(Tag::ModelPixelScaleTag).map_err(|_| {
            BakeError::Tiff(format!(
                "{}: no ModelPixelScale tag; pass --extent west,south,east,north",
                path.display()
            ))
        })?;
        let tie = dec.get_tag_f64_vec(Tag::ModelTiepointTag).map_err(|_| {
            BakeError::Tiff(format!(
                "{}: no ModelTiepoint tag; pass --extent west,south,east,north",
                path.display()
            ))
        })?;
        if scale.len() < 2 || tie.len() < 6 {
            return Err(BakeError::Tiff(format!(
                "{}: short georeference tags",
                path.display()
            )));
        }
        // Blue Marble is pixel-is-area with the tiepoint on the outer corner. A point raster
        // (key 1025 = 2) would shift by half a cell; only the area case is accepted here.
        let keys = dec.get_tag_u16_vec(Tag::Unknown(34735)).unwrap_or_default();
        if keys
            .as_chunks::<4>()
            .0
            .iter()
            .skip(1)
            .any(|k| k[0] == 1025 && k[3] == 2)
        {
            return Err(BakeError::Tiff(format!(
                "{}: pixel-is-point raster; pass --extent west,south,east,north",
                path.display()
            )));
        }
        let (sx, sy) = (scale[0], scale[1]);
        let (west, north) = (tie[3] - tie[0] * sx, tie[4] + tie[1] * sy);
        GridExtent {
            west,
            south: north - height as f64 * sy,
            east: west + width as f64 * sx,
            north,
        }
    };
    Ok((width, height, extent))
}

/// Decodes the chunks of `dec` that overlap rows `r0..r1`, columns `c0..c1` (file coordinates)
/// into `out` (row-major, `(c1 - c0)` pixels wide).
fn read_chunks<R: Read + Seek>(
    dec: &mut Decoder<R>,
    width: usize,
    height: usize,
    (r0, r1, c0, c1): (usize, usize, usize, usize),
    out: &mut [u8],
) -> Result<(), BakeError> {
    let (cw, ch) = dec.chunk_dimensions();
    let (cw, ch) = (cw as usize, ch as usize);
    let tiled = matches!(dec.get_chunk_type(), ChunkType::Tile);
    let across = width.div_ceil(cw);
    let rows_of_chunks = height.div_ceil(ch);
    let (first_cy, last_cy) = (r0 / ch, (r1 - 1) / ch);
    let (first_cx, last_cx) = if tiled {
        (c0 / cw, (c1 - 1) / cw)
    } else {
        (0, 0)
    };
    for cy in first_cy..=last_cy.min(rows_of_chunks - 1) {
        for cx in first_cx..=last_cx {
            let ci = if tiled { cy * across + cx } else { cy };
            let (dw, dh) = dec.chunk_data_dimensions(ci as u32);
            let (dw, dh) = (dw as usize, dh as usize);
            let DecodingResult::U8(buf) = dec.read_chunk(ci as u32)? else {
                return Err(BakeError::Tiff("expected 8-bit samples".into()));
            };
            let (x0, y0) = (if tiled { cx * cw } else { 0 }, cy * ch);
            let stride = if buf.len() == dw * dh * 3 { dw } else { cw };
            for ry in 0..dh {
                let gy = y0 + ry;
                if gy < r0 || gy >= r1 {
                    continue;
                }
                let (xa, xb) = (x0.max(c0), (x0 + dw).min(c1));
                if xa >= xb {
                    continue;
                }
                let src = &buf[(ry * stride + (xa - x0)) * 3..(ry * stride + (xb - x0)) * 3];
                let row_w = c1 - c0;
                let dst = ((gy - r0) * row_w + (xa - c0)) * 3;
                out[dst..dst + src.len()].copy_from_slice(src);
            }
        }
    }
    Ok(())
}

impl RgbImage {
    /// Builds an image from raw RGB bytes (tests and synthetic sources).
    pub fn from_rgb(
        width: usize,
        height: usize,
        extent: GridExtent,
        data: Vec<u8>,
    ) -> Result<RgbImage, BakeError> {
        if data.len() != width * height * 3 {
            return Err(BakeError::Config(format!(
                "RGB image data is {} bytes, expected {}",
                data.len(),
                width * height * 3
            )));
        }
        Ok(RgbImage {
            width,
            height,
            extent,
            data,
            info: format!("{width} x {height} RGB8 (in memory)"),
        })
    }

    /// Reads an 8-bit RGB GeoTIFF whole (small files and tests; `bake-colour` streams instead).
    pub fn open(path: &Path, extent_override: Option<GridExtent>) -> Result<RgbImage, BakeError> {
        let mosaic = TiffMosaic::open(&[path.to_path_buf()], extent_override)?;
        let g = mosaic.geo();
        let data = mosaic.read(0, g.height, 0, g.width)?;
        Ok(RgbImage {
            width: g.width,
            height: g.height,
            extent: g.extent,
            data,
            info: mosaic.info(),
        })
    }

    fn win(&self) -> Win {
        Win {
            row0: 0,
            col0: 0,
            w: self.width,
            h: self.height,
            full_w: self.width,
            data: self.data.clone(),
        }
    }

    fn geo(&self) -> Geo {
        Geo {
            width: self.width,
            height: self.height,
            extent: self.extent,
        }
    }
}

impl PixelSource for RgbImage {
    fn geo(&self) -> Geo {
        RgbImage::geo(self)
    }

    fn info(&self) -> String {
        self.info.clone()
    }

    fn read(&self, r0: usize, r1: usize, c0: usize, c1: usize) -> Result<Vec<u8>, BakeError> {
        let mut out = Vec::with_capacity((r1 - r0) * (c1 - c0) * 3);
        for r in r0..r1 {
            out.extend_from_slice(&self.data[(r * self.width + c0) * 3..(r * self.width + c1) * 3]);
        }
        Ok(out)
    }
}

/// A shared, immutable byte buffer that reads and seeks like a file (so a TIFF decoder runs over
/// it with no system call).
struct SharedBytes {
    data: std::sync::Arc<Vec<u8>>,
    pos: u64,
}

impl Read for SharedBytes {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let start = usize::try_from(self.pos)
            .unwrap_or(usize::MAX)
            .min(self.data.len());
        let n = buf.len().min(self.data.len() - start);
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for SharedBytes {
    fn seek(&mut self, from: std::io::SeekFrom) -> std::io::Result<u64> {
        let target = match from {
            std::io::SeekFrom::Start(p) => Some(p),
            std::io::SeekFrom::End(d) => self
                .data
                .len()
                .checked_add_signed(d as isize)
                .map(|v| v as u64),
            std::io::SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        let Some(t) = target else {
            return Err(std::io::Error::other("seek before the start"));
        };
        self.pos = t;
        Ok(t)
    }
}

/// Total size of source files cached in memory at most: the compressed Blue Marble pieces are
/// 2.5 GB. Many threads opening and reading the same large files with small reads slowed down by
/// an order of magnitude after a few minutes on Windows (measured: 0.09 s to 1.3 s per tile for
/// the read phase), so the compressed bytes are read once and shared; the decoded image never is.
const SOURCE_CACHE_LIMIT: u64 = 6 << 30;

struct MosaicFile {
    path: PathBuf,
    row0: usize,
    col0: usize,
    width: usize,
    height: usize,
    bytes: u64,
    cached: std::sync::OnceLock<Result<std::sync::Arc<Vec<u8>>, String>>,
}

/// Several georeferenced 8-bit RGB GeoTIFFs that tile the globe (the eight 21600 x 21600 pieces
/// of the 500 m Blue Marble, or one global file). Files are decoded on demand, one strip or tile
/// at a time, and nothing is cached: memory is the window being read.
pub struct TiffMosaic {
    files: Vec<MosaicFile>,
    geo: Geo,
    info: String,
    /// Whether the compressed files are cached in memory (see [`SOURCE_CACHE_LIMIT`]).
    cache_all: bool,
}

impl TiffMosaic {
    /// Opens the headers of `paths` and lays them out on one global grid; the files must tile the
    /// globe without gaps or overlap.
    pub fn open(paths: &[PathBuf], extent_override: Option<GridExtent>) -> Result<Self, BakeError> {
        if paths.is_empty() {
            return Err(BakeError::Config("no colour source file".into()));
        }
        if extent_override.is_some() && paths.len() != 1 {
            return Err(BakeError::Config(
                "--extent applies to a single source file".into(),
            ));
        }
        let mut heads = Vec::new();
        for p in paths {
            let mut dec = Decoder::new(std::io::BufReader::new(std::fs::File::open(p)?))?;
            let (w, h, e) = read_geo(&mut dec, p, extent_override)?;
            heads.push((p.clone(), w, h, e));
        }
        let west = heads.iter().map(|h| h.3.west).fold(f64::INFINITY, f64::min);
        let east = heads
            .iter()
            .map(|h| h.3.east)
            .fold(f64::NEG_INFINITY, f64::max);
        let north = heads
            .iter()
            .map(|h| h.3.north)
            .fold(f64::NEG_INFINITY, f64::max);
        let south = heads
            .iter()
            .map(|h| h.3.south)
            .fold(f64::INFINITY, f64::min);
        let dlon = (heads[0].3.east - heads[0].3.west) / heads[0].1 as f64;
        let dlat = (heads[0].3.north - heads[0].3.south) / heads[0].2 as f64;
        let (width, height) = (
            ((east - west) / dlon).round() as usize,
            ((north - south) / dlat).round() as usize,
        );
        let mut covered = 0usize;
        let mut files: Vec<MosaicFile> = Vec::new();
        for (path, w, h, e) in &heads {
            let (fx, fy) = (
                (e.east - e.west) / *w as f64,
                (e.north - e.south) / *h as f64,
            );
            if (fx - dlon).abs() > dlon * 1e-6 || (fy - dlat).abs() > dlat * 1e-6 {
                return Err(BakeError::Config(format!(
                    "{}: pixel size differs from the other source files",
                    path.display()
                )));
            }
            files.push(MosaicFile {
                path: path.clone(),
                row0: ((north - e.north) / dlat).round() as usize,
                col0: ((e.west - west) / dlon).round() as usize,
                width: *w,
                height: *h,
                bytes: std::fs::metadata(path)?.len(),
                cached: std::sync::OnceLock::new(),
            });
            covered += w * h;
        }
        if covered != width * height {
            return Err(BakeError::Config(format!(
                "the {} source files cover {covered} pixels of a {width} x {height} grid (gaps or overlap)",
                files.len()
            )));
        }
        let geo = Geo {
            width,
            height,
            extent: GridExtent {
                west,
                south,
                east,
                north,
            },
        };
        let info = format!(
            "{width} x {height} RGB8 from {} file(s), extent W{west} S{south} E{east} N{north}",
            files.len()
        );
        let cache_all = files.iter().map(|f| f.bytes).sum::<u64>() <= SOURCE_CACHE_LIMIT;
        Ok(TiffMosaic {
            files,
            geo,
            info,
            cache_all,
        })
    }
}

impl PixelSource for TiffMosaic {
    fn geo(&self) -> Geo {
        self.geo
    }

    fn info(&self) -> String {
        self.info.clone()
    }

    fn read(&self, r0: usize, r1: usize, c0: usize, c1: usize) -> Result<Vec<u8>, BakeError> {
        let row_w = c1 - c0;
        let mut out = vec![0u8; (r1 - r0) * row_w * 3];
        for f in &self.files {
            let (fr0, fr1) = (r0.max(f.row0), r1.min(f.row0 + f.height));
            let (fc0, fc1) = (c0.max(f.col0), c1.min(f.col0 + f.width));
            if fr0 >= fr1 || fc0 >= fc1 {
                continue;
            }
            let mut part = vec![0u8; (fr1 - fr0) * (fc1 - fc0) * 3];
            let rect = (fr0 - f.row0, fr1 - f.row0, fc0 - f.col0, fc1 - f.col0);
            if self.cache_all {
                let data = f
                    .cached
                    .get_or_init(|| {
                        std::fs::read(&f.path)
                            .map(std::sync::Arc::new)
                            .map_err(|e| format!("{}: {e}", f.path.display()))
                    })
                    .as_ref()
                    .map_err(|e| BakeError::Config(e.clone()))?;
                let mut dec = Decoder::new(SharedBytes {
                    data: std::sync::Arc::clone(data),
                    pos: 0,
                })?;
                read_chunks(&mut dec, f.width, f.height, rect, &mut part)?;
            } else {
                let mut dec = Decoder::new(std::io::BufReader::new(std::fs::File::open(&f.path)?))?;
                read_chunks(&mut dec, f.width, f.height, rect, &mut part)?;
            }
            let pw = fc1 - fc0;
            for r in 0..(fr1 - fr0) {
                let dst = ((fr0 - r0 + r) * row_w + (fc0 - c0)) * 3;
                out[dst..dst + pw * 3].copy_from_slice(&part[r * pw * 3..(r + 1) * pw * 3]);
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------------------------
// Classification and the land / water images
// ---------------------------------------------------------------------------------------------

/// Longest run of columns that share one classification (a power of two dividing the image
/// width of every Blue Marble layout): in the rows near a pole the pixels are far denser than the
/// heights, so they are classified in groups.
const MAX_MASK_GROUP: usize = 128;

/// Columns per classification group in the row at latitude `lat` degrees: the largest power of
/// two (at most [`MAX_MASK_GROUP`], dividing the width) whose group is not wider on the ground
/// than a third of the pack's finest node spacing (sample level `k`). A pure function of the row
/// and the pack, so a pixel's class never depends on the window.
fn mask_group(lat: f64, geo: &Geo, k: u8) -> usize {
    let spacing = core::f64::consts::FRAC_PI_2 / (1u64 << k) as f64;
    let pixel = geo.dlon().to_radians() * lat.to_radians().cos().max(1e-9);
    let mut s = 1usize;
    while s * 2 <= MAX_MASK_GROUP
        && (s * 2) as f64 * pixel <= spacing / 3.0
        && geo.width.is_multiple_of(s * 2)
    {
        s *= 2;
    }
    s
}

/// 1 when the pack says the ground at pixel `(row, col)` is water: the height at the centre of
/// the pixel's classification group (see [`mask_group`]) at or below sea level.
fn is_water(ds: &Dataset, geo: &Geo, row: usize, col: usize, k: u8) -> u8 {
    let lat = geo.extent.north - (row as f64 + 0.5) * geo.dlat();
    let s = mask_group(lat, geo, k);
    let lon = geo.extent.west + (((col / s) * s) as f64 + s as f64 / 2.0) * geo.dlon();
    let (x, y, z) = lat_lon_to_dir(lat, lon);
    u8::from(ds.height_at_dir(DVec3::new(x, y, z), k).unwrap_or(0.0) <= 0.0)
}

/// Water mask of the pixels of `win`: 1 where the pack says the pixel is water.
fn window_mask(ds: &Dataset, geo: &Geo, win: &Win) -> Vec<u8> {
    let k = ds.max_sample_level();
    let mut mask = vec![0u8; win.w * win.h];
    for r in 0..win.h {
        let gr = (win.row0 + r as i64).clamp(0, geo.height as i64 - 1) as usize;
        let lat = geo.extent.north - (gr as f64 + 0.5) * geo.dlat();
        let s = mask_group(lat, geo, k);
        let mut cur: Option<(usize, u8)> = None;
        for c in 0..win.w {
            let gc = (win.col0 + c as i64).rem_euclid(geo.width as i64) as usize;
            let g = gc / s;
            let v = match cur {
                Some((cg, v)) if cg == g => v,
                _ => {
                    let v = is_water(ds, geo, gr, gc, k);
                    cur = Some((g, v));
                    v
                }
            };
            mask[r * win.w + c] = v;
        }
    }
    mask
}

/// Water mask of a whole in-memory image (tests). Each worker opens its own reader.
pub fn water_mask(image: &RgbImage, pack: &Path, workers: usize) -> Result<Vec<u8>, BakeError> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let geo = image.geo();
    let (w, h) = (image.width, image.height);
    let mut mask = vec![0u8; w * h];
    let next = AtomicUsize::new(0);
    let failure = Mutex::new(None::<BakeError>);
    let rows_per = 16usize;
    let bands: Vec<Mutex<&mut [u8]>> = mask.chunks_mut(rows_per * w).map(Mutex::new).collect();
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            scope.spawn(|| {
                let ds = match Dataset::open(pack) {
                    Ok(d) => d,
                    Err(e) => {
                        failure
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .get_or_insert(e.into());
                        return;
                    }
                };
                let k = ds.max_sample_level();
                loop {
                    let b = next.fetch_add(1, Ordering::Relaxed);
                    let Some(band) = bands.get(b) else { break };
                    let mut band = band.lock().unwrap_or_else(|p| p.into_inner());
                    let row0 = b * rows_per;
                    for (r, row) in band.chunks_mut(w).enumerate() {
                        for (c, m) in row.iter_mut().enumerate() {
                            *m = is_water(&ds, &geo, row0 + r, c, k);
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(e);
    }
    Ok(mask)
}

/// Replaces almost-black pixels of the land surface (lakes, which the heights call land) by
/// [`LAKE`].
fn remap_dark_land(win: &mut Win, mask: &[u8]) {
    for (i, m) in mask.iter().enumerate() {
        let px = &mut win.data[i * 3..i * 3 + 3];
        if *m == 0 && px.iter().all(|c| *c <= DARK_LAKE_MAX) {
            px.copy_from_slice(&LAKE);
        }
    }
}

/// Water pixels the base map paints in a neutral grey (ice, cloud or mosaic-edge remnants such as
/// the grey streak along the dateline column north of 80 degrees) are not water colours: they
/// become [`FILL`].
fn clean_grey_water(win: &mut Win, mask: &[u8]) {
    for (i, m) in mask.iter().enumerate() {
        let px = &mut win.data[i * 3..i * 3 + 3];
        let (lo, hi) = (
            *px.iter().min().unwrap_or(&0),
            *px.iter().max().unwrap_or(&0),
        );
        if *m == 1 && hi >= 30 && hi - lo <= 30 {
            px.copy_from_slice(&FILL);
        }
    }
}

/// The window with every pixel of the unwanted surface (`mask == unwanted`) replaced by the mean
/// of the wanted pixels around it, spread up to [`DILATE_PASSES`] pixels; pixels still without a
/// wanted neighbour become [`FILL`]. The wanted pixels that touch the unwanted surface (coast
/// pixels, which blend the two in the source) are dropped first and refilled from the inside; a
/// wanted pixel with no interior neighbour (a tiny island) keeps its own colour. Longitude wraps
/// for a window as wide as the image; rows clamp at the window edge.
fn dilated(win: &Win, mask: &[u8], unwanted: u8) -> Win {
    let (w, h) = (win.w, win.h);
    let wrap = win.wraps();
    let col = |c: i64| -> usize {
        if wrap {
            c.rem_euclid(w as i64) as usize
        } else {
            c.clamp(0, w as i64 - 1) as usize
        }
    };
    let mut rgb = win.data.clone();
    let wanted: Vec<u8> = mask.iter().map(|m| u8::from(*m != unwanted)).collect();
    let mut valid: Vec<u8> = (0..w * h)
        .map(|i| {
            if wanted[i] == 0 {
                return 0;
            }
            let (r, c) = (i / w, i % w);
            let touches = [-1i64, 0, 1].iter().any(|dr| {
                [-1i64, 0, 1].iter().any(|dc| {
                    let rr = (r as i64 + dr).clamp(0, h as i64 - 1) as usize;
                    wanted[rr * w + col(c as i64 + dc)] == 0
                })
            });
            u8::from(!touches)
        })
        .collect();
    // Ping-pong between two buffers (no allocation per pass): each pass reads the source and
    // writes the pixels that gain a colour into the destination, which starts as a copy.
    let mut next_rgb = rgb.clone();
    let mut next_valid = valid.clone();
    for _ in 0..DILATE_PASSES {
        next_rgb.copy_from_slice(&rgb);
        next_valid.copy_from_slice(&valid);
        for r in 0..h {
            for c in 0..w {
                if valid[r * w + c] != 0 {
                    continue;
                }
                let (mut n, mut sum) = (0u32, [0u32; 3]);
                for dr in [-1i64, 0, 1] {
                    let rr = (r as i64 + dr).clamp(0, h as i64 - 1) as usize;
                    for dc in [-1i64, 0, 1] {
                        let i = rr * w + col(c as i64 + dc);
                        if valid[i] != 0 {
                            n += 1;
                            for k in 0..3 {
                                sum[k] += u32::from(rgb[i * 3 + k]);
                            }
                        }
                    }
                }
                if n > 0 {
                    for k in 0..3 {
                        next_rgb[(r * w + c) * 3 + k] =
                            (sum[k] + n / 2).checked_div(n).unwrap_or(0) as u8;
                    }
                    next_valid[r * w + c] = 1;
                }
            }
        }
        std::mem::swap(&mut rgb, &mut next_rgb);
        std::mem::swap(&mut valid, &mut next_valid);
    }
    for (i, v) in valid.iter().enumerate() {
        if *v == 0 {
            if wanted[i] != 0 {
                rgb[i * 3..i * 3 + 3].copy_from_slice(&win.data[i * 3..i * 3 + 3]);
            } else {
                rgb[i * 3..i * 3 + 3].copy_from_slice(&FILL);
            }
        }
    }
    Win {
        data: rgb,
        ..win.clone()
    }
}

/// The land image and the water image of `win` for the water `mask` (see [`dilated`]).
fn land_and_water(win: &Win, mask: &[u8]) -> (Win, Win) {
    let mut remapped = win.clone();
    remap_dark_land(&mut remapped, mask);
    let land = dilated(&remapped, mask, 1);
    let mut cleaned = win.clone();
    clean_grey_water(&mut cleaned, mask);
    let water = dilated(&cleaned, mask, 0);
    (land, water)
}

/// The land and the water image of a whole in-memory image for a water `mask` (the reference the
/// streaming bake must reproduce window by window).
pub fn land_water_images(image: &RgbImage, mask: &[u8]) -> (RgbImage, RgbImage) {
    let (land, water) = land_and_water(&image.win(), mask);
    let wrap = |w: Win| RgbImage {
        width: image.width,
        height: image.height,
        extent: image.extent,
        data: w.data,
        info: image.info.clone(),
    };
    (wrap(land), wrap(water))
}

// ---------------------------------------------------------------------------------------------
// Footprint averaging
// ---------------------------------------------------------------------------------------------

/// Gamma-2 linear value of the bilinear interpolation of `win` at fractional pixel position
/// `(row, col)` (cell centres at integers; columns wrap, rows reflect over the poles).
fn bilinear_lin(win: &Win, geo: &Geo, row: f64, col: f64) -> [f64; 3] {
    let (r0, c0) = (row.floor(), col.floor());
    let (fr, fc) = (row - r0, col - c0);
    let h = geo.height as i64;
    let w = geo.width as i64;
    let mut sum = [0.0f64; 3];
    for (dr, wr) in [(0i64, 1.0 - fr), (1, fr)] {
        let (r, flip) = reflect_row(r0 as i64 + dr, h);
        for (dc, wc) in [(0i64, 1.0 - fc), (1, fc)] {
            let c = (c0 as i64 + dc + if flip { w / 2 } else { 0 }).rem_euclid(w);
            let px = win.pixel(r, c);
            let wgt = wr * wc;
            for k in 0..3 {
                sum[k] += wgt * f64::from(to_lin(px[k]));
            }
        }
    }
    sum
}

/// Row index after reflecting over the poles, and whether the column continues half a turn away.
fn reflect_row(raw: i64, h: i64) -> (i64, bool) {
    let (r, flip) = if raw < 0 {
        (-raw - 1, true)
    } else if raw >= h {
        (2 * h - raw - 1, true)
    } else {
        (raw, false)
    };
    (r.clamp(0, h - 1), flip)
}

/// Sub-sample positions of all nodes of a tile: `(row, col)` in fractional pixels, node-major
/// (`j * (T + 1) + i`), `m * m` per node.
struct Footprint {
    m: u32,
    pos: Vec<(f64, f64)>,
}

fn footprint(id: PatchId, intervals: u32, geo: &Geo) -> Footprint {
    let t = intervals;
    let g = (u64::from(t) << id.level()) as f64;
    let spacing = core::f64::consts::FRAC_PI_2 / g;
    let cell = geo.dlat().to_radians();
    let m = ((spacing / cell).ceil().max(1.0) as u32).min(16);
    let mut pos = Vec::with_capacity(((t + 1) * (t + 1) * m * m) as usize);
    for j in 0..=t {
        for i in 0..=t {
            let d = vertex_dir(id, t, i, j);
            let (e1, e2) = tangent_basis(d);
            for b in 0..m {
                let y = ((f64::from(b) + 0.5) / f64::from(m) - 0.5) * spacing;
                for a in 0..m {
                    let x = ((f64::from(a) + 0.5) / f64::from(m) - 0.5) * spacing;
                    let q = d + e1 * x + e2 * y;
                    let q = q / q.length();
                    let (lat, lon) = dir_to_lat_lon(q.x, q.y, q.z);
                    let lon_rel = (lon - geo.extent.west).rem_euclid(360.0);
                    pos.push((
                        (geo.extent.north - lat) / geo.dlat() - 0.5,
                        lon_rel / geo.dlon() - 0.5,
                    ));
                }
            }
        }
    }
    Footprint { m, pos }
}

/// Averages `fp` over `win` into a colour tile.
fn average_tile(fp: &Footprint, win: &Win, geo: &Geo, t: u32) -> Result<ColourTile, DatasetError> {
    let per = (fp.m * fp.m) as usize;
    let n = f64::from(fp.m * fp.m);
    let mut data = Vec::with_capacity(((t + 1) * (t + 1)) as usize);
    for node in fp.pos.chunks(per) {
        let mut acc = [0.0f64; 3];
        for &(row, col) in node {
            let v = bilinear_lin(win, geo, row, col);
            for k in 0..3 {
                acc[k] += v[k];
            }
        }
        data.push([
            from_lin(acc[0] / n),
            from_lin(acc[1] / n),
            from_lin(acc[2] / n),
        ]);
    }
    ColourTile::new(t, data)
}

/// The pixel rectangle `(row0, row1, col0, width)` that bilinear taps of `fp` touch, widened by
/// `margin` pixels; `col0` may be negative (the window wraps). A window that would be as wide as
/// the image, or that continues across a pole, is the full width.
fn window_rect(fp: &Footprint, geo: &Geo, margin: i64) -> (usize, usize, i64, usize) {
    let (h, w) = (geo.height as i64, geo.width as i64);
    let (mut r_lo, mut r_hi) = (i64::MAX, i64::MIN);
    let mut over_pole = false;
    let first_col = fp.pos[0].1;
    let (mut c_lo, mut c_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &(row, col) in &fp.pos {
        for raw in [row.floor() as i64, row.floor() as i64 + 1] {
            let (r, flip) = reflect_row(raw, h);
            over_pole |= flip;
            r_lo = r_lo.min(r);
            r_hi = r_hi.max(r);
        }
        // Unwrap the column relative to the first sample.
        let u =
            first_col + (col - first_col + w as f64 / 2.0).rem_euclid(w as f64) - w as f64 / 2.0;
        c_lo = c_lo.min(u.floor());
        c_hi = c_hi.max(u.floor() + 1.0);
    }
    let rows = (
        (r_lo - margin).max(0) as usize,
        ((r_hi + 1 + margin).min(h)) as usize,
    );
    let span = (c_hi - c_lo) as i64 + 1 + 2 * margin;
    if over_pole || span >= w {
        (rows.0, rows.1, 0, w as usize)
    } else {
        (rows.0, rows.1, c_lo as i64 - margin, span as usize)
    }
}

// ---------------------------------------------------------------------------------------------
// Plain (unclassified) reprojection, kept for tests and synthetic sources
// ---------------------------------------------------------------------------------------------

/// Reprojects a global [`RgbImage`] onto colour tile nodes, without land/water separation.
pub struct RgbTileSource {
    pub image: RgbImage,
    pub intervals: u32,
    win: Win,
}

impl RgbTileSource {
    pub fn new(image: RgbImage, intervals: u32) -> Result<RgbTileSource, BakeError> {
        image.geo().check_global()?;
        let win = image.win();
        Ok(RgbTileSource {
            image,
            intervals,
            win,
        })
    }
}

impl ColourTileSource for RgbTileSource {
    fn finest_tile(&self, id: PatchId) -> Result<ColourTile, DatasetError> {
        let geo = self.image.geo();
        let fp = footprint(id, self.intervals, &geo);
        average_tile(&fp, &self.win, &geo, self.intervals)
    }
}

// ---------------------------------------------------------------------------------------------
// The streaming bake
// ---------------------------------------------------------------------------------------------

/// Land and water colour tiles computed window by window from a [`PixelSource`] and a height
/// pack.
pub struct StreamingColour<'a> {
    pub source: &'a dyn PixelSource,
    pub pack: &'a Path,
    pub intervals: u32,
    readers: Mutex<Vec<Dataset>>,
    /// Nanoseconds summed over workers: footprint, read, mask, images, average (diagnostics).
    pub phase_ns: [std::sync::atomic::AtomicU64; 5],
    /// Finest tiles finished (progress report).
    pub done: std::sync::atomic::AtomicUsize,
}

impl<'a> StreamingColour<'a> {
    pub fn new(
        source: &'a dyn PixelSource,
        pack: &'a Path,
        intervals: u32,
    ) -> Result<Self, BakeError> {
        source.geo().check_global()?;
        Ok(Self {
            source,
            pack,
            intervals,
            readers: Mutex::new(Vec::new()),
            phase_ns: Default::default(),
            done: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    fn with_reader<T>(
        &self,
        f: impl FnOnce(&Dataset) -> Result<T, BakeError>,
    ) -> Result<T, BakeError> {
        let taken = self.readers.lock().unwrap_or_else(|p| p.into_inner()).pop();
        let ds = match taken {
            Some(d) => d,
            None => {
                let mut d = Dataset::open_heights(self.pack)?;
                d.set_cache_bytes(96 * 1024 * 1024);
                d
            }
        };
        let out = f(&ds);
        self.readers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(ds);
        out
    }

    /// Land and water tile of finest tile `id`.
    pub fn tiles(&self, id: PatchId) -> Result<(ColourTile, ColourTile), BakeError> {
        use std::sync::atomic::Ordering::Relaxed;
        use std::time::Instant;
        let lap = |i: usize, t: &mut Instant| {
            self.phase_ns[i].fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
            *t = Instant::now();
        };
        let mut t = Instant::now();
        let geo = self.source.geo();
        let fp = footprint(id, self.intervals, &geo);
        let (r0, r1, c0, w) = window_rect(&fp, &geo, WINDOW_MARGIN);
        lap(0, &mut t);
        let win = read_wrapped(self.source, r0, r1, c0, w)?;
        lap(1, &mut t);
        let mask = self.with_reader(|ds| Ok(window_mask(ds, &geo, &win)))?;
        lap(2, &mut t);
        let (land, water) = land_and_water(&win, &mask);
        lap(3, &mut t);
        let out = (
            average_tile(&fp, &land, &geo, self.intervals)?,
            average_tile(&fp, &water, &geo, self.intervals)?,
        );
        lap(4, &mut t);
        self.done.fetch_add(1, Relaxed);
        Ok(out)
    }
}

impl LayeredColourSource for StreamingColour<'_> {
    fn layers(&self) -> usize {
        2
    }

    fn finest_tiles(&self, id: PatchId) -> Result<Vec<ColourTile>, DatasetError> {
        let (land, water) = self
            .tiles(id)
            .map_err(|e| DatasetError::Source(e.to_string()))?;
        Ok(vec![land, water])
    }
}

/// Options of `bake-colour`.
#[derive(Clone, Debug)]
pub struct ColourBakeOptions {
    /// Existing height pack directory (receives the colour files and `colour-manifest.json`).
    pub pack: PathBuf,
    /// One global GeoTIFF, or the files of a mosaic that tiles the globe.
    pub sources: Vec<PathBuf>,
    pub extent: Option<GridExtent>,
    /// Deepest colour tile level.
    pub finest_level: u8,
    pub workers: usize,
    pub hash_source: bool,
    pub dataset_id: String,
    /// Credit line appended to `ATTRIBUTION.txt` (once).
    pub attribution: String,
}

#[derive(Debug)]
pub struct ColourBakeReport {
    pub tiles: usize,
    pub constant_tiles: usize,
    pub water_constant_tiles: usize,
    pub pack_bytes: u64,
    pub water_pack_bytes: u64,
    pub index_bytes: u64,
    pub pack_sha256: String,
}

/// Bakes the colour layers beside the height pack in `o.pack`; the height files are not modified.
///
/// Land pixels near a coast must not average in water and the reverse (the dark rim of a plain
/// bake): the pack's own heights classify every pixel, and each surface gets an image in which the
/// other surface is replaced by its nearest neighbours. `colour.*` is the land layer,
/// `colour_water.*` the water layer.
pub fn run_bake_colour(o: &ColourBakeOptions) -> Result<ColourBakeReport, BakeError> {
    let index = Index::from_bytes(&std::fs::read(o.pack.join(INDEX_FILE))?)?;
    let intervals = index.header().tile_intervals;
    let mosaic = TiffMosaic::open(&o.sources, o.extent)?;
    let info = mosaic.info();
    let cfg = ColourBuildConfig {
        tile_intervals: intervals,
        finest_level: o.finest_level,
        workers: o.workers,
        height_manifest_hash: index.header().manifest_hash,
    };
    let streaming = StreamingColour::new(&mosaic, &o.pack, intervals)?;
    let total = 6usize << (2 * o.finest_level);
    let finished = std::sync::atomic::AtomicBool::new(false);
    let started = std::time::Instant::now();
    let indexes = std::thread::scope(|scope| {
        scope.spawn(|| {
            use std::sync::atomic::Ordering::Relaxed;
            let mut last = 0usize;
            while !finished.load(Relaxed) {
                for _ in 0..20 {
                    if finished.load(Relaxed) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                let done = streaming.done.load(Relaxed);
                let secs = started.elapsed().as_secs_f64();
                println!(
                    "  {done}/{total} finest colour tiles after {secs:.0} s ({:.1} tiles/s over the last 10 s)",
                    (done - last) as f64 / 10.0
                );
                last = done;
            }
        });
        let r = write_colour_layers(
            &o.pack,
            &[
                (COLOUR_INDEX_FILE, COLOUR_PACK_FILE),
                (COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE),
            ],
            &cfg,
            &streaming,
        );
        finished.store(true, std::sync::atomic::Ordering::Relaxed);
        r
    })?;
    let (land, water) = (&indexes[0], &indexes[1]);
    {
        use std::sync::atomic::Ordering::Relaxed;
        let ns: Vec<f64> = streaming
            .phase_ns
            .iter()
            .map(|a| a.load(Relaxed) as f64 / 1e9)
            .collect();
        println!(
            "worker seconds: footprint {:.0}, read {:.0}, mask {:.0}, land/water images {:.0}, average {:.0}",
            ns[0], ns[1], ns[2], ns[3], ns[4]
        );
    }
    let mut source_lines = Vec::new();
    for p in &o.sources {
        let size = std::fs::metadata(p)?.len();
        let sha = if o.hash_source {
            format!("\"{}\"", sha256_file(p)?)
        } else {
            "null".to_string()
        };
        let name = p
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        source_lines.push(format!(
            "    {{\"file\": \"{}\", \"bytes\": {size}, \"sha256\": {sha}}}",
            name.replace('"', "'")
        ));
    }
    let hash_of = |f: &str| sha256_file(&o.pack.join(f));
    let (land_pack_sha, land_idx_sha) = (hash_of(COLOUR_PACK_FILE)?, hash_of(COLOUR_INDEX_FILE)?);
    let (water_pack_sha, water_idx_sha) = (
        hash_of(COLOUR_WATER_PACK_FILE)?,
        hash_of(COLOUR_WATER_INDEX_FILE)?,
    );
    let manifest = format!(
        "{{\n  \"tool\": \"planetary-bake 2 (colour)\",\n  \"dataset\": \"{}\",\n  \"tile_intervals\": {},\n  \"finest_level\": {},\n  \"colour_space\": \"sRGB bytes; averaged in gamma-2 linear light\",\n  \"layers\": \"colour = image with water pixels replaced by the nearest land colour; colour_water = image with land replaced by the nearest water colour; pixels classified by the height pack (height <= 0 is water); {} dilation passes; streamed window by window\",\n  \"source_info\": \"{}\",\n  \"sources\": [\n{}\n  ],\n  \"tiles\": {},\n  \"colour_pack_bytes\": {},\n  \"colour_pack_sha256\": \"{land_pack_sha}\",\n  \"colour_index_sha256\": \"{land_idx_sha}\",\n  \"colour_water_pack_bytes\": {},\n  \"colour_water_pack_sha256\": \"{water_pack_sha}\",\n  \"colour_water_index_sha256\": \"{water_idx_sha}\"\n}}\n",
        o.dataset_id.replace('"', "'"),
        intervals,
        o.finest_level,
        DILATE_PASSES,
        info.replace('"', "'"),
        source_lines.join(",\n"),
        land.entries().len(),
        land.header().pack_len,
        water.header().pack_len,
    );
    std::fs::write(o.pack.join("colour-manifest.json"), manifest)?;
    let attr_path = o.pack.join("ATTRIBUTION.txt");
    let mut attr = std::fs::read_to_string(&attr_path).unwrap_or_default();
    let line = o.attribution.trim();
    if !line.is_empty() && !attr.contains(line) {
        if !attr.is_empty() && !attr.ends_with('\n') {
            attr.push('\n');
        }
        attr.push_str(line);
        attr.push('\n');
        std::fs::write(&attr_path, attr)?;
    }
    let constant = |i: &planetary_dataset::ColourIndex| {
        i.entries()
            .iter()
            .filter(|e| e.flags & planetary_dataset::colour::FLAG_CONSTANT != 0)
            .count()
    };
    Ok(ColourBakeReport {
        tiles: land.entries().len(),
        constant_tiles: constant(land),
        water_constant_tiles: constant(water),
        pack_bytes: land.header().pack_len,
        water_pack_bytes: water.header().pack_len,
        index_bytes: std::fs::metadata(o.pack.join(COLOUR_INDEX_FILE))?.len(),
        pack_sha256: land_pack_sha,
    })
}

/// Times `n` finest tiles per thread, spread evenly over the globe, on `threads` threads (the
/// `--time-tiles` diagnostic): no file is written. Returns the per-phase seconds per tile.
pub fn time_tiles(o: &ColourBakeOptions, n: usize, threads: usize) -> Result<String, BakeError> {
    use std::sync::atomic::Ordering::Relaxed;
    let index = Index::from_bytes(&std::fs::read(o.pack.join(INDEX_FILE))?)?;
    let mosaic = TiffMosaic::open(&o.sources, o.extent)?;
    let streaming = StreamingColour::new(&mosaic, &o.pack, index.header().tile_intervals)?;
    let ids: Vec<PatchId> = PatchId::level_iter(o.finest_level).collect();
    let start = std::time::Instant::now();
    let total = n * threads.max(1);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut last = 0usize;
            loop {
                std::thread::sleep(std::time::Duration::from_secs(10));
                let done = streaming.done.load(Relaxed);
                if done >= total {
                    return;
                }
                eprintln!(
                    "  {done}/{total} after {:.0} s ({:.1} tiles/s)",
                    start.elapsed().as_secs_f64(),
                    (done - last) as f64 / 10.0
                );
                last = done;
            }
        });
        for th in 0..threads.max(1) {
            let (streaming, ids) = (&streaming, &ids);
            scope.spawn(move || {
                for k in 0..n {
                    let at = (k * threads.max(1) + th) * ids.len() / total;
                    let _ = streaming.tiles(ids[at]);
                }
            });
        }
    });
    let wall = start.elapsed().as_secs_f64();
    let per = |i: usize| streaming.phase_ns[i].load(Relaxed) as f64 / 1e9 / total as f64;
    Ok(format!(
        "{total} tiles on {threads} thread(s): {:.3} s wall per tile ({:.1} tiles/s); per tile summed over threads: footprint {:.3}, read {:.3}, mask {:.3}, land/water images {:.3}, average {:.3}; {} tiles in total",
        wall / total as f64,
        total as f64 / wall,
        per(0),
        per(1),
        per(2),
        per(3),
        per(4),
        ids.len()
    ))
}
