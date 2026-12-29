//! The street-kit audit harness (village redesign, step 0): the rules of
//! `docs/village-redesign/02-detail-rules.md` that are marked automated, as functions over
//! [`Parts`]. Each work package adds its own checks and subjects in its own module
//! (`facade::checks`, `metal::audit_subjects`, ...); [`registry`] and [`subjects`] concatenate them
//! and `tests/street_audit.rs` runs the lot, so no package edits another package's files.

use std::collections::{HashMap, HashSet};

use engine_sdk::Vec3;

use super::{Parts, Surface};
use crate::texgen::street::class_of;

/// One violation of one rule.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// The rule, as in the detail rules ("R4").
    pub rule: &'static str,
    /// What is wrong and where.
    pub what: String,
}

/// An inclusive per-axis size band for the extents of an upright part (R1, R3, R9, R11).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeBand {
    /// Smallest allowed extent in x, y, z.
    pub min: Vec3,
    /// Largest allowed extent in x, y, z.
    pub max: Vec3,
}

impl SizeBand {
    /// A door leaf, 0.95 to 1.15 wide, 1.95 to 2.15 high, 3 to 12 cm thick (R3, R14).
    pub const DOOR_LEAF: Self = Self {
        min: Vec3::new(0.95, 1.95, 0.03),
        max: Vec3::new(1.15, 2.15, 0.12),
    };
    /// One quoin stone: never more than 0.5 m on a side (R9).
    pub const QUOIN: Self = Self {
        min: Vec3::new(0.05, 0.05, 0.01),
        max: Vec3::new(0.5, 0.5, 0.5),
    };
    /// A barrel standing upright (R1, R32).
    pub const BARREL: Self = Self {
        min: Vec3::new(0.5, 0.7, 0.5),
        max: Vec3::new(0.9, 1.1, 0.9),
    };
    /// A downpipe, 9 to 20 cm across with its clips, 0.5 to 12 m long (R11).
    pub const DOWNPIPE: Self = Self {
        min: Vec3::new(0.09, 0.5, 0.09),
        max: Vec3::new(0.2, 12.0, 0.2),
    };
}

/// Something to audit: a built part with the context it attaches to.
#[derive(Debug, Clone)]
pub struct Subject {
    /// A name for the report.
    pub name: String,
    /// The part.
    pub parts: Parts,
    /// Walls, floor or ground the part attaches to (a support for R4 and R5 besides its own faces).
    pub context: Option<Parts>,
    /// The size band the part must fit, if it has one.
    pub size: Option<SizeBand>,
}

impl Subject {
    /// A subject with no context and no size band.
    #[must_use]
    pub fn new(name: impl Into<String>, parts: Parts) -> Self {
        Self {
            name: name.into(),
            parts,
            context: None,
            size: None,
        }
    }
}

/// A named rule check. Packages push their own into the registry through their module's `checks`.
#[derive(Clone, Copy)]
pub struct Check {
    /// The rule id.
    pub rule: &'static str,
    /// A short unique name.
    pub name: &'static str,
    /// The check.
    pub run: fn(&Subject) -> Vec<Finding>,
}

/// Every check of the street kit: the generic ones here plus one list per package.
#[must_use]
pub fn registry() -> Vec<Check> {
    let mut v = generic_checks();
    v.extend(super::facade::checks());
    v.extend(super::metal::checks());
    v.extend(super::cloth::checks());
    v.extend(super::plants::checks());
    v.extend(super::street::checks());
    v
}

/// Every subject the packages register (their public builders at representative arguments).
#[must_use]
pub fn subjects() -> Vec<Subject> {
    let mut v = super::facade::audit_subjects();
    v.extend(super::hero::audit_subjects());
    v.extend(super::metal::audit_subjects());
    v.extend(super::cloth::audit_subjects());
    v.extend(super::plants::audit_subjects());
    v.extend(super::street::audit_subjects());
    v
}

/// Run `checks` over `subjects`: (subject name, finding) for every violation.
#[must_use]
pub fn run(subjects: &[Subject], checks: &[Check]) -> Vec<(String, Finding)> {
    let mut out = Vec::new();
    for s in subjects {
        for c in checks {
            out.extend((c.run)(s).into_iter().map(|f| (s.name.clone(), f)));
        }
    }
    out
}

