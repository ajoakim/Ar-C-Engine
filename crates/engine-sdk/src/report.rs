//! The GPU report rows every app can show in the F3 overlay: adapter and capability notes,
//! instancing counters and the time of each render-graph pass.

use engine_diagnostics::{DiagnosticsSnapshot, PassClock};
use engine_render::{BackendTimings, GpuCapabilities};

/// Overlay snapshot of the GPU side of a frame: capability notes (`caps.summary_lines`), the
/// instance counters when buckets were drawn, and one row per render-graph pass: GPU time from
/// the newest readback, or CPU encode time with a notice when the device has no timestamp
/// queries (ADR-0035). `timings` are the previous frame's (`SceneState::timings.backend`).
#[must_use]
pub fn gpu_report(caps: &GpuCapabilities, timings: &BackendTimings) -> DiagnosticsSnapshot {
    let mut s = DiagnosticsSnapshot::default();
    for line in caps.summary_lines() {
        s = s.note(line);
    }
    if timings.instances_total > 0 {
        s = s
            .gauge("instances", f64::from(timings.instances_total))
            .gauge("instances drawn", f64::from(timings.instances_visible))
            .gauge("instance draw calls", f64::from(timings.instance_draws));
    }
    if caps.timestamp_query {
        if let Some(g) = timings.gpu {
            for (pass, ms) in g.passes.as_slice() {
                s = s.pass_time(*pass, *ms);
            }
        }
    } else {
        s.pass_clock = PassClock::Cpu;
        s = s.note("timing: CPU timers (GPU timestamp queries unsupported on this device)");
        for (pass, ms) in timings.cpu_passes.as_slice() {
            s = s.pass_time(*pass, *ms);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::GpuPassTimings;

    fn timings() -> BackendTimings {
        let mut t = BackendTimings {
            instances_total: 100_000,
            instances_visible: 40_000,
            instance_draws: 2,
            ..BackendTimings::default()
        };
        let mut g = GpuPassTimings::default();
        for (n, ms) in [
            ("instance-cull", 0.2),
            ("depth-pyramid", 0.1),
            ("instance-draw", 0.5),
        ] {
            g.passes.push(n, ms);
        }
        t.gpu = Some(g);
        t.cpu_passes.push("instance-draw", 0.01);
        t
    }

    #[test]
    fn gpu_rows_and_instance_gauges() {
        let caps = GpuCapabilities {
            timestamp_query: true,
            ..GpuCapabilities::default()
        };
        let s = gpu_report(&caps, &timings());
        let names: Vec<&str> = s.pass_ms.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["instance-cull", "depth-pyramid", "instance-draw"]);
        assert_eq!(s.pass_clock, PassClock::Gpu);
        assert!(
            s.gauges
                .iter()
                .any(|(n, v)| n == "instances drawn" && *v == 40_000.0)
        );
    }

    #[test]
    fn cpu_rows_with_a_notice_without_timestamps() {
        let s = gpu_report(&GpuCapabilities::default(), &timings());
        assert_eq!(s.pass_clock, PassClock::Cpu);
        assert!(s.notes.iter().any(|n| n.starts_with("timing: CPU timers")));
        assert_eq!(s.pass_ms.len(), 1);
    }
}
