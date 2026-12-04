//! Pyramid reader and the [`HeightProvider`] trait.
//!
//! Sampling by direction uses only `+ - * /`, `sqrt` and the exact-op mapping of planetary-core
//! (`locate`, `equal_angle_t`); there is no inverse tangent. Inside a lattice cell the value is
//! interpolated bilinearly in the cube-face tangent coordinates `(a, b)` (the coordinates in which
//! the node positions are defined), so lattice nodes return their stored value and the result is
//! continuous across tiles and faces.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engine_sdk::DVec3;
pub use planetary_core::{
    DatasetStats, HeightProvider, LocalBound, SurfaceClass, SurfaceSample, WaterBound,
};
use planetary_core::{Face, PatchId, equal_angle_t, face_of_dir, locate};

use crate::cache::{CacheStats, DEFAULT_CACHE_BYTES, TileCache};
use crate::codec::{FLAG_ABSENT, decode_tile};
use crate::colour::{
    COLOUR_INDEX_FILE, COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE, ColourLayer,
};
use crate::error::DatasetError;
use crate::index::Index;
use crate::interp::{CUBIC_DEVIATION, bicubic, stencil};
use crate::tile::Tile;
use crate::water::{Class, WATER_INDEX_FILE, WaterLayer};
use crate::{INDEX_FILE, PACK_FILE};

/// Random-access byte source of the pack file.
pub trait ByteSource: Send + Sync {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn read_at(&self, offset: u64, len: usize) -> std::io::Result<Vec<u8>>;
}

impl ByteSource for Vec<u8> {
    fn len(&self) -> u64 {
        self.as_slice().len() as u64
    }

    fn read_at(&self, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        let start =
            usize::try_from(offset).map_err(|_| std::io::Error::other("offset out of range"))?;
        let end = start
            .checked_add(len)
            .filter(|e| *e <= self.as_slice().len())
            .ok_or_else(|| std::io::Error::other("read past end of pack"))?;
        Ok(self[start..end].to_vec())
    }
}

/// Pack file read with seek and read (no memory mapping: the workspace forbids `unsafe`).
struct FileSource {
    file: Mutex<File>,
    len: u64,
}

impl ByteSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&self, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        let mut f = self.file.lock().unwrap_or_else(|p| p.into_inner());
        f.seek(SeekFrom::Start(offset))?;
        let mut buf = vec![0u8; len];
        f.read_exact(&mut buf)?;
        Ok(buf)
    }
}

/// An opened pyramid.
pub struct Dataset {
    index: Index,
    source: Box<dyn ByteSource>,
    shift: u8,
    cache: TileCache<Tile>,
    read_errors: AtomicU64,
    /// Lookups that found no tile at any level (served as height 0).
    missing: AtomicU64,
    warned: AtomicBool,
    /// Per-tile bounds parallel to the index entries (computed from the index alone).
    bounds: Vec<LocalBound>,
    /// Optional colour sidecar (plan 14-03).
    colour: Option<ColourLayer>,
    /// Optional water colour layer (falls back to `colour`).
    water_colour: Option<ColourLayer>,
    /// Optional water class sidecar (plan 14-05b).
    water: Option<WaterLayer>,
}

/// `|f - 0.5|` of the tangent-space interpolation fraction of a level-`j` midpoint node inside
/// the outermost level-`j-1` lattice cell of a face (the worst case: the tangent map is most
/// non-linear there). The bake measures the mip error with midpoint weights while the reader
/// interpolates in tangent coordinates; this is the difference between the two.
fn tangent_midpoint_skew(j: u8) -> f64 {
    let g = (1u64 << j) as f64;
    let line = |i: f64| equal_angle_t((2.0 * i - g) / g);
    let (lo, hi, mid) = (line(g - 2.0), line(g), line(g - 1.0));
    let d = (mid - lo) / (hi - lo) - 0.5;
    d.abs()
}

