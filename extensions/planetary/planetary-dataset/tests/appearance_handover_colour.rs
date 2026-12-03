//! PLAN 12-01 (measure only): appearance handover on the dataset colour path (payload v7, shader
//! `vs_morph_color`). There the normal, the roughness byte (`aux.x`) and the slope byte (`aux.y`,
//! computed from the unmorphed normal) are not blended; the colour already is (`morph_land`).
//!
//! For a deterministic set of directions and every mesh level a child cell is built with its parent
//! one level coarser. At each child grid vertex the step between what the child shows at morph 1
//! and what the parent showed at that direction (the parent mesh's own values interpolated across
//! its triangle) is measured per term: normal in degrees; rough and slope in 8-bit units; colour in
//! 8-bit sRGB units. `blend_appearance = false` is the v1.0 behaviour; `true` is the predicted
//! behaviour with the parent-level value as the vertex target (normal: parent normals interpolated,
//! snorm16; rough: the parent-level read `vertex_colour_lv(d, level - 1).rough`; slope: the uploader
//! formula on the target normal). The knob belongs to this metric only.

#[path = "../../planetary-app/tests/support/parent_field.rs"]
mod parent_field;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_sdk::DVec3;
use parent_field::{ParentField, abs_pos, angle_deg, max_p99, normal_of, quantise_snorm16};
use planetary_core::lod::{DEFAULT_KAPPA, LodModel};
use planetary_core::{
    CELL_HEADER_LEN, CELL_VERTEX_BYTES_V9, CubeSphere, DatasetHeights, DatasetSource, DetailConfig,
    PatchId, PlanetTerrain, TerrainParams, Topology, decode_cell_payload, encode_cell_payload_v8,
    level_offset,
};
use planetary_dataset::colour::{
    ColourBuildConfig, ColourLayer, build_colour_pyramid, colour_tile_from_fn,
};
use planetary_dataset::{Dataset, HeightProvider};

const SEED: u64 = 0x0014_0003_C010;
/// Visibility floors of plan 12-01: normal degrees, rough/slope bytes, colour bytes.
const T_NORMAL_DEG: f64 = 0.164;
/// Absolute bound (bytes) of the blended rough and slope steps (plan 12-05).
const ABS_BYTES: f64 = 2.0;
const FLOORS: (f64, f64, f64) = (0.5, 4.0, 2.0);

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn pack_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s")
}

fn field(d: DVec3) -> [f64; 3] {
    [128.0 + 100.0 * d.x, 128.0 + 90.0 * d.y, 128.0 + 80.0 * d.z]
}

