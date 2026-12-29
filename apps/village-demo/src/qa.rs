//! Visual and frame-time QA (ADR-0157): the close-up shot set that every milestone must generate
//! and look at, the banding detector run on those pictures, and the frame-time statistics of the
//! walking path. See `docs/qa/visual-qa.md`.

use std::path::Path;

use engine_sdk::prelude::DVec3;
use serde::Deserialize;

use crate::headless::{Frame, Pose};

/// Distances in metres at which every subject is shot.
pub const DISTANCES: [f64; 3] = [0.5, 2.0, 10.0];

/// The walk that ships with the village (a street-level path through the square and the streets).
#[must_use]
pub fn default_walk() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/walk.ron")
}

/// A surface or prop looked at from three distances.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subject {
    /// File stem (`<name>_0.5m.png`, `_2m`, `_10m`).
    pub name: String,
    /// The point looked at: x, height above the ground, z.
    pub at: [f64; 3],
    /// Horizontal direction from the point to the eye (x, z).
    pub from: [f64; 2],
}

/// A free view: an eye and a target, heights above the ground.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// File stem.
    pub name: String,
    /// Eye: x, height above the ground, z.
    pub eye: [f64; 3],
    /// Target: x, height above the ground, z.
    pub target: [f64; 3],
}

/// The close-up set file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CloseupSet {
    /// Subjects shot at every distance.
    pub subjects: Vec<Subject>,
    /// Free views.
    pub views: Vec<View>,
}

/// The set that ships with the village.
#[must_use]
pub fn default_set() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/closeups.ron")
}

impl CloseupSet {
    /// Read a set file.
    ///
    /// # Errors
    /// The file does not read or parse.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Every pose of the set, in the world (heights lifted onto the terrain).
    #[must_use]
    pub fn poses(&self) -> Vec<Pose> {
        let ground = |x: f64, z: f64| f64::from(crate::world::height(x as f32, z as f32));
        let mut out = Vec::new();
        for s in &self.subjects {
            let (dx, dz) = (s.from[0], s.from[1]);
            let l = dx.hypot(dz).max(1e-9);
            for d in DISTANCES {
                let (ex, ez) = (s.at[0] + dx / l * d, s.at[2] + dz / l * d);
                let ey = ground(ex, ez) + s.at[1].max(0.4);
                let name = if d.fract() == 0.0 {
                    format!("{}_{}m", s.name, d as u32)
                } else {
                    format!("{}_{d}m", s.name)
                };
                out.push(Pose {
                    name,
                    eye: DVec3::new(ex, ey, ez),
                    target: DVec3::new(s.at[0], ground(s.at[0], s.at[2]) + s.at[1], s.at[2]),
                });
            }
        }
        for v in &self.views {
            let p = |a: [f64; 3]| DVec3::new(a[0], ground(a[0], a[2]) + a[1], a[2]);
            out.push(Pose {
                name: v.name.clone(),
                eye: p(v.eye),
                target: p(v.target),
            });
        }
        out
    }
}

/// The poses of a walk file's keys, named `frame_000`, `frame_001`, ...: a key with `ground` is a
/// height above the terrain under it. Tavern keys are skipped.
#[must_use]
pub fn tour_poses(tour: &crate::tour::Tour) -> Vec<Pose> {
    let at = |p: [f32; 3], ground: bool| {
        let y = if ground {
            f64::from(crate::world::height(p[0], p[2])) + f64::from(p[1])
        } else {
            f64::from(p[1])
        };
        DVec3::new(f64::from(p[0]), y, f64::from(p[2]))
    };
    tour.keys
        .iter()
        .enumerate()
        .filter(|(_, k)| !k.tavern)
        .map(|(i, k)| Pose {
            name: format!("frame_{i:03}"),
            eye: at(k.eye, k.ground),
            target: at(k.target, k.ground),
        })
        .collect()
}

