//! Flicker QA (ADR-0160): a slow camera path flown offscreen one small step per frame, and the
//! temporal flutter of the pictures measured. See `docs/qa/visual-qa.md`.
//!
//! The metric is the second difference in time of the luminance, `|L(t-1) - 2 L(t) + L(t+1)|`. A
//! camera that moves a small part of a pixel per frame moves a filtered picture smoothly, so its
//! second difference is near zero (true motion adds only `v^2 L''`); a texture sampled below its
//! Nyquist rate, a noise detail narrower than a pixel or a shadow edge that snaps changes sign from
//! frame to frame and shows up at full size. The result is the share of pixels over [`LEVEL`] in
//! the window of interest of each pass (`roi` of a tour key; the whole picture without one).

use std::collections::VecDeque;
use std::path::Path;

use engine_sdk::prelude::Vec3;
use engine_sdk::{Engine, EngineConfig, Runtime, SdkError};

use crate::headless::{self, Frame};
use crate::scene::{Options, Village};

/// Frames of settling (temporal filters, shadow caches, streaming) before the first measured frame.
const WARMUP: u32 = 30;
/// Frames after a jump that are not measured (exposure and the shadow caches settle).
const SETTLE: usize = 45;
/// Second differences above this many levels (of 255) count as flicker.
pub const LEVEL: f32 = 6.0;
/// A camera that moves more than this between two frames (a tour jump) breaks the triple.
const JUMP_M: f64 = 0.02;
/// Largest turn between two frames (radians) before a triple is skipped.
const JUMP_RAD: f32 = 0.01;

/// The flicker path that ships with the village (slow passes along stone, plaster and timbered
/// walls and up the church tower).
#[must_use]
pub fn default_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/flicker.ron")
}

/// What a flown path measured.
pub struct FlickerReport {
    /// Mean share of pixels over [`LEVEL`], over all passes' windows.
    pub mean: f32,
    /// The largest mean of one pass.
    pub worst_pass: f32,
    /// Mean share of each pass.
    pub passes: Vec<f32>,
    /// The report text.
    pub text: String,
}

fn luma(rgba: &[u8]) -> Vec<f32> {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .collect()
}

/// Per-pixel `|a - 2 b + c|`.
#[must_use]
pub fn second_difference(a: &[f32], b: &[f32], c: &[f32]) -> Vec<f32> {
    a.iter()
        .zip(b)
        .zip(c)
        .map(|((a, b), c)| (a - 2.0 * b + c).abs())
        .collect()
}

/// Share of the pixels of `roi` (fractions `[x0, y0, x1, y1]`; all when `None`) of a `size` picture
/// whose value in `d` is over [`LEVEL`].
#[must_use]
pub fn share_over(d: &[f32], size: (u32, u32), roi: Option<[f32; 4]>) -> f32 {
    let [x0, y0, x1, y1] = roi.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    let (w, h) = (size.0 as usize, size.1 as usize);
    let cut = |f: f32, n: usize| ((f * n as f32) as usize).min(n);
    let (mut over, mut all) = (0_usize, 0_usize);
    for y in cut(y0, h)..cut(y1, h) {
        for v in &d[y * w + cut(x0, w)..y * w + cut(x1, w)] {
            over += usize::from(*v > LEVEL);
            all += 1;
        }
    }
    over as f32 / all.max(1) as f32
}

/// A frame kept for the second difference: luminance, camera (eye, forward) and picture.
type Shot = (Vec<f32>, (engine_sdk::prelude::DVec3, Vec3), Vec<u8>);

/// One pass of the path: it starts at a jump of the camera.
struct Pass {
    shares: Vec<f32>,
    /// Sum of the second differences of its measured frames.
    acc: Vec<f32>,
    /// Its last picture.
    last: Vec<u8>,
}

