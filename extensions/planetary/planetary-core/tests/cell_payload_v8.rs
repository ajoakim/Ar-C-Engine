//! Cell payload v8/v9 (plan 12-03): appearance morph targets, lossless round trip and strict decoding.
//! The hex lossless round trip is in hex_topology.rs.

use planetary_core::heights::VertexColour;
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CELL_HEADER_LEN, CELL_PAYLOAD_VERSION_V8, CELL_PAYLOAD_VERSION_V9, CELL_VERTEX_BYTES_V8,
    CELL_VERTEX_BYTES_V9, CellMesh, CubeSphere, Face, PatchId, PayloadError, PlanetTerrain,
    TerrainParams, Topology, decode_cell_payload, encode_cell_payload, encode_cell_payload_v8,
    vertex_count,
};

const N: u32 = 4;

fn sample() -> (CellMesh, u64) {
    let terrain = PlanetTerrain::new(7, TerrainParams::default(), N).expect("terrain");
    let model = LodModel::from_terrain(&terrain, DEFAULT_KAPPA);
    let id = PatchId::root(Face::PosY).children().expect("children")[1];
    let mut m = CubeSphere::new(N)
        .build_mesh(id, &terrain, &model, false, &|| false)
        .expect("mesh");
    // Non-identity targets so the round trip proves the fields travel.
    for (i, t) in m.morph.iter_mut().enumerate() {
        let a = i as f32 * 0.1;
        t.normal = [a.sin() * 0.6, a.cos() * 0.6, 0.8];
    }
    (m, id.raw())
}

fn coloured(mut m: CellMesh) -> CellMesh {
    m.colours = (0..m.vertices.len())
        .map(|i| VertexColour {
            land: [1, 2, 3],
            water: [4, 5, 6],
            mask: (i % 256) as u8,
            mask_lo: 9,
            morph_land: [7, 8, 9],
            morph_water: [10, 11, 12],
            morph_mask: 3,
            morph_mask_lo: 4,
            rough: 17,
            morph_rough: (i % 251) as u8,
            morph_slope: (i % 241) as u8,
        })
        .collect();
    m
}

fn count(class: u8) -> Option<u32> {
    (class == 0).then(|| vertex_count(N) as u32)
}

#[test]
fn v8_round_trips_morph_normals() {
    let (m, raw) = sample();
    let b = encode_cell_payload_v8(&m);
    assert_eq!(&b[4..8], &CELL_PAYLOAD_VERSION_V8.to_le_bytes());
    assert_eq!(CELL_VERTEX_BYTES_V8, 64);
    assert_eq!(b.len(), CELL_HEADER_LEN + vertex_count(N) * 64);
    assert_eq!(decode_cell_payload(&b, raw, &count).expect("decode"), m);
}

#[test]
fn v9_round_trips_morph_normals_rough_and_slope() {
    let (m, raw) = sample();
    let m = coloured(m);
    let b = encode_cell_payload_v8(&m);
    assert_eq!(&b[4..8], &CELL_PAYLOAD_VERSION_V9.to_le_bytes());
    assert_eq!(CELL_VERTEX_BYTES_V9, 83);
    assert_eq!(b.len(), CELL_HEADER_LEN + vertex_count(N) * 83);
    assert_eq!(decode_cell_payload(&b, raw, &count).expect("decode"), m);
}

#[test]
fn legacy_versions_decode_with_identity_targets() {
    let (mut m, raw) = sample();
    for (t, v) in m.morph.iter_mut().zip(&m.vertices) {
        t.normal = v.normal;
    }
    for m in [m.clone(), coloured(m)] {
        let mut m = m;
        for (c, v) in m.colours.iter_mut().zip(&m.vertices) {
            c.morph_rough = c.rough;
            c.morph_slope = planetary_core::morph::own_slope_byte(m.origin, v.position, v.normal);
        }
        let b = encode_cell_payload(&m);
        let back = decode_cell_payload(&b, raw, &count).expect("decode");
        assert_eq!(back, m);
    }
}

#[test]
fn malformed_v8_and_v9_are_rejected() {
    let (m, raw) = sample();
    for m in [m.clone(), coloured(m)] {
        let b = encode_cell_payload_v8(&m);
        let vb = (b.len() - CELL_HEADER_LEN) / m.vertices.len();
        for cut in [1, 4, vb, b.len() - CELL_HEADER_LEN] {
            assert!(decode_cell_payload(&b[..b.len() - cut], raw, &count).is_err());
        }
        let mut long = b.clone();
        long.push(0);
        assert!(decode_cell_payload(&long, raw, &count).is_err());

        // The morph normal of vertex 0 starts right after its legacy bytes.
        let legacy = if m.colours.is_empty() { 52 } else { 69 };
        let at = CELL_HEADER_LEN + legacy;
        let mut nan = b.clone();
        nan[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(
            decode_cell_payload(&nan, raw, &count),
            Err(PayloadError::NonFinite)
        );
        let mut short = b.clone();
        short[at..at + 4].copy_from_slice(&0.5f32.to_le_bytes());
        short[at + 4..at + 12].fill(0);
        assert_eq!(
            decode_cell_payload(&short, raw, &count),
            Err(PayloadError::BadNormal)
        );
        let mut zero = b.clone();
        zero[at..at + 12].fill(0);
        assert_eq!(
            decode_cell_payload(&zero, raw, &count),
            Err(PayloadError::BadNormal)
        );
        let mut v10 = b.clone();
        v10[4..8].copy_from_slice(&10u32.to_le_bytes());
        assert_eq!(
            decode_cell_payload(&v10, raw, &count),
            Err(PayloadError::BadVersion(10))
        );
    }
}
