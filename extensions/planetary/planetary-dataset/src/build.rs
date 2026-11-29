//! Deterministic pyramid builder.
//!
//! The caller supplies the finest level tile by tile through a [`TileSource`] (the bake tool
//! reprojects a geographic raster; tests use an analytic function). Every coarser level is derived
//! here by a separable `[1 2 1]` low-pass of the finer level on the vertex-registered lattice and
//! 2x decimation (coarse node `I` is fine node `2I`). Nodes on a tile edge are filtered along the
//! edge only and tile corners are copied, so nodes shared by neighbouring tiles (and across face
//! edges) are computed from shared fine nodes only and stay bit-identical at every level.
//!
//! The output bytes do not depend on the worker count: subtrees are processed in parallel but
//! committed to the pack in fixed subtree order, and each tile depends only on its own inputs.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use engine_sdk::DVec3;
use planetary_core::{MAX_LEVEL, PatchId, vertex_dir};

use crate::codec::encode_tile;
use crate::error::DatasetError;
use crate::index::{DATUM_SPHERE, Index, IndexEntry, IndexHeader};
use crate::tile::{Tile, validate_intervals};
use crate::{INDEX_FILE, PACK_FILE};

/// Supplies finest-level tiles. Must be a pure function of the id (and fixed inputs).
pub trait TileSource: Sync {
    fn finest_tile(&self, id: PatchId) -> Result<Tile, DatasetError>;
}

impl<F> TileSource for F
where
    F: Fn(PatchId) -> Result<Tile, DatasetError> + Sync,
{
    fn finest_tile(&self, id: PatchId) -> Result<Tile, DatasetError> {
        self(id)
    }
}

/// Builder parameters.
#[derive(Clone, Debug)]
pub struct BuildConfig {
    /// Intervals per tile edge (power of two, 4..=256).
    pub tile_intervals: u32,
    /// Deepest tile level; every tile of this level is requested from the source.
    pub finest_level: u8,
    /// Worker threads (at least 1). Output is identical for any value.
    pub workers: usize,
    /// Sphere radius recorded in the index.
    pub radius_m: f64,
    /// SHA-256 of the bake manifest recorded in the index.
    pub manifest_hash: [u8; 32],
}

/// Rounds a height to the nearest metre (half up), saturating to int16; non-finite gives 0.
pub fn quantise(h: f64) -> i16 {
    if !h.is_finite() {
        return 0;
    }
    let r = (h + 0.5).floor();
    if r <= -32768.0 {
        i16::MIN
    } else if r >= 32767.0 {
        i16::MAX
    } else {
        r as i16
    }
}

/// Samples `f` at every node direction of tile `id` (`vertex_dir`, exact-op) and quantises.
pub fn tile_from_fn<F: Fn(DVec3) -> f64>(
    id: PatchId,
    intervals: u32,
    f: F,
) -> Result<Tile, DatasetError> {
    validate_intervals(intervals)?;
    let n = intervals as usize + 1;
    let mut data = Vec::with_capacity(n * n);
    for j in 0..=intervals {
        for i in 0..=intervals {
            data.push(quantise(f(vertex_dir(id, intervals, i, j))));
        }
    }
    Tile::new(intervals, data)
}

struct Rec {
    id: PatchId,
    flags: u8,
    payload: Vec<u8>,
    min: i16,
    max: i16,
    mip: u16,
}

fn make_rec(id: PatchId, tile: &Tile, mip: u16) -> Rec {
    let (min, max) = tile.min_max();
    let (flags, payload) = encode_tile(tile);
    Rec {
        id,
        flags,
        payload,
        min,
        max,
        mip,
    }
}

/// Value at union coordinates `(u, v)` (`0..=2T`) of the 2x2 block of children (index `cy * 2 + cx`).
fn union_at(children: &[&Tile; 4], t: u32, u: u32, v: u32) -> i32 {
    let cx = usize::from(u >= t);
    let cy = usize::from(v >= t);
    i32::from(children[cy * 2 + cx].get(u - t * cx as u32, v - t * cy as u32))
}

