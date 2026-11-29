//! Pyramid index: header plus one fixed-size entry per tile, sorted by `PatchId::raw()`.
//!
//! Binary layout (little endian):
//! header = magic `PDIX` | version u32 | tile intervals u32 | finest level u8 | datum u8 (0 = sphere)
//! | 2 reserved bytes | radius f64 | pack length u64 | manifest hash 32 bytes | entry count u64,
//! followed by `count` entries of 27 bytes: raw id u64 | offset u64 | length u32 | min i16 |
//! max i16 | flags u8 | mip error u16.

use planetary_core::PatchId;

use crate::error::DatasetError;
use crate::tile::validate_intervals;

/// Index magic.
pub const INDEX_MAGIC: [u8; 4] = *b"PDIX";
/// Index format version.
pub const INDEX_VERSION: u32 = 1;
/// Datum flag: heights are metres above a sphere (ADR-0021 decision 7).
pub const DATUM_SPHERE: u8 = 0;

const HEADER_LEN: usize = 4 + 4 + 4 + 1 + 1 + 2 + 8 + 8 + 32 + 8;
const ENTRY_LEN: usize = 27;

/// Index header.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexHeader {
    /// Intervals per tile edge (power of two, 4..=256).
    pub tile_intervals: u32,
    /// Deepest tile level present.
    pub finest_level: u8,
    /// [`DATUM_SPHERE`].
    pub datum: u8,
    /// Sphere radius in metres the heights refer to.
    pub radius_m: f64,
    /// Expected length of the pack file.
    pub pack_len: u64,
    /// SHA-256 of the bake manifest (all zero when unknown).
    pub manifest_hash: [u8; 32],
}

/// One tile record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexEntry {
    pub raw: u64,
    pub offset: u64,
    pub len: u32,
    /// Minimum node height of the tile (metres); the value of a constant tile.
    pub min: i16,
    /// Maximum node height of the tile (metres).
    pub max: i16,
    /// [`crate::codec::FLAG_CONSTANT`].
    pub flags: u8,
    /// Maximum absolute difference between the tile and the bilinear upsample of its parent
    /// (metres, rounded up, saturating); 0 for level 0.
    pub mip_error: u16,
}

/// Parsed index with the per-level residual table.
#[derive(Clone, Debug, PartialEq)]
pub struct Index {
    header: IndexHeader,
    entries: Vec<IndexEntry>,
    level_mip: Vec<u16>,
    extent: (i16, i16),
}

impl Index {
    /// Builds an index; `entries` are sorted and checked (unique, valid ids, level range).
    pub fn new(header: IndexHeader, mut entries: Vec<IndexEntry>) -> Result<Index, DatasetError> {
        validate_intervals(header.tile_intervals)?;
        entries.sort_by_key(|e| e.raw);
        let mut level_mip = vec![0u16; usize::from(header.finest_level) + 1];
        let mut extent = (i16::MAX, i16::MIN);
        let mut prev: Option<u64> = None;
        for e in &entries {
            if prev == Some(e.raw) {
                return Err(DatasetError::BadIndex(format!(
                    "duplicate tile {:#x}",
                    e.raw
                )));
            }
            prev = Some(e.raw);
            let id = PatchId::from_raw(e.raw)
                .map_err(|err| DatasetError::BadIndex(format!("tile id: {err}")))?;
            if id.level() > header.finest_level {
                return Err(DatasetError::BadIndex(format!(
                    "tile level {} above finest level {}",
                    id.level(),
                    header.finest_level
                )));
            }
            if e.min > e.max {
                return Err(DatasetError::BadIndex(format!(
                    "tile {:#x}: min > max",
                    e.raw
                )));
            }
            let slot = &mut level_mip[usize::from(id.level())];
            *slot = (*slot).max(e.mip_error);
            extent = (extent.0.min(e.min), extent.1.max(e.max));
        }
        if entries.is_empty() {
            extent = (0, 0);
        }
        Ok(Index {
            header,
            entries,
            level_mip,
            extent,
        })
    }

    pub fn header(&self) -> &IndexHeader {
        &self.header
    }

    pub fn entries(&self) -> &[IndexEntry] {
        &self.entries
    }

