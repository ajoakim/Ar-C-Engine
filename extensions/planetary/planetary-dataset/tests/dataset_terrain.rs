//! Dataset-backed `PlanetTerrain` (plan 14-02): level rule, water, seams, bounds, detail cap.
//!
//! Every test runs on the committed synthetic fixture (always) and on the real baked pack
//! `target/earth/gebco-l5` when it is present (skipped with a message otherwise).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_sdk::DVec3;
use planetary_core::lod::{DEFAULT_KAPPA, HeightRange, LodModel};
use planetary_core::mesh::{border_normal_at, skirt_depth};
use planetary_core::{
    CellMesh, CubeSphere, DatasetHeights, DatasetSource, DetailConfig, Face, HexSphere, PatchId,
    PlanetTerrain, TerrainParams, Topology, lattice_dir, level_offset,
};
use planetary_dataset::{Dataset, HeightProvider};

const SEED: u64 = 0x0014_0002_EA27;

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn real_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l5")
}

/// The level 6 sparse pack of plan 14-05 (heights plus the 500 m colour layers), when baked.
fn real_l6_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s")
}

struct Case {
    name: &'static str,
    ds: Arc<Dataset>,
    /// Cells per edge used for the terrain (cube) and sector side (hex).
    n: u32,
}

fn cases() -> Vec<Case> {
    let mut v = vec![Case {
        name: "fixture",
        ds: Arc::new(Dataset::open(&fixture_dir()).expect("fixture")),
        n: 8,
    }];
    match Dataset::open(&real_dir()) {
        Ok(ds) => v.push(Case {
            name: "gebco-l5",
            ds: Arc::new(ds),
            n: 16,
        }),
        Err(e) => eprintln!(
            "SKIP real pack: {} not available ({e}); run planetary-bake to build target/earth/gebco-l5",
            real_dir().display()
        ),
    }
    if let Ok(ds) = Dataset::open(&real_l6_dir()) {
        v.push(Case {
            name: "gebco-l6s",
            ds: Arc::new(ds),
            n: 16,
        });
    }
    v
}

fn source(c: &Case, detail: DetailConfig) -> DatasetSource {
    DatasetSource {
        heights: DatasetHeights::new(c.ds.clone()),
        detail,
    }
}

fn terrain(c: &Case, relief: f64, detail: DetailConfig, n: u32) -> PlanetTerrain {
    let params = TerrainParams {
        relief_scale: relief,
        ..TerrainParams::demo_v3()
    };
    PlanetTerrain::with_dataset(SEED, params, n, &source(c, detail)).expect("dataset terrain")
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
            let v = DVec3::new(
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
            );
            let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
            if l2 > 0.01 && l2 <= 1.0 {
                let l = l2.sqrt();
                return DVec3::new(v.x / l, v.y / l, v.z / l);
            }
        }
    }

    /// A direction over land when the terrain has any (rejection sampling), else any direction.
    fn land_dir(&mut self, t: &PlanetTerrain) -> DVec3 {
        for _ in 0..200 {
            let d = self.dir();
            if t.height_at_dir(d) > 5.0 {
                return d;
            }
        }
        self.dir()
    }
}

fn abs_pos(m: &CellMesh, i: usize) -> DVec3 {
    let p = m.vertices[i].position;
    DVec3::new(
        m.origin.x + f64::from(p[0]),
        m.origin.y + f64::from(p[1]),
        m.origin.z + f64::from(p[2]),
    )
}

fn dist(a: DVec3, b: DVec3) -> f64 {
    let d = DVec3::new(a.x - b.x, a.y - b.y, a.z - b.z);
    (d.x * d.x + d.y * d.y + d.z * d.z).sqrt()
}

fn model_for<T: Topology>(t: &PlanetTerrain, topo: &T) -> LodModel {
    LodModel::for_topology(t, DEFAULT_KAPPA, topo.sample_angle0())
}

/// Mesh of the cube patch `c`.
fn cube_mesh(t: &PlanetTerrain, model: &LodModel, c: PatchId) -> CellMesh {
    CubeSphere::new(t.cells_per_edge())
        .build_mesh(c, t, model, false, &|| false)
        .expect("mesh")
}

