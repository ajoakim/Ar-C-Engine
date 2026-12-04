//! Water class layer of a dataset pyramid (plan 14-05b, ADR-0021): which finest-level nodes are
//! ocean, which are inland water (and at what level) and which are land, stored as a sidecar
//! (`water.idx` and `water.pack`) beside an unchanged height pack. A pack without the sidecar
//! loads exactly as before and keeps the old rule (every point at or below sea level is water).
//!
//! Only the finest level carries payload. Tile `(face, t, x, y)` holds `(T + 1) x (T + 1)`
//! vertex-registered `i16` nodes on the same lattice as the height tiles (edge nodes are shared
//! bit for bit). A node is [`NODE_LAND`] (`i16::MIN`), [`NODE_OCEAN`] (`i16::MAX`, level 0) or the
//! level in metres of the inland water body it belongs to. Coarser mesh levels read the finest
//! nodes (a class is never blended). Each index entry also carries the stored range of the land
//! heights and of the lake levels of its tile, and the reader aggregates them over every
//! coarser tile at open, so the mesh bounds can be derived without reading any payload.
//!
//! Payload: the node plane delta-coded along rows, split into low and high bytes, pure-Rust
//! LZ4 block. A tile whose nodes are all equal stores no payload ([`FLAG_CONSTANT`]).
//!
//! `water.idx` (little endian): magic `PWTX` | version u32 | tile intervals u32 | finest level u8 |
//! 3 reserved | pack length u64 | entry count u64, then 32-byte entries: raw id u64 | offset u64 |
//! length u32 | flags u8 | reserved u8 | constant value i16 | land lo i16 | land hi i16 | lake lo
//! i16 | lake hi i16.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};

use engine_sdk::DVec3;
use planetary_core::{PatchId, equal_angle_t, face_of_dir, locate};

use crate::cache::{DEFAULT_CACHE_BYTES, TileCache};
use crate::error::DatasetError;
use crate::reader::ByteSource;
use crate::tile::validate_intervals;

/// Water index file name inside a dataset directory.
pub const WATER_INDEX_FILE: &str = "water.idx";
/// Water pack file name inside a dataset directory.
pub const WATER_PACK_FILE: &str = "water.pack";
/// Water index magic.
pub const WATER_MAGIC: [u8; 4] = *b"PWTX";
/// Water index format version.
pub const WATER_VERSION: u32 = 1;
/// Node value of land.
pub const NODE_LAND: i16 = i16::MIN;
/// Node value of ocean (water at level 0).
pub const NODE_OCEAN: i16 = i16::MAX;
/// Every node of the tile equals the entry's `value`; no payload.
pub const FLAG_CONSTANT: u8 = 1;
/// The tile has at least one land node (`land_lo`, `land_hi` are valid).
pub const FLAG_HAS_LAND: u8 = 2;
/// The tile has at least one ocean node.
pub const FLAG_HAS_OCEAN: u8 = 4;
/// The tile has at least one inland water node (`lake_lo`, `lake_hi` are valid).
pub const FLAG_HAS_LAKE: u8 = 8;

const HEADER_LEN: usize = 4 + 4 + 4 + 1 + 3 + 8 + 8;
const ENTRY_LEN: usize = 32;

/// One decoded water tile: `(T + 1)^2` nodes, row-major (`j * (T + 1) + i`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaterTile {
    intervals: u32,
    data: Vec<i16>,
}

impl WaterTile {
    pub fn new(intervals: u32, data: Vec<i16>) -> Result<WaterTile, DatasetError> {
        validate_intervals(intervals)?;
        let n = intervals as usize + 1;
        if data.len() != n * n {
            return Err(DatasetError::BadTile(format!(
                "expected {} water nodes, got {}",
                n * n,
                data.len()
            )));
        }
        Ok(WaterTile { intervals, data })
    }

    pub fn constant(intervals: u32, value: i16) -> Result<WaterTile, DatasetError> {
        validate_intervals(intervals)?;
        let n = intervals as usize + 1;
        Ok(WaterTile {
            intervals,
            data: vec![value; n * n],
        })
    }