/// Local bounds of every tile (see [`LocalBound`]): `grad` top-down from the tile spans and mip
/// errors, `err_sub`, `lo` and `hi` bottom-up over the subtree.
fn compute_bounds(index: &Index, shift: u8) -> Vec<LocalBound> {
    let entries = index.entries();
    let level_of =
        |e: &crate::index::IndexEntry| PatchId::from_raw(e.raw).map(|id| id.level()).unwrap_or(0);
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&i| level_of(&entries[i]));
    let parent_of = |i: usize| {
        PatchId::from_raw(entries[i].raw)
            .ok()
            .and_then(|id| id.parent())
            .and_then(|p| index.position(p))
    };
    let mut out: Vec<LocalBound> = entries
        .iter()
        .map(|e| LocalBound {
            err_sub: 0.0,
            grad: f64::from(i32::from(e.max) - i32::from(e.min)),
            lo: f64::from(e.min),
            hi: f64::from(e.max),
        })
        .collect();
    for &i in &order {
        if let Some(p) = parent_of(i) {
            let g = out[p].grad * 0.5 + 2.0 * f64::from(entries[i].mip_error);
            out[i].grad = out[i].grad.min(g);
        }
    }
    // Largest node difference anywhere in the subtree (a child can exceed its parent's bound
    // when its mip error is large), bottom-up: the cubic overshoot of a whole subtree is
    // bounded by this, not by the tile's own value.
    let mut gsub: Vec<f64> = out.iter().map(|b| b.grad).collect();
    for &i in order.iter().rev() {
        if let Some(p) = parent_of(i) {
            gsub[p] = gsub[p].max(gsub[i]);
        }
    }
    for &i in order.iter().rev() {
        let Some(p) = parent_of(i) else { continue };
        let level = level_of(&entries[i]);
        let skew = tangent_midpoint_skew(level + shift);
        // The reader interpolates bicubically: between two levels the surfaces can differ by the
        // bilinear difference (mip error, skew) plus the cubic deviation of each level from its
        // own bilinear surface, `CUBIC_DEVIATION` times the adjacent-node difference of the
        // level, which halves from level to level (plus twice the mip error).
        let cubic = 2.0 * CUBIC_DEVIATION * (out[p].grad + 2.0 * f64::from(entries[i].mip_error));
        let term =
            f64::from(entries[i].mip_error) + 4.0 * skew * out[p].grad + cubic + out[i].err_sub;
        let c = out[i];
        let parent = &mut out[p];
        parent.err_sub = parent.err_sub.max(term);
        parent.lo = parent.lo.min(c.lo);
        parent.hi = parent.hi.max(c.hi);
    }
    // Catmull-Rom overshoots the stored extremes by a fraction of the local node difference.
    for (b, g) in out.iter_mut().zip(&gsub) {
        b.lo -= CUBIC_DEVIATION * g;
        b.hi += CUBIC_DEVIATION * g;
    }
    out
}

fn dot(d: DVec3, b: [i32; 3]) -> f64 {
    d.x * f64::from(b[0]) + d.y * f64::from(b[1]) + d.z * f64::from(b[2])
}

/// Fraction of `a` between the tangent coordinates of lattice lines `x` and `x + 1` at level `k`.
fn axis_frac(a: f64, x: u32, k: u8) -> f64 {
    let g = (1u64 << k) as f64;
    let lo = equal_angle_t((2.0 * f64::from(x) - g) / g);
    let hi = equal_angle_t((2.0 * (f64::from(x) + 1.0) - g) / g);
    let f = (a - lo) / (hi - lo);
    f.clamp(0.0, 1.0)
}

impl Dataset {
    /// Opens `dir/index.bin` and `dir/tiles.pack` and attaches the colour sidecar when present.
    pub fn open(dir: &Path) -> Result<Dataset, DatasetError> {
        Dataset::open_with(dir, true)
    }

    /// Opens only the height files (the colour bake classifies pixels with them while it
    /// rewrites the sidecar).
    pub fn open_heights(dir: &Path) -> Result<Dataset, DatasetError> {
        Dataset::open_with(dir, false)
    }

    fn open_with(dir: &Path, with_colour: bool) -> Result<Dataset, DatasetError> {
        let index = Index::from_bytes(&std::fs::read(dir.join(INDEX_FILE))?)?;
        let file = File::open(dir.join(PACK_FILE))?;
        let len = file.metadata()?.len();
        let mut ds = Dataset::from_parts(
            index,
            Box::new(FileSource {
                file: Mutex::new(file),
                len,
            }),
        )?;
        // A pack baked before plan 14-03 has no colour sidecar and loads exactly as before.
        if with_colour && dir.join(COLOUR_INDEX_FILE).exists() {
            ds.set_colour(ColourLayer::open(dir)?)?;
            if dir.join(COLOUR_WATER_INDEX_FILE).exists() {
                ds.set_water_colour(ColourLayer::open_files(
                    dir,
                    COLOUR_WATER_INDEX_FILE,
                    COLOUR_WATER_PACK_FILE,
                )?)?;
            }
        }
        // A pack without the class sidecar keeps the old rule (water is every point at or below
        // sea level).
        if with_colour && dir.join(WATER_INDEX_FILE).exists() {
            ds.set_water(WaterLayer::open(dir)?)?;
        }
        Ok(ds)
    }

