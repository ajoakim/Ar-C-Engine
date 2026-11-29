//! Geographic raster sources (GeoTIFF, raw grids), the mosaic that joins them and windowed reads.
//!
//! All sources are int16 metres; the value [`NODATA`] marks missing cells. A source is a grid of
//! square-ish cells with a pixel-is-area extent in degrees (`west`, `south`, `east`, `north` are
//! the outer edges of the outer cells). Sources are read by rows (strips or tiles are decoded
//! only where needed), never as a whole file.

use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use tiff::decoder::{ChunkType, Decoder, DecodingResult};
use tiff::tags::Tag;

use crate::error::BakeError;

/// Missing-data marker in int16 grids.
pub const NODATA: i16 = i16::MIN;

/// Outer edges of a grid, degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridExtent {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

impl GridExtent {
    /// Parses `west,south,east,north`.
    pub fn parse(s: &str) -> Result<GridExtent, BakeError> {
        let v: Vec<f64> = s
            .split(',')
            .map(|p| p.trim().parse::<f64>())
            .collect::<Result<_, _>>()
            .map_err(|_| {
                BakeError::Config(format!("bad extent `{s}` (want west,south,east,north)"))
            })?;
        if v.len() != 4 || v[0] >= v[2] || v[1] >= v[3] {
            return Err(BakeError::Config(format!(
                "bad extent `{s}` (want west,south,east,north with west < east and south < north)"
            )));
        }
        Ok(GridExtent {
            west: v[0],
            south: v[1],
            east: v[2],
            north: v[3],
        })
    }
}

/// A row-addressable int16 grid.
pub trait RowSource: Send + Sync {
    fn label(&self) -> String;
    fn width(&self) -> usize;
    fn height(&self) -> usize;
    fn extent(&self) -> GridExtent;
    /// Rows `r0..r1`, full width, row-major, [`NODATA`] for missing cells.
    fn read_rows(&self, r0: usize, r1: usize) -> Result<Vec<i16>, BakeError>;
}

fn clamp_i16(v: f64) -> i16 {
    if !v.is_finite() {
        NODATA
    } else {
        v.round().clamp(-32767.0, 32767.0) as i16
    }
}

fn decode_to_i16(res: DecodingResult, nodata: Option<f64>) -> Result<Vec<i16>, BakeError> {
    let is_nd = |v: f64| nodata.is_some_and(|n| v == n);
    let conv = |v: f64| if is_nd(v) { NODATA } else { clamp_i16(v) };
    Ok(match res {
        DecodingResult::I16(v) => v
            .into_iter()
            .map(|x| if is_nd(f64::from(x)) { NODATA } else { x })
            .collect(),
        DecodingResult::U16(v) => v.into_iter().map(|x| conv(f64::from(x))).collect(),
        DecodingResult::I32(v) => v.into_iter().map(|x| conv(f64::from(x))).collect(),
        DecodingResult::U8(v) => v.into_iter().map(|x| conv(f64::from(x))).collect(),
        DecodingResult::F32(v) => v.into_iter().map(|x| conv(f64::from(x))).collect(),
        DecodingResult::F64(v) => v.into_iter().map(conv).collect(),
        _ => return Err(BakeError::Tiff("unsupported sample type".into())),
    })
}

/// A GeoTIFF with one single-channel image, read by strips or tiles.
pub struct TiffSource {
    path: PathBuf,
    width: usize,
    height: usize,
    extent: GridExtent,
    nodata: Option<f64>,
    pub info: String,
}

fn geo_raster_is_point(keys: &[u16]) -> bool {
    // Header of 4 shorts, then 4 shorts per key: id, location, count, value. Key 1025 = RasterType.
    keys.as_chunks::<4>()
        .0
        .iter()
        .skip(1)
        .any(|k| k[0] == 1025 && k[3] == 2)
}

fn geo_is_projected(keys: &[u16]) -> bool {
    // Key 1024 = ModelType: 1 projected, 2 geographic.
    keys.as_chunks::<4>()
        .0
        .iter()
        .skip(1)
        .any(|k| k[0] == 1024 && k[3] == 1)
}

