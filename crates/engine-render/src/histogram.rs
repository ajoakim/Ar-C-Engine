//! Luminance-histogram auto-exposure (Phase 27, GRADE-02): the CPU twin of the compute passes
//! `exposure-histogram` and `exposure-reduce` (no GPU types).
//!
//! The scene is sampled on a fixed grid, each lit sample goes into one of [`HIST_BINS`] bins of
//! log2 luminance, and the metered luminance is the mean of the log2 luminance over the bins
//! between two percentiles (the dimmest and the brightest tails are dropped, so a sun disc or a
//! patch of black does not steer the exposure). The exposure state, adaptation and clamp reuse
//! [`AutoExposure::target_ev`] and [`AutoExposure::step_ev`]. The default stays the 16x16
//! metered grid of Phase 15; this is chosen by [`AutoExposure::histogram`].
//!
//! Reference: the luminance histogram exposure of "Automatic exposure using a luminance
//! histogram", Alex Tardif, 2016 (the common 64-bin form).

use crate::post::AutoExposure;

/// Number of histogram bins.
pub const HIST_BINS: usize = 64;
/// log2 luminance of the lowest bin edge.
pub const HIST_MIN_EV: f32 = -10.0;
/// log2 luminance of the highest bin edge (brighter samples count in the last bin).
pub const HIST_MAX_EV: f32 = 6.0;
/// Samples dimmer than this luminance are ignored (black space, unlit pixels).
pub const HIST_BLACK: f32 = 1.0e-3;
/// Fraction of the samples dropped from the dim end.
pub const HIST_LOW_PERCENTILE: f32 = 0.10;
/// Fraction of the samples kept up to the bright end.
pub const HIST_HIGH_PERCENTILE: f32 = 0.90;
/// Fraction of the samples that must be lit for the metering to count.
pub const HIST_MIN_LIT: f32 = 0.02;
/// Most samples along one axis of the sampling grid.
pub const HIST_GRID_MAX: (u32, u32) = (320, 180);

/// Luminance of a linear colour (Rec. 709 weights, as the post shader's `luma`).
pub fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The bin of a luminance, or `None` for black (ignored).
pub fn histogram_bin(lum: f32) -> Option<usize> {
    // NaN fails this comparison and is ignored too.
    if lum.is_nan() || lum <= HIST_BLACK {
        return None;
    }
    let ev = lum.max(1.0e-10).log2();
    let t = (ev - HIST_MIN_EV) / (HIST_MAX_EV - HIST_MIN_EV);
    Some(
        ((t * HIST_BINS as f32)
            .floor()
            .clamp(0.0, HIST_BINS as f32 - 1.0)) as usize,
    )
}

/// Size of the sampling grid for a frame of `w` x `h` pixels.
pub fn sample_grid(w: u32, h: u32) -> (u32, u32) {
    (w.clamp(1, HIST_GRID_MAX.0), h.clamp(1, HIST_GRID_MAX.1))
}

/// The pixel sampled by grid cell `(i, j)`: the cell centre, in integer arithmetic so the shader
/// and this twin agree exactly.
pub fn sample_pixel(i: u32, j: u32, grid: (u32, u32), size: (u32, u32)) -> (u32, u32) {
    (
        ((i * 2 + 1) * size.0) / (grid.0 * 2),
        ((j * 2 + 1) * size.1) / (grid.1 * 2),
    )
}

/// Histogram of an image given as a function of the pixel.
pub fn build_histogram(size: (u32, u32), pixel: impl Fn(u32, u32) -> [f32; 3]) -> [u32; HIST_BINS] {
    let grid = sample_grid(size.0, size.1);
    let mut bins = [0u32; HIST_BINS];
    for j in 0..grid.1 {
        for i in 0..grid.0 {
            let (x, y) = sample_pixel(i, j, grid, size);
            if let Some(b) = histogram_bin(luminance(pixel(x, y))) {
                bins[b] += 1;
            }
        }
    }
    bins
}