    /// Attaches the water class layer; its tile lattice must match the heights'.
    pub fn set_water(&mut self, layer: WaterLayer) -> Result<(), DatasetError> {
        let (wt, ht) = (
            layer.index().header().tile_intervals,
            self.index.header().tile_intervals,
        );
        if wt != ht {
            return Err(DatasetError::BadIndex(format!(
                "water tiles have {wt} intervals but the height tiles have {ht}"
            )));
        }
        if layer.index().header().finest_level != self.index.header().finest_level {
            return Err(DatasetError::BadIndex(format!(
                "water class finest level {} differs from the heights' {}",
                layer.index().header().finest_level,
                self.index.header().finest_level
            )));
        }
        self.water = Some(layer);
        Ok(())
    }

    /// The water class layer, when the pack has one.
    pub fn water(&self) -> Option<&WaterLayer> {
        self.water.as_ref()
    }

    /// Attaches a colour layer; its tile lattice must match the heights'.
    pub fn set_colour(&mut self, layer: ColourLayer) -> Result<(), DatasetError> {
        let (ct, ht) = (
            layer.index().header().tile_intervals,
            self.index.header().tile_intervals,
        );
        if ct != ht {
            return Err(DatasetError::BadIndex(format!(
                "colour tiles have {ct} intervals but the height tiles have {ht}"
            )));
        }
        self.colour = Some(layer);
        Ok(())
    }

    /// Attaches the water colour layer (same tile lattice as the heights).
    pub fn set_water_colour(&mut self, layer: ColourLayer) -> Result<(), DatasetError> {
        let (ct, ht) = (
            layer.index().header().tile_intervals,
            self.index.header().tile_intervals,
        );
        if ct != ht {
            return Err(DatasetError::BadIndex(format!(
                "water colour tiles have {ct} intervals but the height tiles have {ht}"
            )));
        }
        self.water_colour = Some(layer);
        Ok(())
    }

    /// The colour layer, when the pack has one.
    pub fn colour(&self) -> Option<&ColourLayer> {
        self.colour.as_ref()
    }

    /// Opens a pyramid held in memory.
    pub fn from_memory(index_bytes: &[u8], pack: Vec<u8>) -> Result<Dataset, DatasetError> {
        Dataset::from_parts(Index::from_bytes(index_bytes)?, Box::new(pack))
    }