impl TiffSource {
    /// Opens `path`. `extent_override` replaces the georeferencing tags (for files without them).
    pub fn open(path: &Path, extent_override: Option<GridExtent>) -> Result<TiffSource, BakeError> {
        let mut dec = Decoder::new(BufReader::new(std::fs::File::open(path)?))?;
        let (w, h) = dec.dimensions()?;
        let ct = dec.colortype()?;
        let samples = format!("{ct:?}");
        if !(samples.starts_with("Gray") && !samples.contains("Alpha")) {
            return Err(BakeError::Tiff(format!(
                "{}: expected a single-channel grayscale image, found {samples}",
                path.display()
            )));
        }
        let (width, height) = (w as usize, h as usize);
        let nodata = dec
            .get_tag_ascii_string(Tag::GdalNodata)
            .ok()
            .and_then(|s| s.trim_matches(char::from(0)).trim().parse::<f64>().ok());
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
            let keys = dec.get_tag_u16_vec(Tag::Unknown(34735)).unwrap_or_default();
            if geo_is_projected(&keys) {
                return Err(BakeError::Tiff(format!(
                    "{}: projected coordinate system, only geographic lat/lon grids are supported",
                    path.display()
                )));
            }
            let half = if geo_raster_is_point(&keys) { 0.5 } else { 0.0 };
            let (sx, sy) = (scale[0], scale[1]);
            let west = tie[3] - (tie[0] + half) * sx;
            let north = tie[4] + (tie[1] + half) * sy;
            GridExtent {
                west,
                south: north - height as f64 * sy,
                east: west + width as f64 * sx,
                north,
            }
        };
        let chunks = match dec.get_chunk_type() {
            ChunkType::Strip => "strips",
            ChunkType::Tile => "tiles",
        };
        let (cw, ch) = dec.chunk_dimensions();
        let info = format!(
            "{width} x {height} {samples}, {chunks} of {cw} x {ch}, extent W{} S{} E{} N{}, nodata {nodata:?}",
            extent.west, extent.south, extent.east, extent.north
        );
        Ok(TiffSource {
            path: path.to_path_buf(),
            width,
            height,
            extent,
            nodata,
            info,
        })
    }
}

impl RowSource for TiffSource {
    fn label(&self) -> String {
        self.path.display().to_string()
    }

    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    fn extent(&self) -> GridExtent {
        self.extent
    }

    fn read_rows(&self, r0: usize, r1: usize) -> Result<Vec<i16>, BakeError> {
        let mut dec = Decoder::new(BufReader::new(std::fs::File::open(&self.path)?))?;
        let (cw, ch) = dec.chunk_dimensions();
        let (cw, ch) = (cw as usize, ch as usize);
        let rows = r1 - r0;
        let mut out = vec![NODATA; rows * self.width];
        let (first, last, across) = match dec.get_chunk_type() {
            ChunkType::Strip => (r0 / ch, (r1 - 1) / ch, 1usize),
            ChunkType::Tile => (0, 0, self.width.div_ceil(cw)),
        };
        let chunk_indices: Vec<usize> = match dec.get_chunk_type() {
            ChunkType::Strip => (first..=last).collect(),
            ChunkType::Tile => {
                let (tr0, tr1) = (r0 / ch, (r1 - 1) / ch);
                (tr0..=tr1)
                    .flat_map(|tr| (0..across).map(move |tc| tr * across + tc))
                    .collect()
            }
        };
        for ci in chunk_indices {
            let (dw, dh) = dec.chunk_data_dimensions(ci as u32);
            let (dw, dh) = (dw as usize, dh as usize);
            let data = decode_to_i16(dec.read_chunk(ci as u32)?, self.nodata)?;
            let (cx0, cy0) = match dec.get_chunk_type() {
                ChunkType::Strip => (0, ci * ch),
                ChunkType::Tile => ((ci % across) * cw, (ci / across) * ch),
            };
            // Chunk data may be stored with padded width for tiles.
            let stride = if data.len() == dw * dh { dw } else { cw };
            for ry in 0..dh {
                let gy = cy0 + ry;
                if gy < r0 || gy >= r1 {
                    continue;
                }
                let src = &data[ry * stride..ry * stride + dw];
                let dst = (gy - r0) * self.width + cx0;
                out[dst..dst + dw].copy_from_slice(src);
            }
        }
        Ok(out)
    }
}

/// Raw little-endian grid (no header), north row first.
pub struct RawSource {
    path: PathBuf,
    width: usize,
    height: usize,
    extent: GridExtent,
    float32: bool,
    nodata: Option<f64>,
}

impl RawSource {
    pub fn open(
        path: &Path,
        width: usize,
        height: usize,
        extent: GridExtent,
        float32: bool,
        nodata: Option<f64>,
    ) -> Result<RawSource, BakeError> {
        let need = (width * height * if float32 { 4 } else { 2 }) as u64;
        let have = std::fs::metadata(path)?.len();
        if have != need {
            return Err(BakeError::Config(format!(
                "{}: {have} bytes, but {width} x {height} {} needs {need}",
                path.display(),
                if float32 { "f32" } else { "i16" }
            )));
        }
        Ok(RawSource {
            path: path.to_path_buf(),
            width,
            height,
            extent,
            float32,
            nodata,
        })
    }
}

impl RowSource for RawSource {
    fn label(&self) -> String {
        self.path.display().to_string()
    }

    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    fn extent(&self) -> GridExtent {
        self.extent
    }