/// The street audit (`village --street-audit`): every registered check over the registered
/// subjects, over every hero the town actually places (its kind, lot and seed, built roofed and
/// unwarped so the declared fittings stand), over every prop of the dressing, and the layout
/// rules of the placed town (no post lamp or prop on a walking line, R34). Returns the table and
/// the number of findings; a finding is a blocker.
#[must_use]
pub fn street_audit() -> (String, usize) {
    use conventional_3d::kit::audit::{Subject, registry, run, subjects};
    use conventional_3d::kit::street;
    let mut all = subjects();
    let mut seen = std::collections::BTreeSet::new();
    let mut placed = Vec::new();
    for p in crate::world::buildings() {
        let Some((kind, lot, seed)) = crate::world::hero_of(p) else {
            continue;
        };
        let key = (
            kind,
            lot.width.to_bits(),
            lot.depth.to_bits(),
            lot.floors,
            seed,
        );
        if seen.insert(key) {
            placed.push((
                format!("placed {kind:?} {:.1}x{:.1} s{seed}", lot.width, lot.depth),
                kind,
                lot,
                seed,
            ));
            all.push(Subject::new(
                format!("placed {kind:?} {:.1}x{:.1} s{seed}", lot.width, lot.depth),
                conventional_3d::kit::hero::audit_parts(kind, &lot, seed),
            ));
        }
    }
    // R35: no cloth or sign board may pass into a wall solid. A vertex of one that lies within
    // 8 cm inside a face of the lot's box (the walls are 25 cm or more thick) is inside the wall.
    let mut wall_hits = Vec::new();
    for (name, kind, lot, seed) in &placed {
        use conventional_3d::kit::Surface;
        let parts = conventional_3d::kit::hero::audit_parts(*kind, lot, *seed);
        let (hw, hd) = (lot.width * 0.5, lot.depth * 0.5);
        for surf in [Surface::Cloth, Surface::SignBoard] {
            let Some(m) = parts.0.get(&surf) else {
                continue;
            };
            let bad = m.vertices.iter().filter(|v| {
                let [x, y, z] = v.position;
                let inside = |d: f32| d > 0.0 && d < 0.08;
                y > 0.2
                    && x.abs() < hw
                    && z.abs() < hd
                    && (inside(hw - x.abs()) || inside(hd - z.abs()))
            });
            let n = bad.count();
            if n > 0 {
                wall_hits.push((
                    name.clone(),
                    "R35".to_owned(),
                    format!("{n} {surf:?} vertices inside a wall"),
                ));
            }
        }
    }
    let mut props = std::collections::BTreeSet::new();
    for f in crate::world::fixtures() {
        if let crate::world::Fixture::Prop(kind) = f.what
            && props.insert((format!("{kind:?}"), f.seed))
        {
            all.push(Subject::new(
                format!("placed prop {kind:?} s{}", f.seed),
                street::prop(kind, f.seed),
            ));
        }
    }
    let mut findings: Vec<(String, String, String)> = run(&all, &registry())
        .into_iter()
        .map(|(who, f)| (who, f.rule.to_owned(), f.what))
        .collect();
    findings.extend(wall_hits);
    // R34: nothing stands on a street's walking line (the middle 1.2 m).
    let near_line = |p: [f32; 2], clear: f32| {
        crate::world::streets().iter().any(|s| {
            s.points.windows(2).any(|w| {
                let (a, b) = (w[0], w[1]);
                let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                let t = ((ap[0] * ab[0] + ap[1] * ab[1])
                    / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6))
                .clamp(0.0, 1.0);
                (p[0] - a[0] - ab[0] * t).hypot(p[1] - a[1] - ab[1] * t) < clear
            })
        })
    };
    for f in crate::world::fixtures() {
        // A prop's inner edge, not only its centre, keeps the walking margin.
        let margin = match f.what {
            crate::world::Fixture::Prop(k) => street::WALK_CLEAR + street::prop_depth(k),
            _ => 0.6,
        };
        if near_line(f.at, margin) && !matches!(f.what, crate::world::Fixture::Stall) {
            findings.push((
                format!("fixture at {:.1},{:.1}", f.at[0], f.at[1]),
                "R34".into(),
                "stands on the walking line of a street".into(),
            ));
        }
    }
    for l in crate::world::POST_LAMPS {
        if near_line(l, 0.6) {
            findings.push((
                format!("lamp at {l:?}"),
                "R34".into(),
                "on a walking line".into(),
            ));
        }
    }
    findings.extend(fixtures_in_walls(crate::world::fixtures()));
    if let Ok(tour) = crate::tour::Tour::load(&crate::tour::street_tour()) {
        findings.extend(tour_eye_clearance(&tour, crate::world::fixtures()));
    }
    // R37: each end of a string of bunting is fixed to a facade: outside every building's
    // footprint (not in a wall) and within 0.5 m of one (not floating in the street).
    if crate::world::bunting().len() < 3 {
        findings.push((
            "bunting".into(),
            "R37".into(),
            "a main street lost its string".into(),
        ));
    }
    for (i, (a, b)) in crate::world::bunting().into_iter().enumerate() {
        for end in [a, b] {
            let b = crate::world::buildings();
            let inside = b.iter().any(|q| q.contains(end[0], end[2], 0.0));
            let touching = b.iter().any(|q| q.contains(end[0], end[2], 0.5));
            if inside || !touching {
                findings.push((
                    format!("bunting {i} end at {:.1},{:.1}", end[0], end[2]),
                    "R37".into(),
                    if inside {
                        "fixed inside a wall".into()
                    } else {
                        "hangs from no facade".into()
                    },
                ));
            }
        }
    }
    let mut text = format!(
        "street audit: {} subjects, {} findings
",
        all.len(),
        findings.len()
    );
    for (who, rule, what) in &findings {
        text.push_str(&format!(
            "{who}	{rule}	{what}
"
        ));
    }
    (text, findings.len())
}