/// Fly `path` (a `Tour` file, slow: well under a pixel of motion per frame) at 1/60 s per frame for
/// `frames` frames (the whole path when `None`) and measure the flutter. For each pass the last
/// picture and the mean second difference (times 16) are written into `out` when given
/// (`flicker_<n>.png`, `flicker_<n>_diff.png`); `ARC_FLICKER_CSV=<file>` writes the share per frame.
///
/// # Errors
/// No adapter, a setup or frame error, or a path without measurable frames.
pub fn flicker(
    mut opts: Options,
    path: &Path,
    frames: Option<u32>,
    out: Option<&Path>,
) -> Result<FlickerReport, SdkError> {
    let tour = crate::tour::Tour::load(path).map_err(SdkError::App)?;
    let frames = frames.unwrap_or_else(|| (tour.duration() * 60.0).ceil() as u32);
    opts.tour = Some(path.to_path_buf());
    opts.dof = 0.0;
    let size = opts.size;
    let (backend, software) = headless::backend(size)?;
    let device = backend.describe_device();
    let mut village = Village::new(opts);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    rt.setup(&mut village)?;
    let still = |a: &(engine_sdk::prelude::DVec3, Vec3), b: &(engine_sdk::prelude::DVec3, Vec3)| {
        (a.0 - b.0).length() < JUMP_M && a.1.dot(b.1) > 1.0 - JUMP_RAD * JUMP_RAD / 2.0
    };
    let new_pass = || Pass {
        shares: Vec::new(),
        acc: vec![0.0; (size.0 * size.1) as usize],
        last: Vec::new(),
    };
    let mut passes = vec![new_pass()];
    // The last three frames: luminance, camera, picture.
    let mut win: VecDeque<Shot> = VecDeque::new();
    let (mut since, mut csv) = (0_usize, String::from("frame,t,share\n"));
    for i in 0..WARMUP + frames {
        rt.frame(&mut village, 1.0 / 60.0)?;
        let t = f64::from(i + 1) / 60.0;
        let rgba = rt
            .backend()
            .read_offscreen_rgba8()
            .map_err(|e| SdkError::App(e.to_string()))?;
        let cam = &rt.scene().camera;
        let pose = (cam.position.local(), cam.orientation * Vec3::NEG_Z);
        win.push_back((luma(&rgba), pose, rgba));
        if win.len() > 3 {
            win.pop_front();
        }
        if i < WARMUP || win.len() < 3 {
            continue;
        }
        let (a, b, c) = (&win[0], &win[1], &win[2]);
        if !still(&a.1, &b.1) || !still(&b.1, &c.1) {
            since = 0;
            passes.push(new_pass());
            continue;
        }
        since += 1;
        if since < SETTLE {
            continue;
        }
        let d = second_difference(&a.0, &b.0, &c.0);
        let share = share_over(&d, size, tour.roi_at(t - 1.0 / 60.0));
        csv.push_str(&format!("{i},{t:.3},{share:.5}\n"));
        if let Some(p) = passes.last_mut() {
            p.shares.push(share);
            p.acc.iter_mut().zip(&d).for_each(|(a, d)| *a += d);
            p.last.clone_from(&b.2);
        }
    }
    if let Ok(p) = std::env::var("ARC_FLICKER_CSV") {
        std::fs::write(&p, &csv).map_err(|e| SdkError::App(format!("{p}: {e}")))?;
    }
    passes.retain(|p| !p.shares.is_empty());
    if passes.is_empty() {
        return Err(SdkError::App("the path has no measurable frames".into()));
    }
    let mean_of = |p: &Pass| p.shares.iter().sum::<f32>() / p.shares.len() as f32;
    let means: Vec<f32> = passes.iter().map(mean_of).collect();
    if let Some(dir) = out {
        let png = |name: String, rgba: Vec<u8>| {
            let f = Frame {
                rgba,
                size,
                software,
                device: String::new(),
            };
            headless::write_png(&dir.join(name), &f).map_err(SdkError::App)
        };
        for (i, p) in passes.iter().enumerate() {
            png(format!("flicker_{i}.png"), p.last.clone())?;
            let k = 16.0 / p.shares.len() as f32;
            let grey = p
                .acc
                .iter()
                .flat_map(|v| {
                    let g = (v * k).min(255.0) as u8;
                    [g, g, g, 255]
                })
                .collect();
            png(format!("flicker_{i}_diff.png"), grey)?;
        }
    }
    let mean = means.iter().sum::<f32>() / means.len() as f32;
    let worst_pass = means.iter().copied().fold(0.0, f32::max);
    let list: Vec<String> = means
        .iter()
        .enumerate()
        .map(|(i, m)| format!("pass {i}: {m:.4}"))
        .collect();
    let text = format!(
        "village flicker: {} passes of {} at {}x{} on {device}\n\
         share of window pixels with a second difference over {LEVEL} levels: mean {mean:.4}, worst pass {worst_pass:.4}\n{}\n",
        passes.len(),
        path.display(),
        size.0,
        size.1,
        list.join(", ")
    );
    Ok(FlickerReport {
        mean,
        worst_pass,
        passes: means,
        text,
    })
}