/// Coarse tile of the four children (order of `PatchId::children`).
pub fn downsample(children: &[&Tile; 4]) -> Result<Tile, DatasetError> {
    let t = children[0].intervals();
    let n = t as usize + 1;
    let mut data = Vec::with_capacity(n * n);
    for j in 0..=t {
        for i in 0..=t {
            let (u, v) = (2 * i, 2 * j);
            let edge_x = i == 0 || i == t;
            let edge_y = j == 0 || j == t;
            let val = if edge_x && edge_y {
                union_at(children, t, u, v)
            } else if edge_x {
                (union_at(children, t, u, v - 1)
                    + 2 * union_at(children, t, u, v)
                    + union_at(children, t, u, v + 1)
                    + 2)
                    >> 2
            } else if edge_y {
                (union_at(children, t, u - 1, v)
                    + 2 * union_at(children, t, u, v)
                    + union_at(children, t, u + 1, v)
                    + 2)
                    >> 2
            } else {
                let mut s = 0;
                for (dv, wv) in [(-1i32, 1), (0, 2), (1, 1)] {
                    for (du, wu) in [(-1i32, 1), (0, 2), (1, 1)] {
                        s += wu
                            * wv
                            * union_at(children, t, (u as i32 + du) as u32, (v as i32 + dv) as u32);
                    }
                }
                (s + 8) >> 4
            };
            data.push(val as i16);
        }
    }
    Tile::new(t, data)
}

/// Max |child - bilinear upsample of parent| over the child nodes (metres, rounded up).
pub fn mip_error(child: &Tile, cx: u32, cy: u32, parent: &Tile) -> u16 {
    let t = child.intervals();
    let mut worst = 0.0f64;
    for j in 0..=t {
        for i in 0..=t {
            let (pu, pv) = (cx * t + i, cy * t + j);
            let (iu, iv) = (pu / 2, pv / 2);
            let (fu, fv) = (pu % 2 == 1, pv % 2 == 1);
            let at = |a: u32, b: u32| f64::from(parent.get(a, b));
            let up = match (fu, fv) {
                (false, false) => at(iu, iv),
                (true, false) => (at(iu, iv) + at(iu + 1, iv)) / 2.0,
                (false, true) => (at(iu, iv) + at(iu, iv + 1)) / 2.0,
                (true, true) => {
                    (at(iu, iv) + at(iu + 1, iv) + at(iu, iv + 1) + at(iu + 1, iv + 1)) / 4.0
                }
            };
            let e = (f64::from(child.get(i, j)) - up).abs();
            if e > worst {
                worst = e;
            }
        }
    }
    let c = worst.ceil();
    if c >= 65535.0 { u16::MAX } else { c as u16 }
}

fn build_subtree(
    id: PatchId,
    cfg: &BuildConfig,
    source: &dyn TileSource,
    out: &mut Vec<Rec>,
) -> Result<Tile, DatasetError> {
    if id.level() == cfg.finest_level {
        let tile = source.finest_tile(id)?;
        if tile.intervals() != cfg.tile_intervals {
            return Err(DatasetError::Source(format!(
                "tile {:#x}: source returned {} intervals, expected {}",
                id.raw(),
                tile.intervals(),
                cfg.tile_intervals
            )));
        }
        return Ok(tile);
    }
    let ids = id
        .children()
        .ok_or_else(|| DatasetError::Config("level beyond MAX_LEVEL".into()))?;
    let c0 = build_subtree(ids[0], cfg, source, out)?;
    let c1 = build_subtree(ids[1], cfg, source, out)?;
    let c2 = build_subtree(ids[2], cfg, source, out)?;
    let c3 = build_subtree(ids[3], cfg, source, out)?;
    let kids = [&c0, &c1, &c2, &c3];
    let parent = downsample(&kids)?;
    for (c, (cid, tile)) in ids.iter().zip(kids).enumerate() {
        let mip = mip_error(tile, (c & 1) as u32, (c >> 1) as u32, &parent);
        out.push(make_rec(*cid, tile, mip));
    }
    Ok(parent)
}

struct SubtreeOut {
    root: Tile,
    recs: Vec<Rec>,
}

struct Committer<'w> {
    writer: &'w mut (dyn Write + Send),
    offset: u64,
    entries: Vec<IndexEntry>,
    pending: BTreeMap<usize, SubtreeOut>,
    next: usize,
    roots: Vec<(usize, Tile)>,
    error: Option<DatasetError>,
}

impl Committer<'_> {
    fn write_recs(&mut self, recs: Vec<Rec>) {
        for r in recs {
            if self.error.is_some() {
                return;
            }
            if let Err(e) = self.writer.write_all(&r.payload) {
                self.error = Some(e.into());
                return;
            }
            self.entries.push(IndexEntry {
                raw: r.id.raw(),
                offset: self.offset,
                len: r.payload.len() as u32,
                min: r.min,
                max: r.max,
                flags: r.flags,
                mip_error: r.mip,
            });
            self.offset += r.payload.len() as u64;
        }
    }

    fn submit(&mut self, idx: usize, out: SubtreeOut) {
        self.pending.insert(idx, out);
        while let Some(o) = self.pending.remove(&self.next) {
            self.roots.push((self.next, o.root));
            self.write_recs(o.recs);
            self.next += 1;
        }
    }
}

