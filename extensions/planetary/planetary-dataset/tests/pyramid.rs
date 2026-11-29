//! Pyramid format, builder and reader tests on an analytic (polynomial) field.

use std::collections::HashMap;

use engine_sdk::DVec3;
use planetary_core::{Face, PatchId, lattice_dir, vertex_dir};
use planetary_dataset::build::{BuildConfig, build_pyramid, quantise, tile_from_fn};
use planetary_dataset::codec::{FLAG_CONSTANT, decode_tile, encode_tile};
use planetary_dataset::{Dataset, HeightProvider, Index, IndexEntry, Tile};

const T: u32 = 16;
const FINEST: u8 = 3;

/// Smooth polynomial field in metres (no trigonometry).
fn field(d: DVec3) -> f64 {
    3000.0 * d.x + 2000.0 * d.y * d.z - 1500.0 * d.x * d.y * d.z + 500.0 * d.z * d.z
}

fn cfg(workers: usize) -> BuildConfig {
    BuildConfig {
        tile_intervals: T,
        finest_level: FINEST,
        workers,
        radius_m: 6_371_000.0,
        manifest_hash: [7; 32],
    }
}

fn build(workers: usize, f: fn(DVec3) -> f64) -> (Vec<u8>, Vec<u8>) {
    let source = move |id: PatchId| tile_from_fn(id, T, f);
    let mut pack = Vec::new();
    let index = build_pyramid(&cfg(workers), &source, &mut pack).expect("build");
    (index.to_bytes(), pack)
}

fn dataset() -> Dataset {
    let (index, pack) = build(1, field);
    Dataset::from_memory(&index, pack).expect("open")
}

struct Lcg(u64);
impl Lcg {
    fn next_f64(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn dir(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(
                self.next_f64() * 2.0 - 1.0,
                self.next_f64() * 2.0 - 1.0,
                self.next_f64() * 2.0 - 1.0,
            );
            let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
            if l2 > 0.01 && l2 <= 1.0 {
                let l = l2.sqrt();
                return DVec3::new(v.x / l, v.y / l, v.z / l);
            }
        }
    }
}

#[test]
fn tile_codec_round_trip() {
    let mut rng = Lcg(1);
    for intervals in [4u32, 16, 64, 256] {
        let n = intervals as usize + 1;
        // Noise including the int16 extremes (wrapping deltas).
        let mut data: Vec<i16> = (0..n * n)
            .map(|_| (rng.next_f64() * 65535.0 - 32768.0) as i16)
            .collect();
        data[0] = i16::MIN;
        data[1] = i16::MAX;
        let tile = Tile::new(intervals, data).expect("tile");
        let (flags, payload) = encode_tile(&tile);
        let (min, max) = tile.min_max();
        let e = IndexEntry {
            raw: 0,
            offset: 0,
            len: payload.len() as u32,
            min,
            max,
            flags,
            mip_error: 0,
        };
        assert_eq!(decode_tile(intervals, &e, &payload).expect("decode"), tile);
    }
    // Smooth tiles compress well; constant tiles store nothing.
    let smooth = tile_from_fn(PatchId::root(Face::PosX), 256, field).expect("tile");
    let (_, payload) = encode_tile(&smooth);
    assert!(
        payload.len() < 257 * 257 * 2 / 2,
        "smooth tile payload {}",
        payload.len()
    );
    let flat = Tile::constant(16, -42).expect("tile");
    let (flags, payload) = encode_tile(&flat);
    assert_eq!(flags, FLAG_CONSTANT);
    assert!(payload.is_empty());
    let e = IndexEntry {
        raw: 0,
        offset: 0,
        len: 0,
        min: -42,
        max: -42,
        flags,
        mip_error: 0,
    };
    assert_eq!(decode_tile(16, &e, &payload).expect("decode"), flat);
}

#[test]
fn corrupt_payload_is_an_error_not_a_panic() {
    let tile = tile_from_fn(PatchId::root(Face::NegY), 16, field).expect("tile");
    let (flags, mut payload) = encode_tile(&tile);
    let e = IndexEntry {
        raw: 0,
        offset: 0,
        len: payload.len() as u32,
        min: -1,
        max: 1,
        flags,
        mip_error: 0,
    };
    payload.truncate(payload.len() / 2);
    assert!(decode_tile(16, &e, &payload).is_err());
}

#[test]
fn shared_nodes_agree_at_every_level_across_tiles_and_faces() {
    let ds = dataset();
    for level in 0..=FINEST {
        // Every node, keyed by the bit pattern of its direction, must carry one value only.
        let mut seen: HashMap<[u64; 3], i16> = HashMap::new();
        let mut shared = 0usize;
        for id in PatchId::level_iter(level) {
            let tile = ds.tile(id).expect("tile present");
            for j in 0..=T {
                for i in 0..=T {
                    let d = vertex_dir(id, T, i, j);
                    let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
                    let v = tile.get(i, j);
                    if let Some(prev) = seen.insert(key, v) {
                        shared += 1;
                        assert_eq!(prev, v, "level {level} tile {:#x} node ({i},{j})", id.raw());
                    }
                }
            }
        }
        assert!(shared > 0, "level {level}: no shared nodes were exercised");
    }
}

