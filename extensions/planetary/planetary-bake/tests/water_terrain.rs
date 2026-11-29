//! Water classes in a dataset `PlanetTerrain` (plan 14-05b) on a synthetic world: an ocean band,
//! a sunken basin the sea does not reach (land with negative heights), a deep basin that is
//! inland water, the old rule for a pack without the class layer, the LOD bounds for negative
//! land and flat water, and borders at class boundaries.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_sdk::DVec3;
use planetary_bake::water_bake::{classify, open_pack_input, write_records};
use planetary_core::lod::{DEFAULT_KAPPA, HeightRange, LodModel};
use planetary_core::{
    CellMesh, CubeSphere, DatasetHeights, DatasetSource, DetailConfig, Edge, HexSphere, Neighbor,
    PatchId, PlanetTerrain, SurfaceClass, TerrainParams, Topology, neighbor,
};
use planetary_dataset::build::{BuildConfig, tile_from_fn, write_pyramid_dir};
use planetary_dataset::{Dataset, HeightProvider};

const T: u32 = 16;
const FINEST: u8 = 3;
const SEED: u64 = 0x0014_005B;
const N: u32 = 8;

struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!(
            "planetary-bake-water-terrain-{}-{name}",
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

fn unit(x: f64, y: f64, z: f64) -> DVec3 {
    let l = (x * x + y * y + z * z).sqrt();
    DVec3::new(x / l, y / l, z / l)
}

/// Centre of the shallow basin the sea does not reach (land, floor about -75 m).
fn basin() -> DVec3 {
    unit(0.6, 0.0, 0.8)
}

/// Centre of the deep basin (floor about -725 m, inland water).
fn deep() -> DVec3 {
    unit(-0.5, -0.5, -0.7)
}

fn dot(a: DVec3, b: DVec3) -> f64 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn smooth(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The world in metres: an ocean band around the equator (|z| < 0.25), land elsewhere rising to
/// 1125 m at the poles, a shallow depression (-75 m) and a deep one (-725 m) in the land.
fn height(d: DVec3) -> f64 {
    let base = 1500.0 * (d.z.abs() - 0.25);
    let w1 = smooth((dot(d, basin()) - 0.97) / 0.03);
    let w2 = smooth((dot(d, deep()) - 0.97) / 0.03);
    base - 900.0 * w1 - 1400.0 * w2
}

fn cfg() -> BuildConfig {
    BuildConfig {
        tile_intervals: T,
        finest_level: FINEST,
        workers: 2,
        radius_m: 6_371_000.0,
        manifest_hash: [5; 32],
    }
}

/// Heights only (an "old" pack) in `dir`; with `water` the class sidecar is baked beside them.
fn pack(dir: &Path, water: bool) -> Arc<Dataset> {
    let source = |id: PatchId| tile_from_fn(id, T, height);
    write_pyramid_dir(dir, &cfg(), &source).expect("heights");
    if water {
        let input = open_pack_input(dir).expect("input");
        let (recs, report) = classify(&input, 2).expect("classify");
        write_records(dir, &input, recs, report).expect("write");
    }
    Arc::new(Dataset::open(dir).expect("open"))
}

fn terrain(ds: &Arc<Dataset>, relief: f64, detail: DetailConfig) -> PlanetTerrain {
    let params = TerrainParams {
        relief_scale: relief,
        ..TerrainParams::demo_v3()
    };
    let src = DatasetSource {
        heights: DatasetHeights::new(ds.clone()),
        detail,
    };
    PlanetTerrain::with_dataset(SEED, params, N, &src).expect("terrain")
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn dir(&mut self) -> DVec3 {
        loop {
            let (x, y, z) = (
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
            );
            let l2 = x * x + y * y + z * z;
            if l2 > 0.01 && l2 <= 1.0 {
                return unit(x, y, z);
            }
        }
    }
}

fn finest_k(ds: &Dataset) -> u8 {
    ds.max_sample_level()
}

#[test]
fn classes_give_flat_sea_negative_land_and_a_flat_lake() {
    let dir = TempDir::new("classes");
    let ds = pack(dir.path(), true);
    assert!(ds.has_water_class());
    let k = finest_k(&ds);
    // The band is ocean, the shallow basin is land below sea level, the deep basin is a lake.
    let on_band = unit(1.0, 0.0, 0.0);
    let raw = ds.height_at_dir(on_band, k).expect("band");
    assert!(raw < -100.0, "{raw}");
    assert_eq!(
        ds.surface_at_dir(on_band, raw).map(|s| s.class),
        Some(SurfaceClass::Ocean)
    );
    let raw_b = ds.height_at_dir(basin(), k).expect("basin");
    assert!(raw_b < -40.0 && raw_b > -110.0, "{raw_b}");
    assert_eq!(
        ds.surface_at_dir(basin(), raw_b).map(|s| s.class),
        Some(SurfaceClass::Land),
        "a depression the sea does not reach is land"
    );
    let raw_d = ds.height_at_dir(deep(), k).expect("deep");
    let Some(SurfaceClass::Lake(level)) = ds.surface_at_dir(deep(), raw_d).map(|s| s.class) else {
        panic!("the deep basin is inland water")
    };
    assert!((-500.0..-150.0).contains(&level), "{level}");
    assert!(raw_d < level);
    for relief in [1.0, 2.0] {
        let t = terrain(&ds, relief, DetailConfig::default());
        // Truth at the finest level (collision, camera altitude).
        assert_eq!(t.height_at_dir(on_band), 0.0, "sea is flat");
        let hb = t.height_at_dir(basin());
        assert!(
            (hb - raw_b * relief).abs() < 1e-6 && hb < 0.0,
            "land below sea level keeps its negative height ({hb})"
        );
        let hd = t.height_at_dir(deep());
        assert!(
            (hd - level * relief).abs() < 1e-6,
            "lake is flat at its level"
        );
    }
}

#[test]
fn a_pack_without_the_layer_keeps_the_old_rule() {
    let dir = TempDir::new("old");
    let ds = pack(dir.path(), false);
    assert!(!ds.has_water_class());
    let t = terrain(&ds, 1.0, DetailConfig::default());
    // Every point at or below zero is sea, flat at zero; the global range starts at zero.
    assert_eq!(t.height_at_dir(basin()), 0.0);
    assert_eq!(t.height_at_dir(deep()), 0.0);
    assert_eq!(t.min_surface_height(), 0.0);
    let topo = CubeSphere::new(N);
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, topo.sample_angle0());
    assert_eq!(model.height.min, 0.0);
}

#[test]
fn the_global_height_range_reaches_the_lowest_land_and_lake() {
    let dir = TempDir::new("range");
    let ds = pack(dir.path(), true);
    let t = terrain(&ds, 2.0, DetailConfig::recommended());
    let topo = CubeSphere::new(N);
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, topo.sample_angle0());
    assert!(model.height.min < 0.0);
    assert!(model.height.min <= ds.land_min_m() * 2.0 - 100.0);
    assert_eq!(model.height.min, t.min_surface_height());
}