/// Builds the whole pyramid and streams the pack to `pack_out`; returns the index.
///
/// The index is not written here; see [`write_pyramid_dir`].
pub fn build_pyramid<W: Write + Send>(
    cfg: &BuildConfig,
    source: &dyn TileSource,
    pack_out: &mut W,
) -> Result<Index, DatasetError> {
    validate_intervals(cfg.tile_intervals)?;
    let shift = cfg.tile_intervals.trailing_zeros();
    if u32::from(cfg.finest_level) + shift > u32::from(MAX_LEVEL) {
        return Err(DatasetError::Config(format!(
            "finest level {} with {} intervals exceeds the lattice depth",
            cfg.finest_level, cfg.tile_intervals
        )));
    }
    let split = cfg.finest_level.min(2);
    let roots: Vec<PatchId> = PatchId::level_iter(split).collect();
    let committer = Mutex::new(Committer {
        writer: pack_out,
        offset: 0,
        entries: Vec::new(),
        pending: BTreeMap::new(),
        next: 0,
        roots: Vec::new(),
        error: None,
    });
    let counter = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let failure: Mutex<Option<DatasetError>> = Mutex::new(None);
    let workers = cfg.workers.max(1);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let idx = counter.fetch_add(1, Ordering::Relaxed);
                    let Some(&id) = roots.get(idx) else { break };
                    let mut recs = Vec::new();
                    match build_subtree(id, cfg, source, &mut recs) {
                        Ok(root) => {
                            let mut c = committer.lock().unwrap_or_else(|p| p.into_inner());
                            c.submit(idx, SubtreeOut { root, recs });
                            if c.error.is_some() {
                                stop.store(true, Ordering::Relaxed);
                            }
                        }
                        Err(e) => {
                            stop.store(true, Ordering::Relaxed);
                            let mut f = failure.lock().unwrap_or_else(|p| p.into_inner());
                            if f.is_none() {
                                *f = Some(e);
                            }
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(e);
    }
    let mut c = committer.into_inner().unwrap_or_else(|p| p.into_inner());
    if let Some(e) = c.error.take() {
        return Err(e);
    }
    // Levels above the split, serially, in ascending id order.
    let mut cur: BTreeMap<PatchId, Tile> = BTreeMap::new();
    for (idx, tile) in std::mem::take(&mut c.roots) {
        cur.insert(roots[idx], tile);
    }
    for level in (1..=split).rev() {
        let mut next: BTreeMap<PatchId, Tile> = BTreeMap::new();
        for pid in PatchId::level_iter(level - 1) {
            let ids = pid
                .children()
                .ok_or_else(|| DatasetError::Config("level beyond MAX_LEVEL".into()))?;
            let get = |k: usize| {
                cur.get(&ids[k])
                    .ok_or_else(|| DatasetError::Config("missing child tile".into()))
            };
            let kids = [get(0)?, get(1)?, get(2)?, get(3)?];
            let parent = downsample(&kids)?;
            let mut recs = Vec::with_capacity(4);
            for (k, (cid, tile)) in ids.iter().zip(kids).enumerate() {
                recs.push(make_rec(
                    *cid,
                    tile,
                    mip_error(tile, (k & 1) as u32, (k >> 1) as u32, &parent),
                ));
            }
            c.write_recs(recs);
            next.insert(pid, parent);
        }
        cur = next;
    }
    let level0: Vec<Rec> = cur.iter().map(|(id, t)| make_rec(*id, t, 0)).collect();
    c.write_recs(level0);
    if let Some(e) = c.error.take() {
        return Err(e);
    }
    let header = IndexHeader {
        tile_intervals: cfg.tile_intervals,
        finest_level: cfg.finest_level,
        datum: DATUM_SPHERE,
        radius_m: cfg.radius_m,
        pack_len: c.offset,
        manifest_hash: cfg.manifest_hash,
    };
    Index::new(header, c.entries)
}

/// Builds the pyramid into `dir` (`index.bin`, `tiles.pack`), creating the directory.
pub fn write_pyramid_dir(
    dir: &Path,
    cfg: &BuildConfig,
    source: &dyn TileSource,
) -> Result<Index, DatasetError> {
    std::fs::create_dir_all(dir)?;
    let file = std::fs::File::create(dir.join(PACK_FILE))?;
    let mut w = std::io::BufWriter::new(file);
    let index = build_pyramid(cfg, source, &mut w)?;
    w.flush()?;
    std::fs::write(dir.join(INDEX_FILE), index.to_bytes())?;
    Ok(index)
}
