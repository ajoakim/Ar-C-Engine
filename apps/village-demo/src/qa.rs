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