fn cube_mesh(t: &PlanetTerrain, model: &LodModel, c: PatchId) -> CellMesh {
    CubeSphere::new(t.cells_per_edge())
        .build_mesh(c, t, model, false, &|| false)
        .expect("mesh")
}

/// Exact f64 directions of every grid vertex of a cell (the directions the mesh builders sample).
trait ExactGrid: Topology {
    fn grid_dirs(&self, c: Self::Cell, n: u32) -> Vec<DVec3>;
}

impl ExactGrid for CubeSphere {
    fn grid_dirs(&self, c: PatchId, n: u32) -> Vec<DVec3> {
        let mut v = Vec::new();
        for j in 0..=n {
            for i in 0..=n {
                v.push(planetary_core::vertex_dir(c, n, i, j));
            }
        }
        v
    }
}

impl ExactGrid for HexSphere {
    fn grid_dirs(&self, c: planetary_core::hex::CellId, n: u32) -> Vec<DVec3> {
        let frame = planetary_core::hex::CellFrame::new(c, n);
        let mut v = Vec::new();
        for k in 0..frame.sectors() {
            for s in 0..=n {
                for t in 0..=(n - s) {
                    v.push(planetary_core::hex::sample_dir(frame.sample(k, s, t)));
                }
            }
        }
        v
    }
}

/// True surface heights at the exact grid directions of cell `c` of `level`.
fn exact_range<T: ExactGrid>(t: &PlanetTerrain, topo: &T, c: T::Cell, level: u8) -> (f64, f64) {
    let a0 = topo.sample_angle0();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for d in topo.grid_dirs(c, N) {
        let h = t.sample_lv(d, level, a0).height;
        lo = lo.min(h);
        hi = hi.max(h);
    }
    (lo, hi)
}

fn aim(rng: &mut Rng, trial: usize) -> DVec3 {
    // A third of the trials aim at the shallow depression, a third at the deep one (the sea
    // band's edge is hit by the random third), each jittered.
    let c = match trial % 3 {
        0 => basin(),
        1 => deep(),
        _ => return rng.dir(),
    };
    let j = DVec3::new(
        rng.unit() * 0.3 - 0.15,
        rng.unit() * 0.3 - 0.15,
        rng.unit() * 0.3 - 0.15,
    );
    unit(c.x + j.x, c.y + j.y, c.z + j.z)
}