    pub fn intervals(&self) -> u32 {
        self.intervals
    }

    pub fn nodes(&self) -> usize {
        self.intervals as usize + 1
    }

    pub fn data(&self) -> &[i16] {
        &self.data
    }

    pub fn get(&self, i: u32, j: u32) -> i16 {
        self.data[j as usize * self.nodes() + i as usize]
    }
}

/// One index record of the water pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaterEntry {
    pub raw: u64,
    pub offset: u64,
    pub len: u32,
    pub flags: u8,
    /// The value of a constant tile (zero otherwise).
    pub value: i16,
    /// Smallest and largest height (metres) of the tile's land nodes (valid with
    /// [`FLAG_HAS_LAND`]).
    pub land_lo: i16,
    pub land_hi: i16,
    /// Smallest and largest lake level of the tile (valid with [`FLAG_HAS_LAKE`]).
    pub lake_lo: i16,
    pub lake_hi: i16,
}

/// Encodes `tile`; `land` is the min and max height of its land nodes (`None` without land).
/// Returns the entry (with `raw` and `offset` zero) and the payload.
#[must_use]
pub fn encode_water_tile(tile: &WaterTile, land: Option<(i16, i16)>) -> (WaterEntry, Vec<u8>) {
    let mut flags = 0u8;
    let (mut lake_lo, mut lake_hi) = (i16::MAX, i16::MIN);
    for &v in &tile.data {
        match v {
            NODE_LAND => flags |= FLAG_HAS_LAND,
            NODE_OCEAN => flags |= FLAG_HAS_OCEAN,
            l => {
                flags |= FLAG_HAS_LAKE;
                lake_lo = lake_lo.min(l);
                lake_hi = lake_hi.max(l);
            }
        }
    }
    let (land_lo, land_hi) = land.unwrap_or((0, 0));
    if flags & FLAG_HAS_LAND == 0 {
        debug_assert!(land.is_none());
    }
    if flags & FLAG_HAS_LAKE == 0 {
        (lake_lo, lake_hi) = (0, 0);
    }
    let first = tile.data[0];
    let mut entry = WaterEntry {
        raw: 0,
        offset: 0,
        len: 0,
        flags,
        value: 0,
        land_lo: if flags & FLAG_HAS_LAND != 0 {
            land_lo
        } else {
            0
        },
        land_hi: if flags & FLAG_HAS_LAND != 0 {
            land_hi
        } else {
            0
        },
        lake_lo,
        lake_hi,
    };
    if tile.data.iter().all(|v| *v == first) {
        entry.flags |= FLAG_CONSTANT;
        entry.value = first;
        return (entry, Vec::new());
    }
    let n = tile.nodes();
    let count = n * n;
    let mut raw = vec![0u8; count * 2];
    for j in 0..n {
        for i in 0..n {
            let pred = if i > 0 {
                tile.data[j * n + i - 1]
            } else if j > 0 {
                tile.data[(j - 1) * n]
            } else {
                0
            };
            let delta = tile.data[j * n + i].wrapping_sub(pred) as u16;
            raw[j * n + i] = (delta & 0xff) as u8;
            raw[count + j * n + i] = (delta >> 8) as u8;
        }
    }
    let payload = lz4_flex::block::compress(&raw);
    entry.len = payload.len() as u32;
    (entry, payload)
}

/// Decodes the payload of `entry` (see [`encode_water_tile`]).
pub fn decode_water_tile(
    intervals: u32,
    entry: &WaterEntry,
    payload: &[u8],
) -> Result<WaterTile, DatasetError> {
    if entry.flags & FLAG_CONSTANT != 0 {
        return WaterTile::constant(intervals, entry.value);
    }
    let n = intervals as usize + 1;
    let count = n * n;
    let raw = lz4_flex::block::decompress(payload, count * 2)
        .map_err(|e| DatasetError::BadTile(format!("water lz4: {e}")))?;
    if raw.len() != count * 2 {
        return Err(DatasetError::BadTile(format!(
            "decoded {} water bytes, expected {}",
            raw.len(),
            count * 2
        )));
    }
    let mut data = vec![0i16; count];
    for j in 0..n {
        for i in 0..n {
            let pred = if i > 0 {
                data[j * n + i - 1]
            } else if j > 0 {
                data[(j - 1) * n]
            } else {
                0
            };
            let delta = u16::from(raw[j * n + i]) | (u16::from(raw[count + j * n + i]) << 8);
            data[j * n + i] = pred.wrapping_add(delta as i16);
        }
    }
    WaterTile::new(intervals, data)
}