    /// Entry of tile `id` (binary search by raw id).
    pub fn find(&self, id: PatchId) -> Option<&IndexEntry> {
        self.entries
            .binary_search_by_key(&id.raw(), |e| e.raw)
            .ok()
            .map(|i| &self.entries[i])
    }

    /// Position of tile `id` in [`Index::entries`] (binary search by raw id).
    pub fn position(&self, id: PatchId) -> Option<usize> {
        self.entries.binary_search_by_key(&id.raw(), |e| e.raw).ok()
    }

    /// Maximum `mip_error` over all tiles of `tile_level` (0 above the finest level).
    pub fn level_mip_error(&self, tile_level: u8) -> u16 {
        self.level_mip
            .get(usize::from(tile_level))
            .copied()
            .unwrap_or(0)
    }

    /// Smallest and largest node height of any tile.
    pub fn extent(&self) -> (i16, i16) {
        self.extent
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let h = &self.header;
        let mut out = Vec::with_capacity(HEADER_LEN + self.entries.len() * ENTRY_LEN);
        out.extend_from_slice(&INDEX_MAGIC);
        out.extend_from_slice(&INDEX_VERSION.to_le_bytes());
        out.extend_from_slice(&h.tile_intervals.to_le_bytes());
        out.push(h.finest_level);
        out.push(h.datum);
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&h.radius_m.to_bits().to_le_bytes());
        out.extend_from_slice(&h.pack_len.to_le_bytes());
        out.extend_from_slice(&h.manifest_hash);
        out.extend_from_slice(&(self.entries.len() as u64).to_le_bytes());
        for e in &self.entries {
            out.extend_from_slice(&e.raw.to_le_bytes());
            out.extend_from_slice(&e.offset.to_le_bytes());
            out.extend_from_slice(&e.len.to_le_bytes());
            out.extend_from_slice(&e.min.to_le_bytes());
            out.extend_from_slice(&e.max.to_le_bytes());
            out.push(e.flags);
            out.extend_from_slice(&e.mip_error.to_le_bytes());
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Index, DatasetError> {
        let bad = |m: &str| DatasetError::BadIndex(m.to_string());
        if bytes.len() < HEADER_LEN {
            return Err(bad("truncated header"));
        }
        if bytes[0..4] != INDEX_MAGIC {
            return Err(bad("bad magic"));
        }
        let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap_or([0; 4]));
        let u64_at = |o: usize| u64::from_le_bytes(bytes[o..o + 8].try_into().unwrap_or([0; 8]));
        let version = u32_at(4);
        if version != INDEX_VERSION {
            return Err(DatasetError::BadIndex(format!(
                "unsupported version {version}"
            )));
        }
        let mut manifest_hash = [0u8; 32];
        manifest_hash.copy_from_slice(&bytes[32..64]);
        let header = IndexHeader {
            tile_intervals: u32_at(8),
            finest_level: bytes[12],
            datum: bytes[13],
            radius_m: f64::from_bits(u64_at(16)),
            pack_len: u64_at(24),
            manifest_hash,
        };
        let count = usize::try_from(u64_at(64)).map_err(|_| bad("entry count"))?;
        let body = &bytes[HEADER_LEN..];
        if body.len()
            != count
                .checked_mul(ENTRY_LEN)
                .ok_or_else(|| bad("entry count"))?
        {
            return Err(bad("entry table length does not match count"));
        }
        let mut entries = Vec::with_capacity(count);
        let (records, _) = body.as_chunks::<ENTRY_LEN>();
        for c in records {
            entries.push(IndexEntry {
                raw: u64::from_le_bytes(c[0..8].try_into().unwrap_or([0; 8])),
                offset: u64::from_le_bytes(c[8..16].try_into().unwrap_or([0; 8])),
                len: u32::from_le_bytes(c[16..20].try_into().unwrap_or([0; 4])),
                min: i16::from_le_bytes([c[20], c[21]]),
                max: i16::from_le_bytes([c[22], c[23]]),
                flags: c[24],
                mip_error: u16::from_le_bytes([c[25], c[26]]),
            });
        }
        if entries.windows(2).any(|w| w[0].raw >= w[1].raw) {
            return Err(bad("entries not strictly sorted by id"));
        }
        Index::new(header, entries)
    }
}