/// The checks that need no knowledge of a package.
#[must_use]
pub fn generic_checks() -> Vec<Check> {
    let c = |rule, name, run| Check { rule, name, run };
    vec![
        c("WF", "well formed", well_formed),
        c(
            "COPLANAR",
            "no coplanar overlapping faces",
            no_coplanar_faces,
        ),
        c("R4", "no part ends inside a wall", free_ends),
        c("R5", "no floaters", floaters),
        c(
            "R36",
            "no wall fitting in an opening",
            mounts_clear_of_openings,
        ),
        c("R32", "minimum segment counts", segment_minimums),
        c("R16", "wood texels are isotropic", wood_isotropy),
        c("F", "texel density band", texel_density),
        c("R1", "size band", size_band),
    ]
}

impl Parts {
    /// The structural audit of this part alone (R4, R5, R32 over what the builder declared; empty
    /// for a builder that declares nothing), with `context` as what it attaches to.
    #[must_use]
    pub fn audit(&self, context: Option<&Parts>) -> Vec<Finding> {
        let s = Subject {
            context: context.cloned(),
            ..Subject::new("", self.clone())
        };
        [free_ends, floaters, segment_minimums]
            .iter()
            .flat_map(|c| c(&s))
            .collect()
    }
}

fn finding(rule: &'static str, what: String) -> Finding {
    Finding { rule, what }
}

type Tri = (Surface, [Vec3; 3], [[f32; 2]; 3]);

/// Triangles of `parts` as (surface, corners, uvs).
fn triangles(parts: &Parts) -> Vec<Tri> {
    let mut out = Vec::new();
    for (s, m) in &parts.0 {
        for t in m.indices.as_chunks::<3>().0 {
            let v = |k: usize| &m.vertices[t[k] as usize];
            out.push((
                *s,
                [0, 1, 2].map(|k| Vec3::from(v(k).position)),
                [0, 1, 2].map(|k| v(k).uv),
            ));
        }
    }
    out
}

/// Indices in range, finite positions, unit normals, whole triangles.
fn well_formed(s: &Subject) -> Vec<Finding> {
    let mut out = Vec::new();
    for (surface, m) in &s.parts.0 {
        if m.indices.len() % 3 != 0 || m.indices.iter().any(|&i| i as usize >= m.vertices.len()) {
            out.push(finding("WF", format!("{surface:?}: bad indices")));
            continue;
        }
        for v in &m.vertices {
            let n = Vec3::from(v.normal);
            if !Vec3::from(v.position).is_finite() || (n.length() - 1.0).abs() > 1e-3 {
                out.push(finding("WF", format!("{surface:?}: bad vertex {v:?}")));
                break;
            }
        }
    }
    out
}

/// A triangle of a built part, for the coincident-face audit.
struct AuditTri {
    surface: Surface,
    p: [Vec3; 3],
    n: Vec3,
}

