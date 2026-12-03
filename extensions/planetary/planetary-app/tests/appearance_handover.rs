//! PLAN 12-01 (measure only): appearance handover at level changes on the procedural v3 planet.
//!
//! A refine event replaces a drawn parent by its children. The vertex shader morphs position and
//! uv but not the normal (`vs_morph`: `o.nrm = draw.normal * i.nrm`), so a child that arrives at
//! morph 1 sits on the parent's surface but shows its OWN normal: the lighting steps by the angle
//! between the child's normal and the normal the parent showed at that point (the parent's own
//! vertex normals interpolated across its triangle). This test measures that step per event, in
//! degrees, for the v1.0 behaviour (`blend_appearance = false`) and for the predicted behaviour
//! with a per-vertex normal target (`blend_appearance = true`, the target being the parent mesh
//! normals interpolated at the child vertex, packed as snorm16). `blend_appearance` is a knob of
//! this metric only; nothing in shipped code reads it.

#[path = "support/parent_field.rs"]
mod parent_field;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use engine_sdk::{DVec3, Engine, EngineConfig, NullBackend, Runtime};
use parent_field::{
    Loc, ParentField, abs_pos, angle_deg, grid_triangles, max_p99, normal_of, quantise_snorm16,
};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::PlanetTerrain;
use planetary_core::lod::LodModel;
use planetary_core::{CellMesh, CubeSphere, HexSphere, IndexVariant, TerrainParams, Topology};
use planetary_terrain::TerrainConfig;

use TopologyKind::{Cube, Hex};

/// Normal term below which a step is not visible (plan 12-01 visibility floor, degrees).
const NORMAL_FLOOR_DEG: f64 = 0.5;

struct Frame {
    cells: BTreeMap<u64, f64>,
    multi_level_handovers: u32,
}

fn settings_for(kind: TopologyKind) -> AppSettings {
    let mut s = match kind {
        Hex => AppSettings::default(),
        Cube => AppSettings::cube_default(),
    };
    s.terrain.settle_each_frame = true;
    s.terrain.terrain = TerrainParams::demo_v3();
    s
}

fn run_script(kind: TopologyKind, script: DescentScript, frames: u32) -> Vec<Frame> {
    let mut settings = settings_for(kind);
    settings.script = Some(script);
    let mut app = PlanetaryApp::new(settings).expect("app");
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).expect("runtime");
    rt.setup(&mut app).expect("setup");
    let mut out = Vec::with_capacity(frames as usize);
    for _ in 0..frames {
        rt.frame(&mut app, 1.0 / 60.0).expect("frame");
        let cells = app
            .drawn_raw()
            .into_iter()
            .zip(app.drawn_morphs())
            .collect();
        out.push(Frame {
            cells,
            multi_level_handovers: app.report().multi_level_handovers,
        });
    }
    app.shutdown();
    rt.shutdown().expect("shutdown");
    out
}

fn radius(kind: TopologyKind) -> f64 {
    settings_for(kind).terrain.terrain.radius
}

/// Constant fraction of the altitude per frame (0.5 %), no lateral motion (as morph_handover.rs).
fn slow_script(kind: TopologyKind) -> (DescentScript, u32) {
    let (start, end, rate) = (1.0e6f64, 100.0f64, 0.005f64);
    let frames = ((end / start).ln() / (1.0 - rate).ln()).ceil() as u32;
    (
        DescentScript {
            start_altitude: start,
            end_altitude: end,
            descent_seconds: f64::from(frames) / 60.0,
            lateral_radians: 0.0,
            ..DescentScript::orbit_to_surface(radius(kind))
        },
        frames,
    )
}

#[derive(Default)]
struct Terms {
    /// Per child grid vertex: angle (degrees) between the normal the child shows and the normal
    /// the parent showed at the same direction.
    vertex: Vec<f64>,
    /// Per child grid triangle centroid: the same for the linearly interpolated normal.
    triangle: Vec<f64>,
    /// Shipped v1.0 uv step (v1.0 morphs uv): max component of |child morph uv - parent uv drawn|.
    uv: Vec<f64>,
    outside: usize,
    multi_level_events: usize,
    multi_level_reported: u32,
}