/// Header of the water index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaterHeader {
    pub tile_intervals: u32,
    /// Deepest tile level (every tile of it has an entry).
    pub finest_level: u8,
    /// Expected length of `water.pack`.
    pub pack_len: u64,
}

/// Parsed water index: entries sorted by raw patch id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaterIndex {
    header: WaterHeader,
    entries: Vec<WaterEntry>,
}

impl WaterIndex {
    pub fn new(
        header: WaterHeader,
        mut entries: Vec<WaterEntry>,
    ) -> Result<WaterIndex, DatasetError> {
        validate_intervals(header.tile_intervals)?;
        entries.sort_by_key(|e| e.raw);
        let mut prev = None;
        for e in &entries {
            if prev == Some(e.raw) {
                return Err(DatasetError::BadIndex(format!(
                    "duplicate water tile {:#x}",
                    e.raw
                )));
            }
            prev = Some(e.raw);
            let id = PatchId::from_raw(e.raw)
                .map_err(|err| DatasetError::BadIndex(format!("water tile id: {err}")))?;
            if id.level() != header.finest_level {
                return Err(DatasetError::BadIndex(format!(
                    "water tile level {} is not the finest level {}",
                    id.level(),
                    header.finest_level
                )));
            }
        }
        Ok(WaterIndex { header, entries })
    }

    pub fn header(&self) -> &WaterHeader {
        &self.header
    }

    pub fn entries(&self) -> &[WaterEntry] {
        &self.entries
    }

    pub fn find(&self, id: PatchId) -> Option<&WaterEntry> {
        self.entries
            .binary_search_by_key(&id.raw(), |e| e.raw)
            .ok()
            .map(|i| &self.entries[i])
    }

    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let h = &self.header;
        let mut out = Vec::with_capacity(HEADER_LEN + self.entries.len() * ENTRY_LEN);
        out.extend_from_slice(&WATER_MAGIC);
        out.extend_from_slice(&WATER_VERSION.to_le_bytes());
        out.extend_from_slice(&h.tile_intervals.to_le_bytes());
        out.push(h.finest_level);
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(&h.pack_len.to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u64).to_le_bytes());
        for e in &self.entries {
            out.extend_from_slice(&e.raw.to_le_bytes());
            out.extend_from_slice(&e.offset.to_le_bytes());
            out.extend_from_slice(&e.len.to_le_bytes());
            out.push(e.flags);
            out.push(0);
            out.extend_from_slice(&e.value.to_le_bytes());
            out.extend_from_slice(&e.land_lo.to_le_bytes());
            out.extend_from_slice(&e.land_hi.to_le_bytes());
            out.extend_from_slice(&e.lake_lo.to_le_bytes());
            out.extend_from_slice(&e.lake_hi.to_le_bytes());
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<WaterIndex, DatasetError> {
        let bad = |m: &str| DatasetError::BadIndex(format!("water index: {m}"));
        if bytes.len() < HEADER_LEN {
            return Err(bad("truncated header"));
        }
        if bytes[0..4] != WATER_MAGIC {
            return Err(bad("bad magic"));
        }
        let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap_or([0; 4]));
        let u64_at = |o: usize| u64::from_le_bytes(bytes[o..o + 8].try_into().unwrap_or([0; 8]));
        let i16_at = |o: usize| i16::from_le_bytes(bytes[o..o + 2].try_into().unwrap_or([0; 2]));
        let version = u32_at(4);
        if version != WATER_VERSION {
            return Err(DatasetError::BadIndex(format!(
                "unsupported water index version {version}"
            )));
        }
        if bytes[13..16] != [0, 0, 0] {
            return Err(bad("reserved bytes are not zero"));
        }
        let header = WaterHeader {
            tile_intervals: u32_at(8),
            finest_level: bytes[12],
            pack_len: u64_at(16),
        };
        let count = usize::try_from(u64_at(24)).map_err(|_| bad("entry count"))?;
        let body = &bytes[HEADER_LEN..];
        if body.len()
            != count
                .checked_mul(ENTRY_LEN)
                .ok_or_else(|| bad("entry count"))?
        {
            return Err(bad("entry table length does not match count"));
        }
        let mut entries = Vec::with_capacity(count);
        for k in 0..count {
            let o = HEADER_LEN + k * ENTRY_LEN;
            entries.push(WaterEntry {
                raw: u64_at(o),
                offset: u64_at(o + 8),
                len: u32_at(o + 16),
                flags: bytes[o + 20],
                value: i16_at(o + 22),
                land_lo: i16_at(o + 24),
                land_hi: i16_at(o + 26),
                lake_lo: i16_at(o + 28),
                lake_hi: i16_at(o + 30),
            });
        }
        if entries.windows(2).any(|w| w[0].raw >= w[1].raw) {
            return Err(bad("entries not strictly sorted by id"));
        }
        WaterIndex::new(header, entries)
    }
}

