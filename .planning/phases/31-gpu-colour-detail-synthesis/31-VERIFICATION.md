# Phase 31 verification

| Requirement | Status | Evidence |
|---|---|---|
| COL-01 | complete | one rule table (`gpu_colour::rule_table!`) read by CPU twin and WGSL, generated prelude, unit tests, changed-rule parity test |
| COL-02 | complete | `gpu_colour_parity` (core, dataset), `gpu_colour_review`; measured max 1 byte level (Arc B580), 0 (WARP); goldens unchanged (gate log) |
| COL-03 | complete | `choose_tile_output` tests, `tile_array_gpu`, all-off caps test, texture and buffer outputs agree |
| COL-04 | partial | 60 PNGs in target/phase31 viewed; seams 0-1 level; mean shift under 5; no mesh-level pair comparison |
| COL-05 | complete | core tile-array API, `conventional-3d/tests/tile_array_scene.rs`, docs/sdk-usage.md |

Gate results: see the final hand-back; slow debug suites (appearance_handover*, dataset_descent_gate) were not run.
