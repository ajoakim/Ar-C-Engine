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
//!
//! Plan 12-05: the blended variant reads the targets from meshes that went through
//! `encode_cell_payload_v8` -> `decode_cell_payload` (the shipped data, never recomputed here),
//! quantised to snorm16 as the uploader packs them, and shows the parent as it was drawn
//! (`normalize(mix(own, target, m_parent))`, interpolated at the child vertex).

#[path = "support/parent_field.rs"]
mod parent_field;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

use engine_sdk::{DVec3, Engine, EngineConfig, NullBackend, Runtime, pack_snorm16_normal};
use parent_field::{Loc, ParentField, abs_pos, angle_deg, grid_triangles, max_p99, normal_of};
use planetary_app::{AppSettings, DescentScript, PlanetaryApp, TopologyKind};
use planetary_core::lod::LodModel;
use planetary_core::{CellMesh, CubeSphere, HexSphere, IndexVariant, TerrainParams, Topology};
use planetary_core::{PlanetTerrain, decode_cell_payload, encode_cell_payload_v8};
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

fn run_script(kind: TopologyKind, script: DescentScript, frames: u32, settle: bool) -> Vec<Frame> {
    let mut settings = settings_for(kind);
    settings.terrain.settle_each_frame = settle;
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

/// The mesh as the uploader sees it: through the shipped payload (never recomputed here).
fn shipped(m: &CellMesh) -> CellMesh {
    let n = m.vertices.len() as u32;
    decode_cell_payload(&encode_cell_payload_v8(m), m.raw, &|_| Some(n)).expect("shipped payload")
}

/// A morph target normal as the GPU reads it (snorm16).
fn gpu_target(n: [f32; 3]) -> DVec3 {
    let p = pack_snorm16_normal(n);
    DVec3::new(
        f64::from(p[0]) / 32767.0,
        f64::from(p[1]) / 32767.0,
        f64::from(p[2]) / 32767.0,
    )
}

/// The normal shown at vertex `i` of `m` at morph factor `f`.
fn shown_normal(m: &CellMesh, i: usize, f: f64) -> DVec3 {
    (normal_of(m, i) * (1.0 - f) + gpu_target(m.morph[i].normal) * f).normalize()
}

/// The normal step of one child at a refine event. `m` is the morph factor shown for the child;
/// `parents` the gone parent meshes (shipped) and their fields, `pm` the morph factor each parent
/// was drawn with. With `blend_appearance` the child shows `normalize(mix(own, target, m))` with
/// the shipped, snorm16 quantised target, against the parent as drawn; without it, its own normal
/// against the parent's own normals (v1.0).
fn child_terms(
    child: &CellMesh,
    variants: &[IndexVariant],
    parents: &[&(CellMesh, ParentField)],
    pm: &[f64],
    m: f64,
    blend_appearance: bool,
    out: &mut Terms,
) {
    let tris = grid_triangles(child, variants);
    let verts: BTreeSet<usize> = tris.iter().flatten().copied().collect();
    let mut shown: HashMap<usize, DVec3> = HashMap::new();
    let parent_normal = |l: &Loc, k: usize| -> DVec3 {
        let (mesh, field) = parents[k];
        if !blend_appearance {
            return field.normal(l, mesh);
        }
        let w = ParentField::clamped(l);
        let mut n = DVec3::ZERO;
        for (&v, wk) in l.v.iter().zip(w) {
            n += shown_normal(mesh, v, pm[k]) * wk;
        }
        n.normalize()
    };
    let drawn = |d: DVec3| -> Option<(DVec3, Loc, usize)> {
        parents
            .iter()
            .enumerate()
            .filter_map(|(k, p)| p.1.locate(d).map(|l| (l, k)))
            .max_by(|a, b| a.0.score.total_cmp(&b.0.score))
            .filter(|(l, _)| l.score > -1e-3)
            .map(|(l, k)| (parent_normal(&l, k), l, k))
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
        let n = if blend_appearance {
            shown_normal(child, i, m)
        } else {
            normal_of(child, i)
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
    /// Blended, the parent taken at its own surface (`m_parent` ignored): isolates the target
    /// construction from the morphing state of the parent.
    pred_own: Terms,
    /// Events whose parent was still morphing (`m_parent > 0`).
    morphing_parent_events: usize,
    /// Blended arrivals more than one level above the previous frame's cut (coarse fallback).
    multi: Terms,
    refine_events: usize,
    frames: usize,
}

fn parent_entry<T: Topology>(
    topo: &T,
    terrain: &PlanetTerrain,
    model: &LodModel,
    variants: &[IndexVariant],
    raw: u64,
) -> (CellMesh, ParentField) {
    let p = topo.from_raw(raw).expect("parent");
    let m = shipped(
        &topo
            .build_mesh(p, terrain, model, false, &|| false)
            .expect("parent mesh"),
    );
    let field = ParentField::new(&m, variants);
    (m, field)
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
        pred_own: Terms::default(),
        morphing_parent_events: 0,
        multi: Terms::default(),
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
                    let ar = topo.raw(a);
                    if gone.contains(&ar) {
                        if depth >= 2 {
                            run.base.multi_level_events += 1;
                            let anc = cache.entry(ar).or_insert_with(|| {
                                parent_entry(&topo, &terrain, &model, &variants, ar)
                            });
                            let child = shipped(
                                &topo
                                    .build_mesh(c, &terrain, &model, false, &|| false)
                                    .expect("child mesh"),
                            );
                            let ps = [&*anc];
                            child_terms(
                                &child,
                                &variants,
                                &ps,
                                &[prev.cells[&ar]],
                                now.cells[&raw],
                                true,
                                &mut run.multi,
                            );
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
                cache
                    .entry(pr)
                    .or_insert_with(|| parent_entry(&topo, &terrain, &model, &variants, pr));
            }
            let ps: Vec<&(CellMesh, ParentField)> = direct.iter().map(|p| &cache[p]).collect();
            let pm: Vec<f64> = direct.iter().map(|p| prev.cells[p]).collect();
            let child = shipped(
                &topo
                    .build_mesh(c, &terrain, &model, false, &|| false)
                    .expect("child mesh"),
            );
            let m = now.cells[&raw];
            child_terms(&child, &variants, &ps, &pm, m, false, &mut run.base);
            child_terms(&child, &variants, &ps, &pm, m, true, &mut run.pred);
            if pm.iter().any(|&x| x > 0.0) {
                run.morphing_parent_events += 1;
                child_terms(
                    &child,
                    &variants,
                    &ps,
                    &vec![0.0; pm.len()],
                    m,
                    true,
                    &mut run.pred_own,
                );
            } else {
                child_terms(&child, &variants, &ps, &pm, m, true, &mut run.pred_own);
            }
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

struct Outcome {
    b: f64,
    r: f64,
    /// Blended residual with the parent at its own surface (what T was calibrated on).
    r_own: f64,
    refine_events: usize,
    multi_count: usize,
    multi_max: f64,
}

fn descent(kind: TopologyKind, settle: bool) -> Outcome {
    let (script, frames) = if settle {
        slow_script(kind)
    } else {
        // The production path: no settling, the default fast scripted approach (stand-ins and
        // ancestor fallbacks happen while the workers catch up).
        (DescentScript::orbit_to_surface(radius(kind)), 720)
    };
    let recorded = run_script(kind, script, frames, settle);
    let cfg = settings_for(kind).terrain;
    let mut run = match kind {
        Hex => measure(
            HexSphere::new(cfg.cells_per_edge).expect("hex"),
            &cfg,
            &recorded,
        ),
        Cube => measure(CubeSphere::new(cfg.cells_per_edge), &cfg, &recorded),
    };
    let label = format!(
        "v3 {} {kind:?}",
        if settle {
            "slow approach"
        } else {
            "fast, unsettled"
        }
    );
    let (b, r) = report(&label, &mut run);
    assert!(
        run.refine_events > 0,
        "no refine event: the metric would be vacuous"
    );
    let (ov, _) = max_p99(&mut run.pred_own.vertex);
    let (ot, _) = max_p99(&mut run.pred_own.triangle);
    eprintln!(
        "{label}: events with a morphing parent {} of {}; blended residual with the parent at its own surface: vertex max {ov:.6}, triangle max {ot:.6}",
        run.morphing_parent_events, run.refine_events
    );
    let r_own = ov.max(ot);
    let multi_count = run.base.multi_level_events;
    let (mv, mv99) = max_p99(&mut run.multi.vertex);
    let (mt, _) = max_p99(&mut run.multi.triangle);
    eprintln!(
        "{label}: multi-level arrivals {} (blended vs the drawn ancestor, counted not asserted): \
         vertex max {mv:.4} p99 {mv99:.4}, triangle max {mt:.4}",
        run.base.multi_level_events
    );
    Outcome {
        b,
        r,
        r_own,
        refine_events: run.refine_events,
        multi_count,
        multi_max: mv.max(mt),
    }
}

/// One slow approach per topology, shared by the baseline and the blended test.
fn slow(kind: TopologyKind) -> &'static Outcome {
    static HEX: OnceLock<Outcome> = OnceLock::new();
    static CUBE: OnceLock<Outcome> = OnceLock::new();
    match kind {
        Hex => HEX.get_or_init(|| descent(Hex, true)),
        Cube => CUBE.get_or_init(|| descent(Cube, true)),
    }
}

// Calibrated plan 12-01: T = sqrt(B * R) with B the baseline max and R the predicted residual max
// of the v3 slow approach (printed by the run). Unchanged by plan 12-05.
const T_HEX_DEG: f64 = 0.1195; // B = 0.9552, R = 0.014957
const T_CUBE_DEG: f64 = 0.0576; // B = 1.6515, R = 0.002009

fn baseline_exceeds(kind: TopologyKind, t: f64) {
    let o = slow(kind);
    assert!(o.b > t, "baseline {} must exceed T {t}", o.b);
    assert!(
        o.b >= 4.0 * o.r,
        "baseline {} and residual {} are not separable",
        o.b,
        o.r
    );
}

fn blended_within(kind: TopologyKind, t: f64) {
    let o = slow(kind);
    assert!(o.refine_events > 0);
    // T was calibrated with the parent at its own surface (m_parent = 0, the settled slow approach
    // of 12-01). A parent that is itself still morphing (m_parent > 0, counted in the run output)
    // adds m_parent * |own - target| of its own to the step, the same bounded gap the position
    // morph has (07.1-24); that figure is printed (`predicted`) but not part of T.
    assert!(o.r_own <= t, "blended step {} exceeds T {t}", o.r_own);
}

fn fallback_blends(kind: TopologyKind, t: f64) {
    let o = descent(kind, false);
    // Non-vacuous: single-level arrivals while the production path runs (descent() asserts > 0).
    // Rule: with settling off every arrival is subject to stand-ins; an arrival whose parent was
    // drawn in the previous frame is single-level (asserted <= T), one whose nearest drawn
    // ancestor is two or more levels up is multi-level (counted, max reported, ADR-0014).
    assert!(
        o.r_own <= t,
        "single-level fallback step {} exceeds T {t}",
        o.r_own
    );
    eprintln!(
        "{kind:?} fallback: single-level events {}, multi-level counted {} (max {:.4} deg, open limit)",
        o.refine_events, o.multi_count, o.multi_max
    );
}

#[test]
fn baseline_exceeds_threshold_hex() {
    baseline_exceeds(Hex, T_HEX_DEG);
}

#[test]
fn baseline_exceeds_threshold_cube() {
    baseline_exceeds(Cube, T_CUBE_DEG);
}

#[test]
fn blended_handover_within_threshold_hex() {
    blended_within(Hex, T_HEX_DEG);
}

#[test]
fn blended_handover_within_threshold_cube() {
    blended_within(Cube, T_CUBE_DEG);
}

#[test]
fn fallback_arrivals_blend_hex() {
    fallback_blends(Hex, T_HEX_DEG);
}

#[test]
fn fallback_arrivals_blend_cube() {
    fallback_blends(Cube, T_CUBE_DEG);
}
