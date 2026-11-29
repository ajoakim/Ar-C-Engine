//! Colour layer of a dataset pyramid (ADR-0021 item 3, plan 14-03): RGB8 tiles on the same cube-face
//! tile lattice as the height tiles, stored as a sidecar (`colour.idx` and `colour.pack`) beside an
//! unchanged height pack, so colour can be added to an existing bake without rebaking heights and
//! old height-only packs load exactly as before.
//!
//! Tile `(face, t, x, y)` holds `(T + 1) x (T + 1)` vertex-registered RGB nodes at the same
//! lattice points as the height tile, so edge nodes are shared bit for bit between neighbouring
//! tiles and across face edges. The colour pyramid may stop at a coarser level than the heights
//! (the source image is usually coarser than the finest height level); readers clamp.
//!
//! Colour space: tiles store sRGB-encoded bytes. All averaging (the bake's footprint filter, the
//! pyramid low-pass and the reader's interpolation) is done in "linear light" approximated by
//! gamma 2 (`lin = c * c`, `c = sqrt(lin)`), which keeps every step exact-op (ADR-0008) and is a
//! good stand-in for the sRGB curve when averaging. Bytes are rounded half up.
//!
//! Payload codec: per channel a horizontal-delta byte plane (the first node of a row is predicted
//! by the first node of the row above), the three planes concatenated, pure-Rust LZ4 block. A tile
//! whose nodes all equal one colour stores no payload (flag [`FLAG_CONSTANT`], colour in the
//! index entry).
//!
//! `colour.idx` (little endian): magic `PCLX` | version u32 | tile intervals u32 | finest level u8
//! | 3 reserved | pack length u64 | height manifest hash 32 bytes | entry count u64, then 24-byte
//! entries: raw id u64 | offset u64 | length u32 | flags u8 | r g b.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use engine_sdk::DVec3;
use planetary_core::{Face, MAX_LEVEL, PatchId, equal_angle_t, face_of_dir, locate, vertex_dir};

use crate::error::DatasetError;
use crate::reader::ByteSource;
use crate::tile::validate_intervals;

/// Colour index file name inside a dataset directory.
pub const COLOUR_INDEX_FILE: &str = "colour.idx";
/// Colour pack file name inside a dataset directory.
pub const COLOUR_PACK_FILE: &str = "colour.pack";
/// Water colour layer (index and pack): the image with land pixels replaced by the nearest water
/// colour, so a water vertex never samples land colour at a coast. Optional; a pack with only
/// `colour.idx` uses that layer for water too.
pub const COLOUR_WATER_INDEX_FILE: &str = "colour_water.idx";
pub const COLOUR_WATER_PACK_FILE: &str = "colour_water.pack";
/// Colour index magic.
pub const COLOUR_MAGIC: [u8; 4] = *b"PCLX";
/// Colour index format version.
pub const COLOUR_VERSION: u32 = 1;
/// Tile has a single colour, no payload bytes.
pub const FLAG_CONSTANT: u8 = 1;

const HEADER_LEN: usize = 4 + 4 + 4 + 1 + 3 + 8 + 32 + 8;
const ENTRY_LEN: usize = 24;

/// Gamma-2 "linear" value of an sRGB byte (0..=65025).
#[must_use]
pub fn to_lin(c: u8) -> u32 {
    u32::from(c) * u32::from(c)
}

/// Inverse of [`to_lin`] for a (possibly fractional) linear value, rounded half up.
#[must_use]
pub fn from_lin(l: f64) -> u8 {
    if l <= 0.0 {
        return 0;
    }
    let v = (l.sqrt() + 0.5).floor();
    if v >= 255.0 { 255 } else { v as u8 }
}

/// One decoded colour tile: `(T + 1)^2` RGB nodes, row-major (`j * (T + 1) + i`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColourTile {
    intervals: u32,
    data: Vec<[u8; 3]>,
}

impl ColourTile {
    pub fn new(intervals: u32, data: Vec<[u8; 3]>) -> Result<ColourTile, DatasetError> {
        validate_intervals(intervals)?;
        let n = intervals as usize + 1;
        if data.len() != n * n {
            return Err(DatasetError::BadTile(format!(
                "expected {} colour nodes, got {}",
                n * n,
                data.len()
            )));
        }
        Ok(ColourTile { intervals, data })
    }