    fn read_rows(&self, r0: usize, r1: usize) -> Result<Vec<i16>, BakeError> {
        let bytes_per = if self.float32 { 4 } else { 2 };
        let mut f = std::fs::File::open(&self.path)?;
        f.seek(SeekFrom::Start((r0 * self.width * bytes_per) as u64))?;
        let mut buf = vec![0u8; (r1 - r0) * self.width * bytes_per];
        f.read_exact(&mut buf)?;
        let is_nd = |v: f64| self.nodata.is_some_and(|n| v == n);
        Ok(if self.float32 {
            buf.as_chunks::<4>()
                .0
                .iter()
                .map(|c| {
                    let v = f64::from(f32::from_le_bytes(*c));
                    if is_nd(v) { NODATA } else { clamp_i16(v) }
                })
                .collect()
        } else {
            buf.as_chunks::<2>()
                .0
                .iter()
                .map(|c| {
                    let v = i16::from_le_bytes(*c);
                    if is_nd(f64::from(v)) { NODATA } else { v }
                })
                .collect()
        })
    }
}

/// Rectangular piece of the mosaic held in memory.
pub struct Window {
    pub row0: usize,
    pub col0: usize,
    pub width: usize,
    pub height: usize,
    data: Vec<i16>,
}

impl Window {
    /// Cell at mosaic coordinates; [`NODATA`] outside the window.
    pub fn get(&self, row: i64, col: i64) -> i16 {
        let (r, c) = (row - self.row0 as i64, col - self.col0 as i64);
        if r < 0 || c < 0 || r >= self.height as i64 || c >= self.width as i64 {
            NODATA
        } else {
            self.data[r as usize * self.width + c as usize]
        }
    }
}

/// Several sources on one common grid (same cell size, cells aligned).
pub struct Mosaic {
    sources: Vec<Box<dyn RowSource>>,
    offsets: Vec<(usize, usize)>,
    pub width: usize,
    pub height: usize,
    pub west: f64,
    pub north: f64,
    pub dlon: f64,
    pub dlat: f64,
    /// True when the columns cover all 360 degrees (longitude wraps).
    pub wraps: bool,
}

impl Mosaic {
    pub fn new(sources: Vec<Box<dyn RowSource>>) -> Result<Mosaic, BakeError> {
        let first = sources
            .first()
            .ok_or_else(|| BakeError::Config("no source rasters given".into()))?;
        let e0 = first.extent();
        let dlon = (e0.east - e0.west) / first.width() as f64;
        let dlat = (e0.north - e0.south) / first.height() as f64;
        let mut west = f64::MAX;
        let mut east = f64::MIN;
        let mut north = f64::MIN;
        let mut south = f64::MAX;
        for s in &sources {
            let e = s.extent();
            let (sx, sy) = (
                (e.east - e.west) / s.width() as f64,
                (e.north - e.south) / s.height() as f64,
            );
            if (sx - dlon).abs() > dlon * 1e-6 || (sy - dlat).abs() > dlat * 1e-6 {
                return Err(BakeError::Config(format!(
                    "{}: cell size differs from the first source",
                    s.label()
                )));
            }
            west = west.min(e.west);
            east = east.max(e.east);
            north = north.max(e.north);
            south = south.min(e.south);
        }
        let mut offsets = Vec::new();
        for s in &sources {
            let e = s.extent();
            let (cf, rf) = ((e.west - west) / dlon, (north - e.north) / dlat);
            if (cf - cf.round()).abs() > 1e-3 || (rf - rf.round()).abs() > 1e-3 {
                return Err(BakeError::Config(format!(
                    "{}: cells are not aligned with the other sources",
                    s.label()
                )));
            }
            offsets.push((cf.round() as usize, rf.round() as usize));
        }
        let width = ((east - west) / dlon).round() as usize;
        let height = ((north - south) / dlat).round() as usize;
        Ok(Mosaic {
            sources,
            offsets,
            width,
            height,
            west,
            north,
            dlon,
            dlat,
            wraps: (width as f64 * dlon - 360.0).abs() < dlon * 0.01,
        })
    }

    /// Reads rows `r0..r1`, columns `c0..c1` (mosaic coordinates).
    pub fn read_window(
        &self,
        r0: usize,
        r1: usize,
        c0: usize,
        c1: usize,
    ) -> Result<Window, BakeError> {
        let (r1, c1) = (r1.min(self.height), c1.min(self.width));
        let (w, h) = (c1.saturating_sub(c0), r1.saturating_sub(r0));
        let mut data = vec![NODATA; w * h];
        for (s, &(sc, sr)) in self.sources.iter().zip(&self.offsets) {
            let (a, b) = (r0.max(sr), r1.min(sr + s.height()));
            let (ca, cb) = (c0.max(sc), c1.min(sc + s.width()));
            if a >= b || ca >= cb {
                continue;
            }
            let rows = s.read_rows(a - sr, b - sr)?;
            for r in a..b {
                let src = &rows[(r - a) * s.width() + (ca - sc)..(r - a) * s.width() + (cb - sc)];
                let dst = (r - r0) * w + (ca - c0);
                data[dst..dst + src.len()].copy_from_slice(src);
            }
        }
        Ok(Window {
            row0: r0,
            col0: c0,
            width: w,
            height: h,
            data,
        })
    }

    pub fn labels(&self) -> Vec<String> {
        self.sources.iter().map(|s| s.label()).collect()
    }
}
