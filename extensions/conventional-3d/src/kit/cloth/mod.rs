//! Cloth: awnings, banners, washing and bunting (village redesign, WP3). Owner: WP3
//! (`kit/cloth/*`). The old `clutter::{banner, laundry_line, pennant_line, ragged_patch}` stay
//! until the final cleanup (they are WP5's file); callers switch to these.
//!
//! Every piece of cloth is a smooth grid with its folds modelled as geometry (R30: sine folds of 2
//! to 5 cm, at least 8 segments to a wave), seen from both sides (the back is a copy 3 mm behind).
//! Colours come from the four canvas surfaces; the wall plane is z = 0, +Z out of the wall.

mod awning;
mod banner;
mod bunting;
mod garment;
pub(crate) mod skin;

use engine_sdk::Vec3;

use super::audit::{Check, Finding, Subject};
use super::{Emblem, Parts, Surface, hash01};

pub use garment::washing_line;

/// What a garment on a line is (R30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GarmentKind {
    /// A shirt.
    Shirt,
    /// A towel.
    Towel,
    /// A sheet.
    Sheet,
}

/// The texture tile of cloth (section F: 0.25 m at 128 px).
pub(crate) const TILE: f32 = 0.25;
/// Thickness of a layer of cloth.
pub(crate) const THICK: f32 = 0.003;

/// The cloth surfaces, in the order a palette draws from them.
pub(crate) const CLOTHS: [Surface; 4] = [
    Surface::CanvasBlue,
    Surface::CanvasYellow,
    Surface::Cloth,
    Surface::CanvasWhite,
];

/// Whether `s` is one of the surfaces cloth is made of.
pub(crate) fn is_cloth(s: Surface) -> bool {
    CLOTHS.contains(&s)
}

/// An awning `w` wide that reaches out `d` metres, sagging 3 to 6 cm between ribs (R30). Its wall
/// rail is the line y = 0, x from `-w / 2` to `w / 2`; the front edge is lower and `d` out.
#[must_use]
pub fn awning(w: f32, d: f32, seed: u32) -> Parts {
    awning::awning(w, d, seed)
}

/// A hanging banner `w` by `h` metres carrying `emblem`, on a pole at y = 0 held 15 cm out of the
/// wall. The emblem is a painted square (`Surface::SignBoard`, uv 0 to 1 over the cell) on the cloth.
#[must_use]
pub fn banner(w: f32, h: f32, emblem: Emblem, seed: u32) -> Parts {
    banner::banner(w, h, emblem, seed)
}

/// One garment hanging by its shoulders or corners, with a crease. Its origin is on the line it
/// hangs from; the garment's plane is x-y, its width along x.
#[must_use]
pub fn garment(kind: GarmentKind, seed: u32) -> Parts {
    garment::garment(kind, seed)
}

/// A bunting string from `a` to `b` with catenary sag of 8 to 12 percent of the span (R31).
#[must_use]
pub fn bunting(a: Vec3, b: Vec3, seed: u32) -> Parts {
    bunting::bunting(a, b, seed)
}

/// A rope from `a` to `b` hanging in a parabola `sag` metres below the chord, `n` segments.
pub(crate) fn catenary(a: Vec3, b: Vec3, sag: f32, n: u32) -> Vec<Vec3> {
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            a.lerp(b, t) - Vec3::Y * (4.0 * sag * t * (1.0 - t))
        })
        .collect()
}

fn finding(rule: &'static str, what: String) -> Finding {
    Finding { rule, what }
}

/// R30: cloth is not a flat card. For a flat grid every vertex normal equals its face normal; folds
/// bend them apart, so at least a third of the triangles of every cloth surface must differ from
/// their vertex normals.
fn cloth_not_flat(s: &Subject) -> Vec<Finding> {
    let mut out = Vec::new();
    for (surface, m) in &s.parts.0 {
        if !is_cloth(*surface) {
            continue;
        }
        let tris = m.indices.as_chunks::<3>().0;
        let bent = tris
            .iter()
            .filter(|t| {
                let p = t.map(|i| Vec3::from(m.vertices[i as usize].position));
                let face = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
                let avg = t
                    .iter()
                    .map(|&i| Vec3::from(m.vertices[i as usize].normal))
                    .sum::<Vec3>()
                    .normalize_or_zero();
                face.dot(avg).abs() < 0.9997
            })
            .count();
        if (bent as f32) < tris.len() as f32 / 3.0 {
            out.push(finding(
                "R30",
                format!(
                    "{surface:?}: only {bent} of {} triangles are bent",
                    tris.len()
                ),
            ));
        }
    }
    out
}

