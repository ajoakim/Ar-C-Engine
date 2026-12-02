# Summary: master test fixes

## streaming_lag
Offending commit: a7310c0 (16-01 telemetry). 2d2ea42 passes (fast max lag 10), a7310c0 fails (12).
Root cause: a7310c0 added eight `ScopeProbe` clock reads per frame in `gpu_frame`. The test harness
uses `SimClock`, which advances a fixed step per read, so the simulated frame cost that drives the
adaptive streaming budget rose from 1.4 ms to 2.2 ms and the budget throttled uploads and starts.
A real wall clock is unaffected (a read costs nanoseconds); this was a measurement artefact of the
simulated clock, but it made the test fail everywhere.
Fix: `Clock::now_scope_ns` (default = `now_ns`); `SimClock` returns the current time without advancing,
used for the `gpu_frame` diagnostic scopes. Bounds unchanged.
Before / after (debug, wait_for_workers pacing): fast max lag 12 / p95 10 / lag>1 on 20.3 percent ->
10 / 9 / 17.3 percent; ordinary frames-to-converge 22 -> within the bound of 15, max lag 7 -> 7 / p95 6,
simulated cost 2.20 ms -> 1.40 ms. All four tests of the file pass.

## Other fixes
- `planetary-dataset/tests/dataset_colour_terrain.rs`: round trip asserts v7; corrupt-colour test now
  checks that v7 masks are a 16-bit field (any value decodes and re-encodes) and keeps the v6 rejection
  rules on a v6 payload derived from the v7 bytes. (The failing tests were in planetary-dataset.)
- `engine-render-wgpu/tests/gpu_lit.rs` colour layout test: fixture writes a zero low byte; the shore is
  an antialiased iso-line (one pixel by design), so the check allows at most one blended pixel per row.
  Not a rendering bug.

## Gates
Full `cargo test --workspace --locked --no-fail-fast`: 1197 passed, 2 failed (the dataset tests, fixed
afterwards and rerun green), 36 ignored. Hardware tests of engine-render-wgpu (with `raytracing`) pass.
fmt, clippy (workspace and `raytracing`), xtask tests, cargo deny, check-deps, check-canary, mesh ratio
and the three strict descent gates (procedural hex, dataset hex, dataset cube) pass.
