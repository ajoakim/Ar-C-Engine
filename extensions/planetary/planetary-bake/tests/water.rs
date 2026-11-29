//! `bake-water` tests on synthetic lattices (nothing is downloaded): flood fill soundness across
//! cube faces, edges, corners and poles, inland water, determinism and the sidecar round trip.

use std::path::{Path, PathBuf};

use engine_sdk::DVec3;
use planetary_bake::water_bake::{NodeInput, TileColours, classify, water_like, write_records};
use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::water::{
    NODE_LAND, NODE_OCEAN, WaterIndex, WaterLayer, decode_water_tile, encode_water_tile,
};

struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!(
            "planetary-bake-water-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("temp dir");
        TempDir(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const T: u32 = 8;
const LEVEL: u8 = 3;

/// Synthetic world. Regions: 1 = ocean band around the equator plus an inlet that reaches the
/// +X face centre; 2 = a below-sea-level basin at the north pole, one at the corner (1,1,1) and
/// one at the south pole (none of them connected to the band); 3 = a lake (blue, above sea
/// level) at the +Y face centre; everything else is land at 300 m.
fn region(d: DVec3) -> u8 {
    let n = |x: f64, y: f64, z: f64| (x * x + y * y + z * z).sqrt();
    let corner = {
        let c = n(1.0, 1.0, 1.0);
        (d.x + d.y + d.z) / c
    };
    if d.z > 0.93 {
        return 2;
    }
    if d.z < -0.93 {
        return 2;
    }
    if corner > 0.985 {
        return 2;
    }
    if d.z.abs() < 0.2 {
        return 1;
    }
    // Inlet: a strip along +X from the band to z = 0.55.
    if d.y.abs() < 0.12 && d.x > 0.5 && d.z > 0.0 && d.z < 0.55 {
        return 1;
    }
    // Lake at +Y: a disc about 0.45 rad wide, clear of the band.
    if d.y > 0.9 && d.z > 0.25 {
        return 3;
    }
    0
}

fn height(d: DVec3) -> f64 {
    match region(d) {
        1 => -100.0,
        2 => -60.0,
        3 => 300.0,
        _ => 300.0,
    }
}

struct Synth {
    colour: bool,
}

impl NodeInput for Synth {
    fn tile_intervals(&self) -> u32 {
        T
    }
    fn finest_level(&self) -> u8 {
        LEVEL
    }
    fn heights(&self, id: PatchId) -> Vec<i16> {
        let mut out = Vec::new();
        for j in 0..=T {
            for i in 0..=T {
                out.push(height(vertex_dir(id, T, i, j)) as i16);
            }
        }
        out
    }
    fn colours(&self, id: PatchId) -> Option<TileColours> {
        if !self.colour {
            return None;
        }
        let mut land = Vec::new();
        let mut water = Vec::new();
        for j in 0..=T {
            for i in 0..=T {
                let r = region(vertex_dir(id, T, i, j));
                // The lake is dark blue; everything else, even the sunken basins, is sand.
                land.push(if r == 3 {
                    [22, 50, 70]
                } else {
                    [200, 170, 110]
                });
                water.push(if r == 1 {
                    [10, 40, 90]
                } else {
                    [200, 170, 110]
                });
            }
        }
        Some((land, water))
    }
}

fn node_value(layer: &WaterLayer, id: PatchId, i: u32, j: u32) -> i16 {
    layer.tile(id).expect("tile").get(i, j)
}

#[test]
fn flood_fill_follows_connectivity_across_faces_corners_and_poles() {
    let (recs, report) = classify(&Synth { colour: false }, 4).expect("classify");
    assert_eq!(recs.len(), 6 * 64);
    let dir = TempDir::new("flood");
    write_records(dir.path(), &Synth { colour: false }, recs, report).expect("write");
    let layer = WaterLayer::open(dir.path()).expect("open");
    let (mut ocean, mut land_basin, mut other_land) = (0, 0, 0);
    for id in PatchId::level_iter(LEVEL) {
        for j in 0..=T {
            for i in 0..=T {
                let d = vertex_dir(id, T, i, j);
                let v = node_value(&layer, id, i, j);
                match region(d) {
                    1 => {
                        // Band and inlet: ocean on every face they touch (+X, -X, +Y, -Y, and
                        // across all four edges between them).
                        assert_eq!(v, NODE_OCEAN, "ocean node {id:?} {i},{j}");
                        ocean += 1;
                    }
                    2 => {
                        // Below sea level but not connected: land, polar basins included.
                        assert_eq!(v, NODE_LAND, "basin node {id:?} {i},{j}");
                        land_basin += 1;
                    }
                    _ => {
                        assert_eq!(v, NODE_LAND, "land node {id:?} {i},{j}");
                        other_land += 1;
                    }
                }
            }
        }
    }
    assert!(ocean > 500 && land_basin > 100 && other_land > 500);
}

#[test]
fn a_basin_stays_land_with_its_real_negative_height() {
    let (recs, report) = classify(&Synth { colour: false }, 2).expect("classify");
    let dir = TempDir::new("basin");
    write_records(dir.path(), &Synth { colour: false }, recs, report).expect("write");
    let layer = WaterLayer::open(dir.path()).expect("open");
    // The lowest land is the basin floor, -60 m, and the layer knows it.
    assert_eq!(layer.land_min(), -60.0);
}

#[test]
fn inland_water_is_found_by_colour_with_the_shoreline_level() {
    let (recs, report) = classify(&Synth { colour: true }, 4).expect("classify");
    assert!(report.lakes >= 1, "{report:?}");
    let dir = TempDir::new("lake");
    write_records(dir.path(), &Synth { colour: true }, recs, report).expect("write");
    let layer = WaterLayer::open(dir.path()).expect("open");
    let (mut lake_nodes, mut total_lake) = (0, 0);
    for id in PatchId::level_iter(LEVEL) {
        for j in 0..=T {
            for i in 0..=T {
                let d = vertex_dir(id, T, i, j);
                let v = node_value(&layer, id, i, j);
                if region(d) == 3 {
                    // The lake's level is the land around it (the outermost ring of nodes may
                    // fall to the opening that removes thin features).
                    assert!(v == 300 || v == NODE_LAND, "lake node {id:?} {i},{j}: {v}");
                    total_lake += 1;
                    if v == 300 {
                        lake_nodes += 1;
                    }
                } else if region(d) == 1 {
                    assert_eq!(v, NODE_OCEAN);
                } else {
                    assert_eq!(v, NODE_LAND, "{id:?} {i},{j} region {}", region(d));
                }
            }
        }
    }
    assert!(
        lake_nodes > 50 && lake_nodes * 10 >= total_lake * 7,
        "{lake_nodes} of {total_lake}"
    );
}

#[test]
fn output_is_identical_for_one_and_four_workers() {
    let a = classify(&Synth { colour: true }, 1).expect("one worker");
    let b = classify(&Synth { colour: true }, 4).expect("four workers");
    let key = |mut r: Vec<planetary_dataset::water::WaterRecord>| {
        r.sort_by_key(|x| x.id.raw());
        r.into_iter()
            .map(|x| (x.id.raw(), x.entry, x.payload))
            .collect::<Vec<_>>()
    };
    assert_eq!(key(a.0), key(b.0));
    let (d1, d2) = (TempDir::new("w1"), TempDir::new("w4"));
    let (r1, rep1) = classify(&Synth { colour: true }, 1).expect("one worker");
    write_records(d1.path(), &Synth { colour: true }, r1, rep1).expect("write");
    let (r4, rep4) = classify(&Synth { colour: true }, 4).expect("four workers");
    write_records(d2.path(), &Synth { colour: true }, r4, rep4).expect("write");
    for f in ["water.idx", "water.pack"] {
        assert_eq!(
            std::fs::read(d1.path().join(f)).expect("read"),
            std::fs::read(d2.path().join(f)).expect("read"),
            "{f}"
        );
    }
}

#[test]
fn colour_reading_rejects_sand_snow_and_forest() {
    assert!(water_like([22, 50, 70]));
    assert!(water_like([10, 40, 90]));
    assert!(water_like([2, 5, 20]));
    assert!(!water_like([200, 170, 110]));
    assert!(!water_like([240, 240, 245]));
    assert!(!water_like([30, 70, 35]));
    assert!(!water_like([120, 110, 100]));
}

#[test]
fn tile_codec_and_index_round_trip_and_reject_corruption() {
    let mut data = vec![NODE_LAND; ((T + 1) * (T + 1)) as usize];
    data[5] = NODE_OCEAN;
    data[6] = 1134;
    data[7] = -28;
    let tile = planetary_dataset::water::WaterTile::new(T, data).expect("tile");
    let (entry, payload) = encode_water_tile(&tile, Some((-5, 4000)));
    assert_eq!((entry.lake_lo, entry.lake_hi), (-28, 1134));
    let back = decode_water_tile(T, &entry, &payload).expect("decode");
    assert_eq!(back, tile);
    // A constant tile has no payload.
    let c = planetary_dataset::water::WaterTile::constant(T, NODE_OCEAN).expect("constant");
    let (ce, cp) = encode_water_tile(&c, None);
    assert!(cp.is_empty());
    assert_eq!(decode_water_tile(T, &ce, &cp).expect("decode"), c);
    // Corrupt payload is an error, not a panic.
    assert!(decode_water_tile(T, &entry, &payload[..payload.len() / 2]).is_err());
    let idx = WaterIndex::new(
        planetary_dataset::water::WaterHeader {
            tile_intervals: T,
            finest_level: 1,
            pack_len: payload.len() as u64,
        },
        vec![planetary_dataset::water::WaterEntry {
            raw: PatchId::new(planetary_core::Face::PosX, 1, 0, 0)
                .expect("id")
                .raw(),
            len: payload.len() as u32,
            ..entry
        }],
    )
    .expect("index");
    let bytes = idx.to_bytes();
    assert_eq!(WaterIndex::from_bytes(&bytes).expect("parse"), idx);
    assert!(WaterIndex::from_bytes(&bytes[..bytes.len() - 1]).is_err());
    let mut bad = bytes.clone();
    bad[0] = b'X';
    assert!(WaterIndex::from_bytes(&bad).is_err());
}
