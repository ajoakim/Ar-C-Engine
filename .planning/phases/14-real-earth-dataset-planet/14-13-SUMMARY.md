---
phase: 14-real-earth-dataset-planet
plan: "13"
subsystem: dataset-bake
tags: [sparsify, rebake]
requires: [14-12]
provides: [level-6 pack that keeps dry-depression tiles]
key-files:
  modified:
    - extensions/planetary/planetary-dataset/src/sparse.rs
    - extensions/planetary/planetary-dataset/tests/sparse.rs
metrics:
  completed: 2026-12-05
---

# Phase 14 Plan 13: Dry-depression re-sparsify Summary

Task 1 done. Task 2 (regional 90/30 m bakes, coast refinement) skipped: 14-12 chose `photo`/no coast refinement and the user did not ask for regional detail.

- Keep-rule (`land_tiles`, `absent_set_keeping`) landed earlier in `2cfc22b`; its synthetic test passes. The plan's `planetary-bake/tests/sparse_keep_land.rs` was not created: `planetary-dataset/tests/sparse.rs` covers it.
- Real rebake on 2026-12-05 from the 8 GEBCO 2026 tiles in `target/earth-cache/gebco-mirror`: full level 6 (about 8 min), bake-water (45 s), sparsify: 32766 tiles, 15173 absent (1225 MB not stored), `tiles.pack` 1537 MB. `planetary-bake verify` ok for heights and colour. Installed as `target/earth/gebco-l6s`; previous pack kept as `gebco-l6s-old` (untracked).
- Tests on the new pack pass: hypsometric, dataset_terrain, ice_surface, dataset_descent_gate, dataset_streaming.

## Deviations
- `rebake.sh` copied `colour*` over `ATTRIBUTION.txt` with a stub, failing `ice_surface`; restored the GEBCO/Blue Marble credit from the old pack and fixed the script.
- Not checked directly: Qattara and Danakil floors at full resolution (no test targets them); the first flight should look.