#[test]
fn index_bounds_each_tile_and_mip_error_is_sound() {
    let ds = dataset();
    let mut checked = 0;
    for e in ds.index().entries() {
        let id = PatchId::from_raw(e.raw).expect("id");
        let tile = ds.tile(id).expect("tile");
        let (min, max) = tile.min_max();
        assert_eq!((e.min, e.max), (min, max), "tile {:#x}", e.raw);
        assert!(tile.data().iter().all(|&v| e.min <= v && v <= e.max));
        // Independent mip-error check against the parent.
        if let Some(parent) = id.parent() {
            let p = ds.tile(parent).expect("parent");
            let (x, y) = id.xy();
            let (cx, cy) = (x & 1, y & 1);
            let mut worst = 0.0f64;
            for j in 0..=T {
                for i in 0..=T {
                    let (pu, pv) = (cx * T + i, cy * T + j);
                    let mut s = 0.0;
                    let mut w = 0.0;
                    for (iu, wu) in if pu % 2 == 0 {
                        vec![(pu / 2, 1.0)]
                    } else {
                        vec![(pu / 2, 0.5), (pu / 2 + 1, 0.5)]
                    } {
                        for (iv, wv) in if pv % 2 == 0 {
                            vec![(pv / 2, 1.0)]
                        } else {
                            vec![(pv / 2, 0.5), (pv / 2 + 1, 0.5)]
                        } {
                            s += wu * wv * f64::from(p.get(iu, iv));
                            w += wu * wv;
                        }
                    }
                    worst = worst.max((f64::from(tile.get(i, j)) - s / w).abs());
                }
            }
            assert!(
                f64::from(e.mip_error) >= worst && f64::from(e.mip_error) < worst + 1.0,
                "tile {:#x}: mip_error {} vs measured {worst}",
                e.raw,
                e.mip_error
            );
            // The coarse tile never reaches outside its four children.
            let kids = parent.children().expect("kids");
            let lo = kids
                .iter()
                .map(|k| ds.tile_height_range(*k).expect("r").0)
                .min();
            let hi = kids
                .iter()
                .map(|k| ds.tile_height_range(*k).expect("r").1)
                .max();
            let (pmin, pmax) = ds.tile_height_range(parent).expect("range");
            assert!(Some(pmin) >= lo && Some(pmax) <= hi);
        } else {
            assert_eq!(e.mip_error, 0);
        }
        checked += 1;
    }
    assert_eq!(checked, 6 * (1 + 4 + 16 + 64));
    // Sampled heights stay inside the covering tile's index range.
    let mut rng = Lcg(5);
    for _ in 0..2000 {
        let d = rng.dir();
        for k in 4..=7u8 {
            let h = ds.height_at_dir(d, k).expect("sample");
            let id = planetary_core::locate(d, k - 4);
            let (lo, hi) = ds.tile_height_range(id).expect("range");
            // Catmull-Rom may overshoot the stored extremes of the covering tile; the runtime
            // bound `local_bound` (the one the cell ranges use) must contain every sample, and
            // for the tile itself the stored extremes hold up to the cubic deviation.
            let b = ds.local_bound(d, k).expect("bound");
            assert!(
                h >= b.lo - 1e-9 && h <= b.hi + 1e-9,
                "level {k}: {h} outside the local bound [{}, {}] (tile [{lo}, {hi}])",
                b.lo,
                b.hi
            );
        }
    }
    assert!(ds.index().level_mip_error(FINEST) > 0);
}

#[test]
fn identical_bytes_at_one_and_four_workers() {
    let (i1, p1) = build(1, field);
    let (i4, p4) = build(4, field);
    let (i3, p3) = build(3, field);
    assert_eq!(i1, i4);
    assert_eq!(p1, p4);
    assert_eq!(i1, i3);
    assert_eq!(p1, p3);
    assert!(!p1.is_empty());
}

