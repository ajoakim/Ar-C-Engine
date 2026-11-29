//! The `bake-colour` command: a global RGB8 image -> colour sidecar of an existing pack.
//!
//! The image is read whole (a 21600 x 10800 image is 700 MB of RGB) and reprojected onto the cube
//! tile nodes exactly like the heights (see [`crate::reproject`]): each node value is the average
//! over the node's footprint, a square of side equal to the nominal node spacing in the tangent
//! plane at the node direction, sampled on an `m x m` grid with bilinear interpolation between
//! pixel centres, averaged in gamma-2 linear light (`lin = c * c`, see
//! `planetary_dataset::colour`) and re-encoded to an sRGB byte. The footprint depends only on the
//! node direction and level, so shared nodes agree bit for bit on both sides, and the polar caps
//! need no special case.

use std::path::{Path, PathBuf};

use engine_sdk::DVec3;
use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::colour::{
    COLOUR_INDEX_FILE, COLOUR_PACK_FILE, COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE,
    ColourBuildConfig, ColourTile, ColourTileSource, from_lin, to_lin, write_colour_files,
};
use planetary_dataset::{Dataset, DatasetError, HeightProvider, INDEX_FILE, Index};
use tiff::decoder::{ChunkType, Decoder, DecodingResult};
use tiff::tags::Tag;

use crate::error::BakeError;
use crate::hash::sha256_file;
use crate::raster::GridExtent;
use crate::reproject::{dir_to_lat_lon, lat_lon_to_dir, tangent_basis};

/// A global equirectangular RGB8 image held in memory.
pub struct RgbImage {
    pub width: usize,
    pub height: usize,
    pub extent: GridExtent,
    /// Row-major, north row first, 3 bytes per pixel.
    data: Vec<u8>,
    pub info: String,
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

    /// Reads an 8-bit RGB GeoTIFF (strips or tiles, deflate or LZW) whole.
    pub fn open(path: &Path, extent_override: Option<GridExtent>) -> Result<RgbImage, BakeError> {
        let mut dec = Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?))?;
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
        let (cw, ch) = dec.chunk_dimensions();
        let (cw, ch) = (cw as usize, ch as usize);
        let tiled = matches!(dec.get_chunk_type(), ChunkType::Tile);
        let across = width.div_ceil(cw);
        let chunks = if tiled {
            across * height.div_ceil(ch)
        } else {
            height.div_ceil(ch)
        };
        let mut data = vec![0u8; width * height * 3];
        for ci in 0..chunks {
            let (dw, dh) = dec.chunk_data_dimensions(ci as u32);
            let (dw, dh) = (dw as usize, dh as usize);
            let DecodingResult::U8(buf) = dec.read_chunk(ci as u32)? else {
                return Err(BakeError::Tiff("expected 8-bit samples".into()));
            };
            let (cx0, cy0) = if tiled {
                ((ci % across) * cw, (ci / across) * ch)
            } else {
                (0, ci * ch)
            };
            let stride = if buf.len() == dw * dh * 3 { dw } else { cw };
            for ry in 0..dh {
                let src = &buf[ry * stride * 3..ry * stride * 3 + dw * 3];
                let dst = ((cy0 + ry) * width + cx0) * 3;
                data[dst..dst + dw * 3].copy_from_slice(src);
            }
        }
        let info = format!(
            "{width} x {height} RGB8, extent W{} S{} E{} N{}",
            extent.west, extent.south, extent.east, extent.north
        );
        Ok(RgbImage {
            width,
            height,
            extent,
            data,
            info,
        })
    }

    fn dlon(&self) -> f64 {
        (self.extent.east - self.extent.west) / self.width as f64
    }

    fn dlat(&self) -> f64 {
        (self.extent.north - self.extent.south) / self.height as f64
    }

    fn pixel(&self, row: i64, col: i64) -> [u8; 3] {
        let i = (row as usize * self.width + col as usize) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }
}

/// Colour written into pixels that have no pixel of the wanted surface within the dilation radius
/// (the deep-ocean fill of the Blue Marble base map).
const FILL: [u8; 3] = [2, 5, 20];

/// Pixels the nearest-surface colour is spread (each pass moves it one pixel, 8-connected).
const DILATE_PASSES: usize = 8;

