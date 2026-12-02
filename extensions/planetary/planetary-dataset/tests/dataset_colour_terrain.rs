//! Per-vertex colour of a dataset planet (plan 14-03) on the committed height fixture with a
//! synthetic colour layer attached in memory: colours exist exactly when the pack has a layer,
//! the water mask follows the height rule, same-level neighbours share border colours, payloads
//! are v5 and identical across threads, and a planet without colour keeps the v4 payload.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_sdk::DVec3;
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CELL_HEADER_LEN, CELL_PAYLOAD_VERSION, CELL_PAYLOAD_VERSION_V6, CELL_PAYLOAD_VERSION_V7,
    CELL_VERTEX_BYTES, CELL_VERTEX_BYTES_V7, CellMesh, CubeSphere, DatasetHeights, DatasetSource,
    DetailConfig, HexSphere, PatchId, PlanetTerrain, TerrainParams, Topology, decode_cell_payload,
    encode_cell_payload, vertex_dir,
};
use planetary_dataset::colour::{
    ColourBuildConfig, ColourLayer, build_colour_pyramid, colour_tile_from_fn,
};
use planetary_dataset::{Dataset, HeightProvider};

const SEED: u64 = 0x0014_0003_C010;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Smooth colour field (bytes), no trigonometry.
fn field(d: DVec3) -> [f64; 3] {
    [128.0 + 100.0 * d.x, 128.0 + 90.0 * d.y, 128.0 + 80.0 * d.z]
}

fn coloured(layer_levels: u8) -> Arc<Dataset> {
    let mut ds = Dataset::open(&fixture_dir()).expect("fixture");
    let t = ds.index().header().tile_intervals;
    let src = move |id: PatchId| colour_tile_from_fn(id, t, field);
    let mut pack = Vec::new();
    let idx = build_colour_pyramid(
        &ColourBuildConfig {
            tile_intervals: t,
            finest_level: layer_levels,
            workers: 1,
            height_manifest_hash: [0; 32],
        },
        &src,
        &mut pack,
    )
    .expect("colour build");
    ds.set_colour(ColourLayer::from_memory(&idx.to_bytes(), pack).expect("layer"))
        .expect("attach");
    Arc::new(ds)
}

fn terrain_of(ds: Arc<Dataset>, n: u32) -> PlanetTerrain {
    let source = DatasetSource {
        heights: DatasetHeights::new(ds),
        detail: DetailConfig::default(),
    };
    PlanetTerrain::with_dataset(SEED, TerrainParams::demo_v3(), n, &source).expect("terrain")
}

fn model_for<T: Topology>(t: &PlanetTerrain, topo: &T) -> LodModel {
    LodModel::for_topology(t, DEFAULT_KAPPA, topo.sample_angle0())
}

fn abs_pos(m: &CellMesh, i: usize) -> DVec3 {
    let p = m.vertices[i].position;
    DVec3::new(
        m.origin.x + f64::from(p[0]),
        m.origin.y + f64::from(p[1]),
        m.origin.z + f64::from(p[2]),
    )
}

fn cells_cube(t: &PlanetTerrain) -> Vec<(CellMesh, PatchId)> {
    let cube = CubeSphere::new(t.cells_per_edge());
    let model = model_for(t, &cube);
    [2u8, 3]
        .iter()
        .flat_map(|&l| {
            PatchId::level_iter(l)
                .step_by(7)
                .take(6)
                .collect::<Vec<_>>()
        })
        .map(|id| {
            (
                cube.build_mesh(id, t, &model, false, &|| false)
                    .expect("mesh"),
                id,
            )
        })
        .collect()
}

#[test]
fn colours_exist_only_with_a_colour_layer() {
    let plain = terrain_of(Arc::new(Dataset::open(&fixture_dir()).expect("fixture")), 8);
    assert!(!plain.has_colour());
    let cube = CubeSphere::new(8);
    let m = cube
        .build_mesh(
            PatchId::level_iter(2).next().expect("id"),
            &plain,
            &model_for(&plain, &cube),
            false,
            &|| false,
        )
        .expect("mesh");
    assert!(m.colours.is_empty());
    let bytes = encode_cell_payload(&m);
    assert_eq!(&bytes[4..8], &CELL_PAYLOAD_VERSION.to_le_bytes());

    let t = terrain_of(coloured(2), 8);
    assert!(t.has_colour());
    for (m, _) in cells_cube(&t) {
        assert_eq!(m.colours.len(), m.vertices.len());
    }
}