    pub fn constant(intervals: u32, rgb: [u8; 3]) -> Result<ColourTile, DatasetError> {
        validate_intervals(intervals)?;
        let n = intervals as usize + 1;
        Ok(ColourTile {
            intervals,
            data: vec![rgb; n * n],
        })
    }

    pub fn intervals(&self) -> u32 {
        self.intervals
    }

    pub fn nodes(&self) -> usize {
        self.intervals as usize + 1
    }

    pub fn data(&self) -> &[[u8; 3]] {
        &self.data
    }

    pub fn get(&self, i: u32, j: u32) -> [u8; 3] {
        self.data[j as usize * self.nodes() + i as usize]
    }

    /// `Some(rgb)` when every node has the same colour.
    pub fn uniform(&self) -> Option<[u8; 3]> {
        let first = self.data[0];
        self.data.iter().all(|c| *c == first).then_some(first)
    }
}

fn predictor(plane: &[u8], n: usize, i: usize, j: usize) -> u8 {
    if i > 0 {
        plane[j * n + i - 1]
    } else if j > 0 {
        plane[(j - 1) * n]
    } else {
        0
    }
}

/// One index record of the colour pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColourEntry {
    pub raw: u64,
    pub offset: u64,
    pub len: u32,
    /// [`FLAG_CONSTANT`].
    pub flags: u8,
    /// The colour of a constant tile (zero otherwise).
    pub rgb: [u8; 3],
}

/// Encodes `tile`; returns the entry fields `(flags, rgb, payload)`.
#[must_use]
pub fn encode_colour_tile(tile: &ColourTile) -> (u8, [u8; 3], Vec<u8>) {
    if let Some(rgb) = tile.uniform() {
        return (FLAG_CONSTANT, rgb, Vec::new());
    }
    let n = tile.nodes();
    let count = n * n;
    let mut raw = vec![0u8; count * 3];
    for ch in 0..3 {
        let plane: Vec<u8> = tile.data.iter().map(|c| c[ch]).collect();
        for j in 0..n {
            for i in 0..n {
                raw[ch * count + j * n + i] =
                    plane[j * n + i].wrapping_sub(predictor(&plane, n, i, j));
            }
        }
    }
    (0, [0; 3], lz4_flex::block::compress(&raw))
}

/// Decodes the payload of `entry` (see [`encode_colour_tile`]).
pub fn decode_colour_tile(
    intervals: u32,
    entry: &ColourEntry,
    payload: &[u8],
) -> Result<ColourTile, DatasetError> {
    if entry.flags & FLAG_CONSTANT != 0 {
        return ColourTile::constant(intervals, entry.rgb);
    }
    let n = intervals as usize + 1;
    let count = n * n;
    let want = count * 3;
    let raw = lz4_flex::block::decompress(payload, want)
        .map_err(|e| DatasetError::BadTile(format!("colour lz4: {e}")))?;
    if raw.len() != want {
        return Err(DatasetError::BadTile(format!(
            "decoded {} colour bytes, expected {want}",
            raw.len()
        )));
    }
    let mut data = vec![[0u8; 3]; count];
    for ch in 0..3 {
        let mut plane = vec![0u8; count];
        for j in 0..n {
            for i in 0..n {
                let pred = predictor(&plane, n, i, j);
                plane[j * n + i] = pred.wrapping_add(raw[ch * count + j * n + i]);
            }
        }
        for (k, v) in plane.iter().enumerate() {
            data[k][ch] = *v;
        }
    }
    ColourTile::new(intervals, data)
}

/// Header of the colour index.
#[derive(Clone, Debug, PartialEq)]
pub struct ColourHeader {
    pub tile_intervals: u32,
    /// Deepest colour tile level.
    pub finest_level: u8,
    /// Expected length of `colour.pack`.
    pub pack_len: u64,
    /// Manifest hash of the height pack the colour was baked beside (provenance only).
    pub height_manifest_hash: [u8; 32],
}

/// Parsed colour index: entries sorted by raw patch id.
#[derive(Clone, Debug, PartialEq)]
pub struct ColourIndex {
    header: ColourHeader,
    entries: Vec<ColourEntry>,
}