/// What one tile (or the subtree below one) holds, from the index alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct WaterAgg {
    pub has_land: bool,
    pub has_ocean: bool,
    pub has_lake: bool,
    pub land_lo: i16,
    pub land_hi: i16,
    pub lake_lo: i16,
    pub lake_hi: i16,
}

impl WaterAgg {
    fn of(e: &WaterEntry) -> WaterAgg {
        WaterAgg {
            has_land: e.flags & FLAG_HAS_LAND != 0,
            has_ocean: e.flags & FLAG_HAS_OCEAN != 0,
            has_lake: e.flags & FLAG_HAS_LAKE != 0,
            land_lo: e.land_lo,
            land_hi: e.land_hi,
            lake_lo: e.lake_lo,
            lake_hi: e.lake_hi,
        }
    }

    fn merge(&mut self, o: &WaterAgg) {
        if o.has_land {
            if self.has_land {
                self.land_lo = self.land_lo.min(o.land_lo);
                self.land_hi = self.land_hi.max(o.land_hi);
            } else {
                self.land_lo = o.land_lo;
                self.land_hi = o.land_hi;
            }
            self.has_land = true;
        }
        if o.has_lake {
            if self.has_lake {
                self.lake_lo = self.lake_lo.min(o.lake_lo);
                self.lake_hi = self.lake_hi.max(o.lake_hi);
            } else {
                self.lake_lo = o.lake_lo;
                self.lake_hi = o.lake_hi;
            }
            self.has_lake = true;
        }
        self.has_ocean |= o.has_ocean;
    }
}

/// Class of a surface point (see [`WaterLayer::surface_at`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Class {
    Land,
    Ocean,
    /// Inland water at this level (metres).
    Lake(f64),
}

/// Result of a surface query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub class: Class,
    /// Range of the land heights of the finest tile the point lies in (the drawn land height is
    /// clamped to it, so the bounds of every coarser tile stay sound).
    pub land_lo: f64,
    pub land_hi: f64,
    /// Share (0 to 1) of the four surrounding nodes' bilinear weight that is not land.
    pub water_frac: f64,
    /// Level of the water the point is measured against: the level of the nearest lake node when
    /// one of the four nodes is a lake, else sea level (0). Land near a lake shore is read
    /// against it (plan quick-16, the shoreline field).
    pub ref_level: f64,
}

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

/// An opened water class layer.
pub struct WaterLayer {
    index: WaterIndex,
    source: Box<dyn ByteSource>,
    shift: u8,
    cache: TileCache<WaterTile>,
    /// Aggregate of every tile of every level (the finest level's own entries are in the index).
    agg: BTreeMap<u64, WaterAgg>,
    land_min: i16,
}

fn dot(d: DVec3, b: [i32; 3]) -> f64 {
    d.x * f64::from(b[0]) + d.y * f64::from(b[1]) + d.z * f64::from(b[2])
}