/// Area of the overlap of two coplanar triangles (square metres), by clipping `b` to `a`.
fn overlap_area(a: &AuditTri, b: &AuditTri) -> f32 {
    let u = (a.p[1] - a.p[0]).normalize();
    let w = a.n.cross(u);
    let pd = |a: Vec3, b: Vec3| a.x * b.y - a.y * b.x;
    let flat = |q: Vec3| Vec3::new((q - a.p[0]).dot(u), (q - a.p[0]).dot(w), 0.0);
    let mut poly: Vec<Vec3> = b.p.iter().map(|q| flat(*q)).collect();
    let mut tri: Vec<Vec3> = a.p.iter().map(|q| flat(*q)).collect();
    // Sutherland-Hodgman needs the clip polygon counter-clockwise.
    if pd(tri[1] - tri[0], tri[2] - tri[0]) < 0.0 {
        tri.swap(1, 2);
    }
    for i in 0..3 {
        let (c0, c1) = (tri[i], tri[(i + 1) % 3]);
        let side = |q: Vec3| pd(c1 - c0, q - c0);
        let input = std::mem::take(&mut poly);
        for j in 0..input.len() {
            let (p, q) = (input[j], input[(j + 1) % input.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                poly.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                poly.push(p + (q - p) * (sp / (sp - sq)));
            }
        }
        if poly.is_empty() {
            return 0.0;
        }
    }
    (0..poly.len())
        .map(|i| pd(poly[i], poly[(i + 1) % poly.len()]))
        .sum::<f32>()
        .abs()
        * 0.5
}

type Grid = HashMap<(i32, i32, i32), Vec<usize>>;

/// Whether nothing stands within 4 m in front of `at` along `n`: a face inside a wall, a floor or
/// under a roof is never seen, so two faces fighting there do not count.
fn open_above(tris: &[AuditTri], grid: &Grid, at: Vec3, n: Vec3) -> bool {
    let o = at + n * 0.005;
    let mut seen = HashSet::new();
    for step in 0..=16 {
        let q = o + n * (0.25 * step as f32);
        let key = (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
        for &i in grid.get(&key).into_iter().flatten() {
            if !seen.insert(i) {
                continue;
            }
            // Moeller-Trumbore, ray `o + n t` against the triangle, 0 < t < 4.
            let t = &tris[i];
            let (e1, e2) = (t.p[1] - t.p[0], t.p[2] - t.p[0]);
            let pv = n.cross(e2);
            let det = e1.dot(pv);
            if det.abs() < 1e-9 {
                continue;
            }
            let tv = o - t.p[0];
            let u = tv.dot(pv) / det;
            let qv = tv.cross(e1);
            let w = n.dot(qv) / det;
            let d = e2.dot(qv) / det;
            if u >= 0.0 && w >= 0.0 && u + w <= 1.0 && d > 0.0 && d < 4.0 {
                return false;
            }
        }
    }
    true
}

/// A pair of triangles that lie in one plane and overlap: (surface a, surface b, same way round,
/// area, a point of the overlap, the normal).
pub type Coincident = (Surface, Surface, bool, f32, Vec3, Vec3);

/// Pairs of triangles of `parts` that lie in one plane (within `gap` metres) and overlap by more
/// than `min_area` where a viewer can see them: the same way round they fight for the depth
/// buffer, back to back they show through a double-sided material (ADR-0165).
#[must_use]
pub fn coincident_faces(parts: &Parts, gap: f32, min_area: f32) -> Vec<Coincident> {
    let mut tris = Vec::new();
    for (s, p, _) in triangles(parts) {
        let c = (p[1] - p[0]).cross(p[2] - p[0]);
        if c.length() > 2e-4 {
            tris.push(AuditTri {
                surface: s,
                p,
                n: c.normalize(),
            });
        }
    }
    let mut grid = Grid::new();
    for (i, t) in tris.iter().enumerate() {
        let (lo, hi) = (
            t.p[0].min(t.p[1]).min(t.p[2]),
            t.p[0].max(t.p[1]).max(t.p[2]),
        );
        let cell = |x: f32| x.floor() as i32;
        for x in cell(lo.x)..=cell(hi.x) {
            for y in cell(lo.y)..=cell(hi.y) {
                for z in cell(lo.z)..=cell(hi.z) {
                    grid.entry((x, y, z)).or_default().push(i);
                }
            }
        }
    }
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for cell in grid.values() {
        for (k, &i) in cell.iter().enumerate() {
            for &j in &cell[k + 1..] {
                let (a, b) = (&tris[i], &tris[j]);
                if a.n.dot(b.n).abs() < 0.9999 || !seen.insert((i, j)) {
                    continue;
                }
                if b.p.iter().any(|q| (*q - a.p[0]).dot(a.n).abs() > gap) {
                    continue;
                }
                let area = overlap_area(a, b);
                if area > min_area {
                    let at = (a.p[0] + a.p[1] + a.p[2]) / 3.0;
                    if open_above(&tris, &grid, at, a.n) {
                        found.push((a.surface, b.surface, a.n.dot(b.n) > 0.0, area, at, a.n));
                    }
                }
            }
        }
    }
    found
}

/// Same-way-round coplanar overlaps (z-fighting) over 1 cm squared within 2 mm.
fn no_coplanar_faces(s: &Subject) -> Vec<Finding> {
    coincident_faces(&s.parts, 0.002, 1e-4)
        .into_iter()
        .filter(|c| c.2)
        .map(|(a, b, _, area, at, _)| {
            finding(
                "COPLANAR",
                format!("{a:?}/{b:?} overlap {area:.4} m2 at {at:.2?}"),
            )
        })
        .collect()
}

/// Distance from `p` to the triangle `t` (Ericson, Real-Time Collision Detection).
fn dist_to_triangle(p: Vec3, t: &[Vec3; 3]) -> f32 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (p - (a + ab * (d1 / (d1 - d3)))).length();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (p - (a + ac * (d2 / (d2 - d6)))).length();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (p - (b + (c - b) * w)).length();
    }
    let denom = 1.0 / (va + vb + vc);
    (p - (a + ab * (vb * denom) + ac * (vc * denom))).length()
}

