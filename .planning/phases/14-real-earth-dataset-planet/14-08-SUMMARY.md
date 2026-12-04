---
phase: 14-real-earth-dataset-planet
plan: "08"
subsystem: planetary-dataset
tags: [test, hypsometry]
requirements-completed: [DATA-07]
key-files:
  created: [extensions/planetary/planetary-dataset/tests/hypsometric.rs]
metrics:
  completed: 2026-12-03
---
# Phase 14 Plan 08: Hypsometric plausibility test Summary

Area-weighted hypsometry test over cube-face lattice nodes, run on the fixture and the real pack (gebco-l6s), through the public HeightProvider and water-class API only.

Measured on gebco-l6s (sample level 9, about 1.58M nodes): ocean fraction 0.7079, mean land 788 m, p99 land 4700 m, extent -10922 m to 8412 m. All within the plan ranges; both tests pass.

## Deviations
- Sampling weight includes the equal-angle Jacobian: (1+a^2)(1+b^2)(1+a^2+b^2)^-1.5, since the code's lattice is equal-angle (tan) not gnomonic-uniform; shared face borders count half. Still algebraic, no trigonometry.
- Sample level is the largest level under 2M nodes (9), not level 5, for a stable p99.
- min/max come from `height_extent()` (stored extent), not the lattice: a level 9 lattice (about 5 km) misses Everest (max read 6152 m). Not a data finding.
- Ocean = `SurfaceClass::Ocean` when the water layer exists (lakes count as land), else height <= 0.

## Commits
- 170fbe7 test(14-08): hypsometric plausibility test

## Self-Check: PASSED