fn axis_frac(a: f64, x: u32, k: u8) -> f64 {
    let g = (1u64 << k) as f64;
    let lo = equal_angle_t((2.0 * f64::from(x) - g) / g);
    let hi = equal_angle_t((2.0 * (f64::from(x) + 1.0) - g) / g);
    ((a - lo) / (hi - lo)).clamp(0.0, 1.0)
}

impl WaterLayer {
    /// Opens `dir/water.idx` and `dir/water.pack`.
    pub fn open(dir: &Path) -> Result<WaterLayer, DatasetError> {
        let index = WaterIndex::from_bytes(&std::fs::read(dir.join(WATER_INDEX_FILE))?)?;
        let file = File::open(dir.join(WATER_PACK_FILE))?;
        let len = file.metadata()?.len();
        WaterLayer::from_parts(
            index,
            Box::new(FileSource {
                file: Mutex::new(file),
                len,
            }),
        )
    }

    pub fn from_memory(index_bytes: &[u8], pack: Vec<u8>) -> Result<WaterLayer, DatasetError> {
        WaterLayer::from_parts(WaterIndex::from_bytes(index_bytes)?, Box::new(pack))
    }

    pub fn from_parts(
        index: WaterIndex,
        source: Box<dyn ByteSource>,
    ) -> Result<WaterLayer, DatasetError> {
        if source.len() != index.header().pack_len {
            return Err(DatasetError::BadIndex(format!(
                "water pack length {} does not match index ({})",
                source.len(),
                index.header().pack_len
            )));
        }
        let shift = index.header().tile_intervals.trailing_zeros() as u8;
        let mut agg: BTreeMap<u64, WaterAgg> = BTreeMap::new();
        let mut land_min = 0i16;
        for e in index.entries() {
            let a = WaterAgg::of(e);
            if a.has_land {
                land_min = land_min.min(a.land_lo);
            }
            if a.has_lake {
                land_min = land_min.min(a.lake_lo);
            }
            let mut id = PatchId::from_raw(e.raw).ok();
            while let Some(cur) = id {
                agg.entry(cur.raw()).or_default().merge(&a);
                id = cur.parent();
            }
        }
        Ok(WaterLayer {
            index,
            source,
            shift,
            cache: TileCache::new(DEFAULT_CACHE_BYTES / 4),
            agg,
            land_min,
        })
    }

    pub fn index(&self) -> &WaterIndex {
        &self.index
    }

    /// Sample level of the nodes (`finest tile level + log2(tile intervals)`).
    pub fn sample_level(&self) -> u8 {
        self.index.header().finest_level + self.shift
    }

    /// Lowest drawn height (land or lake level, metres, at most zero) over the whole layer.
    pub fn land_min(&self) -> f64 {
        f64::from(self.land_min)
    }

    /// Cache hit and miss counters.
    pub fn cache_stats(&self) -> crate::cache::CacheStats {
        self.cache.stats()
    }

    /// Bytes of decoded tiles currently held by the cache.
    pub fn cache_bytes(&self) -> usize {
        self.cache.bytes()
    }

    /// Decodes tile `id` (cached); `None` if absent or unreadable.
    pub fn tile(&self, id: PatchId) -> Option<Arc<WaterTile>> {
        let entry = *self.index.find(id)?;
        if let Some(t) = self.cache.get(id.raw()) {
            return Some(t);
        }
        let decoded = (|| {
            let bytes = if entry.len == 0 {
                Vec::new()
            } else {
                self.source.read_at(entry.offset, entry.len as usize)?
            };
            decode_water_tile(self.index.header().tile_intervals, &entry, &bytes)
        })();
        let t = Arc::new(decoded.ok()?);
        let n = t.nodes();
        self.cache.insert(id.raw(), Arc::clone(&t), n * n * 2 + 64);
        Some(t)
    }

    /// What tile `id` (of any level) and everything below it holds.
    pub fn agg(&self, id: PatchId) -> Option<WaterAgg> {
        self.agg.get(&id.raw()).copied()
    }