/// Metered luminance of a histogram: the mean log2 luminance between the percentiles, as a
/// luminance. `None` when fewer than [`HIST_MIN_LIT`] of the `samples` are lit.
pub fn histogram_mean_luminance(bins: &[u32; HIST_BINS], samples: u32) -> Option<f32> {
    let total: f32 = bins.iter().map(|&c| c as f32).sum();
    if total < samples as f32 * HIST_MIN_LIT || total <= 0.0 {
        return None;
    }
    let (lo, hi) = (total * HIST_LOW_PERCENTILE, total * HIST_HIGH_PERCENTILE);
    let (mut acc, mut w_sum, mut ev_sum) = (0.0_f32, 0.0_f32, 0.0_f32);
    let step = (HIST_MAX_EV - HIST_MIN_EV) / HIST_BINS as f32;
    for (i, &c) in bins.iter().enumerate() {
        let (a, b) = (acc, acc + c as f32);
        let w = (b.min(hi) - a.max(lo)).max(0.0);
        w_sum += w;
        ev_sum += w * (HIST_MIN_EV + (i as f32 + 0.5) * step);
        acc = b;
    }
    (w_sum > 0.0).then(|| (ev_sum / w_sum).exp2())
}

impl AutoExposure {
    /// One exposure update from a histogram: the target for the metered luminance (the maximum
    /// when too little is lit), moved from `prev` by the adaptation rate (`None` jumps to it).
    pub fn histogram_step(&self, bins: &[u32; HIST_BINS], samples: u32, prev: Option<f32>) -> f32 {
        let target =
            histogram_mean_luminance(bins, samples).map_or(self.max_ev, |l| self.target_ev(l));
        prev.map_or(target, |p| self.step_ev(p, target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bins_cover_the_range_and_ignore_black() {
        assert_eq!(histogram_bin(0.0), None);
        assert_eq!(histogram_bin(5.0e-4), None);
        assert_eq!(histogram_bin(f32::NAN), None);
        assert_eq!(histogram_bin(1.0e-3 * 1.01), Some(0));
        assert_eq!(histogram_bin(1.0e6), Some(HIST_BINS - 1));
        // 1.0 is 10 stops above the bottom of a 16 stop range: bin 40.
        assert_eq!(histogram_bin(1.0), Some(40));
        let mut last = 0;
        for k in 0..200 {
            let b = histogram_bin(1.01e-3 * 1.05_f32.powi(k)).unwrap();
            assert!(b >= last);
            last = b;
        }
    }

    #[test]
    fn a_uniform_image_meters_its_own_luminance() {
        let bins = build_histogram((64, 64), |_, _| [0.25; 3]);
        let n = sample_grid(64, 64);
        assert_eq!(bins.iter().sum::<u32>(), n.0 * n.1);
        let l = histogram_mean_luminance(&bins, n.0 * n.1).unwrap();
        // The bin centre is within half a bin (an eighth of a stop) of the true value.
        assert!((l.log2() - 0.25_f32.log2()).abs() < 0.13, "{l}");
    }

    #[test]
    fn the_tails_do_not_steer_the_exposure() {
        // 95% mid grey, 5% sun: the sun sits above the 90th percentile and is dropped.
        let bins = build_histogram((100, 100), |x, y| {
            if (x + y * 100) % 20 == 0 {
                [500.0; 3]
            } else {
                [0.2; 3]
            }
        });
        let n = sample_grid(100, 100);
        let l = histogram_mean_luminance(&bins, n.0 * n.1).unwrap();
        assert!((l.log2() - 0.2_f32.log2()).abs() < 0.13, "{l}");
    }

    #[test]
    fn a_dark_frame_has_no_metering_and_falls_back_to_the_ceiling() {
        let bins = build_histogram((64, 64), |_, _| [0.0; 3]);
        assert_eq!(histogram_mean_luminance(&bins, 64 * 64), None);
        let a = AutoExposure::earth_like();
        assert_eq!(a.histogram_step(&bins, 64 * 64, None), a.max_ev);
    }

    #[test]
    fn the_step_follows_the_target_with_the_adaptation_rate() {
        let a = AutoExposure::earth_like();
        let bins = build_histogram((64, 64), |_, _| [0.035; 3]);
        let n = sample_grid(64, 64);
        let target = a.histogram_step(&bins, n.0 * n.1, None);
        assert!((target - (a.key / 0.035).log2()).abs() < 0.2, "{target}");
        let stepped = a.histogram_step(&bins, n.0 * n.1, Some(0.0));
        assert!((stepped - target * a.adapt).abs() < 1e-5);
    }

    #[test]
    fn sample_pixels_stay_inside_the_image() {
        for (w, h) in [(1, 1), (5, 3), (320, 180), (1920, 1080), (4001, 17)] {
            let g = sample_grid(w, h);
            for (i, j) in [(0, 0), (g.0 - 1, g.1 - 1)] {
                let (x, y) = sample_pixel(i, j, g, (w, h));
                assert!(x < w && y < h);
            }
        }
    }
}