#[test]
fn cube_vertices_are_the_pyramid_nodes_and_water_is_flat() {
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let topo = CubeSphere::new(c.n);
        let model = model_for(&t, &topo);
        let (e, aligned) = level_offset(topo.sample_angle0());
        assert!(aligned, "{}", c.name);
        let n = c.n;
        let mut rng = Rng(7);
        let mut water = 0;
        let mut land = 0;
        for _ in 0..40 {
            let level = (rng.next() % 5) as u8;
            let dir = rng.dir();
            let id = topo.locate(dir, level);
            let m = cube_mesh(&t, &model, id);
            let k = level + e;
            for j in 0..=n {
                for i in 0..=n {
                    let vi = (j * (n + 1) + i) as usize;
                    let d = planetary_core::vertex_dir(id, n, i, j);
                    let want = if k <= c.ds.max_sample_level() && k >= c.ds.min_sample_level() {
                        let g = u64::from(n) << level;
                        let x = u64::from(id.xy().0) * u64::from(n) + u64::from(i);
                        let y = u64::from(id.xy().1) * u64::from(n) + u64::from(j);
                        let _ = g;
                        c.ds.node_height(id.face(), x, y, k).expect("node")
                    } else {
                        c.ds.height_at_dir(d, k).expect("sample")
                    };
                    let h = t.sample_lv(d, level, topo.sample_angle0()).height;
                    // With a water class layer (plan 14-05b) a vertex is the sea (flat at 0), an
                    // inland body (flat at its level) or land (the node height, real below sea
                    // level too, clamped to its tile's land range); without one every height at
                    // or below zero is the sea.
                    let (expect, is_water) = match c.ds.surface_at_dir(d, want) {
                        Some(s) => match s.class {
                            planetary_core::SurfaceClass::Ocean => (0.0, true),
                            planetary_core::SurfaceClass::Lake(l) => (l, true),
                            planetary_core::SurfaceClass::Land => {
                                (want.clamp(s.land_lo, s.land_hi), false)
                            }
                        },
                        None => (want.max(0.0), want <= 0.0),
                    };
                    assert!(
                        (h - expect).abs() < 1e-6,
                        "{} level {level} ({i},{j}): {h} vs {want}",
                        c.name
                    );
                    let r = abs_pos(&m, vi);
                    let radial = (r.x * r.x + r.y * r.y + r.z * r.z).sqrt() - 6_371_000.0;
                    assert!((radial - h).abs() < 0.5, "{}: {radial} vs {h}", c.name);
                    if is_water {
                        water += 1;
                    } else {
                        land += 1;
                    }
                }
            }
            assert!(m.height_min >= t.min_surface_height());
        }
        eprintln!("{}: {land} land and {water} water vertices", c.name);
        assert!(land > 0 && water > 0, "{} needs both", c.name);
    }
}

#[test]
fn mesh_is_a_pure_function_of_the_level_not_of_the_pyramid_cache() {
    // Reading other tiles first (cache churn) must not change a mesh.
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let topo = CubeSphere::new(c.n);
        let model = model_for(&t, &topo);
        let mut rng = Rng(11);
        let ids: Vec<PatchId> = (0..6)
            .map(|_| topo.locate(rng.land_dir(&t), 3 + (rng.next() % 4) as u8))
            .collect();
        let first: Vec<_> = ids.iter().map(|&i| cube_mesh(&t, &model, i)).collect();
        for _ in 0..200 {
            let _ = t.height_at_dir(rng.dir());
        }
        for (i, id) in ids.iter().enumerate().rev() {
            assert_eq!(first[i], cube_mesh(&t, &model, *id), "{}", c.name);
        }
    }
}

/// Border vertices shared by two same-level neighbours must agree bit for bit (normal and uv) and
/// in position to f32 accuracy.
fn assert_shared_borders<T: Topology>(
    name: &str,
    t: &PlanetTerrain,
    topo: &T,
    model: &LodModel,
    cell: T::Cell,
    min_shared: usize,
) -> usize {
    let a = topo
        .build_mesh(cell, t, model, false, &|| false)
        .expect("mesh");
    let mut nbs = Vec::new();
    topo.neighbors(cell, &mut nbs);
    let mut total = 0;
    for nb in nbs {
        let b = topo
            .build_mesh(nb, t, model, false, &|| false)
            .expect("mesh");
        let mut shared = 0;
        let grid_a = a.vertices.len();
        for ia in 0..grid_a {
            let pa = abs_pos(&a, ia);
            for ib in 0..b.vertices.len() {
                let pb = abs_pos(&b, ib);
                if dist(pa, pb) < 0.5 {
                    // Skirt copies hang below by `skirt_depth` and are far apart from the
                    // surface vertices of the other cell, so a match is a surface vertex pair.
                    let (va, vb) = (a.vertices[ia], b.vertices[ib]);
                    assert_eq!(
                        va.normal, vb.normal,
                        "{name}: normals differ at a shared vertex"
                    );
                    assert_eq!(va.uv, vb.uv, "{name}: uv differ at a shared vertex");
                    if !a.colours.is_empty() {
                        assert_eq!(
                            a.colours[ia], b.colours[ib],
                            "{name}: colours differ at a shared vertex"
                        );
                    }
                    shared += 1;
                }
            }
        }
        total += shared;
    }
    assert!(total >= min_shared, "{name}: only {total} shared vertices");
    total
}

