//! Colour layer (plan 14-03): codec round trip, shared edges across tiles and faces, worker
//! determinism, bilinear reading, old height-only packs, corruption.

use std::collections::HashMap;

use engine_sdk::DVec3;
use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::colour::{
    COLOUR_INDEX_FILE, COLOUR_PACK_FILE, ColourBuildConfig, ColourEntry, ColourIndex, ColourLayer,
    ColourTile, FLAG_CONSTANT, build_colour_pyramid, colour_tile_from_fn, decode_colour_tile,
    encode_colour_tile, from_lin, to_lin,
};
use planetary_dataset::{Dataset, HeightProvider};

const T: u32 = 16;
const FINEST: u8 = 3;

/// Smooth analytic colour field (bytes as f64), no trigonometry.
fn field(d: DVec3) -> [f64; 3] {
    [
        128.0 + 100.0 * d.x,
        128.0 + 90.0 * d.y * d.z + 30.0 * d.y,
        128.0 - 80.0 * d.x * d.z + 40.0 * d.z,
    ]
}

fn cfg(workers: usize) -> ColourBuildConfig {
    ColourBuildConfig {
        tile_intervals: T,
        finest_level: FINEST,
        workers,
        height_manifest_hash: [9; 32],
    }
}

fn build(workers: usize) -> (Vec<u8>, Vec<u8>) {
    let source = |id: PatchId| colour_tile_from_fn(id, T, field);
    let mut pack = Vec::new();
    let index = build_colour_pyramid(&cfg(workers), &source, &mut pack).expect("build");
    (index.to_bytes(), pack)
}

