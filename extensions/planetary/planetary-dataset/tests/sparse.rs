//! Sparse pyramids (plan 14-05): `sparsify_dir` drops the payload of all-water tiles at the finest
//! levels; the reader falls back to the nearest present ancestor and every bound is unchanged.

use std::path::PathBuf;

use engine_sdk::DVec3;
use planetary_core::PatchId;
use planetary_dataset::build::{BuildConfig, tile_from_fn, write_pyramid_dir};
use planetary_dataset::codec::FLAG_ABSENT;
use planetary_dataset::sparse::{absent_set, sparsify_dir};
use planetary_dataset::{Dataset, HeightProvider};

const T: u32 = 16;
const FINEST: u8 = 3;
const FROM: u8 = 2;

/// Half the globe is ocean (x < -0.1), the rest hills up to a few hundred metres.
fn field(d: DVec3) -> f64 {
    if d.x < -0.1 {
        -500.0 - 2000.0 * d.y * d.y
    } else {
        400.0 * (d.x + 0.1) + 120.0 * d.y * d.z
    }
}

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp(name: &str) -> Temp {
    // Tests in one process run in parallel and share the pid: a counter keeps each call's dir apart.
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let p = std::env::temp_dir().join(format!(
        "planetary-sparse-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&p);
    Temp(p)
}

fn packs() -> (Temp, Dataset, Dataset) {
    let t = temp("fixture");
    let cfg = BuildConfig {
        tile_intervals: T,
        finest_level: FINEST,
        workers: 2,
        radius_m: 6_371_000.0,
        manifest_hash: [3; 32],
    };
    let full = t.0.join("full");
    write_pyramid_dir(&full, &cfg, &|id: PatchId| tile_from_fn(id, T, field)).expect("build");
    let report = sparsify_dir(&full, &t.0.join("sparse"), FROM).expect("sparsify");
    assert!(report.dropped > 0 && report.dropped < report.tiles);
    let (a, b) = (
        Dataset::open(&full).expect("full"),
        Dataset::open(&t.0.join("sparse")).expect("sparse"),
    );
    (t, a, b)
}

fn dirs() -> Vec<DVec3> {
    let mut s = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = || {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((s >> 11) as f64) / ((1u64 << 53) as f64) * 2.0 - 1.0
    };
    let mut out = Vec::new();
    while out.len() < 1500 {
        let v = DVec3::new(next(), next(), next());
        let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
        if l2 > 0.01 && l2 <= 1.0 {
            let l = l2.sqrt();
            out.push(DVec3::new(v.x / l, v.y / l, v.z / l));
        }
    }
    out
}

#[test]
fn absent_tiles_are_exactly_the_all_water_subtrees_and_bounds_are_unchanged() {
    let (_t, full, sparse) = packs();
    let want = absent_set(full.index(), FROM);
    let mut absent = 0;
    for (i, (e, f)) in full
        .index()
        .entries()
        .iter()
        .zip(sparse.index().entries())
        .enumerate()
    {
        assert_eq!(
            (e.raw, e.min, e.max, e.mip_error),
            (f.raw, f.min, f.max, f.mip_error)
        );
        let id = PatchId::from_raw(e.raw).expect("id");
        assert_eq!(f.flags & FLAG_ABSENT != 0, want[i]);
        if want[i] {
            absent += 1;
            assert!(id.level() >= FROM && e.max <= 0);
            assert!(sparse.tile(id).is_none());
            assert_eq!(f.len, 0);
        } else {
            // Present tiles are copied byte for byte.
            assert_eq!(
                *full.tile(id).expect("full"),
                *sparse.tile(id).expect("sparse")
            );
        }
    }
    assert!(absent > 0);
    // Every bound the cell ranges use is identical to the full pack's.
    for d in dirs() {
        for k in 4..=FINEST + 4 {
            assert_eq!(full.local_bound(d, k), sparse.local_bound(d, k));
        }
    }
}

#[test]
fn heights_fall_back_to_the_nearest_ancestor_deterministically() {
    let (_t, full, sparse) = packs();
    let (mut same, mut fallback) = (0, 0);
    for d in dirs() {
        let k = sparse.max_sample_level();
        let a = sparse.height_at_dir(d, k).expect("sparse height");
        let b = sparse.height_at_dir(d, k).expect("again");
        assert_eq!(a.to_bits(), b.to_bits(), "deterministic");
        let f = full.height_at_dir(d, k).expect("full height");
        let id = planetary_core::locate(d, FINEST);
        if sparse.tile(id).is_some() {
            // Equal unless a neighbouring tile is absent: then the stencil falls back to the
            // cell's own four nodes (bilinear), within the cubic deviation of the bicubic value.
            let grad = sparse.local_bound(d, k).expect("bound").grad;
            assert!(
                (a - f).abs() <= planetary_core::CUBIC_DEVIATION * grad + 1e-9,
                "{a} vs {f} (grad {grad})"
            );
            same += 1;
        } else {
            // The ancestor's surface is within the index mip-error sum of the true surface, and
            // the true surface is water there.
            assert!(f <= 1e-9, "absent tiles are all water: {f}");
            let b = sparse.local_bound(d, k).expect("bound");
            assert!(a <= b.hi && a >= b.lo, "{a} outside [{}, {}]", b.lo, b.hi);
            assert!(a <= 0.0, "an absent tile is water: {a}");
            fallback += 1;
        }
    }
    assert!(
        same > 100 && fallback > 100,
        "{same} present, {fallback} absent"
    );
    assert_eq!(sparse.missing_lookups(), 0);
    assert_eq!(sparse.read_errors(), 0);
}

/// A dry depression lies below sea level yet is land: with a water sidecar the tiles that hold
/// land (and their ancestors) stay present, everything else below sea level is still dropped.
#[test]
fn tiles_with_land_below_sea_level_are_kept_when_a_water_sidecar_says_so() {
    use planetary_dataset::water::{
        FLAG_HAS_LAND, WATER_INDEX_FILE, WaterEntry, WaterHeader, WaterIndex,
    };
    let t = temp("dry");
    let cfg = BuildConfig {
        tile_intervals: T,
        finest_level: FINEST,
        workers: 2,
        radius_m: 6_371_000.0,
        manifest_hash: [3; 32],
    };
    let full = t.0.join("full");
    write_pyramid_dir(&full, &cfg, &|id: PatchId| tile_from_fn(id, T, |_| -300.0)).expect("build");
    let index = planetary_dataset::index::Index::from_bytes(
        &std::fs::read(full.join(planetary_dataset::INDEX_FILE)).expect("index"),
    )
    .expect("parse");
    let plain = sparsify_dir(&full, &t.0.join("plain"), FROM).expect("plain");
    let at_or_below = index
        .entries()
        .iter()
        .filter(|e| PatchId::from_raw(e.raw).expect("id").level() >= FROM)
        .count();
    assert_eq!(
        plain.dropped, at_or_below,
        "all-water pack drops every tile"
    );

    // One finest tile holds land: it and its level-2 parent must stay.
    let land = index
        .entries()
        .iter()
        .find(|e| PatchId::from_raw(e.raw).expect("id").level() == FINEST)
        .expect("finest tile");
    let entry = WaterEntry {
        raw: land.raw,
        offset: 0,
        len: 0,
        flags: FLAG_HAS_LAND,
        value: 0,
        land_lo: -300,
        land_hi: -300,
        lake_lo: 0,
        lake_hi: 0,
    };
    let header = WaterHeader {
        tile_intervals: T,
        finest_level: FINEST,
        pack_len: 0,
    };
    let water = WaterIndex::new(header, vec![entry]).expect("water index");
    std::fs::write(full.join(WATER_INDEX_FILE), water.to_bytes()).expect("write water");
    let kept = sparsify_dir(&full, &t.0.join("kept"), FROM).expect("kept");
    assert_eq!(
        kept.dropped,
        at_or_below - 2,
        "land tile and its parent stay"
    );
}