impl ColourIndex {
    pub fn new(
        header: ColourHeader,
        mut entries: Vec<ColourEntry>,
    ) -> Result<ColourIndex, DatasetError> {
        validate_intervals(header.tile_intervals)?;
        entries.sort_by_key(|e| e.raw);
        let mut prev = None;
        for e in &entries {
            if prev == Some(e.raw) {
                return Err(DatasetError::BadIndex(format!(
                    "duplicate colour tile {:#x}",
                    e.raw
                )));
            }
            prev = Some(e.raw);
            let id = PatchId::from_raw(e.raw)
                .map_err(|err| DatasetError::BadIndex(format!("colour tile id: {err}")))?;
            if id.level() > header.finest_level {
                return Err(DatasetError::BadIndex(format!(
                    "colour tile level {} above finest level {}",
                    id.level(),
                    header.finest_level
                )));
            }
        }
        Ok(ColourIndex { header, entries })
    }

    pub fn header(&self) -> &ColourHeader {
        &self.header
    }

    pub fn entries(&self) -> &[ColourEntry] {
        &self.entries
    }

    pub fn find(&self, id: PatchId) -> Option<&ColourEntry> {
        self.entries
            .binary_search_by_key(&id.raw(), |e| e.raw)
            .ok()
            .map(|i| &self.entries[i])
    }

    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let h = &self.header;
        let mut out = Vec::with_capacity(HEADER_LEN + self.entries.len() * ENTRY_LEN);
        out.extend_from_slice(&COLOUR_MAGIC);
        out.extend_from_slice(&COLOUR_VERSION.to_le_bytes());
        out.extend_from_slice(&h.tile_intervals.to_le_bytes());
        out.push(h.finest_level);
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(&h.pack_len.to_le_bytes());
        out.extend_from_slice(&h.height_manifest_hash);
        out.extend_from_slice(&(self.entries.len() as u64).to_le_bytes());
        for e in &self.entries {
            out.extend_from_slice(&e.raw.to_le_bytes());
            out.extend_from_slice(&e.offset.to_le_bytes());
            out.extend_from_slice(&e.len.to_le_bytes());
            out.push(e.flags);
            out.extend_from_slice(&e.rgb);
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<ColourIndex, DatasetError> {
        let bad = |m: &str| DatasetError::BadIndex(format!("colour index: {m}"));
        if bytes.len() < HEADER_LEN {
            return Err(bad("truncated header"));
        }
        if bytes[0..4] != COLOUR_MAGIC {
            return Err(bad("bad magic"));
        }
        let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap_or([0; 4]));
        let u64_at = |o: usize| u64::from_le_bytes(bytes[o..o + 8].try_into().unwrap_or([0; 8]));
        let version = u32_at(4);
        if version != COLOUR_VERSION {
            return Err(DatasetError::BadIndex(format!(
                "unsupported colour index version {version}"
            )));
        }
        if bytes[13..16] != [0, 0, 0] {
            return Err(bad("reserved bytes are not zero"));
        }
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&bytes[24..56]);
        let header = ColourHeader {
            tile_intervals: u32_at(8),
            finest_level: bytes[12],
            pack_len: u64_at(16),
            height_manifest_hash: hash,
        };
        let count = usize::try_from(u64_at(56)).map_err(|_| bad("entry count"))?;
        let body = &bytes[HEADER_LEN..];
        if body.len()
            != count
                .checked_mul(ENTRY_LEN)
                .ok_or_else(|| bad("entry count"))?
        {
            return Err(bad("entry table length does not match count"));
        }
        let mut entries = Vec::with_capacity(count);
        for c in body.as_chunks::<ENTRY_LEN>().0 {
            entries.push(ColourEntry {
                raw: u64::from_le_bytes(c[0..8].try_into().unwrap_or([0; 8])),
                offset: u64::from_le_bytes(c[8..16].try_into().unwrap_or([0; 8])),
                len: u32::from_le_bytes(c[16..20].try_into().unwrap_or([0; 4])),
                flags: c[20],
                rgb: [c[21], c[22], c[23]],
            });
        }
        if entries.windows(2).any(|w| w[0].raw >= w[1].raw) {
            return Err(bad("entries not strictly sorted by id"));
        }
        ColourIndex::new(header, entries)
    }
}

// ---------------------------------------------------------------------------------------------
// Builder
// ---------------------------------------------------------------------------------------------

/// Supplies finest-level colour tiles. Must be a pure function of the id (and fixed inputs).
pub trait ColourTileSource: Sync {
    fn finest_tile(&self, id: PatchId) -> Result<ColourTile, DatasetError>;
}