/// Frames after a jump not compared at walking speed (the shadow caches refill within 12).
const WALK_SETTLE: usize = 20;
/// A step longer than this (metres) between two frames of a walking path is a jump of the tour.
const WALK_JUMP_M: f64 = 0.25;

/// What [`compare`] measured over the measured frames of the windows.
pub struct CompareReport {
    /// Mean share of pixels with a second difference over [`LEVEL`], normal rendering.
    pub normal: f32,
    /// The same for the reference rendering (no shadow cache, no shadow level of detail).
    pub reference: f32,
    /// Mean share of pixels where normal and reference differ by more than [`LEVEL`].
    pub diff: f32,
    /// The worst pass of `diff` (share per pass).
    pub worst_diff: f32,
    /// The report text.
    pub text: String,
}

/// Fly `path` at 1/60 s per frame and give each frame's index, camera pose and luminance (0..255,
/// rounded) to `each`.
fn fly(
    mut opts: Options,
    path: &Path,
    frames: Option<u32>,
    mut each: impl FnMut(u32, (engine_sdk::prelude::DVec3, Vec3), Vec<u8>),
) -> Result<(), SdkError> {
    let tour = crate::tour::Tour::load(path).map_err(SdkError::App)?;
    let frames = frames.unwrap_or_else(|| (tour.duration() * 60.0).ceil() as u32);
    opts.tour = Some(path.to_path_buf());
    opts.dof = 0.0;
    let (backend, _) = headless::backend(opts.size)?;
    let mut village = Village::new(opts);
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), backend)?;
    rt.setup(&mut village)?;
    for i in 0..WARMUP + frames {
        rt.frame(&mut village, 1.0 / 60.0)?;
        let rgba = rt
            .backend()
            .read_offscreen_rgba8()
            .map_err(|e| SdkError::App(e.to_string()))?;
        let cam = &rt.scene().camera;
        let pose = (cam.position.local(), cam.orientation * Vec3::NEG_Z);
        each(
            i,
            pose,
            luma(&rgba).iter().map(|v| v.round() as u8).collect(),
        );
    }
    Ok(())
}