/// R38: nothing placed on the street (stall, awning, cloth, prop) reaches into a building: no
/// vertex above the ground lies inside a ground-storey footprint (a jetty leaves room under it).
#[must_use]
pub fn fixtures_in_walls(fixtures: &[crate::world::Fix]) -> Vec<(String, String, String)> {
    use conventional_3d::kit::street;
    let blds = crate::world::buildings();
    let mut out = Vec::new();
    for (i, f) in fixtures.iter().enumerate() {
        let parts = match f.what {
            crate::world::Fixture::Prop(kind) => street::prop(kind, f.seed),
            crate::world::Fixture::Stall => street::market_stall(2.8, 1.8, f.seed),
        };
        let (sn, cs) = f.yaw.sin_cos();
        let n = parts
            .0
            .values()
            .flat_map(|m| m.vertices.iter())
            .filter(|v| {
                let [x, y, z] = v.position;
                let (wx, wz) = (f.at[0] + cs * x + sn * z, f.at[1] - sn * x + cs * z);
                y > 0.3 && blds.iter().any(|q| q.contains_at(wx, wz, 0.0, false))
            })
            .count();
        if n > 0 {
            out.push((
                format!("fixture {i} {:?} at {:.1},{:.1}", f.what, f.at[0], f.at[1]),
                "R38".into(),
                format!("{n} vertices inside a building"),
            ));
        }
    }
    out
}

/// R39: no tour key's eye lies within `CAM_CLEAR` of a prop or a wall: the camera must not poke
/// its near plane through geometry (frame 109 stood inside a plank). Eye height is above the
/// ground at the eye, props are modelled from the ground at their own foot.
pub const CAM_CLEAR: f32 = 0.4;

/// Whether the footprint of `kind` is solid walls. The gate and the lane arch have a passage, the
/// stepped street, jetty, stair, pergola, reeds and rose beds are open or low: a camera in their
/// footprint is not in a wall.
fn has_solid_walls(kind: &crate::world::Kind) -> bool {
    use crate::world::Kind::*;
    matches!(
        kind,
        House(_) | Tavern(_) | Barn(_) | Church | Rathaus | Mill | Tower(..) | Wall(..)
    )
}