impl<F> ColourTileSource for F
where
    F: Fn(PatchId) -> Result<ColourTile, DatasetError> + Sync,
{
    fn finest_tile(&self, id: PatchId) -> Result<ColourTile, DatasetError> {
        self(id)
    }
}

/// Colour builder parameters.
#[derive(Clone, Debug)]
pub struct ColourBuildConfig {
    pub tile_intervals: u32,
    /// Deepest colour tile level; every tile of this level is requested from the source.
    pub finest_level: u8,
    /// Worker threads (at least 1). Output is identical for any value.
    pub workers: usize,
    /// Manifest hash of the height pack, recorded in the header.
    pub height_manifest_hash: [u8; 32],
}

fn union_lin(children: &[&ColourTile; 4], t: u32, u: u32, v: u32, ch: usize) -> u32 {
    let cx = usize::from(u >= t);
    let cy = usize::from(v >= t);
    to_lin(children[cy * 2 + cx].get(u - t * cx as u32, v - t * cy as u32)[ch])
}

/// Coarse tile of the four children (order of `PatchId::children`): the separable `[1 2 1]`
/// low-pass of the heights, in gamma-2 linear light. Nodes on a tile edge are filtered along the
/// edge only and corners are copied, so shared nodes stay bit-identical at every level.
pub fn downsample_colour(children: &[&ColourTile; 4]) -> Result<ColourTile, DatasetError> {
    let t = children[0].intervals();
    let n = t as usize + 1;
    let mut data = Vec::with_capacity(n * n);
    for j in 0..=t {
        for i in 0..=t {
            let (u, v) = (2 * i, 2 * j);
            let edge_x = i == 0 || i == t;
            let edge_y = j == 0 || j == t;
            let mut px = [0u8; 3];
            for (ch, out) in px.iter_mut().enumerate() {
                let at = |du: i32, dv: i32| {
                    union_lin(
                        children,
                        t,
                        (u as i32 + du) as u32,
                        (v as i32 + dv) as u32,
                        ch,
                    )
                };
                *out = if edge_x && edge_y {
                    children[usize::from(v >= t) * 2 + usize::from(u >= t)]
                        .get(u - t * u32::from(u >= t), v - t * u32::from(v >= t))[ch]
                } else if edge_x {
                    from_lin(f64::from(at(0, -1) + 2 * at(0, 0) + at(0, 1)) / 4.0)
                } else if edge_y {
                    from_lin(f64::from(at(-1, 0) + 2 * at(0, 0) + at(1, 0)) / 4.0)
                } else {
                    let mut s = 0u32;
                    for (dv, wv) in [(-1i32, 1u32), (0, 2), (1, 1)] {
                        for (du, wu) in [(-1i32, 1u32), (0, 2), (1, 1)] {
                            s += wu * wv * at(du, dv);
                        }
                    }
                    from_lin(f64::from(s) / 16.0)
                };
            }
            data.push(px);
        }
    }
    ColourTile::new(t, data)
}