#[test]
fn same_level_neighbours_share_borders_cube_and_hex() {
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let mut rng = Rng(21);
        let cube = CubeSphere::new(c.n);
        let cm = model_for(&t, &cube);
        let hex = HexSphere::new(c.n).expect("hex");
        let hm = model_for(&t, &hex);
        for _ in 0..4 {
            let d = rng.land_dir(&t);
            assert_shared_borders(c.name, &t, &cube, &cm, cube.locate(d, 3), 4 * c.n as usize);
            assert_shared_borders(c.name, &t, &hex, &hm, hex.locate(d, 3), 3 * c.n as usize);
        }
        // Across a cube-face edge: a patch touching the +Z / +X edge.
        let id = PatchId::new(Face::PosZ, 3, 7, 3).expect("id");
        assert_shared_borders(c.name, &t, &cube, &cm, id, 4 * c.n as usize);
    }
}

#[test]
fn level_mismatch_cracks_stay_inside_the_skirts() {
    // At the border between a parent (level L) and the child (level L+1) the two read different
    // pyramid levels. The skirts (ADR-0010) must cover the gap on both sides.
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let n = c.n;
        let topo = CubeSphere::new(n);
        let model = model_for(&t, &topo);
        let mut rng = Rng(31);
        let mut worst_ratio: f64 = 0.0;
        for _ in 0..60 {
            let level = 2 + (rng.next() % 5) as u8;
            let parent = topo.locate(rng.land_dir(&t), level);
            let (px, py) = parent.xy();
            let child_ids: Vec<PatchId> = (0..4)
                .map(|q| {
                    PatchId::new(
                        parent.face(),
                        level + 1,
                        2 * px + (q & 1),
                        2 * py + (q >> 1),
                    )
                    .expect("child")
                })
                .collect();
            let hp = |i: u32, j: u32| {
                t.sample_lv(
                    planetary_core::vertex_dir(parent, n, i, j),
                    level,
                    topo.sample_angle0(),
                )
                .height
            };
            let depth_parent = skirt_depth(&model, level);
            let depth_child = skirt_depth(&model, level + 1);
            for (q, cid) in child_ids.iter().enumerate() {
                let (ox, oy) = ((q as u32) & 1, (q as u32) >> 1);
                // Child edge on the parent's -u side (ox == 0, i == 0) and -v side (oy == 0, j == 0).
                for t_idx in 0..=n {
                    let hc_u = t
                        .sample_lv(
                            planetary_core::vertex_dir(*cid, n, 0, t_idx),
                            level + 1,
                            topo.sample_angle0(),
                        )
                        .height;
                    let hc_v = t
                        .sample_lv(
                            planetary_core::vertex_dir(*cid, n, t_idx, 0),
                            level + 1,
                            topo.sample_angle0(),
                        )
                        .height;
                    for (on_edge, hc, along_v) in [(ox == 0, hc_u, true), (oy == 0, hc_v, false)] {
                        if !on_edge {
                            continue;
                        }
                        // Parent coordinate along the edge, in parent grid cells.
                        let off = if along_v { oy } else { ox };
                        let pos = (f64::from(off * n + t_idx)) / 2.0;
                        let lo = pos.floor() as u32;
                        let hi = (lo + 1).min(n);
                        let f = pos - f64::from(lo);
                        let (a, b) = if along_v {
                            (hp(0, lo), hp(0, hi))
                        } else {
                            (hp(lo, 0), hp(hi, 0))
                        };
                        let coarse = a + (b - a) * f;
                        let diff = hc - coarse;
                        // Coarse above fine is hidden by the fine skirt, fine above coarse by the
                        // coarse skirt.
                        let ratio = if diff < 0.0 {
                            -diff / depth_child
                        } else {
                            diff / depth_parent
                        };
                        worst_ratio = worst_ratio.max(ratio);
                    }
                }
            }
        }
        eprintln!("{}: worst crack / skirt = {worst_ratio:.3}", c.name);
        assert!(
            worst_ratio <= 1.0,
            "{}: a level-mismatch crack exceeds the skirt ({worst_ratio})",
            c.name
        );
    }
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
    for d in topo.grid_dirs(c, t.cells_per_edge()) {
        let h = t.sample_lv(d, level, a0).height;
        lo = lo.min(h);
        hi = hi.max(h);
    }
    (lo, hi)
}