#[test]
fn mask_follows_the_water_rule_and_colours_come_from_the_layer() {
    let t = terrain_of(coloured(2), 8);
    let (mut water, mut land) = (0usize, 0usize);
    for (m, id) in cells_cube(&t) {
        let n = t.cells_per_edge();
        for i in 0..((n + 1) * (n + 1)) as usize {
            // Exact vertex direction (the f32 positions would blur a knife-edge coast).
            let d = vertex_dir(id, n, i as u32 % (n + 1), i as u32 / (n + 1));
            let h = t
                .sample_lv(d, id.level(), std::f64::consts::FRAC_PI_2 / f64::from(n))
                .height;
            let c = m.colours[i];
            if h <= 0.0 {
                assert!(c.is_water(), "water vertex {i}");
                water += 1;
            } else {
                assert!(!c.is_water(), "land vertex {i}");
                land += 1;
                let want = field(d);
                for ch in 0..3 {
                    assert!(
                        (f64::from(c.land[ch]) - want[ch]).abs() < 12.0,
                        "land colour {:?} vs field {want:?}",
                        c.land
                    );
                }
            }
        }
    }
    assert!(water > 0 && land > 0, "fixture should show both surfaces");
}

#[test]
fn same_level_neighbours_share_border_colours() {
    let t = terrain_of(coloured(2), 8);
    let cube = CubeSphere::new(8);
    let model = model_for(&t, &cube);
    let hex = HexSphere::new(8).expect("hex");
    let hmodel = model_for(&t, &hex);
    let mut checked = 0usize;
    let mut compare = |a: &CellMesh, b: &CellMesh| {
        for ia in 0..a.vertices.len() {
            let pa = abs_pos(a, ia);
            for ib in 0..b.vertices.len() {
                let pb = abs_pos(b, ib);
                let d = DVec3::new(pa.x - pb.x, pa.y - pb.y, pa.z - pb.z);
                if (d.x * d.x + d.y * d.y + d.z * d.z).sqrt() < 0.5 {
                    assert_eq!(a.colours[ia], b.colours[ib]);
                    checked += 1;
                }
            }
        }
    };
    for id in PatchId::level_iter(3).step_by(37).take(4) {
        let a = cube
            .build_mesh(id, &t, &model, false, &|| false)
            .expect("mesh");
        let mut nbs = Vec::new();
        cube.neighbors(id, &mut nbs);
        for nb in nbs {
            let b = cube
                .build_mesh(nb, &t, &model, false, &|| false)
                .expect("mesh");
            compare(&a, &b);
        }
    }
    let cell = hex.locate(DVec3::new(0.6, 0.48, 0.64), 3);
    let a = hex
        .build_mesh(cell, &t, &hmodel, false, &|| false)
        .expect("mesh");
    let mut nbs = Vec::new();
    hex.neighbors(cell, &mut nbs);
    for nb in nbs {
        let b = hex
            .build_mesh(nb, &t, &hmodel, false, &|| false)
            .expect("mesh");
        compare(&a, &b);
    }
    assert!(checked > 100, "only {checked} shared vertices compared");
}

#[test]
fn payload_v7_round_trips_and_is_identical_across_threads() {
    let t = Arc::new(terrain_of(coloured(2), 8));
    let cube = Arc::new(CubeSphere::new(8));
    let model = model_for(&t, &*cube);
    let ids: Vec<PatchId> = PatchId::level_iter(3).step_by(11).take(16).collect();
    let serial: Vec<Vec<u8>> = ids
        .iter()
        .map(|&id| {
            encode_cell_payload(
                &cube
                    .build_mesh(id, &t, &model, false, &|| false)
                    .expect("mesh"),
            )
        })
        .collect();
    let vc = ((8 + 1) * (8 + 1) + 4 * (8 + 1)) as u32;
    for (id, bytes) in ids.iter().zip(&serial) {
        assert_eq!(&bytes[4..8], &CELL_PAYLOAD_VERSION_V7.to_le_bytes());
        let m = decode_cell_payload(bytes, id.raw(), &|_| Some(vc)).expect("decode");
        assert_eq!(m.colours.len(), m.vertices.len());
        assert_eq!(&encode_cell_payload(&m), bytes, "re-encode is identical");
    }
    let mut handles = Vec::new();
    for w in 0..4usize {
        let (t, cube, ids) = (Arc::clone(&t), Arc::clone(&cube), ids.clone());
        handles.push(std::thread::spawn(move || {
            let model = model_for(&t, &*cube);
            ids.iter()
                .enumerate()
                .filter(|(k, _)| k % 4 == w)
                .map(|(k, &id)| {
                    (
                        k,
                        encode_cell_payload(
                            &cube
                                .build_mesh(id, &t, &model, false, &|| false)
                                .expect("mesh"),
                        ),
                    )
                })
                .collect::<Vec<_>>()
        }));
    }
    for h in handles {
        for (k, bytes) in h.join().expect("thread") {
            assert_eq!(bytes, serial[k], "cell {k}");
        }
    }
}