/// Builds the whole colour pyramid in memory, streams `colour.pack` to `pack_out` and returns the
/// index. The finest level is computed in parallel (any worker count gives the same bytes); the
/// coarser levels follow serially and tiles are written in ascending id order.
pub fn build_colour_pyramid<W: Write>(
    cfg: &ColourBuildConfig,
    source: &dyn ColourTileSource,
    pack_out: &mut W,
) -> Result<ColourIndex, DatasetError> {
    validate_intervals(cfg.tile_intervals)?;
    let shift = cfg.tile_intervals.trailing_zeros();
    if u32::from(cfg.finest_level) + shift > u32::from(MAX_LEVEL) {
        return Err(DatasetError::Config(format!(
            "colour finest level {} with {} intervals exceeds the lattice depth",
            cfg.finest_level, cfg.tile_intervals
        )));
    }
    let ids: Vec<PatchId> = PatchId::level_iter(cfg.finest_level).collect();
    let next = AtomicUsize::new(0);
    let failure: Mutex<Option<DatasetError>> = Mutex::new(None);
    let results: Mutex<Vec<(usize, ColourTile)>> = Mutex::new(Vec::with_capacity(ids.len()));
    std::thread::scope(|scope| {
        for _ in 0..cfg.workers.max(1) {
            scope.spawn(|| {
                let mut local = Vec::new();
                loop {
                    if failure.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
                        break;
                    }
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&id) = ids.get(k) else { break };
                    match source.finest_tile(id) {
                        Ok(t) if t.intervals() == cfg.tile_intervals => local.push((k, t)),
                        Ok(t) => {
                            let mut f = failure.lock().unwrap_or_else(|p| p.into_inner());
                            f.get_or_insert(DatasetError::Source(format!(
                                "colour tile {:#x}: source returned {} intervals, expected {}",
                                id.raw(),
                                t.intervals(),
                                cfg.tile_intervals
                            )));
                            break;
                        }
                        Err(e) => {
                            let mut f = failure.lock().unwrap_or_else(|p| p.into_inner());
                            f.get_or_insert(e);
                            break;
                        }
                    }
                }
                results
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .extend(local);
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(e);
    }
    let mut all: BTreeMap<u64, ColourTile> = BTreeMap::new();
    let mut cur: BTreeMap<u64, ColourTile> = BTreeMap::new();
    for (k, t) in results.into_inner().unwrap_or_else(|p| p.into_inner()) {
        cur.insert(ids[k].raw(), t);
    }
    for level in (0..cfg.finest_level).rev() {
        let mut parents: BTreeMap<u64, ColourTile> = BTreeMap::new();
        for pid in PatchId::level_iter(level) {
            let kids = pid
                .children()
                .ok_or_else(|| DatasetError::Config("level beyond MAX_LEVEL".into()))?;
            let get = |c: usize| {
                cur.get(&kids[c].raw())
                    .ok_or_else(|| DatasetError::Config("missing colour child tile".into()))
            };
            let refs = [get(0)?, get(1)?, get(2)?, get(3)?];
            parents.insert(pid.raw(), downsample_colour(&refs)?);
        }
        all.append(&mut cur);
        cur = parents;
    }
    all.append(&mut cur);
    let mut entries = Vec::with_capacity(all.len());
    let mut offset = 0u64;
    for (raw, tile) in &all {
        let (flags, rgb, payload) = encode_colour_tile(tile);
        pack_out.write_all(&payload)?;
        entries.push(ColourEntry {
            raw: *raw,
            offset,
            len: payload.len() as u32,
            flags,
            rgb,
        });
        offset += payload.len() as u64;
    }
    ColourIndex::new(
        ColourHeader {
            tile_intervals: cfg.tile_intervals,
            finest_level: cfg.finest_level,
            pack_len: offset,
            height_manifest_hash: cfg.height_manifest_hash,
        },
        entries,
    )
}

/// Builds the colour pyramid into `dir` (`colour.idx`, `colour.pack`); the height files are not
/// touched.
pub fn write_colour_dir(
    dir: &Path,
    cfg: &ColourBuildConfig,
    source: &dyn ColourTileSource,
) -> Result<ColourIndex, DatasetError> {
    write_colour_files(dir, COLOUR_INDEX_FILE, COLOUR_PACK_FILE, cfg, source)
}

/// Like [`write_colour_dir`] with explicit file names (the water layer uses its own pair).
pub fn write_colour_files(
    dir: &Path,
    index_file: &str,
    pack_file: &str,
    cfg: &ColourBuildConfig,
    source: &dyn ColourTileSource,
) -> Result<ColourIndex, DatasetError> {
    std::fs::create_dir_all(dir)?;
    let file = File::create(dir.join(pack_file))?;
    let mut w = std::io::BufWriter::new(file);
    let index = build_colour_pyramid(cfg, source, &mut w)?;
    w.flush()?;
    std::fs::write(dir.join(index_file), index.to_bytes())?;
    Ok(index)
}

/// Samples `f` (linear-ish `[0, 1]` per channel is the caller's business: values are sRGB bytes
/// as `f64` 0..=255) at every node direction of tile `id`. Test helper.
pub fn colour_tile_from_fn<F: Fn(DVec3) -> [f64; 3]>(
    id: PatchId,
    intervals: u32,
    f: F,
) -> Result<ColourTile, DatasetError> {
    validate_intervals(intervals)?;
    let n = intervals as usize + 1;
    let mut data = Vec::with_capacity(n * n);
    for j in 0..=intervals {
        for i in 0..=intervals {
            let c = f(vertex_dir(id, intervals, i, j));
            data.push(c.map(|v| (v + 0.5).floor().clamp(0.0, 255.0) as u8));
        }
    }
    ColourTile::new(intervals, data)
}

// ---------------------------------------------------------------------------------------------
// Reader
// ---------------------------------------------------------------------------------------------

use std::collections::VecDeque;
use std::sync::Arc;

const CACHE_TILES: usize = 16;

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

/// An opened colour pyramid.
pub struct ColourLayer {
    index: ColourIndex,
    source: Box<dyn ByteSource>,
    shift: u8,
    cache: Mutex<VecDeque<(u64, Arc<ColourTile>)>>,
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

impl ColourLayer {
    /// Opens `dir/colour.idx` and `dir/colour.pack`.
    pub fn open(dir: &Path) -> Result<ColourLayer, DatasetError> {
        ColourLayer::open_files(dir, COLOUR_INDEX_FILE, COLOUR_PACK_FILE)
    }

    /// Opens a layer stored under explicit file names.
    pub fn open_files(
        dir: &Path,
        index_file: &str,
        pack_file: &str,
    ) -> Result<ColourLayer, DatasetError> {
        let index = ColourIndex::from_bytes(&std::fs::read(dir.join(index_file))?)?;
        let file = File::open(dir.join(pack_file))?;
        let len = file.metadata()?.len();
        ColourLayer::from_parts(
            index,
            Box::new(FileSource {
                file: Mutex::new(file),
                len,
            }),
        )
    }

    pub fn from_memory(index_bytes: &[u8], pack: Vec<u8>) -> Result<ColourLayer, DatasetError> {
        ColourLayer::from_parts(ColourIndex::from_bytes(index_bytes)?, Box::new(pack))
    }

    pub fn from_parts(
        index: ColourIndex,
        source: Box<dyn ByteSource>,
    ) -> Result<ColourLayer, DatasetError> {
        if source.len() != index.header().pack_len {
            return Err(DatasetError::BadIndex(format!(
                "colour pack length {} does not match index ({})",
                source.len(),
                index.header().pack_len
            )));
        }
        let shift = index.header().tile_intervals.trailing_zeros() as u8;
        Ok(ColourLayer {
            index,
            source,
            shift,
            cache: Mutex::new(VecDeque::new()),
        })
    }

    pub fn index(&self) -> &ColourIndex {
        &self.index
    }

    /// Smallest sample level (`log2(tile intervals)`).
    pub fn min_sample_level(&self) -> u8 {
        self.shift
    }

    /// Deepest sample level of the colour pyramid.
    pub fn max_sample_level(&self) -> u8 {
        self.index.header().finest_level + self.shift
    }

    /// Decodes tile `id` (cached); `None` if absent or unreadable.
    pub fn tile(&self, id: PatchId) -> Option<Arc<ColourTile>> {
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
            decode_colour_tile(self.index.header().tile_intervals, &entry, &bytes)
        })();
        let t = Arc::new(decoded.ok()?);
        let mut c = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        if c.len() >= CACHE_TILES {
            c.pop_front();
        }
        c.push_back((id.raw(), Arc::clone(&t)));
        Some(t)
    }

    /// Stored colour of lattice node `(gu, gv)` of `face` at sample level `k`, exactly.
    pub fn node(&self, face: Face, gu: u64, gv: u64, k: u8) -> Option<[u8; 3]> {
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
        Some(tile.get((gu - (tx << shift)) as u32, (gv - (ty << shift)) as u32))
    }

    /// Colour at unit direction `d`, bilinear between the four nodes of the lattice cell at
    /// sample level `sample_level` (clamped to the available range) in gamma-2 linear light.
    /// A missing tile falls back to the nearest coarser level that has one.
    pub fn colour_at_dir(&self, d: DVec3, sample_level: u8) -> Option<[u8; 3]> {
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
            let Ok(id) = PatchId::new(face, kk - self.shift, cx >> shift, cy >> shift) else {
                continue;
            };
            let Some(tile) = self.tile(id) else { continue };
            let mask = (1u32 << shift) - 1;
            let (i, j) = (cx & mask, cy & mask);
            let (fu, fv) = (axis_frac(a, cx, kk), axis_frac(b, cy, kk));
            let mut out = [0u8; 3];
            for (ch, o) in out.iter_mut().enumerate() {
                let l = |di: u32, dj: u32| f64::from(to_lin(tile.get(i + di, j + dj)[ch]));
                let bottom = l(0, 0) * (1.0 - fu) + l(1, 0) * fu;
                let top = l(0, 1) * (1.0 - fu) + l(1, 1) * fu;
                *o = from_lin(bottom * (1.0 - fv) + top * fv);
            }
            return Some(out);
        }
        None
    }
}