fn check_bounds<T: ExactGrid>(
    name: &str,
    t: &PlanetTerrain,
    topo: &T,
    model: &LodModel,
    seed: u64,
    trials: usize,
) -> usize {
    let mut rng = Rng(seed);
    // Strict: heights are recomputed at the exact f64 grid directions of both cells.
    let tol = 1e-6;
    let mut checked = 0;
    let mut worst: f64 = 0.0;
    for _ in 0..trials {
        let extra = 1 + (rng.next() % 3) as u8;
        let level = 1 + (rng.next() % 6) as u8;
        let dir = rng.land_dir(t);
        // A descendant cell and its ancestor through the primary-parent chain, which is the
        // relation the selection uses (`range_for`): for the hex sphere the descendant can stick
        // out of the ancestor's footprint.
        let b = topo.locate(dir, level + extra);
        let mut a = b;
        for _ in 0..extra {
            a = topo.primary_parent(a).expect("ancestor");
        }
        assert_eq!(topo.level(a), level);
        let ma = topo
            .build_mesh(a, t, model, false, &|| false)
            .expect("mesh");
        let own = exact_range(t, topo, a, level);
        assert!(
            ma.height_min <= own.0 + tol && ma.height_max >= own.1 - tol,
            "{name}: the cell range [{}, {}] does not hold its own samples {own:?}",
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
            "{name}: level {level}+{extra}: descendant surface [{lo}, {hi}] outside the \
             ancestor bound [{}, {}] (own samples {own:?})",
            range.min,
            range.max,
        );
        worst = worst.max((hi - own.1).max(own.0 - lo));
        checked += 1;
        let g = model.height;
        assert!(lo >= g.min - tol && hi <= g.max + tol);
    }
    eprintln!("{name}: {checked} ancestor/descendant pairs, worst excursion {worst:.1} m");
    checked
}

#[test]
fn lod_bounds_are_sound_for_random_cell_pairs() {
    for c in cases() {
        for detail in [
            DetailConfig::default(),
            DetailConfig {
                enabled: true,
                cap_m: 60.0,
            },
        ] {
            for relief in [1.0, 3.0] {
                // The real pack is slow in debug builds: two corners of the matrix are enough.
                if c.name != "fixture" && (relief == 1.0) == detail.enabled {
                    continue;
                }
                let t = terrain(&c, relief, detail, c.n);
                let cube = CubeSphere::new(c.n);
                let cm = model_for(&t, &cube);
                let hex = HexSphere::new(c.n).expect("hex");
                let hm = model_for(&t, &hex);
                let trials = if c.name == "fixture" { 60 } else { 30 };
                let label = format!("{} relief {relief} detail {}", c.name, detail.enabled);
                let n1 = check_bounds(&format!("{label} cube"), &t, &cube, &cm, 5, trials);
                let n2 = check_bounds(&format!("{label} hex"), &t, &hex, &hm, 6, trials);
                assert!(n1 > 20 && n2 > 20, "{label}: too few pairs ({n1}, {n2})");
            }
        }
    }
}