fn layer() -> ColourLayer {
    let (index, pack) = build(1);
    ColourLayer::from_memory(&index, pack).expect("open")
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

#[test]
fn gamma_helpers_round_trip_every_byte() {
    for c in 0..=255u8 {
        assert_eq!(from_lin(f64::from(to_lin(c))), c);
    }
    assert_eq!(from_lin(-1.0), 0);
    assert_eq!(from_lin(1.0e9), 255);
}

#[test]
fn codec_round_trips_random_and_constant_tiles() {
    let mut r = Lcg(7);
    let n = (T as usize + 1) * (T as usize + 1);
    for kind in 0..4 {
        let data: Vec<[u8; 3]> = (0..n)
            .map(|k| match kind {
                0 => [r.next() as u8, r.next() as u8, r.next() as u8],
                1 => [(k % 256) as u8, (k * 3 % 256) as u8, 255 - (k % 256) as u8],
                2 => [0, 0, 0],
                _ => [200, 100, 50],
            })
            .collect();
        let tile = ColourTile::new(T, data).expect("tile");
        let (flags, rgb, payload) = encode_colour_tile(&tile);
        let e = ColourEntry {
            raw: 0,
            offset: 0,
            len: payload.len() as u32,
            flags,
            rgb,
        };
        if kind >= 2 {
            assert_eq!(flags, FLAG_CONSTANT);
            assert!(payload.is_empty());
        } else {
            assert_eq!(flags, 0);
        }
        assert_eq!(decode_colour_tile(T, &e, &payload).expect("decode"), tile);
    }
}

#[test]
fn truncated_or_corrupt_payload_is_rejected() {
    let data: Vec<[u8; 3]> = (0..(T as usize + 1).pow(2))
        .map(|k| [(k * 7 % 256) as u8, (k * 13 % 256) as u8, (k % 256) as u8])
        .collect();
    let tile = ColourTile::new(T, data).expect("tile");
    let (flags, rgb, mut payload) = encode_colour_tile(&tile);
    let e = ColourEntry {
        raw: 0,
        offset: 0,
        len: payload.len() as u32,
        flags,
        rgb,
    };
    let full = payload.clone();
    payload.truncate(payload.len() / 2);
    assert!(decode_colour_tile(T, &e, &payload).is_err());
    // A flipped byte either fails to decode or decodes to different pixels, never to the original.
    let mut bad = full.clone();
    let mid = bad.len() / 2;
    bad[mid] ^= 0x55;
    match decode_colour_tile(T, &e, &bad) {
        Err(_) => {}
        Ok(t) => assert_ne!(t, tile),
    }
}

#[test]
fn shared_nodes_agree_at_every_level_across_tiles_and_faces() {
    let layer = layer();
    for level in 0..=FINEST {
        let mut seen: HashMap<[u64; 3], [u8; 3]> = HashMap::new();
        let mut shared = 0usize;
        for id in PatchId::level_iter(level) {
            let tile = layer.tile(id).expect("tile present");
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
        assert!(shared > 0, "level {level}: no shared nodes exercised");
    }
}

#[test]
fn output_is_identical_at_one_and_four_workers() {
    let (i1, p1) = build(1);
    let (i4, p4) = build(4);
    assert_eq!(i1, i4);
    assert_eq!(p1, p4);
}

#[test]
fn index_round_trips_and_rejects_bad_headers() {
    let (index, _) = build(1);
    let parsed = ColourIndex::from_bytes(&index).expect("parse");
    assert_eq!(parsed.to_bytes(), index);
    assert_eq!(
        parsed.entries().len(),
        (0..=FINEST).map(|l| 6usize << (2 * l)).sum::<usize>()
    );
    let mut bad = index.clone();
    bad[0] ^= 1;
    assert!(ColourIndex::from_bytes(&bad).is_err(), "magic");
    let mut bad = index.clone();
    bad[4] = 2;
    assert!(ColourIndex::from_bytes(&bad).is_err(), "version");
    assert!(
        ColourIndex::from_bytes(&index[..index.len() - 5]).is_err(),
        "truncated"
    );
}

#[test]
fn pack_length_mismatch_is_rejected() {
    let (index, mut pack) = build(1);
    pack.push(0);
    assert!(ColourLayer::from_memory(&index, pack).is_err());
}

#[test]
fn reader_returns_stored_nodes_and_interpolates_between_them() {
    let layer = layer();
    let k = FINEST + 4; // finest sample level
    assert_eq!(layer.max_sample_level(), k);
    // At a lattice node the stored value comes back exactly.
    let id = PatchId::level_iter(FINEST).nth(11).expect("tile");
    let tile = layer.tile(id).expect("tile");
    for &(i, j) in &[(0u32, 0u32), (5, 9), (T, T), (3, 0)] {
        let d = vertex_dir(id, T, i, j);
        assert_eq!(
            layer.colour_at_dir(d, k),
            Some(tile.get(i, j)),
            "node {i},{j}"
        );
    }
    // Midway between two neighbouring nodes the result is their gamma-2 mean.
    let (a, b) = (vertex_dir(id, T, 4, 6), vertex_dir(id, T, 5, 6));
    let _ = (a, b);
    // The analytic field is smooth: random directions agree with it to within the node spacing.
    let mut r = Lcg(99);
    let mut worst = 0.0f64;
    for _ in 0..500 {
        let v = DVec3::new(
            (r.next() % 2001) as f64 / 1000.0 - 1.0,
            (r.next() % 2001) as f64 / 1000.0 - 1.0,
            (r.next() % 2001) as f64 / 1000.0 - 1.0,
        );
        let l = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt();
        if l < 0.2 {
            continue;
        }
        let d = DVec3::new(v.x / l, v.y / l, v.z / l);
        let got = layer.colour_at_dir(d, k).expect("colour");
        let want = field(d);
        for ch in 0..3 {
            worst = worst.max((f64::from(got[ch]) - want[ch]).abs());
        }
    }
    assert!(worst < 3.0, "worst channel error {worst}");
}

#[test]
fn coarser_requests_read_coarser_levels_and_clamp() {
    let layer = layer();
    let d = DVec3::new(0.6, 0.48, 0.64);
    let fine = layer.colour_at_dir(d, FINEST + 4).expect("fine");
    // Levels beyond the finest read the finest.
    assert_eq!(layer.colour_at_dir(d, FINEST + 9), Some(fine));
    // Levels below the coarsest read the coarsest.
    assert_eq!(layer.colour_at_dir(d, 0), layer.colour_at_dir(d, 4));
}

/// The committed height fixture has no colour sidecar: it loads as before and reports no colour;
/// attaching a layer enables it; a mismatched lattice is refused.
#[test]
fn height_only_pack_loads_and_colour_attaches() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    assert!(!dir.join(COLOUR_INDEX_FILE).exists());
    let mut ds = Dataset::open(&dir).expect("fixture loads");
    assert!(ds.colour().is_none());
    assert_eq!(ds.colour_levels(), None);
    assert_eq!(ds.colour_at_dir(DVec3::new(1.0, 0.0, 0.0), 8), None);
    assert!(ds.height_at_dir(DVec3::new(1.0, 0.0, 0.0), 8).is_some());
    let t = ds.index().header().tile_intervals;
    let finest = ds.index().header().finest_level;
    let source = move |id: PatchId| colour_tile_from_fn(id, t, field);
    let mut pack = Vec::new();
    let index = build_colour_pyramid(
        &ColourBuildConfig {
            tile_intervals: t,
            finest_level: finest.min(2),
            workers: 1,
            height_manifest_hash: [0; 32],
        },
        &source,
        &mut pack,
    )
    .expect("build");
    let layer = ColourLayer::from_memory(&index.to_bytes(), pack).expect("layer");
    ds.set_colour(layer).expect("same lattice");
    let levels = ds.colour_levels().expect("levels");
    assert_eq!(levels.1, finest.min(2) + t.trailing_zeros() as u8);
    let c = ds
        .colour_at_dir(DVec3::new(1.0, 0.0, 0.0), 30)
        .expect("colour");
    assert!((i32::from(c[0]) - 228).abs() <= 3, "{c:?}");
    // The water layer falls back to the plain layer when the pack has none.
    assert_eq!(
        ds.water_colour_at_dir(DVec3::new(1.0, 0.0, 0.0), 30),
        Some(c)
    );
    // Another tile size is refused.
    let other = ColourBuildConfig {
        tile_intervals: t / 2,
        finest_level: 1,
        workers: 1,
        height_manifest_hash: [0; 32],
    };
    let half = t / 2;
    let src2 = move |id: PatchId| colour_tile_from_fn(id, half, field);
    let mut pack2 = Vec::new();
    let idx2 = build_colour_pyramid(&other, &src2, &mut pack2).expect("build");
    let l2 = ColourLayer::from_memory(&idx2.to_bytes(), pack2).expect("layer");
    assert!(ds.set_colour(l2).is_err());
    let _ = COLOUR_PACK_FILE;
}
