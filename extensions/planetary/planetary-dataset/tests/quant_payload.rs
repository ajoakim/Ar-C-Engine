//! Phase 29 (DEC-01, DEC-04): the quantised payload is written from existing baked tiles, round
//! trips them exactly, and the existing codec, pack and index stay byte-identical.

use planetary_dataset::{Dataset, Tile, decode_quant_tile, encode_quant_tile, quant_payloads};

fn fixture_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[test]
fn every_fixture_tile_round_trips_through_both_layouts() {
    let ds = Dataset::open(&fixture_dir()).expect("fixture");
    let pack_before = std::fs::read(fixture_dir().join("tiles.pack")).unwrap();
    let index_before = std::fs::read(fixture_dir().join("index.bin")).unwrap();
    for delta in [false, true] {
        let all = quant_payloads(&ds, delta);
        assert!(!all.is_empty());
        for (raw, bytes) in &all {
            let id = planetary_core::PatchId::from_raw(*raw).unwrap();
            let tile = ds.tile(id).unwrap();
            assert_eq!(
                decode_quant_tile(bytes).unwrap(),
                *tile,
                "tile {raw:#x} delta {delta}"
            );
        }
    }
    // Writing the payloads read the dataset only.
    assert_eq!(
        pack_before,
        std::fs::read(fixture_dir().join("tiles.pack")).unwrap()
    );
    assert_eq!(
        index_before,
        std::fs::read(fixture_dir().join("index.bin")).unwrap()
    );
}

#[test]
fn extreme_ranges_stay_lossless() {
    let mut data = vec![0i16; 17 * 17];
    data[3] = i16::MIN;
    data[200] = i16::MAX;
    let t = Tile::new(16, data).unwrap();
    for delta in [false, true] {
        assert_eq!(
            decode_quant_tile(&encode_quant_tile(&t, delta).unwrap()).unwrap(),
            t
        );
    }
}
