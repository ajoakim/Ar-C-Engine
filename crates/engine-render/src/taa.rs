//! Temporal anti-aliasing and upscaling (Phase 27, TAA-01 to TAA-04): settings, the jitter
//! sequence, the history validity rules and the CPU reference of the resolve (no GPU types).
//!
//! Each frame the projection is shifted by a sub-pixel offset from a Halton(2, 3) sequence, so
//! consecutive frames sample different positions inside each pixel. The resolve pass reprojects
//! the previous output with a per-pixel motion vector, clips it to the colour box of the current
//! 3x3 neighbourhood (which rejects stale colour after disocclusions and lighting changes) and
//! blends it with the current frame. With a render scale below 1 the same pass reads the smaller
//! image and writes the display-sized one (the temporal upscaler).
//!
//! References: Karis, "High Quality Temporal Supersampling", SIGGRAPH 2014 Advances in Real-Time
//! Rendering; Pedersen, "Temporal Reprojection Anti-Aliasing in INSIDE", GDC 2016 (the AABB clip).

use crate::error::RenderError;

/// Largest number of jitter phases.
pub const MAX_JITTER_PHASES: u32 = 64;
/// Smallest render scale.
pub const MIN_RENDER_SCALE: f32 = 0.5;

/// TAA and upscaler settings (`PostSettings::taa`; `None` = off, the default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaaSettings {
    /// Internal render resolution as a fraction of the display, in `[0.5, 1]` (1 = native).
    pub render_scale: f32,
    /// Length of the jitter sequence for a native render (2 to 64); a smaller render scale
    /// raises it (see [`TaaSettings::phases`]).
    pub jitter_phases: u32,
    /// History weight when the pixel moves fast (4 pixels per frame or more).
    pub feedback_min: f32,
    /// History weight when the pixel is still.
    pub feedback_max: f32,
    /// A camera move longer than this many metres in one frame is a cut that drops the history
    /// (0 = off; planetary flight legitimately moves kilometres per frame).
    pub cut_distance_m: f32,
}

impl Default for TaaSettings {
    fn default() -> Self {
        Self {
            render_scale: 1.0,
            jitter_phases: 8,
            feedback_min: 0.80,
            feedback_max: 0.95,
            cut_distance_m: 0.0,
        }
    }
}

impl TaaSettings {
    /// Check every value is finite and in range.
    ///
    /// # Errors
    /// Returns [`RenderError::InvalidLight`] when a value is out of range.
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = self.render_scale.is_finite()
            && (MIN_RENDER_SCALE..=1.0).contains(&self.render_scale)
            && (2..=MAX_JITTER_PHASES).contains(&self.jitter_phases)
            && self.feedback_min.is_finite()
            && self.feedback_max.is_finite()
            && (0.0..=1.0).contains(&self.feedback_min)
            && (0.0..=0.99).contains(&self.feedback_max)
            && self.feedback_min <= self.feedback_max
            && self.cut_distance_m.is_finite()
            && self.cut_distance_m >= 0.0;
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("taa setting out of range"))
        }
    }

    /// The jitter sequence length: at least enough phases to cover the `1 / scale^2` internal
    /// samples each display pixel needs (eight per sample), at most [`MAX_JITTER_PHASES`].
    pub fn phases(&self) -> u32 {
        let per_pixel = (1.0 / (self.render_scale * self.render_scale)).ceil() as u32;
        self.jitter_phases.max(per_pixel * 8).min(MAX_JITTER_PHASES)
    }

    /// The internal size for a display of `size` pixels (at least 1).
    pub fn internal_size(&self, size: (u32, u32)) -> (u32, u32) {
        (
            ((size.0 as f32 * self.render_scale).ceil() as u32).clamp(1, size.0.max(1)),
            ((size.1 as f32 * self.render_scale).ceil() as u32).clamp(1, size.1.max(1)),
        )
    }
}

/// The `index`-th element (from 1) of the Halton sequence in `base`, in `[0, 1)`.
pub fn halton(index: u32, base: u32) -> f32 {
    let (mut f, mut r, mut i) = (1.0_f32, 0.0_f32, index);
    while i > 0 {
        f /= base as f32;
        r += f * (i % base) as f32;
        i /= base;
    }
    r
}

/// The sub-pixel jitter of frame `frame` in pixels of the internal image, each axis in
/// `[-0.5, 0.5)` (x right, y down), from a Halton(2, 3) sequence of `phases` points.
pub fn jitter_pixels(frame: u64, phases: u32) -> [f32; 2] {
    let k = (frame % u64::from(phases.max(1))) as u32 + 1;
    [halton(k, 2) - 0.5, halton(k, 3) - 0.5]
}