/// Fly a walking-speed `path` twice, normal and with the shadow cache and shadow level of detail
/// off (ADR-0161), and compare per frame inside each pass's window: the share of flickering pixels
/// (second difference) of each mode and the share of pixels where the two renderings differ by
/// more than [`LEVEL`]. Camera motion makes the second difference non-zero in both; the error the
/// caching introduces is the difference between the two renderings. The mean difference of the pass
/// (times 16) is written into `out` as `compare_<n>_diff.png`.
///
/// # Errors
/// No adapter, a setup or frame error, or a path without measurable frames.
pub fn compare(
    opts: Options,
    path: &Path,
    frames: Option<u32>,
    out: Option<&Path>,
    supersample: bool,
) -> Result<CompareReport, SdkError> {
    let tour = crate::tour::Tour::load(path).map_err(SdkError::App)?;
    let size = opts.size;
    let mut reference = opts.clone();
    if supersample {
        // The reference is the same picture at twice the size, box-filtered down: what the
        // pixels should hold, so the error of the normal rendering is its aliasing.
        reference.size = (size.0 * 2, size.1 * 2);
    } else {
        reference.shadow_cache = false;
        reference.shadow_lod = false;
    }
    // The reference never culls by occlusion: `--occlusion` puts its pop-in into the difference
    // (ADR-0163).
    reference.occlusion = false;
    let mut refs: Vec<(Vec3, Vec<u8>)> = Vec::new();
    let mut ref_poses = Vec::new();
    fly(reference, path, frames, |_, pose, l| {
        let l = if supersample {
            let w = size.0 as usize * 2;
            (0..size.1 as usize)
                .flat_map(|y| (0..size.0 as usize).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let i = 2 * y * w + 2 * x;
                    ((u16::from(l[i])
                        + u16::from(l[i + 1])
                        + u16::from(l[i + w])
                        + u16::from(l[i + w + 1])
                        + 2)
                        / 4) as u8
                })
                .collect()
        } else {
            l
        };
        ref_poses.push(pose.0);
        refs.push((pose.1, l));
    })?;
    let to_f = |v: &[u8]| v.iter().map(|b| f32::from(*b)).collect::<Vec<f32>>();
    // Per pass: (normal d2 shares, reference d2 shares, diff shares, accumulated diff).
    type PassData = (Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>);
    let new_pass = || {
        (
            vec![],
            vec![],
            vec![],
            vec![0.0; (size.0 * size.1) as usize],
        )
    };
    let mut passes: Vec<PassData> = vec![new_pass()];
    let mut win: VecDeque<(Vec<f32>, Vec<f32>)> = VecDeque::new();
    let (mut since, mut prev, mut csv) = (
        0_usize,
        None,
        String::from(
            "frame,normal,ref,diff,any
",
        ),
    );
    fly(opts, path, frames, |i, pose, l| {
        let k = i as usize;
        let Some((_, r)) = refs.get(k) else { return };
        win.push_back((to_f(&l), to_f(r)));
        if win.len() > 3 {
            win.pop_front();
        }
        let jumped = prev
            .is_some_and(|p: engine_sdk::prelude::DVec3| (p - pose.0).length() > WALK_JUMP_M)
            || (ref_poses[k] - pose.0).length() > 1e-6;
        prev = Some(pose.0);
        if jumped {
            since = 0;
            win.clear();
            passes.push(new_pass());
            return;
        }
        since += 1;
        if i < WARMUP || since < WALK_SETTLE || win.len() < 3 {
            return;
        }
        let roi = tour.roi_at(f64::from(i) / 60.0);
        let (n, r) = (&win, &win);
        let dn = second_difference(&n[0].0, &n[1].0, &n[2].0);
        let dr = if supersample {
            let e =
                |k: usize| -> Vec<f32> { r[k].0.iter().zip(&r[k].1).map(|(a, b)| a - b).collect() };
            second_difference(&e(0), &e(1), &e(2))
        } else {
            second_difference(&r[0].1, &r[1].1, &r[2].1)
        };
        let diff: Vec<f32> = win[2]
            .0
            .iter()
            .zip(&win[2].1)
            .map(|(a, b)| (a - b).abs())
            .collect();
        let (sn, sr, sd) = (
            share_over(&dn, size, roi),
            share_over(&dr, size, roi),
            share_over(&diff, size, roi),
        );
        csv.push_str(&format!("{i},{sn:.5},{sr:.5},{sd:.5}\n"));
        let p = passes.last_mut().expect("a pass");
        p.0.push(sn);
        p.1.push(sr);
        p.2.push(sd);
        p.3.iter_mut().zip(&diff).for_each(|(a, d)| *a += d);
    })?;
    if let Ok(p) = std::env::var("ARC_FLICKER_CSV") {
        std::fs::write(&p, &csv).map_err(|e| SdkError::App(format!("{p}: {e}")))?;
    }
    passes.retain(|p| !p.0.is_empty());
    if passes.is_empty() {
        return Err(SdkError::App("the path has no measurable frames".into()));
    }
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let avg = |f: fn(&PassData) -> &Vec<f32>| {
        mean(&passes.iter().map(|p| mean(f(p))).collect::<Vec<_>>())
    };
    let diffs: Vec<f32> = passes.iter().map(|p| mean(&p.2)).collect();
    if let Some(dir) = out {
        for (i, p) in passes.iter().enumerate() {
            let k = 16.0 / p.2.len() as f32;
            let grey =
                p.3.iter()
                    .flat_map(|v| {
                        let g = (v * k).min(255.0) as u8;
                        [g, g, g, 255]
                    })
                    .collect();
            let f = Frame {
                rgba: grey,
                size,
                software: false,
                device: String::new(),
            };
            headless::write_png(&dir.join(format!("compare_{i}_diff.png")), &f)
                .map_err(SdkError::App)?;
        }
    }
    let list: Vec<String> = passes
        .iter()
        .zip(&diffs)
        .enumerate()
        .map(|(i, (p, d))| {
            format!(
                "pass {i}: flicker normal {:.4} ref {:.4}, normal vs ref {d:.4}",
                mean(&p.0),
                mean(&p.1)
            )
        })
        .collect();
    let (normal, reference, diff) = (avg(|p| &p.0), avg(|p| &p.1), mean(&diffs));
    let worst_diff = diffs.iter().copied().fold(0.0, f32::max);
    let text = format!(
        "village flicker compare: {} passes of {} at {}x{}\n\
         second-difference share over {LEVEL} levels: normal {normal:.4}, reference {reference:.4}; \
         normal vs reference over {LEVEL} levels: mean {diff:.4}, worst pass {worst_diff:.4}\n{}\n",
        passes.len(),
        path.display(),
        size.0,
        size.1,
        list.join("\n")
    );
    Ok(CompareReport {
        normal,
        reference,
        diff,
        worst_diff,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ramp moving a fraction of a pixel per frame has a second difference of zero; a pattern
    /// that flips sign each frame is all flicker, and the window picks what it covers.
    #[test]
    fn smooth_motion_is_not_flicker_and_a_sign_flip_is() {
        let ramp = |t: f32| {
            (0..64)
                .map(|x| x as f32 * 2.0 + t * 0.7)
                .collect::<Vec<_>>()
        };
        let d = second_difference(&ramp(0.0), &ramp(1.0), &ramp(2.0));
        assert_eq!(share_over(&d, (8, 8), None), 0.0);
        let hi = vec![100.0_f32; 64];
        let lo = vec![140.0_f32; 64];
        let d = second_difference(&hi, &lo, &hi);
        assert_eq!(share_over(&d, (8, 8), None), 1.0);
        // Only the left half flips.
        let lo_left: Vec<f32> = (0..64)
            .map(|i| if i % 8 < 4 { 140.0 } else { 100.0 })
            .collect();
        let d = second_difference(&hi, &lo_left, &hi);
        assert_eq!(share_over(&d, (8, 8), Some([0.0, 0.0, 0.5, 1.0])), 1.0);
        assert_eq!(share_over(&d, (8, 8), Some([0.5, 0.0, 1.0, 1.0])), 0.0);
    }

    /// The shipped path parses, has a window on every pass and jumps between passes.
    #[test]
    fn the_shipped_path_loads_with_a_window_per_pass() {
        let t = crate::tour::Tour::load(&default_path()).unwrap();
        assert!(!t.repeat && t.linear);
        let windows = t.keys.iter().filter(|k| k.roi.is_some()).count();
        assert_eq!(windows, 5);
        assert!(t.keys.windows(2).filter(|w| w[1].t - w[0].t < 0.05).count() >= 4);
        assert!(t.roi_at(0.5).is_some() && t.roi_at(0.0).is_some());
    }
}
