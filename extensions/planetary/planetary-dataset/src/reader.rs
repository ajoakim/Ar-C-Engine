//! Pyramid reader and the [`HeightProvider`] trait.
//!
//! Sampling by direction uses only `+ - * /`, `sqrt` and the exact-op mapping of planetary-core
//! (`locate`, `equal_angle_t`); there is no inverse tangent. Inside a lattice cell the value is
//! interpolated bilinearly in the cube-face tangent coordinates `(a, b)` (the coordinates in which
//! the node positions are defined), so lattice nodes return their stored value and the result is
//! continuous across tiles and faces.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engine_sdk::DVec3;
use planetary_core::{Face, PatchId, equal_angle_t, face_of_dir, locate};
pub use planetary_core::{HeightProvider, LocalBound};

use crate::codec::decode_tile;
use crate::colour::{
    COLOUR_INDEX_FILE, COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE, ColourLayer,
};
use crate::error::DatasetError;
use crate::index::Index;
use crate::tile::Tile;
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

const CACHE_TILES: usize = 16;

/// An opened pyramid.
pub struct Dataset {
    index: Index,
    source: Box<dyn ByteSource>,
    shift: u8,
    cache: Mutex<VecDeque<(u64, Arc<Tile>)>>,
    read_errors: AtomicU64,
    /// Per-tile bounds parallel to the index entries (computed from the index alone).
    bounds: Vec<LocalBound>,
    /// Optional colour sidecar (plan 14-03).
    colour: Option<ColourLayer>,
    /// Optional water colour layer (falls back to `colour`).
    water_colour: Option<ColourLayer>,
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
    for &i in order.iter().rev() {
        let Some(p) = parent_of(i) else { continue };
        let level = level_of(&entries[i]);
        let skew = tangent_midpoint_skew(level + shift);
        let term = f64::from(entries[i].mip_error) + 4.0 * skew * out[p].grad + out[i].err_sub;
        let c = out[i];
        let parent = &mut out[p];
        parent.err_sub = parent.err_sub.max(term);
        parent.lo = parent.lo.min(c.lo);
        parent.hi = parent.hi.max(c.hi);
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
    /// Opens `dir/index.bin` and `dir/tiles.pack`.
    pub fn open(dir: &Path) -> Result<Dataset, DatasetError> {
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
        if dir.join(COLOUR_INDEX_FILE).exists() {
            ds.set_colour(ColourLayer::open(dir)?)?;
            if dir.join(COLOUR_WATER_INDEX_FILE).exists() {
                ds.set_water_colour(ColourLayer::open_files(
                    dir,
                    COLOUR_WATER_INDEX_FILE,
                    COLOUR_WATER_PACK_FILE,
                )?)?;
            }
        }
        Ok(ds)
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
            cache: Mutex::new(VecDeque::new()),
            read_errors: AtomicU64::new(0),
            bounds,
            colour: None,
            water_colour: None,
        })
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    /// Number of tile reads or decodes that failed (each served by a coarser level instead).
    pub fn read_errors(&self) -> u64 {
        self.read_errors.load(Ordering::Relaxed)
    }

    /// Decodes tile `id` (cached); `None` if absent or unreadable.
    pub fn tile(&self, id: PatchId) -> Option<Arc<Tile>> {
        let entry = *self.index.find(id)?;
        {
            let c = self.cache.lock().unwrap_or_else(|p| p.into_inner());
            if let Some((_, t)) = c.iter().find(|(r, _)| *r == id.raw()) {
                return Some(Arc::clone(t));
            }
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
                let mut c = self.cache.lock().unwrap_or_else(|p| p.into_inner());
                if c.len() >= CACHE_TILES {
                    c.pop_front();
                }
                c.push_back((id.raw(), Arc::clone(&t)));
                Some(t)
            }
            Err(_) => {
                self.read_errors.fetch_add(1, Ordering::Relaxed);
                None
            }
        }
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

    fn height_at_dir(&self, d: DVec3, sample_level: u8) -> Option<f64> {
        let k = sample_level.clamp(self.shift, self.max_sample_level());
        let face = face_of_dir(d);
        let basis = face.basis();
        let dn = dot(d, basis.n);
        let a = dot(d, basis.u) / dn;
        let b = dot(d, basis.v) / dn;
        let (x, y) = locate(d, k).xy();
        let shift = u32::from(self.shift);
        for kk in (self.shift..=k).rev() {
            let dl = u32::from(k - kk);
            let (cx, cy) = (x >> dl, y >> dl);
            let t = kk - self.shift;
            let Ok(id) = PatchId::new(face, t, cx >> shift, cy >> shift) else {
                continue;
            };
            let Some(tile) = self.tile(id) else { continue };
            let mask = (1u32 << shift) - 1;
            let (i, j) = (cx & mask, cy & mask);
            let (fu, fv) = (axis_frac(a, cx, kk), axis_frac(b, cy, kk));
            let h = |di: u32, dj: u32| f64::from(tile.get(i + di, j + dj));
            let bottom = h(0, 0) * (1.0 - fu) + h(1, 0) * fu;
            let top = h(0, 1) * (1.0 - fu) + h(1, 1) * fu;
            return Some(bottom * (1.0 - fv) + top * fv);
        }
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
}