/// Whether `p` is within 2 cm of a face of `parts` that points back against `dir` (the wall a part
/// runs into faces the part; the part's own end face points along `dir` and never counts).
fn supported(parts: &Parts, p: Vec3, dir: Vec3) -> bool {
    triangles(parts).iter().any(|(_, t, _)| {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
        n.dot(dir) < -0.5 && dist_to_triangle(p, t) <= 0.02
    })
}

fn supported_in(s: &Subject, p: Vec3, dir: Vec3) -> bool {
    supported(&s.parts, p, dir) || s.context.as_ref().is_some_and(|c| supported(c, p, dir))
}

/// R36: no declared wall fixing (a downpipe clip, a bracket plate) stands inside the box of an
/// opening: its window or door with the frame and the open shutters, 30 cm in and out of the wall.
fn mounts_clear_of_openings(s: &Subject) -> Vec<Finding> {
    let m = &s.parts.1;
    m.mounts
        .iter()
        .flat_map(|p| {
            m.keepouts
                .iter()
                .filter(|(lo, hi)| p.cmpge(*lo).all() && p.cmple(*hi).all())
                .map(move |_| {
                    finding(
                        "R36",
                        format!("a wall fitting stands in an opening at {p:.2?}"),
                    )
                })
        })
        .collect()
}

/// R4: every declared free end without a terminal is within 2 cm of a surface other than its own
/// end face.
fn free_ends(s: &Subject) -> Vec<Finding> {
    s.parts
        .1
        .ends
        .iter()
        .filter(|e| e.terminal.is_none() && !supported_in(s, e.at, e.dir))
        .map(|e| finding("R4", format!("free end at {:.2?} meets nothing", e.at)))
        .collect()
}

/// R5: every declared hanging or standing point is within 2 cm of a support.
fn floaters(s: &Subject) -> Vec<Finding> {
    s.parts
        .1
        .hangs
        .iter()
        .filter(|c| !supported_in(s, c.at, c.dir))
        .map(|c| finding("R5", format!("floating part at {:.2?}", c.at)))
        .collect()
}

/// R32 (and R11, R23): the declared segment counts reach the minimum of their kind.
fn segment_minimums(s: &Subject) -> Vec<Finding> {
    s.parts
        .1
        .rounds
        .iter()
        .filter(|r| r.segments < r.kind.min_segments())
        .map(|r| {
            finding(
                "R32",
                format!(
                    "{:?} has {} segments, needs {}",
                    r.kind,
                    r.segments,
                    r.kind.min_segments()
                ),
            )
        })
        .collect()
}

/// Metres per uv unit along the two principal directions of a triangle (the singular values of
/// the uv-to-world map), or `None` for a triangle with no area in either space.
fn texel_scale(p: &[Vec3; 3], uv: &[[f32; 2]; 3]) -> Option<(f32, f32)> {
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let a = [uv[1][0] - uv[0][0], uv[1][1] - uv[0][1]];
    let b = [uv[2][0] - uv[0][0], uv[2][1] - uv[0][1]];
    let det = a[0] * b[1] - a[1] * b[0];
    if det.abs() < 1e-9 || e1.cross(e2).length() < 2e-4 {
        return None;
    }
    // dP/du and dP/dv from [e1 e2] = [Pu Pv] * [[a0 b0] [a1 b1]].
    let pu = (e1 * b[1] - e2 * a[1]) / det;
    let pv = (e2 * a[0] - e1 * b[0]) / det;
    let (g11, g12, g22) = (pu.dot(pu), pu.dot(pv), pv.dot(pv));
    let disc = ((g11 - g22) * (g11 - g22) + 4.0 * g12 * g12).sqrt();
    let (l1, l2) = (
        0.5 * (g11 + g22 + disc),
        (0.5 * (g11 + g22 - disc)).max(0.0),
    );
    Some((l1.sqrt(), l2.sqrt()))
}

const WOOD: [Surface; 7] = [
    Surface::Timber,
    Surface::TimberRed,
    Surface::Plank,
    Surface::ShutterGreen,
    Surface::ShutterBlue,
    Surface::Lath,
    Surface::SignBoard,
];

/// R16: the texel aspect ratio of every triangle on a wood surface is within 0.7 to 1.4.
fn wood_isotropy(s: &Subject) -> Vec<Finding> {
    let (mut bad, mut worst) = (0, 1.0f32);
    for (surface, p, uv) in triangles(&s.parts) {
        if let (true, Some((hi, lo))) = (WOOD.contains(&surface), texel_scale(&p, &uv)) {
            let ratio = hi / lo.max(1e-9);
            if ratio > 1.4 {
                bad += 1;
                worst = worst.max(ratio);
            }
        }
    }
    if bad == 0 {
        vec![]
    } else {
        vec![finding(
            "R16",
            format!("{bad} wood triangles stretched, worst aspect {worst:.2}"),
        )]
    }
}