    pub fn from_parts(index: Index, source: Box<dyn ByteSource>) -> Result<Dataset, DatasetError> {
        if source.len() != index.header().pack_len {
            return Err(DatasetError::BadIndex(format!(
                "pack length {} does not match index ({})",
                source.len(),
                index.header().pack_len
            )));
        }
        let shift = index.header().tile_intervals.trailing_zeros() as u8;
        let bounds = compute_bounds(&index, shift);
        Ok(Dataset {
            index,
            source,
            shift,
            cache: TileCache::new(DEFAULT_CACHE_BYTES),
            read_errors: AtomicU64::new(0),
            missing: AtomicU64::new(0),
            warned: AtomicBool::new(false),
            bounds,
            colour: None,
            water_colour: None,
            water: None,
        })
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    /// Number of tile reads or decodes that failed (each served by a coarser level instead).
    pub fn read_errors(&self) -> u64 {
        self.read_errors.load(Ordering::Relaxed)
    }

    /// Decodes tile `id` (cached); `None` if absent (sparse pyramid) or unreadable.
    pub fn tile(&self, id: PatchId) -> Option<Arc<Tile>> {
        let entry = *self.index.find(id)?;
        if entry.flags & FLAG_ABSENT != 0 {
            return None;
        }
        if let Some(t) = self.cache.get(id.raw()) {
            return Some(t);
        }
        let decoded = (|| {
            let bytes = if entry.len == 0 {
                Vec::new()
            } else {
                self.source.read_at(entry.offset, entry.len as usize)?
            };
            decode_tile(self.index.header().tile_intervals, &entry, &bytes)
        })();
        match decoded {
            Ok(t) => {
                let t = Arc::new(t);
                let n = t.nodes();
                self.cache.insert(id.raw(), Arc::clone(&t), n * n * 2 + 64);
                Some(t)
            }
            Err(_) => {
                self.read_errors.fetch_add(1, Ordering::Relaxed);
                None
            }
        }
    }

    fn note_missing(&self) {
        self.missing.fetch_add(1, Ordering::Relaxed);
        if !self.warned.swap(true, Ordering::Relaxed) {
            eprintln!(
                "planetary-dataset: no tile at any level for a height lookup (served as 0 m);                  the pack is incomplete or unreadable (this warning is printed once, see                  Dataset::missing_lookups)"
            );
        }
    }

    /// Sets the byte budget of the decoded-tile cache (default [`DEFAULT_CACHE_BYTES`]).
    pub fn set_cache_bytes(&mut self, bytes: usize) {
        self.cache = TileCache::new(bytes);
    }

    /// Cache hit and miss counters.
    pub fn cache_stats(&self) -> CacheStats {
        self.cache.stats()
    }

    /// Cache counters of every layer plus the missing-lookup count, in one snapshot.
    pub fn stats(&self) -> DatasetStats {
        let colours = [self.colour.as_ref(), self.water_colour.as_ref()];
        let c = |f: fn(CacheStats) -> u64| -> u64 {
            colours.iter().flatten().map(|l| f(l.cache_stats())).sum()
        };
        let (h, w) = (
            self.cache_stats(),
            self.water.as_ref().map(WaterLayer::cache_stats),
        );
        let w = w.unwrap_or_default();
        let resident = self.cache.bytes()
            + colours
                .iter()
                .flatten()
                .map(|l| l.cache_bytes())
                .sum::<usize>()
            + self.water.as_ref().map_or(0, WaterLayer::cache_bytes);
        DatasetStats {
            height_hits: h.hits,
            height_misses: h.misses,
            colour_hits: c(|s| s.hits),
            colour_misses: c(|s| s.misses),
            water_hits: w.hits,
            water_misses: w.misses,
            resident_bytes: resident as u64,
            missing_lookups: self.missing_lookups(),
        }
    }

    /// Number of lookups that found no tile at any level and were served as height 0.
    pub fn missing_lookups(&self) -> u64 {
        self.missing.load(Ordering::Relaxed)
    }

    /// Stored height of lattice node `(gu, gv)` of `face` at sample level `k` (0..=2^k), exactly,
    /// with no interpolation; `None` if the tile is absent.
    pub fn node_height(&self, face: Face, gu: u64, gv: u64, k: u8) -> Option<f64> {
        let shift = u32::from(self.shift);
        let t = k.checked_sub(self.shift)?;
        if t > self.index.header().finest_level {
            return None;
        }
        let last = (1u64 << t) - 1;
        let tx = (gu >> shift).min(last);
        let ty = (gv >> shift).min(last);
        let id = PatchId::new(face, t, tx as u32, ty as u32).ok()?;
        let tile = self.tile(id)?;
        let i = (gu - (tx << shift)) as u32;
        let j = (gv - (ty << shift)) as u32;
        Some(f64::from(tile.get(i, j)))
    }
}

impl HeightProvider for Dataset {
    fn max_sample_level(&self) -> u8 {
        self.index.header().finest_level + self.shift
    }

    fn min_sample_level(&self) -> u8 {
        self.shift
    }

    fn stats(&self) -> DatasetStats {
        Dataset::stats(self)
    }

    fn height_at_dir(&self, d: DVec3, sample_level: u8) -> Option<f64> {
        let k = sample_level.clamp(self.shift, self.max_sample_level());
        let face = face_of_dir(d);
        let basis = face.basis();
        let dn = dot(d, basis.n);
        let a = dot(d, basis.u) / dn;
        let b = dot(d, basis.v) / dn;
        let (x, y) = locate(d, k).xy();
        let shift = u32::from(self.shift);
        // Walk up to the nearest ancestor level whose tile is present (a sparse pyramid, a
        // tile that failed to read): a pure function of the pack, never of the cache. A skipped
        // tile that is absent by design is all water (its whole subtree is at or below sea
        // level), so the coarser surface served in its place is cut at sea level: it must not
        // show a coastal fringe of land that only the coarser nodes next to the coast imply.
        let mut absent = false;
        for kk in (self.shift..=k).rev() {
            let dl = u32::from(k - kk);
            let (cx, cy) = (x >> dl, y >> dl);
            let t = kk - self.shift;
            let Ok(id) = PatchId::new(face, t, cx >> shift, cy >> shift) else {
                continue;
            };
            let Some(tile) = self.tile(id) else {
                absent |= self
                    .index
                    .find(id)
                    .is_some_and(|e| e.flags & FLAG_ABSENT != 0);
                continue;
            };
            let mask = (1u32 << shift) - 1;
            let (fu, fv) = (axis_frac(a, cx, kk), axis_frac(b, cy, kk));
            let last = 1u64 << kk;
            let mut near: [Option<(u64, Arc<Tile>)>; 3] = [None, None, None];
            let own = id.raw();
            let mut fetch = |gx: u64, gy: u64| -> Option<f64> {
                let lt = (1u64 << t) - 1;
                let (tx, ty) = ((gx >> shift).min(lt), (gy >> shift).min(lt));
                let i = (gx - (tx << shift)) as u32;
                let j = (gy - (ty << shift)) as u32;
                if tx == u64::from(cx >> shift) && ty == u64::from(cy >> shift) {
                    return Some(f64::from(tile.get(i, j)));
                }
                let nid = PatchId::new(face, t, tx as u32, ty as u32).ok()?;
                debug_assert_ne!(nid.raw(), own);
                for slot in near.iter().flatten() {
                    if slot.0 == nid.raw() {
                        return Some(f64::from(slot.1.get(i, j)));
                    }
                }
                let nt = self.tile(nid)?;
                let v = f64::from(nt.get(i, j));
                if let Some(free) = near.iter_mut().find(|s| s.is_none()) {
                    *free = Some((nid.raw(), nt));
                }
                Some(v)
            };
            let own_nodes =
                |di: u32, dj: u32| f64::from(tile.get((cx & mask) + di, (cy & mask) + dj));
            let p = stencil(u64::from(cx), u64::from(cy), last, &mut fetch);
            let h = match p {
                Some(p) => bicubic(&p, fu, fv),
                None => {
                    // A neighbouring tile is not available: bilinear on this tile's own nodes.
                    let bottom = own_nodes(0, 0) * (1.0 - fu) + own_nodes(1, 0) * fu;
                    let top = own_nodes(0, 1) * (1.0 - fu) + own_nodes(1, 1) * fu;
                    bottom * (1.0 - fv) + top * fv
                }
            };
            return Some(if absent { h.min(0.0) } else { h });
        }
        self.note_missing();
        None
    }