#[test]
fn nodes_return_stored_values_and_sampling_tracks_the_field() {
    let ds = dataset();
    let k = ds.max_sample_level();
    assert_eq!(k, FINEST + 4);
    let g = 1u64 << k;
    let mut rng = Lcg(9);
    // Exact node access equals the quantised field, on every face, edges included.
    for face in Face::ALL {
        for _ in 0..200 {
            let gu = (rng.next_f64() * (g as f64 + 1.0)) as u64;
            let gv = (rng.next_f64() * (g as f64 + 1.0)) as u64;
            let (gu, gv) = (gu.min(g), gv.min(g));
            let d = lattice_dir(face, gu, gv, g);
            let want = f64::from(quantise(field(d)));
            assert_eq!(ds.node_height(face, gu, gv, k), Some(want));
            let got = ds.height_at_dir(d, k).expect("sample");
            assert!(
                (got - want).abs() < 1e-6,
                "node ({gu},{gv}) {got} vs {want}"
            );
        }
        for (gu, gv) in [(0, 0), (g, 0), (0, g), (g, g)] {
            assert!(ds.node_height(face, gu, gv, k).is_some());
        }
    }
    // Arbitrary directions: quantisation (0.5 m) plus interpolation error.
    for _ in 0..3000 {
        let d = rng.dir();
        let got = ds.height_at_dir(d, k).expect("sample");
        assert!((got - field(d)).abs() < 1.0, "{got} vs {}", field(d));
    }
    // Coarser levels are band-limited but still close on this smooth field.
    for _ in 0..500 {
        let d = rng.dir();
        let got = ds.height_at_dir(d, 4).expect("sample");
        assert!((got - field(d)).abs() < 40.0);
    }
}

#[test]
fn missing_tile_falls_back_to_a_coarser_level() {
    let (index_bytes, pack) = build(1, field);
    let index = Index::from_bytes(&index_bytes).expect("index");
    let d = DVec3::new(0.3, 0.5, 0.8);
    let l = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
    let d = DVec3::new(d.x / l, d.y / l, d.z / l);
    let k = FINEST + 4;
    let victim = planetary_core::locate(d, FINEST);
    let kept: Vec<IndexEntry> = index
        .entries()
        .iter()
        .copied()
        .filter(|e| e.raw != victim.raw())
        .collect();
    let holey = Index::new(index.header().clone(), kept).expect("index");
    let ds = Dataset::from_parts(holey, Box::new(pack)).expect("open");
    let h = ds.height_at_dir(d, k).expect("falls back");
    assert!((h - field(d)).abs() < 40.0, "{h} vs {}", field(d));
}

#[test]
fn constant_field_stores_no_payload() {
    let (index_bytes, pack) = build(2, |_| -123.0);
    assert!(pack.is_empty());
    let ds = Dataset::from_memory(&index_bytes, pack).expect("open");
    assert!(
        ds.index()
            .entries()
            .iter()
            .all(|e| e.flags == FLAG_CONSTANT)
    );
    assert_eq!(ds.height_at_dir(DVec3::new(0.0, 1.0, 0.0), 7), Some(-123.0));
}

#[test]
fn index_round_trip_and_corruption_checks() {
    let (bytes, _) = build(1, field);
    let index = Index::from_bytes(&bytes).expect("index");
    assert_eq!(index.to_bytes(), bytes);
    assert_eq!(index.header().manifest_hash, [7; 32]);
    assert_eq!(index.header().tile_intervals, T);
    let mut bad = bytes.clone();
    bad[0] = b'X';
    assert!(Index::from_bytes(&bad).is_err());
    assert!(Index::from_bytes(&bytes[..bytes.len() - 5]).is_err());
    assert!(Index::from_bytes(&bytes[..10]).is_err());
    // Unsorted entries are rejected.
    let mut swapped = bytes.clone();
    let (a, b) = (72, 72 + 27);
    let first: Vec<u8> = swapped[a..a + 27].to_vec();
    let second: Vec<u8> = swapped[b..b + 27].to_vec();
    swapped[a..a + 27].copy_from_slice(&second);
    swapped[b..b + 27].copy_from_slice(&first);
    assert!(Index::from_bytes(&swapped).is_err());
    // A pack of the wrong length is rejected on open.
    assert!(Dataset::from_memory(&bytes, vec![0u8; 3]).is_err());
}

/// ADR-0008 item 8: the runtime crate has no transcendental or hashing-unsafe calls.
#[test]
fn no_banned_math_in_runtime_sources() {
    let banned = [
        ".sin(",
        ".cos(",
        ".tan(",
        ".asin(",
        ".acos(",
        ".atan",
        ".exp(",
        ".ln(",
        ".log(",
        ".log2(",
        ".log10(",
        ".powf(",
        ".powi(",
        ".cbrt(",
        ".hypot(",
        ".tanh(",
        ".mul_add(",
        "DefaultHasher",
        "HashMap",
        "HashSet",
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = 0;
    for entry in std::fs::read_dir(dir).expect("src") {
        let path = entry.expect("entry").path();
        if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("read");
            for b in banned {
                assert!(
                    !text.contains(b),
                    "{} contains banned `{b}`",
                    path.display()
                );
            }
            files += 1;
        }
    }
    assert!(files >= 6);
}