    /// Aggregate of the tile that contains `d` at tile level `tile_level` (clamped to the
    /// finest level).
    pub fn agg_at_dir(&self, d: DVec3, tile_level: u8) -> Option<WaterAgg> {
        let t = tile_level.min(self.index.header().finest_level);
        let (x, y) = locate(d, t + self.shift).xy();
        let id = PatchId::new(face_of_dir(d), t, x >> self.shift, y >> self.shift).ok()?;
        self.agg(id)
    }

    /// Whether the node `(gx, gy)` of the finest grid of `face` is not land (indices clamp to the
    /// face); `None` when its tile cannot be read.
    fn node_is_water(&self, face: planetary_core::Face, k: u8, gx: i64, gy: i64) -> Option<bool> {
        let shift = u32::from(self.shift);
        let last = 1i64 << k;
        let (gx, gy) = (gx.clamp(0, last) as u64, gy.clamp(0, last) as u64);
        let lt = (1u64 << (k - self.shift)) - 1;
        let (tx, ty) = ((gx >> shift).min(lt), (gy >> shift).min(lt));
        let id = PatchId::new(face, k - self.shift, tx as u32, ty as u32).ok()?;
        let entry = *self.index.find(id)?;
        let v = if entry.flags & FLAG_CONSTANT != 0 {
            entry.value
        } else {
            self.tile(id)?
                .get((gx - (tx << shift)) as u32, (gy - (ty << shift)) as u32)
        };
        Some(v != NODE_LAND)
    }

    /// Mitchell-Netravali weight of water around the cell `(x, y)` at the fractions `(fu, fv)`,
    /// in `[0, 1]`; `None` when a node's tile cannot be read.
    fn smooth_water(
        &self,
        face: planetary_core::Face,
        k: u8,
        x: u32,
        y: u32,
        fu: f64,
        fv: f64,
    ) -> Option<f64> {
        let kernel = |d: f64| {
            let d = d.abs();
            if d < 1.0 {
                (7.0 * d * d * d - 12.0 * d * d + 16.0 / 3.0) / 6.0
            } else if d < 2.0 {
                (-7.0 / 3.0 * d * d * d + 12.0 * d * d - 20.0 * d + 32.0 / 3.0) / 6.0
            } else {
                0.0
            }
        };
        let taps = |f: f64| [kernel(f + 1.0), kernel(f), kernel(1.0 - f), kernel(2.0 - f)];
        let (wx, wy) = (taps(fu), taps(fv));
        let mut sum = 0.0;
        for (j, wj) in wy.iter().enumerate() {
            for (i, wi) in wx.iter().enumerate() {
                let (gx, gy) = (i64::from(x) + i as i64 - 1, i64::from(y) + j as i64 - 1);
                if self.node_is_water(face, k, gx, gy)? {
                    sum += wi * wj;
                }
            }
        }
        Some(sum.clamp(0.0, 1.0))
    }

