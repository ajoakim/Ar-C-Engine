//! Planet-agnostic diagnostics snapshot: plain data a debug overlay can draw.
//!
//! Applications fill a [`DiagnosticsSnapshot`] each frame; a UI crate renders it. Nothing here
//! knows about any renderer, UI toolkit or application domain.

/// A used/cap budget (memory, uploads, queue slots, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct Budget {
    pub label: String,
    pub used: f64,
    pub cap: f64,
}

impl Budget {
    /// `used / cap` clamped to `[0, 1]`; `0` when the cap is not positive or the ratio is not
    /// finite.
    #[must_use]
    pub fn fraction(&self) -> f64 {
        if self.cap > 0.0 && self.cap.is_finite() {
            let f = self.used / self.cap;
            if f.is_finite() {
                f.clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        }
    }
}

/// Bin counts of a histogram; bin `i` is whatever the producer defines (for example a level).
#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    pub label: String,
    pub bins: Vec<u32>,
}

/// What the per-pass times of a snapshot were measured with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PassClock {
    /// GPU timestamp queries.
    #[default]
    Gpu,
    /// CPU timers (encode time): the fallback when timestamp queries are unsupported.
    Cpu,
}

/// One frame of overlay data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiagnosticsSnapshot {
    pub frame_ms: f64,
    pub prepare_ms: f64,
    pub gauges: Vec<(String, f64)>,
    /// GPU milliseconds per render-graph pass name, in execution order (empty without timestamp
    /// support or before the first readback).
    pub pass_ms: Vec<(String, f64)>,
    /// The clock behind `pass_ms`.
    pub pass_clock: PassClock,
    /// Plain text lines shown as they are: adapter, capabilities, fallbacks, the CPU-timer notice.
    pub notes: Vec<String>,
    pub budgets: Vec<Budget>,
    pub histograms: Vec<Histogram>,
    /// Aggregated profiler call tree (empty unless the span ring is on, see `spans`).
    pub spans: Vec<crate::spans::SpanLine>,
}

impl DiagnosticsSnapshot {
    /// Append a labelled value.
    #[must_use]
    pub fn gauge(mut self, label: impl Into<String>, value: f64) -> Self {
        self.gauges.push((label.into(), value));
        self
    }

    /// Append the GPU time of one render-graph pass.
    #[must_use]
    pub fn pass_time(mut self, pass: impl Into<String>, ms: f64) -> Self {
        self.pass_ms.push((pass.into(), ms));
        self
    }

    /// Append a plain text line.
    #[must_use]
    pub fn note(mut self, line: impl Into<String>) -> Self {
        self.notes.push(line.into());
        self
    }

    /// Append one gauge per CPU memory counter (`crate::memory`), in MiB.
    #[must_use]
    pub fn cpu_memory(mut self) -> Self {
        for (name, bytes) in crate::memory::all() {
            self.gauges
                .push((format!("cpu mem {name} (MiB)"), bytes as f64 / 1_048_576.0));
        }
        self
    }

    /// Append the global span ring's call tree (nothing when the profiler is off).
    #[must_use]
    pub fn profiler(mut self) -> Self {
        let p = crate::spans::SpanProfiler::global();
        if p.enabled() {
            self.spans = p.lines();
        }
        self
    }

    /// Append a used/cap budget.
    #[must_use]
    pub fn budget(mut self, label: impl Into<String>, used: f64, cap: f64) -> Self {
        self.budgets.push(Budget {
            label: label.into(),
            used,
            cap,
        });
        self
    }

    /// Append a histogram.
    #[must_use]
    pub fn histogram(mut self, label: impl Into<String>, bins: Vec<u32>) -> Self {
        self.histograms.push(Histogram {
            label: label.into(),
            bins,
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty() {
        let s = DiagnosticsSnapshot::default();
        assert!(s.gauges.is_empty() && s.budgets.is_empty() && s.histograms.is_empty());
        assert_eq!(s.frame_ms, 0.0);
    }

    #[test]
    fn builders_append_in_order() {
        let s = DiagnosticsSnapshot::default()
            .gauge("a", 1.0)
            .gauge("b", 2.0)
            .budget("m", 1.0, 2.0)
            .histogram("h", vec![1, 2]);
        assert_eq!(s.gauges[0].0, "a");
        assert_eq!(s.gauges[1], ("b".to_string(), 2.0));
        assert_eq!(s.budgets[0].label, "m");
        assert_eq!(s.histograms[0].bins, vec![1, 2]);
        assert_eq!(s.clone(), s);
    }

    #[test]
    fn cpu_memory_appends_mib_gauges() {
        crate::memory::set("snap_test.x", 3 * 1_048_576);
        let s = DiagnosticsSnapshot::default().cpu_memory();
        let g = s.gauges.iter().find(|(l, _)| l.contains("snap_test.x"));
        assert_eq!(g.map(|(_, v)| *v), Some(3.0));
    }

    #[test]
    fn fraction_clamps_and_never_nan() {
        let b = |used, cap| Budget {
            label: String::new(),
            used,
            cap,
        };
        assert_eq!(b(1.0, 2.0).fraction(), 0.5);
        assert_eq!(b(5.0, 2.0).fraction(), 1.0);
        assert_eq!(b(-1.0, 2.0).fraction(), 0.0);
        assert_eq!(b(1.0, 0.0).fraction(), 0.0);
        assert_eq!(b(0.0, 0.0).fraction(), 0.0);
        assert_eq!(b(f64::NAN, 2.0).fraction(), 0.0);
        assert_eq!(b(1.0, f64::NAN).fraction(), 0.0);
        assert_eq!(b(f64::INFINITY, f64::INFINITY).fraction(), 0.0);
    }
}