#[test]
fn corrupt_colour_bytes_are_rejected() {
    let t = terrain_of(coloured(2), 8);
    let cube = CubeSphere::new(8);
    let id = PatchId::level_iter(2).nth(5).expect("id");
    let m = cube
        .build_mesh(id, &t, &model_for(&t, &cube), false, &|| false)
        .expect("mesh");
    let bytes = encode_cell_payload(&m);
    let vc = m.vertices.len() as u32;
    let count = &move |_: u8| Some(vc);
    assert!(decode_cell_payload(&bytes, id.raw(), count).is_ok());
    // v7: the mask bytes are the halves of a 16-bit field, so any value is a valid field and the
    // payload re-encodes unchanged.
    let at = CELL_HEADER_LEN + CELL_VERTEX_BYTES_V7;
    let mut field = bytes.clone();
    field[at + 3] = 7;
    field[at + 7] = 1;
    field[at + 8 + 3] = 9;
    let m = decode_cell_payload(&field, id.raw(), count).expect("16-bit field");
    assert_eq!(encode_cell_payload(&m), field);
    // The legacy v6 layout (one byte less per vertex) still decodes, and there the mask must be
    // 0 or 255 and the pad byte zero.
    let v6 = |edit: &dyn Fn(&mut [u8])| {
        let mut out = bytes[..CELL_HEADER_LEN].to_vec();
        out[4..8].copy_from_slice(&CELL_PAYLOAD_VERSION_V6.to_le_bytes());
        for v in bytes[CELL_HEADER_LEN..].chunks(CELL_VERTEX_BYTES_V7) {
            out.extend_from_slice(&v[..CELL_VERTEX_BYTES_V7 - 1]);
        }
        edit(&mut out[CELL_HEADER_LEN..]);
        out
    };
    let stride6 = CELL_VERTEX_BYTES_V7 - 1;
    let ok = v6(&|b| {
        // v7 smooth masks are not legal v6 values; clear them so the legacy rules hold.
        for v in b.chunks_mut(stride6) {
            v[CELL_VERTEX_BYTES + 3] = 0;
            v[CELL_VERTEX_BYTES + 7] = 0;
            v[CELL_VERTEX_BYTES + 8 + 3] = 0;
        }
    });
    assert!(decode_cell_payload(&ok, id.raw(), count).is_ok());
    let mut bad = ok.clone();
    bad[CELL_HEADER_LEN + CELL_VERTEX_BYTES + 3] = 7;
    assert!(decode_cell_payload(&bad, id.raw(), count).is_err());
    let mut bad = ok.clone();
    bad[CELL_HEADER_LEN + CELL_VERTEX_BYTES + 7] = 1;
    assert!(decode_cell_payload(&bad, id.raw(), count).is_err());
    let mut bad = ok.clone();
    bad[CELL_HEADER_LEN + CELL_VERTEX_BYTES + 8 + 3] = 9;
    assert!(decode_cell_payload(&bad, id.raw(), count).is_err());
    assert!(decode_cell_payload(&bytes[..bytes.len() - 3], id.raw(), count).is_err());
}

#[test]
fn provider_without_colour_reports_none() {
    let ds = Dataset::open(&fixture_dir()).expect("fixture");
    assert!(ds.colour_levels().is_none());
}

/// The geomorph colour (plan 14-05): a vertex's morph colour is the colour the same direction has
/// one mesh level coarser, so a vertex that moves onto its parent's surface also takes its
/// parent's colour. Levels beyond the finest data level have nothing coarser to differ, and a read
/// is a pure function of direction and level.
#[test]
fn morph_colour_is_the_parent_level_colour() {
    let t = terrain_of(coloured(2), 8);
    let cube = CubeSphere::new(8);
    let a0 = cube.sample_angle0();
    let (e, _) = planetary_core::level_offset(a0);
    let ds = coloured(2);
    let (_, ck) = ds.colour_levels().expect("colour");
    let kmax = ds.max_sample_level();
    let mut differing = 0;
    for id in PatchId::level_iter(3).step_by(5).take(12) {
        for (i, j) in [(1u32, 2u32), (3, 5), (7, 1), (4, 4)] {
            let d = vertex_dir(id, 8, i, j);
            for level in 1..=8u8 {
                let me = t.vertex_colour_lv(d, level, a0).expect("colour");
                let k = level + e;
                if k > ck.max(kmax) {
                    assert_eq!(
                        (me.morph_land, me.morph_water, me.morph_field()),
                        (me.land, me.water, me.field()),
                        "level {level} has nothing coarser than the data"
                    );
                } else {
                    let parent = t.vertex_colour_lv(d, level - 1, a0).expect("parent colour");
                    assert_eq!(me.morph_land, parent.land, "level {level}");
                    assert_eq!(me.morph_water, parent.water);
                    assert_eq!(me.morph_field(), parent.field());
                    differing += usize::from(me.morph_land != me.land);
                }
                assert_eq!(me, t.vertex_colour_lv(d, level, a0).expect("again"));
            }
        }
    }
    assert!(differing > 0, "no vertex changes colour between levels");
}