    /// Class of the surface at unit direction `d`, given the height `raw` that the pyramid
    /// reads there: the four finest nodes around `d` decide, the sub-node coastline comes from
    /// `raw` (a vertex is ocean when the height is at or below sea level and an ocean node is
    /// among the four, or when all four are ocean). `None` when the tile cannot be read.
    pub fn surface_at(&self, d: DVec3, raw: f64) -> Option<Surface> {
        let k = self.sample_level();
        let face = face_of_dir(d);
        let basis = face.basis();
        let dn = dot(d, basis.n);
        let a = dot(d, basis.u) / dn;
        let b = dot(d, basis.v) / dn;
        let (x, y) = locate(d, k).xy();
        let shift = u32::from(self.shift);
        let id = PatchId::new(face, k - self.shift, x >> shift, y >> shift).ok()?;
        let entry = *self.index.find(id)?;
        let (fu, fv) = (axis_frac(a, x, k), axis_frac(b, y, k));
        let mask = (1u32 << shift) - 1;
        let (i, j) = (x & mask, y & mask);
        let nodes: [i16; 4] = if entry.flags & FLAG_CONSTANT != 0 {
            [entry.value; 4]
        } else {
            let t = self.tile(id)?;
            [
                t.get(i, j),
                t.get(i + 1, j),
                t.get(i, j + 1),
                t.get(i + 1, j + 1),
            ]
        };
        let w = [
            (1.0 - fu) * (1.0 - fv),
            fu * (1.0 - fv),
            (1.0 - fu) * fv,
            fu * fv,
        ];
        let mut w_lake = 0.0;
        let (mut n_land, mut n_ocean) = (0u32, 0u32);
        let (mut best_w, mut best_level) = (-1.0, 0i16);
        for (v, wt) in nodes.iter().zip(w) {
            match *v {
                NODE_LAND => n_land += 1,
                NODE_OCEAN => n_ocean += 1,
                l => {
                    w_lake += wt;
                    if wt > best_w {
                        (best_w, best_level) = (wt, l);
                    }
                }
            }
        }
        let n_lake = 4 - n_land - n_ocean;
        let level = f64::from(best_level);
        // The weight the class nodes give to water, for the shoreline field (not for the class):
        // Mitchell-Netravali (B = C = 1/3) over 4x4 nodes, so a one-node island is a round blob
        // and a staircase of nodes a smooth line, where the bilinear weight draws squares,
        // diamonds and teeth, and a Catmull-Rom kernel rings round small islands.
        let smooth_frac = self.smooth_water(face, k, x, y, fu, fv).unwrap_or_else(|| {
            nodes
                .iter()
                .zip(w)
                .filter(|(v, _)| **v != NODE_LAND)
                .map(|(_, wt)| wt)
                .sum::<f64>()
                .clamp(0.0, 1.0)
        });
        let class = if n_ocean == 4
            || (n_land == 0 && n_ocean > 0 && w_lake < 0.5)
            || (n_ocean > 0 && raw <= 0.0 && w_lake < 0.5)
        {
            Class::Ocean
        } else if n_lake > 0 && n_land > 0 && raw < level - 1.0 {
            // A lake with bathymetry: where the bed lies below the surface the point is water,
            // so the shore follows the contour of the surface level between the nodes, not the
            // node lattice.
            Class::Lake(level)
        } else if n_lake > 0 && n_land > 0 && raw > level + 3.0 {
            Class::Land
        } else if w_lake >= 0.5 || n_land == 0 {
            Class::Lake(level)
        } else {
            Class::Land
        };
        let has_land = entry.flags & FLAG_HAS_LAND != 0;
        Some(Surface {
            class,
            land_lo: if has_land {
                f64::from(entry.land_lo)
            } else {
                raw
            },
            land_hi: if has_land {
                f64::from(entry.land_hi)
            } else {
                raw
            },
            water_frac: smooth_frac,
            ref_level: if n_lake > 0 { level } else { 0.0 },
        })
    }
}

/// One finished tile record for [`write_water_files`].
pub struct WaterRecord {
    pub id: PatchId,
    pub entry: WaterEntry,
    pub payload: Vec<u8>,
}

/// Writes `water.pack` and `water.idx` into `dir` from finished records (any order; the pack
/// is written in ascending id order, so the bytes do not depend on how the records were made).
pub fn write_water_files(
    dir: &Path,
    tile_intervals: u32,
    finest_level: u8,
    mut records: Vec<WaterRecord>,
) -> Result<WaterIndex, DatasetError> {
    use std::io::Write;
    validate_intervals(tile_intervals)?;
    std::fs::create_dir_all(dir)?;
    records.sort_by_key(|r| r.id.raw());
    let mut out = std::io::BufWriter::new(File::create(dir.join(WATER_PACK_FILE))?);
    let mut offset = 0u64;
    let mut entries = Vec::with_capacity(records.len());
    for r in records {
        out.write_all(&r.payload)?;
        let mut e = r.entry;
        e.raw = r.id.raw();
        e.offset = offset;
        e.len = r.payload.len() as u32;
        offset += r.payload.len() as u64;
        entries.push(e);
    }
    out.flush()?;
    let index = WaterIndex::new(
        WaterHeader {
            tile_intervals,
            finest_level,
            pack_len: offset,
        },
        entries,
    )?;
    std::fs::write(dir.join(WATER_INDEX_FILE), index.to_bytes())?;
    Ok(index)
}