/// Water mask of `image`: 1 where the height pack says the pixel centre is water (height at or
/// below sea level, the runtime's rule), 0 on land. Each worker opens its own reader.
pub fn water_mask(image: &RgbImage, pack: &Path, workers: usize) -> Result<Vec<u8>, BakeError> {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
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
                        let lat = image.extent.north - ((row0 + r) as f64 + 0.5) * image.dlat();
                        for (c, m) in row.iter_mut().enumerate() {
                            let lon = image.extent.west + (c as f64 + 0.5) * image.dlon();
                            let (x, y, z) = lat_lon_to_dir(lat, lon);
                            let hgt = ds.height_at_dir(DVec3::new(x, y, z), k).unwrap_or(0.0);
                            *m = u8::from(hgt <= 0.0);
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

/// Colour of inland water that the base map renders almost black (all channels at or below
/// [`DARK_LAKE_MAX`]): a dark teal, so lakes read as water and not as holes.
const LAKE: [u8; 3] = [22, 50, 70];
const DARK_LAKE_MAX: u8 = 14;

/// Replaces almost-black pixels of the land surface (lakes, which the heights call land) by
/// [`LAKE`].
fn remap_dark_land(image: &mut RgbImage, mask: &[u8]) {
    for (i, m) in mask.iter().enumerate() {
        let px = &mut image.data[i * 3..i * 3 + 3];
        if *m == 0 && px.iter().all(|c| *c <= DARK_LAKE_MAX) {
            px.copy_from_slice(&LAKE);
        }
    }
}

/// Water pixels the base map paints in a neutral grey (ice, cloud or mosaic-edge remnants such as
/// the grey streak along the dateline column north of 80 degrees) are not water colours: they
/// become [`FILL`]. Returns how many pixels changed and how many of them lie in the outermost
/// 16 columns of the image.
fn clean_grey_water(image: &mut RgbImage, mask: &[u8]) -> (usize, usize) {
    let (w, mut changed, mut at_edge) = (image.width, 0usize, 0usize);
    for (i, m) in mask.iter().enumerate() {
        let px = &mut image.data[i * 3..i * 3 + 3];
        let (lo, hi) = (
            *px.iter().min().unwrap_or(&0),
            *px.iter().max().unwrap_or(&0),
        );
        if *m == 1 && hi >= 30 && hi - lo <= 30 {
            px.copy_from_slice(&FILL);
            changed += 1;
            let c = i % w;
            if c < 16 || c >= w - 16 {
                at_edge += 1;
            }
        }
    }
    (changed, at_edge)
}

/// The image with every pixel of the unwanted surface (`mask == unwanted`) replaced by the mean of
/// the wanted pixels around it, spread up to [`DILATE_PASSES`] pixels; pixels still without a
/// wanted neighbour become [`FILL`]. The wanted pixels that touch the unwanted surface (coast
/// pixels, which blend the two in the source) are dropped first and refilled from the inside; a
/// wanted pixel with no interior neighbour (a tiny island) keeps its own colour. Longitude wraps;
/// rows clamp at the poles.
fn dilated(image: &RgbImage, mask: &[u8], unwanted: u8, workers: usize) -> RgbImage {
    let (w, h) = (image.width, image.height);
    let mut rgb = image.data.clone();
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
                    let cc = (c as i64 + dc).rem_euclid(w as i64) as usize;
                    wanted[rr * w + cc] == 0
                })
            });
            u8::from(!touches)
        })
        .collect();
    for _ in 0..DILATE_PASSES {
        let (src_rgb, src_valid) = (rgb.clone(), valid.clone());
        let rows_per = h.div_ceil(workers.max(1));
        std::thread::scope(|scope| {
            let rgb_chunks = rgb.chunks_mut(rows_per * w * 3);
            let valid_chunks = valid.chunks_mut(rows_per * w);
            for (b, (rc, vc)) in rgb_chunks.zip(valid_chunks).enumerate() {
                let (src_rgb, src_valid) = (&src_rgb, &src_valid);
                scope.spawn(move || {
                    let row0 = b * rows_per;
                    for (r, (rrow, vrow)) in rc.chunks_mut(w * 3).zip(vc.chunks_mut(w)).enumerate()
                    {
                        let gr = row0 + r;
                        for c in 0..w {
                            if vrow[c] != 0 {
                                continue;
                            }
                            let (mut n, mut sum) = (0u32, [0u32; 3]);
                            for dr in [-1i64, 0, 1] {
                                let rr = (gr as i64 + dr).clamp(0, h as i64 - 1) as usize;
                                for dc in [-1i64, 0, 1] {
                                    let cc = (c as i64 + dc).rem_euclid(w as i64) as usize;
                                    let i = rr * w + cc;
                                    if src_valid[i] != 0 {
                                        n += 1;
                                        for k in 0..3 {
                                            sum[k] += u32::from(src_rgb[i * 3 + k]);
                                        }
                                    }
                                }
                            }
                            if n > 0 {
                                for k in 0..3 {
                                    rrow[c * 3 + k] =
                                        (sum[k] + n / 2).checked_div(n).unwrap_or(0) as u8;
                                }
                                vrow[c] = 1;
                            }
                        }
                    }
                });
            }
        });
    }
    for (i, v) in valid.iter().enumerate() {
        if *v == 0 {
            if wanted[i] != 0 {
                rgb[i * 3..i * 3 + 3].copy_from_slice(&image.data[i * 3..i * 3 + 3]);
            } else {
                rgb[i * 3..i * 3 + 3].copy_from_slice(&FILL);
            }
        }
    }
    RgbImage {
        width: w,
        height: h,
        extent: image.extent,
        data: rgb,
        info: image.info.clone(),
    }
}

