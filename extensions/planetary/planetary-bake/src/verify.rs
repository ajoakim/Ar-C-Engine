//! The `verify` command: re-hash, decode every tile, check index bounds and shared nodes.

use std::collections::HashMap;
use std::path::Path;

use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::colour::{
    COLOUR_INDEX_FILE, COLOUR_PACK_FILE, COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE,
    ColourLayer,
};
use planetary_dataset::{Dataset, INDEX_FILE, PACK_FILE};

use crate::error::BakeError;
use crate::hash::sha256_file;

#[derive(Debug)]
pub struct VerifyReport {
    pub tiles: usize,
    pub shared_nodes: usize,
    pub min_height: i16,
    pub max_height: i16,
    pub hashes_checked: bool,
    /// Colour sidecar checks, when the pack has one.
    pub colour: Option<ColourVerify>,
}

#[derive(Debug)]
pub struct ColourVerify {
    pub tiles: usize,
    pub shared_nodes: usize,
    pub hashes_checked: bool,
}

/// Checks `colour.idx` and `colour.pack`: hashes against `colour-manifest.json`, every tile
/// decodes, constant flags agree with the data, and shared edge nodes agree within each level.
fn verify_colour(dir: &Path) -> Result<ColourVerify, BakeError> {
    let mut r = verify_colour_layer(dir, COLOUR_INDEX_FILE, COLOUR_PACK_FILE, "colour")?;
    if dir.join(COLOUR_WATER_INDEX_FILE).exists() {
        let w = verify_colour_layer(
            dir,
            COLOUR_WATER_INDEX_FILE,
            COLOUR_WATER_PACK_FILE,
            "colour_water",
        )?;
        r.tiles += w.tiles;
        r.shared_nodes += w.shared_nodes;
        r.hashes_checked &= w.hashes_checked;
    }
    Ok(r)
}

fn verify_colour_layer(
    dir: &Path,
    index_file: &str,
    pack_file: &str,
    key: &str,
) -> Result<ColourVerify, BakeError> {
    let layer = ColourLayer::open_files(dir, index_file, pack_file)?;
    let t = layer.index().header().tile_intervals;
    let mut hashes_checked = false;
    if let Ok(manifest) = std::fs::read_to_string(dir.join("colour-manifest.json")) {
        for (field, file) in [
            (format!("{key}_pack_sha256"), pack_file),
            (format!("{key}_index_sha256"), index_file),
        ] {
            if let Some(want) = manifest_field(&manifest, &field) {
                let got = sha256_file(&dir.join(file))?;
                if got != want {
                    return Err(BakeError::Verify(format!(
                        "{file}: sha256 {got} != colour manifest {want}"
                    )));
                }
                hashes_checked = true;
            }
        }
    }
    let mut shared = 0usize;
    for level in 0..=layer.index().header().finest_level {
        let mut seen: HashMap<[u64; 3], [u8; 3]> = HashMap::new();
        for e in layer.index().entries() {
            let id = PatchId::from_raw(e.raw).map_err(|x| BakeError::Verify(x.to_string()))?;
            if id.level() != level {
                continue;
            }
            let tile = layer
                .tile(id)
                .ok_or_else(|| BakeError::Verify(format!("colour tile {:#x} unreadable", e.raw)))?;
            for j in 0..=t {
                for i in 0..=t {
                    if i != 0 && i != t && j != 0 && j != t {
                        continue;
                    }
                    let d = vertex_dir(id, t, i, j);
                    let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
                    if let Some(prev) = seen.insert(key, tile.get(i, j)) {
                        shared += 1;
                        if prev != tile.get(i, j) {
                            return Err(BakeError::Verify(format!(
                                "colour seam mismatch at tile {:#x} node ({i},{j})",
                                e.raw
                            )));
                        }
                    }
                }
            }
        }
    }
    Ok(ColourVerify {
        tiles: layer.index().entries().len(),
        shared_nodes: shared,
        hashes_checked,
    })
}

fn manifest_field(manifest: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\": \"");
    let start = manifest.find(&pat)? + pat.len();
    let end = manifest[start..].find('"')?;
    Some(manifest[start..start + end].to_string())
}

pub fn verify_dir(dir: &Path) -> Result<VerifyReport, BakeError> {
    let ds = Dataset::open(dir)?;
    let t = ds.index().header().tile_intervals;
    let mut hashes_checked = false;
    if let Ok(manifest) = std::fs::read_to_string(dir.join("manifest.json")) {
        for (key, file) in [("pack_sha256", PACK_FILE), ("index_sha256", INDEX_FILE)] {
            if let Some(want) = manifest_field(&manifest, key) {
                let got = sha256_file(&dir.join(file))?;
                if got != want {
                    return Err(BakeError::Verify(format!(
                        "{file}: sha256 {got} != manifest {want}"
                    )));
                }
                hashes_checked = true;
            }
        }
    }
    let finest = ds.index().header().finest_level;
    let mut shared = 0usize;
    let (mut gmin, mut gmax) = (i16::MAX, i16::MIN);
    for level in 0..=finest {
        // Only edge nodes are shared between tiles, and only within one level (coarser levels are
        // low-passed, so equal directions at different levels legitimately differ).
        let mut seen: HashMap<[u64; 3], i16> = HashMap::new();
        for e in ds.index().entries() {
            let id = PatchId::from_raw(e.raw).map_err(|x| BakeError::Verify(x.to_string()))?;
            if id.level() != level {
                continue;
            }
            if e.flags & planetary_dataset::codec::FLAG_ABSENT != 0 {
                // Sparse pyramid: the tile carries no payload, only bounds (all at or below sea
                // level); the index range still has to be a sane range.
                if e.len != 0 || e.max > 0 {
                    return Err(BakeError::Verify(format!(
                        "absent tile {:#x} has a payload or land",
                        e.raw
                    )));
                }
                gmin = gmin.min(e.min);
                gmax = gmax.max(e.max);
                continue;
            }
            let tile = ds
                .tile(id)
                .ok_or_else(|| BakeError::Verify(format!("tile {:#x} unreadable", e.raw)))?;
            let (lo, hi) = tile.min_max();
            if (lo, hi) != (e.min, e.max) {
                return Err(BakeError::Verify(format!(
                    "tile {:#x}: index range is not the data range",
                    e.raw
                )));
            }
            gmin = gmin.min(lo);
            gmax = gmax.max(hi);
            for j in 0..=t {
                for i in 0..=t {
                    if i != 0 && i != t && j != 0 && j != t {
                        continue;
                    }
                    let d = vertex_dir(id, t, i, j);
                    let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
                    if let Some(prev) = seen.insert(key, tile.get(i, j)) {
                        shared += 1;
                        if prev != tile.get(i, j) {
                            return Err(BakeError::Verify(format!(
                                "seam mismatch at tile {:#x} node ({i},{j})",
                                e.raw
                            )));
                        }
                    }
                }
            }
        }
    }
    let colour = if dir.join(COLOUR_INDEX_FILE).exists() {
        Some(verify_colour(dir)?)
    } else {
        None
    };
    Ok(VerifyReport {
        tiles: ds.index().entries().len(),
        shared_nodes: shared,
        min_height: gmin,
        max_height: gmax,
        hashes_checked,
        colour,
    })
}
