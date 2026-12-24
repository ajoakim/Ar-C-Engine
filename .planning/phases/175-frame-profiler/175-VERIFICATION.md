# Phase 175 verification

- `FrameProfiler` unit tests (window, p95, repeated readback is one sample); `gpu_village` test `the_culled_village_matches_the_uncovered_one_and_the_benchmark_reports` runs `bench::run` on a hardware adapter and checks the series.
- `no_wait_guard` unchanged: the benchmark's bounded queue uses the existing blocking readback tool in the app, not the frame path.
- The overlay was not looked at in a screenshot unless stated in the gate.
