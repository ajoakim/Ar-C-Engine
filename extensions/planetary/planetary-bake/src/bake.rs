//! The `bake` command: sources -> mosaic -> reprojected finest level -> pyramid on disk.

use std::path::{Path, PathBuf};

use planetary_dataset::{BuildConfig, write_pyramid_dir};

use crate::error::BakeError;
use crate::hash::{sha256_file, sha256_hex, sha256_raw};
use crate::raster::{GridExtent, Mosaic, RawSource, RowSource, TiffSource};
use crate::reproject::RasterTileSource;

/// Mean Earth radius of the engine planet (ADR-0021 decision 2).
pub const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// One input raster.
#[derive(Clone, Debug)]
pub enum SourceSpec {
    Tiff {
        path: PathBuf,
        extent: Option<GridExtent>,
    },
    Raw {
        path: PathBuf,
        width: usize,
        height: usize,
        extent: GridExtent,
        float32: bool,
        nodata: Option<f64>,
    },
}

#[derive(Clone, Debug)]
pub struct BakeOptions {
    pub out: PathBuf,
    pub sources: Vec<SourceSpec>,
    pub finest_level: u8,
    pub tile_intervals: u32,
    pub workers: usize,
    pub fill_missing: Option<i16>,
    /// Hash every source file into the manifest (slow for multi-GB inputs).
    pub hash_sources: bool,
    pub attribution: String,
    /// Free-form dataset id recorded in the manifest.
    pub dataset_id: String,
}

#[derive(Debug)]
pub struct BakeReport {
    pub tiles: usize,
    pub pack_bytes: u64,
    pub index_bytes: u64,
    pub pack_sha256: String,
}

fn open_sources(specs: &[SourceSpec]) -> Result<Vec<Box<dyn RowSource>>, BakeError> {
    let mut v: Vec<Box<dyn RowSource>> = Vec::new();
    for s in specs {
        match s {
            SourceSpec::Tiff { path, extent } => v.push(Box::new(TiffSource::open(path, *extent)?)),
            SourceSpec::Raw {
                path,
                width,
                height,
                extent,
                float32,
                nodata,
            } => v.push(Box::new(RawSource::open(
                path, *width, *height, *extent, *float32, *nodata,
            )?)),
        }
    }
    Ok(v)
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// Runs a bake and writes `index.bin`, `tiles.pack`, `manifest.json` and `ATTRIBUTION.txt`.
pub fn run_bake(o: &BakeOptions) -> Result<BakeReport, BakeError> {
    let mosaic = Mosaic::new(open_sources(&o.sources)?)?;
    let labels = mosaic.labels();
    // Manifest inputs: everything that determines the output, hashed into the index header.
    let mut inputs = format!(
        "planetary-bake 1\ndataset={}\ntile_intervals={}\nfinest_level={}\nradius_m={}\nfill={:?}\nmosaic={}x{} west={} north={} dlon={} dlat={}\n",
        o.dataset_id,
        o.tile_intervals,
        o.finest_level,
        EARTH_RADIUS_M,
        o.fill_missing,
        mosaic.width,
        mosaic.height,
        mosaic.west,
        mosaic.north,
        mosaic.dlon,
        mosaic.dlat
    );
    let mut source_lines = Vec::new();
    for (spec, label) in o.sources.iter().zip(&labels) {
        let path = match spec {
            SourceSpec::Tiff { path, .. } | SourceSpec::Raw { path, .. } => path,
        };
        let size = std::fs::metadata(path)?.len();
        let sha = if o.hash_sources {
            Some(sha256_file(path)?)
        } else {
            None
        };
        inputs.push_str(&format!("source={label} bytes={size} sha256={sha:?}\n"));
        source_lines.push(format!(
            "    {{\"path\": \"{}\", \"bytes\": {size}, \"sha256\": {}}}",
            json_escape(label),
            sha.map_or("null".to_string(), |s| format!("\"{s}\""))
        ));
    }
    let manifest_hash = sha256_raw(inputs.as_bytes());
    let source = RasterTileSource {
        mosaic,
        intervals: o.tile_intervals,
        fill: o.fill_missing,
    };
    let cfg = BuildConfig {
        tile_intervals: o.tile_intervals,
        finest_level: o.finest_level,
        workers: o.workers,
        radius_m: EARTH_RADIUS_M,
        manifest_hash,
    };
    let index = write_pyramid_dir(&o.out, &cfg, &source)?;
    let pack_sha = sha256_file(&o.out.join(planetary_dataset::PACK_FILE))?;
    let index_sha = sha256_file(&o.out.join(planetary_dataset::INDEX_FILE))?;
    let pack_bytes = index.header().pack_len;
    let index_bytes = std::fs::metadata(o.out.join(planetary_dataset::INDEX_FILE))?.len();
    let manifest = format!(
        "{{\n  \"tool\": \"planetary-bake 1\",\n  \"dataset\": \"{}\",\n  \"tile_intervals\": {},\n  \"finest_level\": {},\n  \"radius_m\": {},\n  \"axes\": \"polar +Y, longitude 0 at +X, east towards -Z\",\n  \"inputs_sha256\": \"{}\",\n  \"sources\": [\n{}\n  ],\n  \"tiles\": {},\n  \"pack_bytes\": {},\n  \"pack_sha256\": \"{}\",\n  \"index_sha256\": \"{}\"\n}}\n",
        json_escape(&o.dataset_id),
        o.tile_intervals,
        o.finest_level,
        EARTH_RADIUS_M,
        sha256_hex(inputs.as_bytes()),
        source_lines.join(",\n"),
        index.entries().len(),
        pack_bytes,
        pack_sha,
        index_sha,
    );
    std::fs::write(o.out.join("manifest.json"), manifest)?;
    std::fs::write(
        o.out.join("ATTRIBUTION.txt"),
        format!("{}\n", o.attribution.trim()),
    )?;
    Ok(BakeReport {
        tiles: index.entries().len(),
        pack_bytes,
        index_bytes,
        pack_sha256: pack_sha,
    })
}

/// Expected raw (uncompressed int16) size of a global pyramid, for the plan printout.
pub fn estimate_raw_bytes(finest_level: u8, tile_intervals: u32) -> u64 {
    let nodes = u64::from(tile_intervals) + 1;
    let tiles: u64 = (0..=u32::from(finest_level)).map(|l| 6u64 << (2 * l)).sum();
    tiles * nodes * nodes * 2
}

/// Convenience for tests and the CLI: a TIFF source with no extent override.
pub fn tiff_spec(path: &Path) -> SourceSpec {
    SourceSpec::Tiff {
        path: path.to_path_buf(),
        extent: None,
    }
}
