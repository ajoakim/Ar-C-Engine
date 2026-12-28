//! Frame profiler: rolling min / avg / p95 / max of every frame number the runtime reports (CPU
//! time per phase, GPU time per render-graph pass, draw calls, triangles, instances and uploads).
//! Plain data in, plain data out: the clock lives with the caller, the GPU timestamps are read
//! back by the backend without waiting, and nothing here names a GPU type.

use std::collections::VecDeque;
use std::fmt::Write as _;

use engine_diagnostics::DiagnosticsSnapshot;
use engine_render::GpuPassTimings;

use crate::app::FrameTimings;

/// Summary of one series.
#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    pub name: String,
    pub n: usize,
    pub min: f64,
    pub avg: f64,
    pub p95: f64,
    pub max: f64,
}

/// Rolling windows of named series, in first-seen order.
#[derive(Clone, Debug)]
pub struct FrameProfiler {
    rows: Vec<(String, VecDeque<f64>)>,
    window: usize,
    frames: u64,
    last_gpu: Option<GpuPassTimings>,
}

impl FrameProfiler {
    /// A profiler keeping the newest `window` samples of every series (at least 1).
    #[must_use]
    pub fn new(window: usize) -> Self {
        Self {
            rows: Vec::new(),
            window: window.max(1),
            frames: 0,
            last_gpu: None,
        }
    }

    /// Frames recorded so far.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Add one sample to the series `name` (non-finite values are dropped).
    pub fn push(&mut self, name: &str, v: f64) {
        if !v.is_finite() {
            return;
        }
        let i = match self.rows.iter().position(|(n, _)| n == name) {
            Some(i) => i,
            None => {
                self.rows.push((name.to_owned(), VecDeque::new()));
                self.rows.len() - 1
            }
        };
        let q = &mut self.rows[i].1;
        if q.len() == self.window {
            q.pop_front();
        }
        q.push_back(v);
    }

    /// Record one frame: its wall time (the caller's clock) and everything the runtime measured.
    /// GPU pass times arrive a few frames late and the backend repeats the newest readback until
    /// a newer one lands, so a GPU sample is taken only when the readback changed.
    pub fn record_frame(&mut self, wall_ms: f64, t: &FrameTimings) {
        self.frames += 1;
        self.push("frame wall", wall_ms);
        let b = &t.backend;
        for (name, v) in [
            ("cpu update", t.update_ms),
            ("cpu tick", t.tick_ms),
            ("cpu gpu_frame", t.gpu_frame_ms),
            ("cpu extract", t.extract_ms),
            ("cpu packet", t.packet_ms),
            ("cpu instances", t.instances_ms),
            ("cpu submit", t.submit_ms),
            ("cpu uniforms upload", b.uniforms_ms),
            ("cpu scene encode", b.scene_encode_ms),
            ("cpu post encode", b.post_encode_ms),
            ("cpu queue submit", b.queue_submit_ms),
            ("cpu acquire+present", b.acquire_present_ms),
        ] {
            self.push(name, v);
        }
        for (name, v) in [
            ("draw calls", f64::from(b.draw_calls)),
            ("triangles", b.triangles as f64),
            ("uploads", f64::from(b.uploads)),
            ("upload KiB", b.upload_bytes as f64 / 1024.0),
            ("bind groups", f64::from(b.bind_groups)),
            ("instances", f64::from(b.instances_total)),
            ("instances drawn", f64::from(b.instances_visible)),
        ] {
            self.push(name, v);
        }
        if let Some(g) = b.gpu.filter(|g| self.last_gpu != Some(*g)) {
            self.last_gpu = Some(g);
            let mut total = 0.0;
            for (pass, ms) in g.passes.as_slice() {
                self.push(&format!("gpu {pass}"), *ms);
                total += ms;
            }
            self.push("gpu total", total);
        }
    }

    /// Summary of every series, in first-seen order.
    #[must_use]
    pub fn stats(&self) -> Vec<Stat> {
        self.rows
            .iter()
            .filter(|(_, q)| !q.is_empty())
            .map(|(name, q)| {
                let mut s: Vec<f64> = q.iter().copied().collect();
                s.sort_by(f64::total_cmp);
                let p95 = s[(((s.len() - 1) as f64) * 0.95).round() as usize];
                Stat {
                    name: name.clone(),
                    n: s.len(),
                    min: s[0],
                    avg: s.iter().sum::<f64>() / s.len() as f64,
                    p95,
                    max: s[s.len() - 1],
                }
            })
            .collect()
    }

    /// The summary as a text table.
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = format!(
            "{:<22} {:>6} {:>10} {:>10} {:>10} {:>10}\n",
            "series", "n", "min", "avg", "p95", "max"
        );
        for s in self.stats() {
            let _ = writeln!(
                out,
                "{:<22} {:>6} {:>10.3} {:>10.3} {:>10.3} {:>10.3}",
                s.name, s.n, s.min, s.avg, s.p95, s.max
            );
        }
        out
    }

    /// The summary as overlay rows: frame rate in the header, GPU passes (average) as pass rows,
    /// everything else as gauges.
    #[must_use]
    pub fn snapshot(&self) -> DiagnosticsSnapshot {
        let mut s = DiagnosticsSnapshot::default();
        for st in self.stats() {
            if st.name == "frame wall" {
                s.frame_ms = st.avg;
                s = s
                    .gauge("fps (avg)", 1000.0 / st.avg.max(1e-6))
                    .gauge("frame ms p95", st.p95)
                    .gauge("frame ms max", st.max);
            } else if let Some(pass) = st.name.strip_prefix("gpu ") {
                s = s.pass_time(pass, st.avg);
            } else {
                s = s.gauge(format!("{} (avg)", st.name), st.avg);
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_of_a_window() {
        let mut p = FrameProfiler::new(4);
        for v in [9.0, 1.0, 2.0, 3.0, 4.0] {
            p.push("a", v);
        }
        p.push("a", f64::NAN);
        let s = &p.stats()[0];
        assert_eq!((s.n, s.min, s.max), (4, 1.0, 4.0));
        assert!((s.avg - 2.5).abs() < 1e-12);
        assert_eq!(s.p95, 4.0);
        assert!(p.text().contains("a"));
    }

    #[test]
    fn repeated_gpu_readback_is_one_sample() {
        let mut t = FrameTimings::default();
        let mut g = GpuPassTimings::default();
        g.passes.push("scene", 2.0);
        t.backend.gpu = Some(g);
        let mut p = FrameProfiler::new(8);
        p.record_frame(16.0, &t);
        p.record_frame(16.0, &t);
        let gs = p
            .stats()
            .into_iter()
            .find(|s| s.name == "gpu scene")
            .unwrap();
        assert_eq!(gs.n, 1);
        let snap = p.snapshot();
        assert_eq!(
            snap.pass_ms,
            vec![("scene".to_owned(), 2.0), ("total".to_owned(), 2.0)]
        );
    }
}