/// Reprojects a global [`RgbImage`] onto colour tile nodes.
pub struct RgbTileSource {
    pub image: RgbImage,
    pub intervals: u32,
}

impl RgbTileSource {
    pub fn new(image: RgbImage, intervals: u32) -> Result<RgbTileSource, BakeError> {
        let span = image.extent.east - image.extent.west;
        let lat_span = image.extent.north - image.extent.south;
        if (span - 360.0).abs() > image.dlon() * 0.01
            || (lat_span - 180.0).abs() > image.dlat() * 0.01
        {
            return Err(BakeError::Config(format!(
                "the colour image must cover the whole globe (it spans {span} x {lat_span} degrees)"
            )));
        }
        Ok(RgbTileSource { image, intervals })
    }

    fn spacing(&self, level: u8) -> f64 {
        let g = (u64::from(self.intervals) << level) as f64;
        core::f64::consts::FRAC_PI_2 / g
    }

    /// Gamma-2 linear value of the bilinear interpolation at direction `p`.
    fn bilinear_lin(&self, p: DVec3) -> [f64; 3] {
        let im = &self.image;
        let (lat, lon) = dir_to_lat_lon(p.x, p.y, p.z);
        let row = (im.extent.north - lat) / im.dlat() - 0.5;
        let col = (lon - im.extent.west).rem_euclid(360.0) / im.dlon() - 0.5;
        let (r0, c0) = (row.floor(), col.floor());
        let (fr, fc) = (row - r0, col - c0);
        let h = im.height as i64;
        let w = im.width as i64;
        let mut sum = [0.0f64; 3];
        for (dr, wr) in [(0i64, 1.0 - fr), (1, fr)] {
            // Beyond a pole the global grid continues on the opposite meridian.
            let raw = r0 as i64 + dr;
            let (r, flip) = if raw < 0 {
                (-raw - 1, true)
            } else if raw >= h {
                (2 * h - raw - 1, true)
            } else {
                (raw, false)
            };
            let r = r.clamp(0, h - 1);
            for (dc, wc) in [(0i64, 1.0 - fc), (1, fc)] {
                let c = (c0 as i64 + dc + if flip { w / 2 } else { 0 }).rem_euclid(w);
                let px = im.pixel(r, c);
                let wgt = wr * wc;
                for k in 0..3 {
                    sum[k] += wgt * f64::from(to_lin(px[k]));
                }
            }
        }
        sum
    }
}

impl ColourTileSource for RgbTileSource {
    fn finest_tile(&self, id: PatchId) -> Result<ColourTile, DatasetError> {
        let t = self.intervals;
        let spacing = self.spacing(id.level());
        let cell = self.image.dlat().to_radians();
        let m = ((spacing / cell).ceil().max(1.0) as u32).min(16);
        let mut data = Vec::with_capacity(((t + 1) * (t + 1)) as usize);
        for j in 0..=t {
            for i in 0..=t {
                let d = vertex_dir(id, t, i, j);
                let (e1, e2) = tangent_basis(d);
                let mut acc = [0.0f64; 3];
                for b in 0..m {
                    let y = ((f64::from(b) + 0.5) / f64::from(m) - 0.5) * spacing;
                    for a in 0..m {
                        let x = ((f64::from(a) + 0.5) / f64::from(m) - 0.5) * spacing;
                        let q = d + e1 * x + e2 * y;
                        let v = self.bilinear_lin(q / q.length());
                        for k in 0..3 {
                            acc[k] += v[k];
                        }
                    }
                }
                let n = f64::from(m * m);
                data.push([
                    from_lin(acc[0] / n),
                    from_lin(acc[1] / n),
                    from_lin(acc[2] / n),
                ]);
            }
        }
        ColourTile::new(t, data)
    }
}

