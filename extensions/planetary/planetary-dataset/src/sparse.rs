//! Sparse pyramids (plan 14-05): the open ocean does not need the finest level.
//!
//! Water is flat at sea level in the mesh (ADR-0021 decision 6); only the depth tint reads the
//! bathymetry, and bathymetry is smooth. [`sparsify_dir`] rewrites a finished pack so that every
//! tile at or above `from_level` whose whole subtree is at or below sea level carries no payload
//! (`FLAG_ABSENT`). The index keeps the tile's minimum, maximum and mip error, so all bounds stay
//! exactly what the full pack gives, and a reader serves a position inside an absent tile from the
//! nearest present ancestor, deterministically (see `Dataset::height_at_dir`). Tiles that are not
//! absent are copied byte for byte.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use planetary_core::PatchId;

use crate::codec::FLAG_ABSENT;
use crate::error::DatasetError;
use crate::index::{Index, IndexEntry, IndexHeader};
use crate::water::{FLAG_HAS_LAND, WATER_INDEX_FILE, WaterIndex};
use crate::{INDEX_FILE, PACK_FILE};

/// What a sparsify run did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SparseReport {
    pub tiles: usize,
    pub dropped: usize,
    pub dropped_bytes: u64,
    pub pack_bytes: u64,
}

/// Which tiles of `index` become absent: `level >= from_level`, not already absent, and the
/// stored maximum of the tile and of every tile below it at or below sea level.
#[must_use]
pub fn absent_set(index: &Index, from_level: u8) -> Vec<bool> {
    absent_set_keeping(index, from_level, &BTreeSet::new())
}

/// Raw ids of every tile (and all its ancestors) that holds land nodes according to the water
/// sidecar index: dry depressions such as Qattara or Danakil lie below sea level yet are land.
#[must_use]
pub fn land_tiles(water: &WaterIndex) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    for e in water
        .entries()
        .iter()
        .filter(|e| e.flags & FLAG_HAS_LAND != 0)
    {
        let mut id = PatchId::from_raw(e.raw).ok();
        while let Some(i) = id {
            if !out.insert(i.raw()) {
                break; // ancestors already marked
            }
            id = i.parent();
        }
    }
    out
}

/// [`absent_set`] that never drops a tile whose raw id is in `keep` (see [`land_tiles`]).
#[must_use]
pub fn absent_set_keeping(index: &Index, from_level: u8, keep: &BTreeSet<u64>) -> Vec<bool> {
    let entries = index.entries();
    let pos: BTreeMap<u64, usize> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.raw, i))
        .collect();
    let level = |e: &IndexEntry| PatchId::from_raw(e.raw).map_or(0, |id| id.level());
    // Subtree maximum, finest level first.
    let mut sub: Vec<i16> = entries.iter().map(|e| e.max).collect();
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(level(&entries[i])));
    for &i in &order {
        let Some(p) = PatchId::from_raw(entries[i].raw)
            .ok()
            .and_then(|id| id.parent())
            .and_then(|p| pos.get(&p.raw()).copied())
        else {
            continue;
        };
        sub[p] = sub[p].max(sub[i]);
    }
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            level(e) >= from_level
                && sub[i] <= 0
                && e.flags & FLAG_ABSENT == 0
                && !keep.contains(&e.raw)
        })
        .collect()
}

/// Writes a sparse copy of the pack in `src` to `dst` (`index.bin` and `tiles.pack`); the
/// manifest and attribution files of `src` are copied too. Colour sidecars are not copied
/// (bake them beside the new pack).
pub fn sparsify_dir(src: &Path, dst: &Path, from_level: u8) -> Result<SparseReport, DatasetError> {
    let index = Index::from_bytes(&std::fs::read(src.join(INDEX_FILE))?)?;
    // A water sidecar beside the source pack protects tiles that hold land below sea level.
    let keep = match std::fs::read(src.join(WATER_INDEX_FILE)) {
        Ok(b) => land_tiles(&WaterIndex::from_bytes(&b)?),
        Err(_) => BTreeSet::new(),
    };
    let drop = absent_set_keeping(&index, from_level, &keep);
    std::fs::create_dir_all(dst)?;
    let mut input = std::fs::File::open(src.join(PACK_FILE))?;
    let mut out = std::io::BufWriter::new(std::fs::File::create(dst.join(PACK_FILE))?);
    // Copy in source pack order so reads stay sequential.
    let mut by_offset: Vec<usize> = (0..index.entries().len()).collect();
    by_offset.sort_by_key(|&i| index.entries()[i].offset);
    let mut entries: Vec<IndexEntry> = index.entries().to_vec();
    let (mut offset, mut dropped, mut dropped_bytes) = (0u64, 0usize, 0u64);
    let mut buf = Vec::new();
    for &i in &by_offset {
        let e = &mut entries[i];
        if drop[i] {
            dropped += 1;
            dropped_bytes += u64::from(e.len);
            e.len = 0;
            e.offset = 0;
            e.flags |= FLAG_ABSENT;
            continue;
        }
        buf.resize(e.len as usize, 0);
        if e.len > 0 {
            input.seek(SeekFrom::Start(e.offset))?;
            input.read_exact(&mut buf)?;
            out.write_all(&buf)?;
        }
        e.offset = offset;
        offset += u64::from(e.len);
    }
    out.flush()?;
    let header = IndexHeader {
        pack_len: offset,
        ..index.header().clone()
    };
    let sparse = Index::new(header, entries)?;
    std::fs::write(dst.join(INDEX_FILE), sparse.to_bytes())?;
    for name in ["manifest.json", "ATTRIBUTION.txt"] {
        if src.join(name).exists() {
            std::fs::copy(src.join(name), dst.join(name))?;
        }
    }
    Ok(SparseReport {
        tiles: sparse.entries().len(),
        dropped,
        dropped_bytes,
        pack_bytes: offset,
    })
}