fn check_bounds<T: ExactGrid>(name: &str, t: &PlanetTerrain, topo: &T, trials: usize) -> usize {
    let model = LodModel::for_topology(t, DEFAULT_KAPPA, topo.sample_angle0());
    let mut rng = Rng(11);
    let tol = 1e-6;
    let (mut checked, mut negative) = (0, 0);
    for trial in 0..trials {
        let extra = 1 + (rng.next() % 3) as u8;
        let level = 1 + (rng.next() % 5) as u8;
        let dir = aim(&mut rng, trial);
        // A descendant cell and its ancestor through the primary-parent chain, the relation the
        // selection uses (a hex descendant can stick out of the ancestor's footprint).
        let b = topo.locate(dir, level + extra);
        let mut a = b;
        for _ in 0..extra {
            a = topo.primary_parent(a).expect("ancestor");
        }
        let ma = topo
            .build_mesh(a, t, &model, false, &|| false)
            .expect("mesh");
        let own = exact_range(t, topo, a, level);
        assert!(
            ma.height_min <= own.0 + tol && ma.height_max >= own.1 - tol,
            "{name}: cell range [{}, {}] does not hold its own samples {own:?}",
            ma.height_min,
            ma.height_max
        );
        let range = model.derived_range(
            HeightRange {
                min: ma.height_min,
                max: ma.height_max,
            },
            level,
        );
        let (lo, hi) = exact_range(t, topo, b, level + extra);
        assert!(
            lo >= range.min - tol && hi <= range.max + tol,
            "{name}: level {level}+{extra}: descendant [{lo}, {hi}] outside the ancestor              bound [{}, {}] (own {own:?})",
            range.min,
            range.max
        );
        assert!(lo >= model.height.min - tol && hi <= model.height.max + tol);
        if own.0 < 0.0 || lo < 0.0 {
            negative += 1;
        }
        checked += 1;
    }
    assert!(
        negative > 10,
        "{name}: the sample must include cells with negative heights ({negative})"
    );
    checked
}

#[test]
fn lod_bounds_hold_for_negative_land_and_flat_water_on_both_topologies() {
    let dir = TempDir::new("bounds");
    let ds = pack(dir.path(), true);
    let cube = CubeSphere::new(N);
    let hex = HexSphere::new(N).expect("hex");
    for relief in [1.0, 3.0] {
        for detail in [
            DetailConfig::default(),
            DetailConfig {
                enabled: true,
                cap_m: 60.0,
            },
        ] {
            let t = terrain(&ds, relief, detail);
            let label = format!("relief {relief} detail {}", detail.enabled);
            assert!(check_bounds(&format!("{label} cube"), &t, &cube, 220) >= 200);
            assert!(check_bounds(&format!("{label} hex"), &t, &hex, 120) >= 100);
        }
    }
}

/// Positions of the border vertices of `mesh` on edge `e`, in order along the edge.
fn edge_positions(m: &CellMesh, e: Edge) -> Vec<DVec3> {
    let n = N as usize;
    let w = n + 1;
    (0..=n)
        .map(|t| {
            let (i, j) = match e {
                Edge::NegU => (0, t),
                Edge::PosU => (n, t),
                Edge::NegV => (t, 0),
                Edge::PosV => (t, n),
            };
            let p = m.vertices[j * w + i].position;
            DVec3::new(
                m.origin.x + f64::from(p[0]),
                m.origin.y + f64::from(p[1]),
                m.origin.z + f64::from(p[2]),
            )
        })
        .collect()
}

#[test]
fn borders_agree_across_class_boundaries() {
    let dir = TempDir::new("seams");
    let ds = pack(dir.path(), true);
    let t = terrain(&ds, 1.0, DetailConfig::recommended());
    let topo = CubeSphere::new(N);
    let model = LodModel::for_topology(&t, DEFAULT_KAPPA, topo.sample_angle0());
    let mut checked = 0;
    let mut rng = Rng(3);
    for trial in 0..120 {
        let level = 2 + (rng.next() % 3) as u8;
        let aim = match trial % 3 {
            0 => unit(1.0, 0.0, 0.26),
            1 => deep(),
            _ => rng.dir(),
        };
        let j = DVec3::new(
            rng.unit() * 0.2 - 0.1,
            rng.unit() * 0.2 - 0.1,
            rng.unit() * 0.2 - 0.1,
        );
        let id = topo.locate(unit(aim.x + j.x, aim.y + j.y, aim.z + j.z), level);
        let m = cube_mesh(&t, &model, id);
        for e in [Edge::PosU, Edge::PosV] {
            let Neighbor { patch, edge, .. } = neighbor(id, e);
            let other = cube_mesh(&t, &model, patch);
            let mut a = edge_positions(&m, e);
            let mut b = edge_positions(&other, edge);
            // Neighbouring cells on different faces may run the shared edge in opposite
            // directions; compare as sets.
            let key = |v: &DVec3| (v.x.to_bits(), v.y.to_bits(), v.z.to_bits());
            let near = |x: DVec3, y: DVec3| {
                let d = DVec3::new(x.x - y.x, x.y - y.y, x.z - y.z);
                (d.x * d.x + d.y * d.y + d.z * d.z).sqrt() < 0.5
            };
            a.sort_by_key(key);
            b.sort_by_key(key);
            for p in &a {
                assert!(
                    b.iter().any(|q| near(*p, *q)),
                    "border vertex {p:?} of {id:?} has no partner on {patch:?}"
                );
            }
            checked += 1;
        }
    }
    assert!(checked > 100);
}