    fn tile_height_range(&self, id: PatchId) -> Option<(i16, i16)> {
        self.index.find(id).map(|e| (e.min, e.max))
    }

    fn mip_residual(&self, tile_level: u8) -> f64 {
        f64::from(self.index.level_mip_error(tile_level))
    }

    fn local_bound(&self, d: DVec3, sample_level: u8) -> Option<LocalBound> {
        let k = sample_level.clamp(self.shift, self.max_sample_level());
        let (x, y) = locate(d, k).xy();
        let shift = u32::from(self.shift);
        let id = PatchId::new(face_of_dir(d), k - self.shift, x >> shift, y >> shift).ok()?;
        self.index.position(id).map(|i| self.bounds[i])
    }

    fn height_extent(&self) -> (f64, f64) {
        let (lo, hi) = self.index.extent();
        (f64::from(lo), f64::from(hi))
    }

    fn radius_m(&self) -> f64 {
        self.index.header().radius_m
    }

    fn colour_levels(&self) -> Option<(u8, u8)> {
        self.colour
            .as_ref()
            .map(|c| (c.min_sample_level(), c.max_sample_level()))
    }

    fn colour_at_dir(&self, d: DVec3, sample_level: u8) -> Option<[u8; 3]> {
        self.colour.as_ref()?.colour_at_dir(d, sample_level)
    }

    fn water_colour_at_dir(&self, d: DVec3, sample_level: u8) -> Option<[u8; 3]> {
        match &self.water_colour {
            Some(w) => w.colour_at_dir(d, sample_level),
            None => self.colour_at_dir(d, sample_level),
        }
    }

    fn has_water_class(&self) -> bool {
        self.water.is_some()
    }

    fn surface_at_dir(&self, d: DVec3, raw: f64) -> Option<SurfaceSample> {
        let s = self.water.as_ref()?.surface_at(d, raw)?;
        Some(SurfaceSample {
            class: match s.class {
                Class::Land => SurfaceClass::Land,
                Class::Ocean => SurfaceClass::Ocean,
                Class::Lake(l) => SurfaceClass::Lake(l),
            },
            land_lo: s.land_lo,
            land_hi: s.land_hi,
            water_frac: s.water_frac,
            ref_level: s.ref_level,
        })
    }

    fn water_bound(&self, d: DVec3, tile_level: u8) -> Option<WaterBound> {
        let a = self.water.as_ref()?.agg_at_dir(d, tile_level)?;
        Some(WaterBound {
            land: a
                .has_land
                .then(|| (f64::from(a.land_lo), f64::from(a.land_hi))),
            ocean: a.has_ocean,
            lake: a
                .has_lake
                .then(|| (f64::from(a.lake_lo), f64::from(a.lake_hi))),
        })
    }

    fn land_min_m(&self) -> f64 {
        self.water.as_ref().map_or(0.0, WaterLayer::land_min)
    }
}
