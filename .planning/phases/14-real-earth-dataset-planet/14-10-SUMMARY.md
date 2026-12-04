---
phase: 14-real-earth-dataset-planet
plan: "10"
subsystem: planetary-app
tags: [dataset, descent, gate]
requires: [14-06, 14-09]
provides: [dataset descent gate]
key-files:
  created: [extensions/planetary/planetary-app/tests/dataset_descent_gate.rs]
  modified: [docs/limitations.md]
requirements-completed: [DATA-05]
completed: 2026-12-03
---

# Phase 14 Plan 10: Dataset descent gate Summary

Descent over the dataset arm is now a test: fixture on both topologies (no frame over 100 ms, identical drawn cut at 1 and 4 workers, cache hit rate above 50 percent) plus a real-pack structural case that skips when `target/earth/gebco-l6s` is absent.

## Results
- Fixture gate: hex worst frame 9.8 ms, cube 7.3 ms, hit rate 1.000, max pending 12/16.
- Real pack (structural): drawn leaves above zero after frame 5, max pending 12 (hex) / 14 (cube) against a 20000 bound, missing_lookups 0, hit rate 0.995/0.994. Cold worst frame 84 ms hex, 45 ms cube (not asserted).
- Strict bench `--bench-descent --dataset target/earth/gebco-l6s --strict --budget-ms 8`: hex worst band p95 4.70 ms, cube 1.89 ms, PASS, no stalls. Procedural default: hex 4.43 ms, cube 3.93 ms, PASS (gate unchanged). Whole-frame CPU, GPU fragment time not included. Machine: Ryzen 9 5950X, 128 GB, Intel Arc B580.
- Clippy `-D warnings` on planetary-app clean.

## Deviations
- The real-pack gate uses the l6s pack (the plan's text), not the l5 pack of dataset_planet.rs.
- The stall limit is 100 ms (matching the bench's stall definition); wall-clock p95 stays in the example, as planned.
- Cache hit rate is cumulative over the run from `Telemetry::last().dataset`.

## Commits
- 1beb197 test(14-10): dataset descent gate