/// Options of `bake-colour`.
#[derive(Clone, Debug)]
pub struct ColourBakeOptions {
    /// Existing height pack directory (receives the colour files and `colour-manifest.json`).
    pub pack: PathBuf,
    pub source: PathBuf,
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
    let image = RgbImage::open(&o.source, o.extent)?;
    let info = image.info.clone();
    let cfg = ColourBuildConfig {
        tile_intervals: intervals,
        finest_level: o.finest_level,
        workers: o.workers,
        height_manifest_hash: index.header().manifest_hash,
    };
    let mask = water_mask(&image, &o.pack, o.workers)?;
    let mut remapped = RgbImage {
        width: image.width,
        height: image.height,
        extent: image.extent,
        data: image.data.clone(),
        info: image.info.clone(),
    };
    remap_dark_land(&mut remapped, &mask);
    let land_image = dilated(&remapped, &mask, 1, o.workers);
    drop(remapped);
    let mut cleaned = RgbImage {
        width: image.width,
        height: image.height,
        extent: image.extent,
        data: image.data.clone(),
        info: image.info.clone(),
    };
    let (grey, grey_edge) = clean_grey_water(&mut cleaned, &mask);
    println!(
        "{grey} grey water pixels reset to the deep fill ({grey_edge} in the outermost 16 columns)"
    );
    let water_image = dilated(&cleaned, &mask, 0, o.workers);
    drop(cleaned);
    drop(image);
    let land = write_colour_files(
        &o.pack,
        COLOUR_INDEX_FILE,
        COLOUR_PACK_FILE,
        &cfg,
        &RgbTileSource::new(land_image, intervals)?,
    )?;
    let water = write_colour_files(
        &o.pack,
        COLOUR_WATER_INDEX_FILE,
        COLOUR_WATER_PACK_FILE,
        &cfg,
        &RgbTileSource::new(water_image, intervals)?,
    )?;
    let size = std::fs::metadata(&o.source)?.len();
    let src_sha = if o.hash_source {
        format!("\"{}\"", sha256_file(&o.source)?)
    } else {
        "null".to_string()
    };
    let name = o
        .source
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let hash_of = |f: &str| sha256_file(&o.pack.join(f));
    let (land_pack_sha, land_idx_sha) = (hash_of(COLOUR_PACK_FILE)?, hash_of(COLOUR_INDEX_FILE)?);
    let (water_pack_sha, water_idx_sha) = (
        hash_of(COLOUR_WATER_PACK_FILE)?,
        hash_of(COLOUR_WATER_INDEX_FILE)?,
    );
    let manifest = format!(
        "{{\n  \"tool\": \"planetary-bake 1 (colour)\",\n  \"dataset\": \"{}\",\n  \"tile_intervals\": {},\n  \"finest_level\": {},\n  \"colour_space\": \"sRGB bytes; averaged in gamma-2 linear light\",\n  \"layers\": \"colour = image with water pixels replaced by the nearest land colour; colour_water = image with land replaced by the nearest water colour; pixels classified by the height pack (height <= 0 is water); {} dilation passes\",\n  \"source\": {{\"file\": \"{}\", \"bytes\": {size}, \"sha256\": {src_sha}, \"info\": \"{}\"}},\n  \"tiles\": {},\n  \"colour_pack_bytes\": {},\n  \"colour_pack_sha256\": \"{land_pack_sha}\",\n  \"colour_index_sha256\": \"{land_idx_sha}\",\n  \"colour_water_pack_bytes\": {},\n  \"colour_water_pack_sha256\": \"{water_pack_sha}\",\n  \"colour_water_index_sha256\": \"{water_idx_sha}\"\n}}\n",
        o.dataset_id.replace('"', "'"),
        intervals,
        o.finest_level,
        DILATE_PASSES,
        name.replace('"', "'"),
        info.replace('"', "'"),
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
        constant_tiles: constant(&land),
        water_constant_tiles: constant(&water),
        pack_bytes: land.header().pack_len,
        water_pack_bytes: water.header().pack_len,
        index_bytes: std::fs::metadata(o.pack.join(COLOUR_INDEX_FILE))?.len(),
        pack_sha256: land_pack_sha,
    })
}