/// The normal step of one child at a refine event. `m` is the morph factor shown for the child;
/// `parents` the gone parent meshes and their fields. With `blend_appearance` the child shows
/// `normalize(mix(own, target, m))` where `target` is the parent field at the vertex, snorm16
/// quantised; without it, its own normal (v1.0).
fn child_terms(
    child: &CellMesh,
    variants: &[IndexVariant],
    parents: &[&(CellMesh, ParentField)],
    m: f64,
    blend_appearance: bool,
    out: &mut Terms,
) {
    let tris = grid_triangles(child, variants);
    let verts: BTreeSet<usize> = tris.iter().flatten().copied().collect();
    let mut shown: HashMap<usize, DVec3> = HashMap::new();
    let drawn = |d: DVec3| -> Option<(DVec3, Loc, usize)> {
        parents
            .iter()
            .enumerate()
            .filter_map(|(k, p)| p.1.locate(d).map(|l| (l, k)))
            .max_by(|a, b| a.0.score.total_cmp(&b.0.score))
            .filter(|(l, _)| l.score > -1e-3)
            .map(|(l, k)| (parents[k].1.normal(&l, &parents[k].0), l, k))
    };
    for &i in &verts {
        let d = abs_pos(child, i).normalize();
        let Some((parent_n, loc, k)) = drawn(d) else {
            out.outside += 1;
            continue;
        };
        if !blend_appearance {
            let pm = &parents[k].0;
            let uv = |c: usize| {
                ParentField::interp(
                    &loc,
                    [0, 1, 2].map(|j| f64::from(pm.vertices[loc.v[j]].uv[c])),
                )
            };
            let mu = child.morph[i].uv;
            out.uv.push(
                (f64::from(mu[0]) - uv(0))
                    .abs()
                    .max((f64::from(mu[1]) - uv(1)).abs()),
            );
        }
        let own = normal_of(child, i);
        let n = if blend_appearance {
            let target = quantise_snorm16(parent_n);
            (own * (1.0 - m) + target * m).normalize()
        } else {
            own
        };
        shown.insert(i, n);
        out.vertex.push(angle_deg(n, parent_n));
    }
    for t in &tris {
        let (Some(a), Some(b), Some(c)) = (shown.get(&t[0]), shown.get(&t[1]), shown.get(&t[2]))
        else {
            continue;
        };
        let centre =
            (abs_pos(child, t[0]) + abs_pos(child, t[1]) + abs_pos(child, t[2])).normalize();
        if let Some((parent_n, _, _)) = drawn(centre) {
            out.triangle.push(angle_deg(*a + *b + *c, parent_n));
        }
    }
}

struct Run {
    base: Terms,
    pred: Terms,
    refine_events: usize,
    frames: usize,
}

fn measure<T: Topology>(topo: T, cfg: &TerrainConfig, frames: &[Frame]) -> Run {
    let terrain =
        PlanetTerrain::new(cfg.world_seed, cfg.terrain, cfg.cells_per_edge).expect("terrain");
    let model = LodModel::for_topology(&terrain, cfg.kappa, topo.sample_angle0());
    let variants = topo.index_variants();
    let mut cache: HashMap<u64, (CellMesh, ParentField)> = HashMap::new();
    let mut run = Run {
        base: Terms::default(),
        pred: Terms::default(),
        refine_events: 0,
        frames: frames.len(),
    };
    for f in 1..frames.len() {
        let (prev, now) = (&frames[f - 1], &frames[f]);
        let gone: BTreeSet<u64> = prev
            .cells
            .keys()
            .filter(|k| !now.cells.contains_key(k))
            .copied()
            .collect();
        let appeared: Vec<u64> = now
            .cells
            .keys()
            .filter(|k| !prev.cells.contains_key(k))
            .copied()
            .collect();
        for raw in appeared {
            let c = topo.from_raw(raw).expect("cell");
            let mut parents = Vec::new();
            topo.parents(c, &mut parents);
            let direct: Vec<u64> = parents
                .iter()
                .map(|&p| topo.raw(p))
                .filter(|p| gone.contains(p))
                .collect();
            if direct.is_empty() {
                // Grandparent (or deeper) replaced: counted, the metric needs a drawn parent.
                let mut cur = topo.primary_parent(c);
                let mut depth = 1;
                while let Some(a) = cur {
                    if gone.contains(&topo.raw(a)) {
                        if depth >= 2 {
                            run.base.multi_level_events += 1;
                        }
                        break;
                    }
                    cur = topo.primary_parent(a);
                    depth += 1;
                }
                continue;
            }
            run.refine_events += 1;
            for &pr in &direct {
                cache.entry(pr).or_insert_with(|| {
                    let p = topo.from_raw(pr).expect("parent");
                    let m = topo
                        .build_mesh(p, &terrain, &model, false, &|| false)
                        .expect("parent mesh");
                    let field = ParentField::new(&m, &variants);
                    (m, field)
                });
            }
            let ps: Vec<&(CellMesh, ParentField)> = direct.iter().map(|p| &cache[p]).collect();
            let child = topo
                .build_mesh(c, &terrain, &model, false, &|| false)
                .expect("child mesh");
            let m = now.cells[&raw];
            child_terms(&child, &variants, &ps, m, false, &mut run.base);
            child_terms(&child, &variants, &ps, m, true, &mut run.pred);
        }
        run.base.multi_level_reported += now.multi_level_handovers;
    }
    run
}

