//! The shoreline field (quick task 16): a signed height above the local water level, encoded in
//! 16 bits, interpolated across triangles and thresholded in the fragment. Properties of the
//! encoding that the shader relies on.

use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CELL_PAYLOAD_VERSION_V7, CubeSphere, Face, PatchId, PlanetTerrain, SHORE_FIELD_MAX,
    SHORE_FIELD_WATER, TerrainParams, Topology, VertexColour, decode_cell_payload,
    encode_cell_payload, encode_cell_payload_v8, shore_field,
};

#[test]
fn sides_are_kept_whatever_the_height() {
    for spacing in [50.0, 400.0, 20_000.0] {
        for depth in [-5000.0, -300.0, -1.0, -0.2, 0.0, 0.2, 1.0, 300.0, 5000.0] {
            let w = shore_field(depth, true, spacing, 0.5, false);
            let l = shore_field(depth, false, spacing, 0.5, false);
            assert!(
                (SHORE_FIELD_WATER..=SHORE_FIELD_MAX).contains(&w),
                "water {depth} {w}"
            );
            assert!(l < SHORE_FIELD_WATER, "land {depth} {l}");
        }
    }
}

#[test]
fn field_is_monotone_in_the_depth_and_bounded() {
    for spacing in [50.0, 400.0, 20_000.0] {
        let mut prev_w = 0;
        let mut prev_l = 0;
        for i in -400..=400 {
            let depth = f64::from(i) * spacing * 0.002;
            let w = shore_field(depth, true, spacing, 0.5, false);
            let l = shore_field(depth, false, spacing, 0.5, false);
            assert!(w >= prev_w && l >= prev_l, "monotone at {depth}");
            assert!(w <= SHORE_FIELD_MAX && l <= SHORE_FIELD_MAX);
            (prev_w, prev_l) = (w, l);
        }
        // Saturated beyond the clamp, a quarter of the spacing: deep water and high land are
        // the end values.
        assert_eq!(
            shore_field(1.0e6, true, spacing, 0.5, false),
            SHORE_FIELD_MAX
        );
        assert_eq!(shore_field(-1.0e6, false, spacing, 0.5, false), 0);
    }
}

#[test]
fn iso_line_of_the_interpolated_field_follows_the_data() {
    // Between a land vertex 3 m above the water and a water vertex 1 m below it, 100 m apart,
    // the zero of the linearly interpolated field sits 75 m from the water vertex's side, and
    // moves with the heights: the shore is not at the midpoint of the edge.
    let spacing = 100.0;
    let a = f64::from(shore_field(-3.0, false, spacing, 0.5, false)) / f64::from(SHORE_FIELD_MAX);
    let b = f64::from(shore_field(1.0, true, spacing, 0.5, false)) / f64::from(SHORE_FIELD_MAX);
    let t = (0.5 - a) / (b - a);
    assert!((t - 0.75).abs() < 0.01, "shore at {t} of the edge");
}

#[test]
fn payload_v7_round_trips_the_field() {
    let terrain = PlanetTerrain::new(7, TerrainParams::default(), 4).expect("terrain");
    let model = LodModel::from_terrain(&terrain, DEFAULT_KAPPA);
    let cube = CubeSphere::new(4);
    let id = PatchId::root(Face::PosY).children().expect("children")[1];
    let mut m = cube
        .build_mesh(id, &terrain, &model, false, &|| false)
        .expect("mesh");
    m.colours = (0..m.vertices.len())
        .map(|i| {
            let f = shore_field(i as f64 * 0.37 - 20.0, i % 3 != 0, 100.0, 0.5, false);
            let mf = shore_field(i as f64 * 0.11 - 9.0, i % 4 != 0, 200.0, 0.5, false);
            VertexColour {
                land: [1, 2, 3],
                water: [4, 5, 6],
                mask: (f / 255) as u8,
                mask_lo: (f % 255) as u8,
                morph_land: [7, 8, 9],
                morph_water: [10, 11, 12],
                morph_mask: (mf / 255) as u8,
                morph_mask_lo: (mf % 255) as u8,
                rough: 17,
                morph_rough: 17,
                morph_slope: 0,
            }
        })
        .collect();
    let bytes = encode_cell_payload(&m);
    assert_eq!(&bytes[4..8], &CELL_PAYLOAD_VERSION_V7.to_le_bytes());
    let n = m.vertices.len() as u32;
    let back = decode_cell_payload(&bytes, id.raw(), &|c| (c == 0).then_some(n)).expect("decode");
    // The legacy bytes carry no appearance targets: they decode to the identity morph normal.
    let mut identity = m.clone();
    for (t, v) in identity.morph.iter_mut().zip(&identity.vertices) {
        t.normal = v.normal;
    }
    // The legacy slope target is the vertex's own slope.
    for (c, v) in identity.colours.iter_mut().zip(&identity.vertices) {
        c.morph_slope = planetary_core::morph::own_slope_byte(m.origin, v.position, v.normal);
    }
    assert_eq!(back.colours, identity.colours);
    assert_eq!(back, identity);
    // And the v8/v9 encoder round-trips the real targets losslessly.
    let n9 = encode_cell_payload_v8(&m);
    let back9 = decode_cell_payload(&n9, id.raw(), &|c| (c == 0).then_some(n)).expect("decode v9");
    assert_eq!(back9, m);
}

#[test]
fn interior_values_keep_a_margin_from_the_threshold() {
    // A sea floor at the water level and a depression floor with every surrounding node of one
    // kind: the field stays at least a tenth away from one half, so the pixel is never a blend.
    let w = f64::from(shore_field(0.0, true, 100.0, 1.0, false)) / f64::from(SHORE_FIELD_MAX);
    let l = f64::from(shore_field(300.0, false, 100.0, 0.0, false)) / f64::from(SHORE_FIELD_MAX);
    assert!(w > 0.5 + 0.04 && l < 0.5 - 0.04, "{w} {l}");
    // Next to the shore the data and the node weight decide together (a gentle ramp, no margin).
    let w = f64::from(shore_field(0.2, true, 100.0, 0.7, false)) / f64::from(SHORE_FIELD_MAX);
    assert!(w > 0.5 && w < 0.6, "{w}");
}

#[test]
fn lake_shores_keep_a_floor_on_both_sides() {
    // A flat lake (water vertex at the level) beside a land vertex 0.3 m higher: the shore sits
    // at the midpoint region of the edge, not at the water vertex.
    let spacing = 100.0;
    let a = f64::from(shore_field(-0.3, false, spacing, 0.5, true)) / f64::from(SHORE_FIELD_MAX);
    let b = f64::from(shore_field(0.0, true, spacing, 0.5, true)) / f64::from(SHORE_FIELD_MAX);
    let t = (0.5 - a) / (b - a);
    assert!((0.4..0.8).contains(&t), "shore at {t} of the edge");
}

#[test]
fn flat_shore_follows_the_node_weight() {
    // Height says nothing (both vertices at the level): the shore sits where the node weight
    // crosses one half, not at the midpoint of the edge.
    let spacing = 100.0;
    let a = f64::from(shore_field(0.0, false, spacing, 0.3, true)) / f64::from(SHORE_FIELD_MAX);
    let b = f64::from(shore_field(0.0, true, spacing, 0.9, true)) / f64::from(SHORE_FIELD_MAX);
    let t = (0.5 - a) / (b - a);
    assert!(t > 0.2 && t < 0.4, "shore at {t} of the edge");
}