#[must_use]
pub fn tour_eye_clearance(
    tour: &crate::tour::Tour,
    fixtures: &[crate::world::Fix],
) -> Vec<(String, String, String)> {
    use conventional_3d::kit::street;
    let blds = crate::world::buildings();
    let mut out = Vec::new();
    for (i, k) in tour
        .keys
        .iter()
        .enumerate()
        .filter(|(_, k)| k.ground && !k.tavern)
    {
        let [ex, ey, ez] = k.eye;
        let mut hit = blds
            .iter()
            .filter(|q| has_solid_walls(&q.kind))
            .find(|q| q.contains_at(ex, ez, CAM_CLEAR, false))
            .map(|q| {
                format!("a wall of {:?} at {:.1},{:.1}", q.kind, q.at[0], q.at[1])
                    .chars()
                    .take(60)
                    .collect::<String>()
            });
        for f in fixtures {
            if hit.is_some() || (f.at[0] - ex).hypot(f.at[1] - ez) > 6.0 {
                continue;
            }
            let parts = match f.what {
                crate::world::Fixture::Prop(kind) => street::prop(kind, f.seed),
                crate::world::Fixture::Stall => street::market_stall(2.8, 1.8, f.seed),
            };
            let (sn, cs) = f.yaw.sin_cos();
            if parts.0.values().flat_map(|m| m.vertices.iter()).any(|v| {
                let [x, y, z] = v.position;
                let (wx, wz) = (f.at[0] + cs * x + sn * z, f.at[1] - sn * x + cs * z);
                (wx - ex).hypot(wz - ez) < CAM_CLEAR && (y - ey).abs() < CAM_CLEAR
            }) {
                hit = Some(format!("{:?} at {:.1},{:.1}", f.what, f.at[0], f.at[1]));
            }
        }
        if let Some(what) = hit {
            out.push((
                format!("tour key {i} eye {ex:.1},{ez:.1}"),
                "R39".into(),
                format!("camera within {CAM_CLEAR} m of {what}"),
            ));
        }
    }
    out
}

/// Banding of a smooth area: the share of the rectangle's pixels that lie on a contour step, that
/// is, in a run of at least `MIN_RUN` identical RGB values (along a row or a column) whose
/// neighbour run is also that long and differs by one to three levels in some channel. A smooth
/// gradient quantised to few levels is exactly that: plateaus with sudden steps. Grain or a dither
/// breaks the plateaus, a flat colour has no step, a textured surface has no long runs.
///
/// `rect` is `(x0, y0, x1, y1)` (exclusive end) in the frame.
#[must_use]
pub fn banding(f: &Frame, rect: (u32, u32, u32, u32)) -> f32 {
    const MIN_RUN: usize = 10;
    let (w, _) = f.size;
    let (x0, y0, x1, y1) = rect;
    let px = |x: u32, y: u32| -> [u8; 3] {
        let i = ((y * w + x) * 4) as usize;
        [f.rgba[i], f.rgba[i + 1], f.rgba[i + 2]]
    };
    let line = |get: &dyn Fn(u32) -> [u8; 3], n: u32| -> usize {
        // Runs of identical values as (start, length, value).
        let mut runs: Vec<(u32, usize, [u8; 3])> = Vec::new();
        for i in 0..n {
            let v = get(i);
            match runs.last_mut() {
                Some(r) if r.2 == v && r.0 as usize + r.1 == i as usize => r.1 += 1,
                _ => runs.push((i, 1, v)),
            }
        }
        let mut on = vec![false; runs.len()];
        for k in 1..runs.len() {
            let (a, b) = (&runs[k - 1], &runs[k]);
            let step = a.2.iter().zip(&b.2).map(|(p, q)| p.abs_diff(*q)).max();
            if a.1 >= MIN_RUN && b.1 >= MIN_RUN && matches!(step, Some(1..=3)) {
                on[k - 1] = true;
                on[k] = true;
            }
        }
        runs.iter()
            .zip(&on)
            .filter(|(_, o)| **o)
            .map(|(r, _)| r.1)
            .sum()
    };
    let (mut rows, mut cols) = (0, 0);
    for y in y0..y1 {
        rows += line(&|i| px(x0 + i, y), x1 - x0);
    }
    for x in x0..x1 {
        cols += line(&|i| px(x, y0 + i), y1 - y0);
    }
    rows.max(cols) as f32 / ((x1 - x0) * (y1 - y0)).max(1) as f32
}

/// Statistics of a series of frame times in milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Stats {
    /// Mean.
    pub avg: f64,
    /// 95th percentile.
    pub p95: f64,
    /// 99th percentile.
    pub p99: f64,
    /// Largest.
    pub max: f64,
    /// Frames longer than 1.5 times the budget.
    pub over: usize,
    /// Number of frames.
    pub n: usize,
}

