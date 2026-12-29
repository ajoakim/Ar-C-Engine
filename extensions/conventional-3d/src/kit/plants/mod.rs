//! Plants and living things (village redesign, WP4). Owner: WP4 (`kit/plants/*`, `kit/trees.rs`,
//! `foliage.rs`). Pure CPU builders; WP6 calls them from `build.rs`; WP4 does not edit `build.rs`.
//!
//! Every leaf and petal is a square card cut out by the alpha of the leaf atlas
//! (`texgen::leaf_atlas`): the `LeafIvy`, `LeafRose` and `LeafHedge` materials must be the atlas of
//! their `LeafKind`, alpha-tested at 0.5 and double sided like `LeafCard`.
//!
//! Wall plants: origin at the left foot of the wall, +X along the wall, +Y up, +Z out of it; a leaf
//! stands at most 6 cm out (R24). Leaves use `Surface::LeafIvy`, `LeafRose`, `LeafHedge`; stems use
//! `Surface::Bark`.

mod common;
mod grass;
mod ivy;
mod rose;
mod shrub;
mod window_box;

pub use common::pot_positions;
pub use grass::grass_tuft;
pub use ivy::ivy;
pub use rose::rose;
pub use shrub::shrub;
pub use window_box::window_box;

/// A ball of `cards` atlas leaves (4 to 6 cm, `LeafHedge`) over the ellipsoid of half sizes `half`
/// round `centre`, each leaf facing outward with its shading normal bent out of the ball (the
/// shrub's recipe), for topiary and climbers' clumps. Deterministic for `seed`.
pub(crate) fn foliage_ball(p: &mut Parts, centre: Vec3, half: Vec3, cards: u32, seed: u32) {
    let mut rng = Rng::new(seed, 0x70B);
    let mut planes = Planes::default();
    for _ in 0..cards {
        let d = rng.dir();
        let rad = 0.75 + 0.25 * rng.f().sqrt();
        let at = centre + d * half * rad;
        let radial = (d * Vec3::new(1.0 / half.x, 1.0 / half.y, 1.0 / half.z)).normalize_or_zero();
        let out = (radial + rng.dir() * 0.4).normalize_or_zero();
        let side = rng.dir();
        let along = (side - out * side.dot(out)).normalize_or_zero();
        if out == Vec3::ZERO || along == Vec3::ZERO || !planes.clear(at + along * 0.025, out) {
            continue;
        }
        let s = rng.range(0.045, 0.07);
        let cell = rng.leaf();
        card(
            p.on(Surface::LeafHedge),
            (at, along, out),
            s,
            cell,
            rng.f() < 0.5,
            radial,
        );
    }
}

/// A rose bloom of petal cards at `c` opening along `axis` (unit), outer petals of `size` metres.
pub(crate) fn rose_bloom(p: &mut Parts, c: Vec3, axis: Vec3, size: f32, seed: u32) {
    let mut rng = Rng::new(seed, 0xB10);
    let tint = (rng.f() * 8.0) as u32;
    bloom(p.on(Surface::LeafRose), (c, axis), size, tint, 6, &mut rng);
}

use self::common::{Planes, Rng, bloom, card};
use super::audit::{Check, Finding, SizeBand, Subject};
use super::{Parts, Surface};
use engine_sdk::Vec3;

const LEAVES: [Surface; 3] = [Surface::LeafIvy, Surface::LeafRose, Surface::LeafHedge];

/// Leaf cards of `parts`: (surface, four corners, uv of the first corner). A petal lives in the
/// bottom quarter of the atlas (`v >= 0.8`).
fn cards(parts: &Parts) -> Vec<(Surface, [Vec3; 4], [f32; 2])> {
    let mut out = Vec::new();
    for s in LEAVES {
        let Some(m) = parts.0.get(&s) else { continue };
        for q in m.indices.chunks(6) {
            let v = |k: usize| &m.vertices[q[k] as usize];
            out.push((s, [0, 1, 2, 5].map(|k| Vec3::from(v(k).position)), v(0).uv));
        }
    }
    out
}

fn finding(rule: &'static str, what: String) -> Finding {
    Finding { rule, what }
}