/// Section F: the pixels per metre of every surface that has a texture class stay within 0.8 to 4
/// times its target (guards a texture mapped over 10 m, or squeezed into a centimetre).
fn texel_density(s: &Subject) -> Vec<Finding> {
    let mut out: HashMap<Surface, (u32, f32)> = HashMap::new();
    for (surface, p, uv) in triangles(&s.parts) {
        let (Some(class), Some((hi, lo))) = (class_of(surface), texel_scale(&p, &uv)) else {
            continue;
        };
        let spec = class.spec();
        let ratio = spec.size_px as f32 / (hi * lo).sqrt() / spec.target_px_per_m;
        if !(0.8..=4.0).contains(&ratio) {
            out.entry(surface).or_insert((0, ratio)).0 += 1;
        }
    }
    out.into_iter()
        .map(|(surface, (n, ratio))| {
            finding(
                "F",
                format!(
                    "{surface:?}: {n} triangles off the density band, e.g. {ratio:.2} x target"
                ),
            )
        })
        .collect()
}

/// R1, R3, R9, R11: the extents fit the subject's size band.
fn size_band(s: &Subject) -> Vec<Finding> {
    let Some(band) = s.size else {
        return vec![];
    };
    let (lo, hi) = s.parts.bounds();
    let e = hi - lo;
    if e.cmplt(band.min).any() || e.cmpgt(band.max).any() {
        vec![finding(
            "R1",
            format!("extents {e:.3?} outside {:.2?}..{:.2?}", band.min, band.max),
        )]
    } else {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::{MeshBuilder, RoundKind, Terminal};

    fn one(surface: Surface, f: impl FnOnce(&mut MeshBuilder)) -> Parts {
        let mut p = Parts::new();
        f(p.on(surface));
        p
    }

    fn square(z: f32, tile: f32, s: Surface, size: f32) -> Parts {
        one(s, |m| {
            m.quad(
                [
                    Vec3::new(0.0, 0.0, z),
                    Vec3::new(size, 0.0, z),
                    Vec3::new(size, size, z),
                    Vec3::new(0.0, size, z),
                ],
                tile,
            );
        })
    }

    fn count(s: Subject, rule: &str) -> usize {
        run(&[s], &registry())
            .iter()
            .filter(|(_, f)| f.rule == rule)
            .count()
    }

    #[test]
    fn a_clean_beam_passes_every_generic_check() {
        let p = one(Surface::Timber, |m| {
            m.cuboid(Vec3::ZERO, Vec3::new(1.0, 0.2, 0.2), 1.0);
        });
        assert_eq!(run(&[Subject::new("beam", p)], &registry()), vec![]);
    }

    #[test]
    fn two_faces_in_one_plane_are_found_and_apart_they_are_not() {
        let mut both = square(0.0, 1.0, Surface::Plaster, 1.0);
        both.on(Surface::Timber).append_at(
            &square(0.0, 1.0, Surface::Plaster, 1.0).0[&Surface::Plaster],
            Vec3::ZERO,
        );
        assert_eq!(count(Subject::new("t", both), "COPLANAR"), 2);
        let mut apart = square(0.0, 1.0, Surface::Plaster, 1.0);
        apart.on(Surface::Timber).append_at(
            &square(0.0, 1.0, Surface::Plaster, 1.0).0[&Surface::Plaster],
            Vec3::new(0.0, 0.0, 0.03),
        );
        assert_eq!(count(Subject::new("t", apart), "COPLANAR"), 0);
    }

    #[test]
    fn a_wall_fitting_in_an_opening_is_found() {
        let at = |x: f32| {
            let mut p = Parts::new();
            p.keepout(Vec3::new(-0.8, 1.0, -0.3), Vec3::new(0.8, 2.4, 0.3));
            p.mount(Vec3::new(x, 1.5, 0.0));
            Subject::new("t", p)
        };
        assert_eq!(count(at(0.5), "R36"), 1); // a clip on the shutter
        assert_eq!(count(at(1.2), "R36"), 0); // beside the window
        // A rotated placement moves the box with the mount.
        let mut q = Parts::new();
        q.place(
            &at(0.5).parts,
            engine_sdk::Quat::from_rotation_y(1.0),
            Vec3::new(3.0, 0.0, 0.0),
        );
        assert_eq!(count(Subject::new("t", q), "R36"), 1);
    }

    #[test]
    fn a_free_end_must_touch_something_or_wear_a_terminal() {
        let wall = one(Surface::Plaster, |m| {
            m.cuboid(Vec3::new(-2.0, 0.0, -1.0), Vec3::new(2.0, 3.0, 0.0), 1.0);
        });
        // A pipe running along +z towards the wall's front face at z = 0: its end faces -z.
        let pipe = |end_z: f32, t: Option<Terminal>| {
            let mut p = one(Surface::Iron, |m| {
                m.cuboid(
                    Vec3::new(-0.05, 1.0, end_z),
                    Vec3::new(0.05, 1.1, end_z + 1.0),
                    1.0,
                );
            });
            p.end(Vec3::new(0.0, 1.05, end_z), -Vec3::Z, t);
            Subject {
                context: Some(wall.clone()),
                ..Subject::new("pipe", p)
            }
        };
        assert_eq!(count(pipe(0.05, None), "R4"), 1); // stops 5 cm short of the wall
        assert_eq!(count(pipe(0.0, None), "R4"), 0); // meets the wall
        assert_eq!(count(pipe(0.05, Some(Terminal::Cap)), "R4"), 0);
        assert_eq!(pipe(0.05, None).parts.audit(Some(&wall)).len(), 1);
    }

    #[test]
    fn a_floating_sign_is_found_and_a_hung_one_is_not() {
        let wall = one(Surface::Plaster, |m| {
            m.cuboid(Vec3::new(-2.0, 0.0, -1.0), Vec3::new(2.0, 3.0, 0.0), 1.0);
        });
        let sign = |gap: f32| {
            let mut p = Parts::new();
            p.hang(Vec3::new(0.0, 2.0, gap), -Vec3::Z);
            Subject {
                context: Some(wall.clone()),
                ..Subject::new("sign", p)
            }
        };
        assert_eq!((count(sign(0.0), "R5"), count(sign(0.1), "R5")), (0, 1));
    }

    #[test]
    fn low_segment_counts_are_found() {
        let mut p = Parts::new();
        p.round(RoundKind::Barrel, 12);
        p.round(RoundKind::Fountain, 48);
        assert_eq!(count(Subject::new("t", p), "R32"), 1);
    }

    #[test]
    fn stretched_wood_is_found_and_metre_uvs_are_not() {
        let plank = |u: f32| {
            one(Surface::Plank, move |m| {
                m.quad_uv(
                    [
                        Vec3::ZERO,
                        Vec3::new(1.0, 0.0, 0.0),
                        Vec3::new(1.0, 1.0, 0.0),
                        Vec3::new(0.0, 1.0, 0.0),
                    ],
                    Vec3::Z,
                    [[0.0, 0.0], [u, 0.0], [u, 1.0], [0.0, 1.0]],
                );
            })
        };
        assert_eq!(count(Subject::new("t", plank(1.0)), "R16"), 0);
        assert_eq!(count(Subject::new("t", plank(3.0)), "R16"), 1);
    }

    #[test]
    fn a_texture_mapped_over_ten_metres_is_found() {
        // Cobbles: 1024 px over a 2.56 m tile is the 400 px/m target; over 25.6 m it is a tenth.
        let paving = |tile| Subject::new("t", square(0.0, tile, Surface::Paving, 4.0));
        assert_eq!(count(paving(2.56), "F"), 0);
        assert_eq!(count(paving(25.6), "F"), 1);
    }

    #[test]
    fn a_door_outside_its_band_is_found() {
        let door = |w: f32| Subject {
            size: Some(SizeBand::DOOR_LEAF),
            ..Subject::new(
                "door",
                one(Surface::Plank, |m| {
                    m.cuboid(Vec3::ZERO, Vec3::new(w, 2.05, 0.05), 1.0);
                }),
            )
        };
        assert_eq!((count(door(1.0), "R1"), count(door(1.6), "R1")), (0, 1));
    }

    #[test]
    fn the_registry_names_are_unique_and_the_packages_start_clean() {
        let r = registry();
        let names: HashSet<_> = r.iter().map(|c| c.name).collect();
        assert_eq!(names.len(), r.len());
        assert_eq!(run(&subjects(), &r), vec![]);
    }
}