fn coloured_fixture(layer_levels: u8) -> Arc<Dataset> {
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

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// `count` seeded unit directions.
fn directions(count: usize) -> Vec<DVec3> {
    let mut s = 0x12_01u64;
    let mut u = || (splitmix(&mut s) >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
    let mut out = Vec::new();
    while out.len() < count {
        let v = DVec3::new(u(), u(), u());
        if (0.01..=1.0).contains(&v.length_squared()) {
            out.push(v.normalize());
        }
    }
    out
}

/// The uploader's slope byte value (`uploader.rs::upload_colour`) of normal `n` at direction `d`.
fn slope_byte(n: DVec3, d: DVec3) -> f64 {
    ((2.0 * (1.0 - n.dot(d)).max(0.0)).sqrt().min(1.0) * 255.0 + 0.5).floor()
}

#[derive(Default)]
struct Terms {
    normal: Vec<f64>,
    rough: Vec<f64>,
    slope: Vec<f64>,
    colour: Vec<f64>,
    /// Plan definition of dC: |morph_land - the parent-level land colour at the same direction|.
    colour_plan: Vec<f64>,
    /// The same, split by whether the vertex lies on the patch border (diagnostic).
    colour_plan_border: Vec<f64>,
    colour_plan_interior: Vec<f64>,
    pairs: usize,
}

fn measure(
    t: &PlanetTerrain,
    n: u32,
    levels: std::ops::RangeInclusive<u8>,
    dirs: &[DVec3],
    blend_appearance: bool,
    shipped: bool,
) -> Terms {
    let cube = CubeSphere::new(n);
    let a0 = cube.sample_angle0();
    let model = LodModel::for_topology(t, DEFAULT_KAPPA, a0);
    let variants = cube.index_variants();
    let mut out = Terms::default();
    for &d0 in dirs {
        for level in levels.clone() {
            let (cc, pc) = (cube.locate(d0, level), cube.locate(d0, level - 1));
            let mut child = cube
                .build_mesh(cc, t, &model, false, &|| false)
                .expect("child");
            if shipped {
                // Plan 12-05: the targets as the uploader receives them, through the V9 payload.
                let bytes = encode_cell_payload_v8(&child);
                assert_eq!(bytes[4..8], 9u32.to_le_bytes());
                assert_eq!(
                    bytes.len(),
                    CELL_HEADER_LEN + child.vertices.len() * CELL_VERTEX_BYTES_V9
                );
                let nv = child.vertices.len() as u32;
                let back = decode_cell_payload(&bytes, child.raw, &|_| Some(nv)).expect("decode");
                assert_eq!(back, child, "V9 round trip is lossless");
                child = back;
            }
            let parent = cube
                .build_mesh(pc, t, &model, false, &|| false)
                .expect("parent");
            let pf = ParentField::new(&parent, &variants);
            out.pairs += 1;
            let grid = ((n + 1) * (n + 1)) as usize;
            for i in 0..grid {
                let d = abs_pos(&child, i).normalize();
                let Some(loc) = pf.locate(d) else { continue };
                if loc.score < -1e-3 {
                    continue;
                }
                let drawn_n = pf.normal(&loc, &parent);
                let drawn = |f: &dyn Fn(usize) -> f64| {
                    ParentField::interp(&loc, [f(loc.v[0]), f(loc.v[1]), f(loc.v[2])])
                };
                let drawn_rough = drawn(&|k| f64::from(parent.colours[k].rough));
                let drawn_slope =
                    drawn(&|k| slope_byte(normal_of(&parent, k), abs_pos(&parent, k).normalize()));
                let own_n = normal_of(&child, i);
                let own_rough = f64::from(child.colours[i].rough);
                let own_slope = slope_byte(own_n, d);
                let pc_here = t.vertex_colour_lv(d, level - 1, a0).expect("parent colour");
                let (shown_n, shown_rough, shown_slope);
                if shipped {
                    // Plan 12-04: what the mesh build actually carries (parent mesh values
                    // interpolated at the child vertex), normal quantised as the vertex packs it.
                    let target_n = quantise_snorm16(DVec3::new(
                        f64::from(child.morph[i].normal[0]),
                        f64::from(child.morph[i].normal[1]),
                        f64::from(child.morph[i].normal[2]),
                    ));
                    shown_n = target_n;
                    shown_rough = f64::from(child.colours[i].morph_rough);
                    shown_slope = f64::from(child.colours[i].morph_slope);
                } else if blend_appearance {
                    let target_n = quantise_snorm16(drawn_n);
                    shown_n = target_n;
                    shown_rough = f64::from(pc_here.rough);
                    shown_slope = slope_byte(target_n, d);
                } else {
                    shown_n = own_n;
                    shown_rough = own_rough;
                    shown_slope = own_slope;
                }
                out.normal.push(angle_deg(shown_n, drawn_n));
                out.rough.push((shown_rough - drawn_rough).abs());
                out.slope.push((shown_slope - drawn_slope).abs());
                // Colour: the child already shows `morph_land` at morph 1 (shipped v1.0 behaviour);
                // without the morph it would show its own land colour.
                let shown_c = if blend_appearance {
                    child.colours[i].morph_land
                } else {
                    child.colours[i].land
                };
                let mut dc = 0.0f64;
                for (ch, &sc) in shown_c.iter().enumerate() {
                    let drawn_c = ParentField::interp(
                        &loc,
                        [
                            f64::from(parent.colours[loc.v[0]].land[ch]),
                            f64::from(parent.colours[loc.v[1]].land[ch]),
                            f64::from(parent.colours[loc.v[2]].land[ch]),
                        ],
                    );
                    dc = dc.max((f64::from(sc) - drawn_c).abs());
                }
                out.colour.push(dc);
                let plan = (0..3)
                    .map(|ch| f64::from(child.colours[i].morph_land[ch].abs_diff(pc_here.land[ch])))
                    .fold(0.0, f64::max);
                out.colour_plan.push(plan);
                let (x, y) = (i as u32 % (n + 1), i as u32 / (n + 1));
                if x == 0 || y == 0 || x == n || y == n {
                    out.colour_plan_border.push(plan);
                } else {
                    out.colour_plan_interior.push(plan);
                }
            }
        }
    }
    out
}

/// Prints one block and returns `(B, R)` per term in the order normal, rough, slope, colour.
fn report(
    label: &str,
    t: &PlanetTerrain,
    n: u32,
    levels: std::ops::RangeInclusive<u8>,
    dirs: &[DVec3],
) -> [(f64, f64, f64); 4] {
    let mut base = measure(t, n, levels.clone(), dirs, false, false);
    let mut pred = measure(t, n, levels.clone(), dirs, true, false);
    let mut ship = measure(t, n, levels.clone(), dirs, true, true);
    let mut res = [(0.0, 0.0, 0.0); 4];
    for (name, v) in [
        ("all", &mut base.colour_plan),
        ("border", &mut base.colour_plan_border),
        ("interior", &mut base.colour_plan_interior),
    ] {
        let over = v.iter().filter(|&&x| x > FLOORS.2).count();
        let (m, p) = max_p99(v);
        eprintln!(
            "  plan dC {name} (morph_land vs parent-level land at the vertex): max {m} p99 {p}, above floor {over} of {}",
            v.len()
        );
    }
    eprintln!(
        "{label}: levels {levels:?}, directions {}, parent/child pairs {}, vertices {}",
        dirs.len(),
        base.pairs,
        base.normal.len()
    );
    let rows = [
        (
            "normal deg",
            &mut base.normal,
            &mut pred.normal,
            &mut ship.normal,
            FLOORS.0,
        ),
        (
            "rough byte",
            &mut base.rough,
            &mut pred.rough,
            &mut ship.rough,
            FLOORS.1,
        ),
        (
            "slope byte",
            &mut base.slope,
            &mut pred.slope,
            &mut ship.slope,
            FLOORS.1,
        ),
        (
            "colour byte",
            &mut base.colour,
            &mut pred.colour,
            &mut ship.colour,
            FLOORS.2,
        ),
    ];
    for (k, (name, b, p, sh, floor)) in rows.into_iter().enumerate() {
        let (bm, b99) = max_p99(b);
        let (pm, p99) = max_p99(p);
        let (sm, s99) = max_p99(sh);
        eprintln!(
            "  {name:11} SHIPPED (plan 12-04 mesh targets) max {sm:9.6} p99 {s99:9.6} | B/R {:.1}",
            bm / sm.max(1e-12)
        );
        eprintln!(
            "  {name:11} baseline max {bm:9.4} p99 {b99:9.4} | predicted max {pm:9.6} p99 {p99:9.6} | floor {floor} | B/R {:.1}",
            bm / pm.max(1e-12)
        );
        res[k] = (bm, pm, sm);
    }
    res
}

#[test]
fn baseline_exceeds_threshold_colour_fixture() {
    let ds = coloured_fixture(2);
    let (hk, ck) = ds.colour_levels().expect("colour");
    eprintln!(
        "fixture: max height sample level {}, colour levels {hk}..{ck}",
        ds.max_sample_level()
    );
    let t = terrain_of(ds, 8);
    let a0 = CubeSphere::new(8).sample_angle0();
    let (e, _) = level_offset(a0);
    eprintln!(
        "fixture: level offset e = {e}; colour read levels L+e for L in 2..=8 -> {}..{}",
        2 + e,
        8 + e
    );
    let r = report(
        "colour fixture (synthetic layer, cube n=8)",
        &t,
        8,
        2..=8,
        &directions(64),
    );
    assert!(
        r[0].0 > 0.0,
        "no normal step measured: the metric would be vacuous"
    );
}

#[test]
fn baseline_exceeds_threshold_colour_pack() {
    let dir = pack_dir();
    if !dir.join("index.bin").exists() {
        eprintln!("skipped: no Earth pack at {}", dir.display());
        return;
    }
    let ds = Arc::new(Dataset::open(&dir).expect("pack"));
    let colour = ds.colour_levels();
    eprintln!(
        "pack: max height sample level {}, colour levels {colour:?}",
        ds.max_sample_level()
    );
    let mut p = TerrainParams::demo_v3();
    p.radius = ds.radius_m();
    let source = DatasetSource {
        heights: DatasetHeights::new(ds),
        detail: DetailConfig::recommended(),
    };
    let t = PlanetTerrain::with_dataset(SEED, p, 16, &source).expect("terrain");
    assert!(t.has_colour(), "the pack has a colour layer");
    let r = report("Earth pack (cube n=16)", &t, 16, 3..=10, &directions(64));
    assert!(
        r[0].0 > 0.0,
        "no normal step measured: the metric would be vacuous"
    );
    // Calibrated plan 12-01: T = sqrt(B * R) from B = 17.9034, R = 0.0015 (normal, degrees).
    // Roughness, slope and colour are not separable (B < 4 R with the point-sampled parent-level
    // target) and get no threshold; the blended assertion is added by plan 05.
    assert!(
        r[0].0 > T_NORMAL_DEG,
        "baseline {} must exceed T {T_NORMAL_DEG}",
        r[0].0
    );
    assert!(
        r[0].0 >= 4.0 * r[0].1,
        "normal baseline and residual are not separable"
    );
    // Plan 12-05 pass criteria: the normal uses the calibrated T (baseline above, blended at or
    // below); rough and slope use absolute bounds (blended step <= 2 bytes, baseline above it).
    // The shipped slope is the INTERPOLATED parent slope (payload V9 `morph_slope`).
    assert!(r[0].2 <= T_NORMAL_DEG, "blended normal step {} deg", r[0].2);
    for (k, name) in [(1, "rough"), (2, "slope")] {
        assert!(
            r[k].0 > ABS_BYTES,
            "{name} baseline {} must exceed {ABS_BYTES}",
            r[k].0
        );
        assert!(r[k].2 <= ABS_BYTES, "blended {name} step {} bytes", r[k].2);
    }
    // Colour already morphs (`morph_land`): unchanged by plan 12-05, reported only.
}