/// Tiny committed fixture (synthetic polynomial field, no real data, no licence): the builder
/// must reproduce it byte for byte, and the committed bytes must read back correctly. A change in
/// `lz4_flex` output or in the builder shows up here; regenerate knowingly with
/// `UPDATE_FIXTURE=1 cargo test -p planetary-dataset fixture`.
#[test]
fn committed_fixture_matches_builder_and_reads_back() {
    let c = BuildConfig {
        tile_intervals: 8,
        finest_level: 1,
        workers: 2,
        radius_m: 6_371_000.0,
        manifest_hash: [0; 32],
    };
    let source = |id: PatchId| tile_from_fn(id, 8, field);
    let mut pack = Vec::new();
    let index = build_pyramid(&c, &source, &mut pack)
        .expect("build")
        .to_bytes();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    if std::env::var_os("UPDATE_FIXTURE").is_some() {
        std::fs::write(dir.join("index.bin"), &index).expect("write");
        std::fs::write(dir.join("tiles.pack"), &pack).expect("write");
    }
    assert_eq!(
        std::fs::read(dir.join("index.bin")).expect("fixture"),
        index
    );
    assert_eq!(
        std::fs::read(dir.join("tiles.pack")).expect("fixture"),
        pack
    );
    let ds = Dataset::open(&dir).expect("open fixture dir");
    assert!(
        pack.len() < 16 * 1024,
        "fixture must stay tiny: {}",
        pack.len()
    );
    let d = lattice_dir(Face::PosZ, 5, 9, 16);
    let got = ds.height_at_dir(d, 4).expect("sample");
    assert!((got - field(d)).abs() < 8.0, "{got} vs {}", field(d));
}

fn step_dir(d: DVec3, t: DVec3, delta: f64) -> DVec3 {
    let q = DVec3::new(d.x + delta * t.x, d.y + delta * t.y, d.z + delta * t.z);
    let l = (q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
    DVec3::new(q.x / l, q.y / l, q.z / l)
}

/// The bicubic surface is continuous across lattice lines: tile boundaries inside a face and face
/// edges (where the missing stencil nodes are extrapolated along the row).
#[test]
fn bicubic_reads_are_continuous_across_tile_and_face_edges() {
    let ds = dataset();
    let k = ds.max_sample_level();
    let g = 1u64 << k;
    let tile = u64::from(T);
    let mut rng = Lcg(31);
    let mut checked = 0;
    for face in Face::ALL {
        let b = face.basis();
        let (u, v) = (
            DVec3::new(f64::from(b.u[0]), f64::from(b.u[1]), f64::from(b.u[2])),
            DVec3::new(f64::from(b.v[0]), f64::from(b.v[1]), f64::from(b.v[2])),
        );
        for _ in 0..60 {
            // A lattice line on a tile boundary (or a face edge), an interior point along it.
            let line = (rng.next_f64() * (g / tile) as f64) as u64 * tile;
            let along = (rng.next_f64() * (g - 1) as f64) as u64;
            for (a, b2, across) in [
                (
                    lattice_dir(face, line, along, g),
                    lattice_dir(face, line, along + 1, g),
                    u,
                ),
                (
                    lattice_dir(face, along, line, g),
                    lattice_dir(face, along + 1, line, g),
                    v,
                ),
            ] {
                let m = DVec3::new(a.x + b2.x, a.y + b2.y, a.z + b2.z);
                let l = (m.x * m.x + m.y * m.y + m.z * m.z).sqrt();
                let mid = DVec3::new(m.x / l, m.y / l, m.z / l);
                let (lo, hi) = (step_dir(mid, across, -1e-9), step_dir(mid, across, 1e-9));
                let (h0, h1) = (
                    ds.height_at_dir(lo, k).expect("lo"),
                    ds.height_at_dir(hi, k).expect("hi"),
                );
                // The field changes by at most ~1e4 m per radian: 2e-9 rad is far below 1 mm.
                assert!(
                    (h0 - h1).abs() < 1e-3,
                    "jump {h0} vs {h1} at line {line} along {along}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 300);
}

/// A read never depends on the state of the tile cache or its size.
#[test]
fn reads_are_bit_identical_for_any_cache_size() {
    let (index, pack) = build(1, field);
    let big = Dataset::from_memory(&index, pack.clone()).expect("open");
    let mut tiny = Dataset::from_memory(&index, pack).expect("open");
    tiny.set_cache_bytes(1);
    let mut rng = Lcg(77);
    for _ in 0..3000 {
        let d = rng.dir();
        for k in [4u8, 5, 6, 7] {
            assert_eq!(
                big.height_at_dir(d, k).map(f64::to_bits),
                tiny.height_at_dir(d, k).map(f64::to_bits)
            );
        }
    }
    assert!(tiny.cache_stats().misses > big.cache_stats().misses);
}