/// The clip-space offset (before the perspective divide is applied: multiply by `clip.w`) that
/// moves the image by `jitter` pixels on an internal image of `size` pixels.
pub fn jitter_clip(jitter: [f32; 2], size: (u32, u32)) -> [f32; 2] {
    [
        2.0 * jitter[0] / size.0.max(1) as f32,
        -2.0 * jitter[1] / size.1.max(1) as f32,
    ]
}

/// A draw that moved by itself since the previous frame (not only because the camera did):
/// its own motion vectors are drawn over the camera-motion ones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrawMotion {
    /// Index of the draw in the first pass of the packet.
    pub draw_index: u32,
    /// The draw's model-view-projection of the previous frame (camera-relative to the previous
    /// camera, un-jittered).
    pub prev_mvp: glam::Mat4,
}

/// What decides whether the history of the last frame may be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryKey {
    /// Display size.
    pub display: (u32, u32),
    /// Internal render size.
    pub internal: (u32, u32),
}

/// Tracks the validity of the TAA history across frames: the history is unusable on the first
/// frame, after a resize or a render-scale change, and whenever the caller reports a reset (a
/// camera cut, an origin rebase to a frame that cannot be compared, a teleport).
#[derive(Debug, Clone, Copy, Default)]
pub struct HistoryTracker {
    last: Option<HistoryKey>,
}

impl HistoryTracker {
    /// Record this frame and return whether last frame's history may be used for it.
    pub fn update(&mut self, key: HistoryKey, reset: bool) -> bool {
        let valid = !reset && self.last == Some(key);
        self.last = Some(key);
        valid
    }

    /// Forget the history (TAA was turned off): the next frame starts clean.
    pub fn clear(&mut self) {
        self.last = None;
    }
}