/// R31: a bunting string hangs 8 to 12 percent of its span below the chord.
fn bunting_sag(s: &Subject) -> Vec<Finding> {
    if !s.name.starts_with("bunting") {
        return vec![];
    }
    let Some(rope) = s.parts.0.get(&Surface::Bark) else {
        return vec![finding("R31", "no rope".into())];
    };
    let (Some(a), Some(b)) = (s.parts.1.ends.first(), s.parts.1.ends.last()) else {
        return vec![finding("R31", "rope ends not declared".into())];
    };
    let (a, b) = (a.at, b.at);
    let span = (b - a).length();
    let flat = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    // The deepest point of the rope below the chord, less the rope's own 4 mm radius.
    let sag = rope
        .vertices
        .iter()
        .map(|v| {
            let p = Vec3::from(v.position);
            let t = ((p - a).dot(flat) / flat.length_squared()).clamp(0.0, 1.0);
            a.y + (b.y - a.y) * t - p.y - 0.004
        })
        .fold(0.0f32, f32::max);
    let r = sag / span;
    if (0.08..=0.125).contains(&r) {
        vec![]
    } else {
        vec![finding(
            "R31",
            format!("sag {sag:.2} m of {span:.2} m is {:.0} percent", r * 100.0),
        )]
    }
}

/// WP3's checks for the audit registry.
#[must_use]
pub fn checks() -> Vec<Check> {
    let c = |rule, name, run| Check { rule, name, run };
    vec![
        c("R30", "cloth is folded geometry", cloth_not_flat),
        c("R31", "bunting sag 8 to 12 percent", bunting_sag),
    ]
}

/// A rope along x at the origin for a garment to hang from.
fn line() -> Parts {
    let mut p = Parts::new();
    p.on(Surface::Bark).cuboid(
        Vec3::new(-1.0, -0.004, -0.004),
        Vec3::new(1.0, 0.004, 0.004),
        0.1,
    );
    p
}

/// WP3's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    let wall = super::metal::test_wall();
    let on = |name: &str, parts: Parts, context: &Parts| Subject {
        context: Some(context.clone()),
        ..Subject::new(name, parts)
    };
    let mut v = vec![
        on("awning 2.4 x 1.2", awning(2.4, 1.2, 1), &wall),
        on("awning 1.2 x 0.9", awning(1.2, 0.9, 2), &wall),
        on(
            "banner 0.6 x 1.4",
            banner(0.6, 1.4, Emblem::Crown, 3),
            &wall,
        ),
        Subject::new(
            "bunting level",
            bunting(Vec3::new(0.0, 3.2, 0.4), Vec3::new(3.0, 3.2, 0.4), 4),
        ),
        Subject::new(
            "bunting slanted",
            bunting(Vec3::new(-1.0, 3.6, 0.0), Vec3::new(2.5, 3.0, 1.0), 5),
        ),
        Subject::new(
            "washing line",
            washing_line(Vec3::new(-1.5, 3.0, 0.4), Vec3::new(1.8, 3.1, 0.6), 6),
        ),
    ];
    let rope = line();
    for (i, k) in [GarmentKind::Shirt, GarmentKind::Towel, GarmentKind::Sheet]
        .into_iter()
        .enumerate()
    {
        v.push(on(&format!("garment {k:?}"), garment(k, i as u32), &rope));
    }
    v
}

/// A palette pick: the `k`-th draw of `seed` out of the cloth surfaces.
pub(crate) fn pick(seed: u32, k: u32) -> Surface {
    CLOTHS[(hash01(seed, k) * CLOTHS.len() as f32) as usize % CLOTHS.len()]
}