#[test]
fn bounds_are_local_index_derived_and_tight_over_water() {
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let topo = CubeSphere::new(c.n);
        let model = model_for(&t, &topo);
        let (_, hi) = c.ds.height_extent();
        // The global range is the data extent (water floors at 0, or at the lowest land and lake
        // when the pack has a water class layer) and no global residual exists.
        assert_eq!(model.height.min, t.min_surface_height());
        if c.ds.has_water_class() {
            assert!(model.height.min <= c.ds.land_min_m());
        } else {
            assert_eq!(model.height.min, 0.0);
        }
        assert!(model.height.max >= hi.max(0.0) && model.height.max < hi.max(0.0) + 1.0);
        assert!((0..25u8).all(|l| model.residual(l) == 0.0), "{}", c.name);
        // A cell over open ocean carries a range of exactly sea level (the tile extremes cut the
        // widening), so the selection never has to treat open water as potential mountains.
        let mut rng = Rng(61);
        let mut ocean_cells = 0;
        for _ in 0..400 {
            let d = rng.dir();
            // Levels whose tiles are not the coarsest one (sample level above the first tile level).
            let level = 7 + (rng.next() % 3) as u8;
            let id = topo.locate(d, level);
            let m = cube_mesh(&t, &model, id);
            if m.height_max == 0.0 {
                ocean_cells += 1;
                assert_eq!(m.height_min, 0.0);
            }
            // Without a class layer land cells never carry a negative minimum; with one the
            // minimum is at most the lowest land. The range is a real range either way.
            assert!(m.height_min >= model.height.min && m.height_min <= m.height_max);
            if !c.ds.has_water_class() {
                assert!(m.height_min >= 0.0);
            }
        }
        eprintln!(
            "{}: {ocean_cells} of 400 cells are pure ocean ranges",
            c.name
        );
        if c.name != "fixture" {
            assert!(ocean_cells > 50, "{}: {ocean_cells}", c.name);
        }
    }
}

#[test]
fn detail_off_is_the_plain_dataset_and_on_never_exceeds_the_cap() {
    for c in cases() {
        let off = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let cap = 37.0;
        let on = terrain(
            &c,
            1.0,
            DetailConfig {
                enabled: true,
                cap_m: cap,
            },
            c.n,
        );
        let topo = CubeSphere::new(c.n);
        let a0 = topo.sample_angle0();
        let kmax = c.ds.max_sample_level();
        let (e, _) = level_offset(a0);
        let mut rng = Rng(41);
        let mut max_seen: f64 = 0.0;
        let (mut sum, mut cnt) = (0.0, 0u32);
        for _ in 0..500 {
            let d = rng.land_dir(&off);
            // Levels at and below the data are untouched; finer levels get detail.
            for extra in [0u8, 1, 3, 6, 9] {
                let level = (kmax - e) + extra;
                let h0 = off.sample_lv(d, level, a0).height;
                let h1 = on.sample_lv(d, level, a0).height;
                let dd = h1 - h0;
                assert!(
                    dd.abs() <= cap + 1e-9,
                    "{}: detail {dd} > cap {cap}",
                    c.name
                );
                assert!(h1 >= 0.0, "detail pushed the surface below sea level");
                if extra == 0 {
                    assert_eq!(h0, h1, "{}: detail must not touch native levels", c.name);
                }
                if h0 == 0.0 {
                    assert_eq!(h1, 0.0, "{}: detail over water", c.name);
                }
                max_seen = max_seen.max(dd.abs());
                if extra == 9 {
                    sum += dd;
                    cnt += 1;
                }
            }
        }
        eprintln!(
            "{}: max |detail| {max_seen:.2} m of cap {cap}, mean {:.3} m",
            c.name,
            sum / f64::from(cnt)
        );
        // Zero-mean by construction (symmetric noise): the sample mean is tiny against the cap.
        assert!((sum / f64::from(cnt)).abs() < 0.25 * cap, "{}", c.name);
        // The collision truth includes the detail.
        let d = rng.land_dir(&off);
        let (hf, hn) = (on.height_at_dir(d), off.height_at_dir(d));
        assert!((hf - hn).abs() <= cap + 1e-9);
    }
}

#[test]
fn relief_scales_land_only() {
    for c in cases() {
        let a = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let b = terrain(&c, 2.0, DetailConfig::default(), c.n);
        let mut rng = Rng(51);
        for _ in 0..500 {
            let d = rng.dir();
            let (ha, hb) = (a.height_at_dir(d), b.height_at_dir(d));
            assert_eq!(hb, ha * 2.0, "{}", c.name);
        }
        assert!(b.params().max_relief() > a.params().max_relief());
    }
}

#[test]
fn finest_height_matches_the_pyramid_at_a_node() {
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let k = c.ds.max_sample_level();
        let g = 1u64 << k;
        let d = lattice_dir(Face::PosZ, g / 3, g / 5, g);
        let want = c.ds.height_at_dir(d, k).expect("sample");
        assert_eq!(t.height_at_dir(d), want.max(0.0));
        assert!((border_normal_at(&t, 4, d, 0.1).x).is_finite());
    }
}

