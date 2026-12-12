//! Builds the planet-agnostic [`DiagnosticsSnapshot`] from planetary telemetry.
//!
//! Level and patch vocabulary stays here; the overlay UI only sees gauges, budgets and
//! histograms.

use engine_sdk::{DiagnosticsSnapshot, GpuCapabilities, PassClock};
use planetary_terrain::{StageMode, StreamBudget};

use crate::telemetry::FrameSample;

/// Counts per level: bin `i` holds the number of cells at level `i`.
#[must_use]
pub fn level_histogram(levels: &[u8]) -> Vec<u32> {
    let Some(&max) = levels.iter().max() else {
        return Vec::new();
    };
    let mut bins = vec![0u32; usize::from(max) + 1];
    for &l in levels {
        bins[usize::from(l)] = bins[usize::from(l)].saturating_add(1);
    }
    bins
}

/// Build the overlay snapshot from one frame's data. Pure and deterministic.
#[must_use]
pub fn build(
    sample: &FrameSample,
    drawn_levels: &[u8],
    wanted_levels: &[u8],
    budget: StreamBudget,
    held_mesh_cap: u64,
    caps: &GpuCapabilities,
) -> DiagnosticsSnapshot {
    let mut s = DiagnosticsSnapshot::default();
    // Adapter, backend, negotiated capabilities and the fallback of every missing one.
    for line in caps.summary_lines() {
        s = s.note(line);
    }
    s = s
        .histogram("LOD drawn", level_histogram(drawn_levels))
        .histogram("LOD wanted", level_histogram(wanted_levels))
        .gauge("selected", sample.wanted_leaves as f64)
        .gauge("drawn", sample.drawn_leaves as f64)
        .gauge("queue pending", sample.pending as f64)
        .gauge("queue in flight", sample.in_flight as f64)
        .gauge("queue awaiting upload", sample.awaiting_upload as f64)
        .budget(
            "held meshes (base+detail)",
            sample.held_meshes as f64,
            held_mesh_cap as f64,
        )
        .budget(
            "uploads/frame",
            f64::from(sample.uploads),
            f64::from(budget.uploads),
        )
        .budget(
            "starts/frame",
            f64::from(sample.started),
            f64::from(budget.starts),
        );
    if caps.timestamp_query {
        // GPU time per graph pass and per compute dispatch, from the newest readback (a few
        // frames old).
        if let Some(g) = sample.prev.backend.gpu {
            for (pass, ms) in g.passes.as_slice() {
                s = s.pass_time(*pass, *ms);
            }
        }
    } else {
        // No timestamp queries: CPU encode time per pass, and say so.
        s.pass_clock = PassClock::Cpu;
        s = s.note("timing: CPU timers (GPU timestamp queries unsupported on this device)");
        for (pass, ms) in sample.prev.backend.cpu_passes.as_slice() {
            s = s.pass_time(*pass, *ms);
        }
    }
    // Per-dispatch kernel times (decode, detail, colour) from the same readbacks, then the GPU
    // generation stage: its mode (with the reason when the CPU runs), promotions and residency.
    for (name, ms) in sample.prev.backend.kernels.as_slice() {
        s = s.pass_time(*name, *ms);
    }
    if let Some(n) = sample.prev.backend.kernel_notice {
        s = s.note(n);
    }
    match &sample.gpu.mode {
        StageMode::Off => {}
        StageMode::Active => {
            s = s
                .gauge("gpu tiles promoted", sample.gpu.promoted as f64)
                .gauge("gpu colour tiles", sample.gpu.colour_tiles as f64)
                .gauge("gpu fallbacks", sample.gpu.fallbacks as f64)
                .gauge("gpu resident bytes", sample.gpu.resident_bytes as f64)
                .gauge("gpu resident peak", sample.gpu.peak_resident_bytes as f64);
        }
        StageMode::Fallback(why) => s = s.note(why.clone()),
    }
    s.frame_ms = sample.frame_ms;
    s.prepare_ms = sample.prepare_ms;
    s.cpu_memory().profiler()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> (FrameSample, StreamBudget) {
        let sample = FrameSample {
            frame_ms: 8.0,
            prepare_ms: 1.5,
            wanted_leaves: 40,
            drawn_leaves: 30,
            held_meshes: 750,
            pending: 5,
            in_flight: 3,
            awaiting_upload: 2,
            uploads: 4,
            started: 6,
            ..FrameSample::default()
        };
        let budget = StreamBudget {
            uploads: 8,
            starts: 12,
            requests: 16,
            scale: 1.0,
        };
        (sample, budget)
    }

    #[test]
    fn maps_fields() {
        let (sample, budget) = inputs();
        let s = build(
            &sample,
            &[1, 1, 3],
            &[2, 3],
            budget,
            1500,
            &GpuCapabilities::default(),
        );
        assert_eq!(s.histograms[0].label, "LOD drawn");
        assert_eq!(s.histograms[0].bins, vec![0, 2, 0, 1]);
        assert_eq!(s.histograms[1].label, "LOD wanted");
        assert_eq!(s.histograms[1].bins, vec![0, 0, 1, 1]);
        let g = |name: &str| s.gauges.iter().find(|(l, _)| l == name).map(|(_, v)| *v);
        assert_eq!(g("selected"), Some(40.0));
        assert_eq!(g("drawn"), Some(30.0));
        assert_eq!(g("queue pending"), Some(5.0));
        assert_eq!(g("queue in flight"), Some(3.0));
        assert_eq!(g("queue awaiting upload"), Some(2.0));
        let b = |name: &str| s.budgets.iter().find(|b| b.label == name).cloned().unwrap();
        assert_eq!(
            (
                b("held meshes (base+detail)").used,
                b("held meshes (base+detail)").cap
            ),
            (750.0, 1500.0)
        );
        assert_eq!(
            (b("uploads/frame").used, b("uploads/frame").cap),
            (4.0, 8.0)
        );
        assert_eq!((b("starts/frame").used, b("starts/frame").cap), (6.0, 12.0));
        assert_eq!((s.frame_ms, s.prepare_ms), (8.0, 1.5));
    }

    #[test]
    fn caps_lines_and_the_timer_notice_follow_timestamp_support() {
        let (mut sample, budget) = inputs();
        sample.prev.backend.cpu_passes.push("scene", 0.5);
        let off = build(&sample, &[], &[], budget, 10, &GpuCapabilities::default());
        assert_eq!(off.pass_clock, PassClock::Cpu);
        assert!(
            off.notes
                .iter()
                .any(|n| n.starts_with("timing: CPU timers"))
        );
        assert!(off.notes.iter().any(|n| n.starts_with("adapter:")));
        assert_eq!(off.pass_ms, vec![("scene".to_string(), 0.5)]);
        let caps = GpuCapabilities {
            timestamp_query: true,
            ..GpuCapabilities::default()
        };
        let on = build(&sample, &[], &[], budget, 10, &caps);
        assert_eq!(on.pass_clock, PassClock::Gpu);
        assert!(!on.notes.iter().any(|n| n.starts_with("timing:")));
        assert!(on.pass_ms.is_empty(), "no GPU readback yet");
    }

    #[test]
    fn deterministic_and_empty_levels_ok() {
        let (sample, budget) = inputs();
        assert_eq!(
            build(&sample, &[2], &[], budget, 10, &GpuCapabilities::default()),
            build(&sample, &[2], &[], budget, 10, &GpuCapabilities::default())
        );
        assert!(level_histogram(&[]).is_empty());
    }

    #[test]
    fn held_meshes_at_cap_is_not_over_cap() {
        // Default cap is 526 base + 1500 detail = 2026; the flight showed 2026 held.
        let (mut sample, budget) = inputs();
        sample.held_meshes = 2026;
        let s = build(&sample, &[], &[], budget, 2026, &GpuCapabilities::default());
        let b = s
            .budgets
            .iter()
            .find(|b| b.label == "held meshes (base+detail)")
            .cloned()
            .unwrap();
        assert!(b.used <= b.cap);
        assert_eq!(b.fraction(), 1.0);
        assert!(s.budgets.iter().all(|b| b.label != "detail patches"));
    }

    #[test]
    fn gpu_stage_lines_show_only_when_a_path_is_requested() {
        let (mut sample, budget) = inputs();
        let none =
            |s: &FrameSample| build(s, &[1], &[1], budget, 1500, &GpuCapabilities::default());
        let off = none(&sample);
        assert!(!off.gauges.iter().any(|(l, _)| l.starts_with("gpu ")));
        sample.gpu.mode = StageMode::Active;
        sample.gpu.promoted = 12;
        sample.gpu.peak_resident_bytes = 4096;
        sample
            .prev
            .backend
            .kernels
            .push("dispatch:terrain_detail", 0.25);
        sample
            .prev
            .backend
            .kernels
            .push("dispatch:tile_decode", 0.0625);
        let on = none(&sample);
        let g = |name: &str| on.gauges.iter().find(|(l, _)| l == name).map(|(_, v)| *v);
        assert_eq!(g("gpu tiles promoted"), Some(12.0));
        assert_eq!(g("gpu resident peak"), Some(4096.0));
        let times: Vec<_> = on.pass_ms.iter().map(|p| p.0.as_str()).collect();
        assert!(times.contains(&"dispatch:terrain_detail"), "{times:?}");
        assert!(times.contains(&"dispatch:tile_decode"), "{times:?}");
        sample.gpu.mode = StageMode::Fallback("gpu terrain: CPU (device lost)".into());
        let fb = none(&sample);
        assert!(fb.notes.iter().any(|n| n.contains("device lost")));
    }
}