fn report(label: &str, run: &mut Run) -> (f64, f64) {
    let (bv, bv99) = max_p99(&mut run.base.vertex);
    let (bt, bt99) = max_p99(&mut run.base.triangle);
    let (pv, pv99) = max_p99(&mut run.pred.vertex);
    let (pt, pt99) = max_p99(&mut run.pred.triangle);
    let b = bv.max(bt);
    let r = pv.max(pt);
    let over = run
        .base
        .vertex
        .iter()
        .filter(|&&x| x > NORMAL_FLOOR_DEG)
        .count();
    let (uvm, uv99) = max_p99(&mut run.base.uv);
    eprintln!(
        "{label}: frames {} refine events {} (multi-level grandparent arrivals {}, report counter sum {}), \
         vertices measured {} (outside parent {}), triangles {}\n  \
         NORMAL degrees  baseline: vertex max {bv:.4} p99 {bv99:.4}, triangle max {bt:.4} p99 {bt99:.4}\n  \
         NORMAL degrees  predicted: vertex max {pv:.6} p99 {pv99:.6}, triangle max {pt:.6} p99 {pt99:.6}\n  \
         baseline vertices above the {NORMAL_FLOOR_DEG} degree floor: {over} of {}
           uv step of the shipped morph (not part of this plan's fix): max {uvm:.5} p99 {uv99:.5}
           B = {b:.4}, R = {r:.6}, B/R = {:.1}, floor {NORMAL_FLOOR_DEG}",
        run.frames,
        run.refine_events,
        run.base.multi_level_events,
        run.base.multi_level_reported,
        run.base.vertex.len(),
        run.base.outside,
        run.base.triangle.len(),
        run.base.vertex.len(),
        b / r.max(1e-12),
    );
    (b, r)
}

fn descent(kind: TopologyKind) -> (f64, f64, usize) {
    let (script, frames) = slow_script(kind);
    let recorded = run_script(kind, script, frames);
    let cfg = settings_for(kind).terrain;
    let mut run = match kind {
        Hex => measure(
            HexSphere::new(cfg.cells_per_edge).expect("hex"),
            &cfg,
            &recorded,
        ),
        Cube => measure(CubeSphere::new(cfg.cells_per_edge), &cfg, &recorded),
    };
    let (b, r) = report(&format!("v3 slow approach {kind:?}"), &mut run);
    assert!(
        run.refine_events > 0,
        "no refine event: the metric would be vacuous"
    );
    (b, r, run.refine_events)
}

// Calibrated plan 12-01: T = sqrt(B * R) with B the baseline max and R the predicted residual max
// of the v3 slow approach (printed by the run). The blended assertion is added by plan 05.
const T_HEX_DEG: f64 = 0.1195; // B = 0.9552, R = 0.014957
const T_CUBE_DEG: f64 = 0.0576; // B = 1.6515, R = 0.002009

#[test]
fn baseline_exceeds_threshold_hex() {
    let (b, r, _) = descent(Hex);
    assert!(b > T_HEX_DEG, "baseline {b} must exceed T {T_HEX_DEG}");
    assert!(
        b >= 4.0 * r,
        "baseline {b} and residual {r} are not separable"
    );
}

#[test]
fn baseline_exceeds_threshold_cube() {
    let (b, r, _) = descent(Cube);
    assert!(b > T_CUBE_DEG, "baseline {b} must exceed T {T_CUBE_DEG}");
    assert!(
        b >= 4.0 * r,
        "baseline {b} and residual {r} are not separable"
    );
}