impl Stats {
    /// Statistics of `ms` against a frame `budget_ms`.
    #[must_use]
    pub fn of(ms: &[f64], budget_ms: f64) -> Self {
        let mut s = ms.to_vec();
        s.sort_by(f64::total_cmp);
        let pct = |p: f64| {
            s.get(((s.len() as f64 * p).ceil() as usize).clamp(1, s.len().max(1)) - 1)
                .copied()
                .unwrap_or(0.0)
        };
        Self {
            avg: s.iter().sum::<f64>() / s.len().max(1) as f64,
            p95: pct(0.95),
            p99: pct(0.99),
            max: s.last().copied().unwrap_or(0.0),
            over: s.iter().filter(|v| **v > 1.5 * budget_ms).count(),
            n: s.len(),
        }
    }
}

impl std::fmt::Display for Stats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "avg {:.2} p95 {:.2} p99 {:.2} max {:.2} ms, {} of {} frames over 1.5x budget",
            self.avg, self.p95, self.p99, self.max, self.over, self.n
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tour_eyes_stay_clear_of_walls_but_not_of_passages() {
        let tour = crate::tour::Tour::load(&crate::tour::street_tour()).unwrap();
        assert!(super::tour_eye_clearance(&tour, &[]).is_empty());
        let mut inside = tour.clone();
        // The first ground key moved into the town hall (at -5.8, -15.5).
        let k = inside
            .keys
            .iter_mut()
            .find(|k| k.ground && !k.tavern)
            .unwrap();
        k.eye = [-5.8, 1.7, -15.5];
        assert_eq!(super::tour_eye_clearance(&inside, &[]).len(), 1);
    }

    #[test]
    fn a_stall_moved_into_a_wall_is_found() {
        use crate::world::{Fix, Fixture};
        // Into the town hall (at -5.8, -15.5, half 7.2 x 5.5) from the street.
        let inside = Fix {
            what: Fixture::Stall,
            at: [-5.8, -15.5],
            yaw: 0.0,
            seed: 70,
        };
        let clear = Fix {
            what: Fixture::Stall,
            at: [-9.6, 6.0],
            yaw: std::f32::consts::FRAC_PI_2,
            seed: 70,
        };
        assert_eq!(fixtures_in_walls(&[inside]).len(), 1);
        assert!(fixtures_in_walls(&[clear]).is_empty());
    }

    use super::*;

    fn frame(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Frame {
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let v = f(x, y);
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Frame {
            rgba,
            size: (w, h),
            software: false,
            device: String::new(),
        }
    }

    /// A horizontal ramp over 3 levels in 600 px: 200 px plateaus, the banding the detector is for.
    #[test]
    fn a_quantised_ramp_is_banded_and_a_dithered_or_flat_or_noisy_one_is_not() {
        let rect = (0, 0, 600, 40);
        let ramp = |x: u32| 100.0 + x as f32 / 200.0;
        let banded = frame(600, 40, |x, _| ramp(x) as u8);
        assert!(banding(&banded, rect) > 0.9, "{}", banding(&banded, rect));
        // The same ramp with a one-level triangular dither from a hash: plateaus break up.
        let hash = |x: u32, y: u32| {
            let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA6B);
            h ^= h >> 15;
            h = h.wrapping_mul(0x2C1B_3C6D);
            (h >> 8) as f32 / 16_777_216.0
        };
        let dithered = frame(600, 40, |x, y| (ramp(x) + hash(x, y) - 0.5) as u8);
        assert!(banding(&dithered, rect) < 0.05);
        let flat = frame(600, 40, |_, _| 120);
        assert_eq!(banding(&flat, rect), 0.0);
        let texture = frame(600, 40, |x, y| (hash(x, y) * 255.0) as u8);
        assert_eq!(banding(&texture, rect), 0.0);
    }

    #[test]
    fn statistics_count_the_frames_over_one_and_a_half_budgets() {
        let ms = [10.0, 11.0, 12.0, 10.0, 40.0, 10.0, 10.0, 10.0, 10.0, 10.0];
        let s = Stats::of(&ms, 16.7);
        assert_eq!((s.n, s.over), (10, 1));
        assert!((s.max - 40.0).abs() < 1e-9 && s.p99 == 40.0 && s.p95 == 40.0);
    }
}