/// CPU reference of the resolve pass for one pixel. `neighbourhood` is the 3x3 of the current
/// frame (row-major, index 4 is the centre), `center` the current colour sampled at the pixel
/// (the same as `neighbourhood[4]` at native scale), `history` the reprojected previous output
/// (`None` when the history is invalid or the reprojection left the screen) and
/// `velocity_px` the length of the motion vector in display pixels.
pub fn taa_resolve(
    neighbourhood: &[[f32; 3]; 9],
    center: [f32; 3],
    history: Option<[f32; 3]>,
    velocity_px: f32,
    s: &TaaSettings,
) -> [f32; 3] {
    let Some(h) = history else {
        return center;
    };
    let mut mn = neighbourhood[0];
    let mut mx = neighbourhood[0];
    for n in neighbourhood {
        for k in 0..3 {
            mn[k] = mn[k].min(n[k]);
            mx[k] = mx[k].max(n[k]);
        }
    }
    let mut mid = [0.0; 3];
    let mut half = [0.0; 3];
    let mut m = 0.0_f32;
    for k in 0..3 {
        mid[k] = (mn[k] + mx[k]) * 0.5;
        half[k] = (mx[k] - mn[k]) * 0.5 + 1.0e-5;
        m = m.max(((h[k] - mid[k]) / half[k]).abs());
    }
    let clipped: [f32; 3] = std::array::from_fn(|k| {
        if m > 1.0 {
            mid[k] + (h[k] - mid[k]) / m
        } else {
            h[k]
        }
    });
    let t = (velocity_px / 4.0).clamp(0.0, 1.0);
    let feedback = s.feedback_max + (s.feedback_min - s.feedback_max) * t;
    std::array::from_fn(|k| center[k] + (clipped[k] - center[k]) * feedback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halton_is_the_radical_inverse() {
        assert_eq!(halton(1, 2), 0.5);
        assert_eq!(halton(2, 2), 0.25);
        assert_eq!(halton(3, 2), 0.75);
        assert!((halton(1, 3) - 1.0 / 3.0).abs() < 1e-6);
        assert!((halton(4, 3) - 4.0 / 9.0).abs() < 1e-6);
    }

    #[test]
    fn the_jitter_stays_inside_the_pixel_cycles_and_covers_it_evenly() {
        let phases = 8;
        let mut quadrants = [0; 4];
        for f in 0..phases {
            let j = jitter_pixels(u64::from(f), phases);
            assert!(j.iter().all(|v| (-0.5..0.5).contains(v)), "{j:?}");
            assert_eq!(j, jitter_pixels(u64::from(f + phases), phases), "cycles");
            quadrants[usize::from(j[0] >= 0.0) * 2 + usize::from(j[1] >= 0.0)] += 1;
        }
        assert!(quadrants.iter().all(|&q| q >= 1), "{quadrants:?}");
        let distinct: std::collections::HashSet<_> = (0..phases)
            .map(|f| jitter_pixels(u64::from(f), phases).map(f32::to_bits))
            .collect();
        assert_eq!(distinct.len(), phases as usize);
    }

    #[test]
    fn the_clip_offset_is_the_pixel_offset_in_ndc_with_y_up() {
        let c = jitter_clip([0.5, 0.25], (100, 50));
        assert!(
            (c[0] - 0.01).abs() < 1e-7 && (c[1] + 0.01).abs() < 1e-7,
            "{c:?}"
        );
    }

    #[test]
    fn a_smaller_render_scale_lengthens_the_sequence_and_sizes_the_image() {
        let native = TaaSettings::default();
        assert_eq!(native.phases(), 8);
        assert_eq!(native.internal_size((1920, 1080)), (1920, 1080));
        let half = TaaSettings {
            render_scale: 0.5,
            ..native
        };
        assert_eq!(half.phases(), 32);
        assert_eq!(half.internal_size((1920, 1080)), (960, 540));
        assert_eq!(half.internal_size((5, 5)), (3, 3));
        let seven = TaaSettings {
            render_scale: 0.7,
            ..native
        };
        assert_eq!(seven.internal_size((100, 100)), (70, 70));
        assert!(seven.phases() > 8 && seven.phases() <= MAX_JITTER_PHASES);
    }

    #[test]
    fn validation_rejects_out_of_range_values() {
        assert!(TaaSettings::default().validate().is_ok());
        for s in [
            TaaSettings {
                render_scale: 0.4,
                ..Default::default()
            },
            TaaSettings {
                render_scale: f32::NAN,
                ..Default::default()
            },
            TaaSettings {
                jitter_phases: 1,
                ..Default::default()
            },
            TaaSettings {
                jitter_phases: 65,
                ..Default::default()
            },
            TaaSettings {
                feedback_min: 0.9,
                feedback_max: 0.8,
                ..Default::default()
            },
            TaaSettings {
                feedback_max: 1.0,
                ..Default::default()
            },
            TaaSettings {
                cut_distance_m: -1.0,
                ..Default::default()
            },
        ] {
            assert!(s.validate().is_err(), "{s:?}");
        }
    }

    #[test]
    fn history_is_rejected_on_the_first_frame_resize_scale_change_and_reset() {
        let key = |d: (u32, u32), i: (u32, u32)| HistoryKey {
            display: d,
            internal: i,
        };
        let mut t = HistoryTracker::default();
        assert!(!t.update(key((64, 64), (64, 64)), false), "first frame");
        assert!(t.update(key((64, 64), (64, 64)), false));
        assert!(!t.update(key((32, 32), (32, 32)), false), "resize");
        assert!(t.update(key((32, 32), (32, 32)), false));
        assert!(
            !t.update(key((32, 32), (16, 16)), false),
            "render scale change"
        );
        assert!(t.update(key((32, 32), (16, 16)), false));
        assert!(!t.update(key((32, 32), (16, 16)), true), "cut or rebase");
        assert!(
            t.update(key((32, 32), (16, 16)), false),
            "recovers the next frame"
        );
        t.clear();
        assert!(
            !t.update(key((32, 32), (16, 16)), false),
            "after TAA was off"
        );
    }

    #[test]
    fn a_ghost_outside_the_neighbourhood_is_clipped_and_a_valid_history_is_kept() {
        let s = TaaSettings::default();
        let flat = [[0.2; 3]; 9];
        // A bright trail from a previous object: clipped to the flat neighbourhood in one frame.
        let out = taa_resolve(&flat, [0.2; 3], Some([0.9; 3]), 0.0, &s);
        for v in out {
            assert!((v - 0.2).abs() < 1e-3, "{v}");
        }
        // A history inside the colour box is blended with the feedback weight.
        let mut edge = [[0.1; 3]; 9];
        for n in edge.iter_mut().take(5) {
            *n = [0.9; 3];
        }
        let out = taa_resolve(&edge, [0.9; 3], Some([0.5; 3]), 0.0, &s);
        let want = 0.9 + (0.5 - 0.9) * s.feedback_max;
        assert!((out[0] - want).abs() < 1e-5, "{out:?}");
        // No history: the current colour.
        assert_eq!(taa_resolve(&edge, [0.9; 3], None, 0.0, &s), [0.9; 3]);
    }

    #[test]
    fn fast_motion_trusts_the_history_less() {
        let s = TaaSettings::default();
        let mut n = [[0.1; 3]; 9];
        n[0] = [0.9; 3];
        let slow = taa_resolve(&n, [0.1; 3], Some([0.5; 3]), 0.0, &s);
        let fast = taa_resolve(&n, [0.1; 3], Some([0.5; 3]), 8.0, &s);
        assert!(fast[0] < slow[0], "{fast:?} {slow:?}");
    }
}