/// At a level change the two sides read different pyramid levels; their height difference at the
/// same direction must stay below the skirt depth of the finer cell (the smaller of the two
/// skirts). The field difference is topology independent, so this covers hex and cube.
#[test]
fn level_mismatch_field_difference_is_inside_the_skirt_on_both_topologies() {
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let mut rng = Rng(71);
        let cube = CubeSphere::new(c.n);
        let hex = HexSphere::new(c.n).expect("hex");
        let models = [
            ("cube", cube.sample_angle0(), model_for(&t, &cube)),
            ("hex", hex.sample_angle0(), model_for(&t, &hex)),
        ];
        for (name, a0, model) in models {
            let mut worst: f64 = 0.0;
            for _ in 0..1500 {
                let d = rng.land_dir(&t);
                let level = 1 + (rng.next() % 9) as u8;
                let coarse = t.sample_lv(d, level, a0).height;
                let fine = t.sample_lv(d, level + 1, a0).height;
                let depth = skirt_depth(&model, level + 1);
                worst = worst.max((fine - coarse).abs() / depth);
            }
            eprintln!(
                "{} {name}: worst level-mismatch difference / skirt = {worst:.3}",
                c.name
            );
            assert!(worst <= 1.0, "{} {name}: {worst}", c.name);
        }
    }
}

/// The geomorph target of a child vertex that coincides with a parent vertex is the parent's own
/// mesh vertex (the parent level's height, not the child's).
#[test]
fn cube_morph_targets_land_on_the_parent_mesh() {
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let n = c.n;
        let topo = CubeSphere::new(n);
        let model = model_for(&t, &topo);
        let mut rng = Rng(81);
        let mut checked = 0;
        for _ in 0..12 {
            let level = 2 + (rng.next() % 5) as u8;
            let child = topo.locate(rng.land_dir(&t), level);
            let parent = child.parent().expect("parent");
            let targets = planetary_core::topology::cube::cube_morph_targets_f64(&t, &model, child)
                .expect("targets");
            let (x, y) = child.xy();
            for j in 0..=n {
                for i in 0..=n {
                    let (ni, nj) = ((x & 1) * n + i, (y & 1) * n + j);
                    if ni & 1 == 1 || nj & 1 == 1 {
                        continue;
                    }
                    let want = planetary_core::vertex_position_f64(&t, parent, ni / 2, nj / 2);
                    let got = targets.position[(j * (n + 1) + i) as usize];
                    assert_eq!(got, want, "{} level {level} ({i},{j})", c.name);
                    checked += 1;
                }
            }
        }
        assert!(checked > 100);
    }
}

/// Hex morph targets of the grid vertices lie on the parents' surface: nearly all of them stay
/// inside the parents' own sample range (the parent triangles interpolate between its samples;
/// the few vertices without a hit keep their own position, the documented identity fallback).
#[test]
fn hex_morph_targets_stay_inside_the_parent_range() {
    for c in cases() {
        let t = terrain(&c, 1.0, DetailConfig::default(), c.n);
        let n = c.n;
        let topo = HexSphere::new(n).expect("hex");
        let model = model_for(&t, &topo);
        let mut rng = Rng(91);
        let (mut inside, mut total) = (0usize, 0usize);
        for _ in 0..10 {
            let level = 2 + (rng.next() % 5) as u8;
            let child = topo.locate(rng.land_dir(&t), level);
            let mut parents = Vec::new();
            topo.parents(child, &mut parents);
            let (mut plo, mut phi) = (f64::INFINITY, f64::NEG_INFINITY);
            for p in parents {
                let (lo, hi) = exact_range(&t, &topo, p, level - 1);
                plo = plo.min(lo);
                phi = phi.max(hi);
            }
            let targets = planetary_core::hex::mesh::hex_morph_targets_f64(child, &t, &model)
                .expect("targets");
            let frame = planetary_core::hex::CellFrame::new(child, n);
            let grid = usize::from(frame.sectors()) * ((n + 1) * (n + 2) / 2) as usize;
            let slack = 1.0 + 0.01 * (phi - plo);
            for p in &targets.position[..grid] {
                let h = (p.x * p.x + p.y * p.y + p.z * p.z).sqrt() - 6_371_000.0;
                total += 1;
                if h >= plo - slack && h <= phi + slack {
                    inside += 1;
                }
            }
        }
        let frac = inside as f64 / total as f64;
        eprintln!(
            "{}: {:.1} percent of hex morph targets inside the parents' range",
            c.name,
            100.0 * frac
        );
        assert!(frac >= 0.9, "{}: only {frac}", c.name);
    }
}