/// R23: every leaf card is a whole cell of the atlas (so its alpha cuts the leaf out) and is 3 to
/// 11 cm; a petal 2.75 to 4.5 cm.
fn leaf_cards(s: &Subject) -> Vec<Finding> {
    let mut out = Vec::new();
    for (surface, c, uv) in cards(&s.parts) {
        let side = (c[3] - c[0]).length();
        let petal = uv[1] >= 0.8;
        let band = if petal {
            0.0275..=0.0455
        } else {
            0.028..=0.115
        };
        if !band.contains(&side) {
            out.push(finding("R23", format!("{surface:?} card of {side:.3} m")));
        }
        let m = &s.parts.0[&surface];
        if m.vertices
            .iter()
            .any(|v| v.uv.iter().any(|t| !(0.0..=1.0).contains(t)))
        {
            out.push(finding("R23", format!("{surface:?} uv outside the atlas")));
            break;
        }
    }
    out
}

/// R24: leaves of a wall plant stand at most 6 cm off the wall (blooms excepted), stems within 2
/// cm of it, and no leaf is below the wall plane.
fn wall_standoff(s: &Subject) -> Vec<Finding> {
    if !(s.name.starts_with("ivy") || s.name.starts_with("rose")) {
        return vec![];
    }
    let mut out = Vec::new();
    for (surface, c, uv) in cards(&s.parts) {
        let (hi, lo) = (
            c.iter().map(|p| p.z).fold(f32::MIN, f32::max),
            c.iter().map(|p| p.z).fold(f32::MAX, f32::min),
        );
        if uv[1] < 0.8 && (hi > 0.06 || lo < 0.0) {
            out.push(finding(
                "R24",
                format!("{surface:?} leaf z {lo:.3}..{hi:.3}"),
            ));
        }
    }
    if let Some(bark) = s.parts.0.get(&Surface::Bark) {
        let near = bark
            .vertices
            .iter()
            .map(|v| v.position[2])
            .fold(f32::MAX, f32::min);
        if near > 0.02 {
            out.push(finding(
                "R24",
                format!("stems stand {near:.3} m off the wall"),
            ));
        }
    }
    out
}

/// R24: 120 to 300 leaves per square metre of the wall the ivy covers (0.25 m cells).
fn ivy_density(s: &Subject) -> Vec<Finding> {
    if !s.name.starts_with("ivy") {
        return vec![];
    }
    let cs = cards(&s.parts);
    let cells: std::collections::HashSet<(i32, i32)> = cs
        .iter()
        .map(|(_, c, _)| {
            (
                (c[0].x / 0.25).floor() as i32,
                (c[0].y / 0.25).floor() as i32,
            )
        })
        .collect();
    let per_m2 = cs.len() as f32 / (cells.len() as f32 * 0.0625);
    if (120.0..=300.0).contains(&per_m2) {
        vec![]
    } else {
        vec![finding("R24", format!("{per_m2:.0} leaves per m2"))]
    }
}

/// WP4's checks for the audit registry (R23 to R28).
#[must_use]
pub fn checks() -> Vec<Check> {
    let c = |rule, name, run| Check { rule, name, run };
    vec![
        c("R23", "leaf cards are atlas cells of leaf size", leaf_cards),
        c("R24", "wall plants cling to the wall", wall_standoff),
        c("R24", "ivy leaf density", ivy_density),
    ]
}

/// WP4's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    let mut v = Vec::new();
    for seed in [1, 2] {
        v.push(Subject::new(
            format!("ivy 4x3 s{seed}"),
            ivy(4.0, 3.0, seed),
        ));
        v.push(Subject::new(
            format!("rose 3x3.5 s{seed}"),
            rose(3.0, 3.5, seed),
        ));
        v.push(Subject {
            size: Some(SizeBand {
                min: Vec3::new(0.3, 0.3, 0.3),
                max: Vec3::new(1.3, 1.6, 1.3),
            }),
            ..Subject::new(format!("shrub r0.35 s{seed}"), shrub(seed, 0.35))
        });
        v.push(Subject::new(
            format!("window box 0.9 s{seed}"),
            window_box(0.9, seed),
        ));
        v.push(Subject::new(
            format!("grass tuft s{seed}"),
            grass_tuft(seed),
        ));
    }
    v
}
