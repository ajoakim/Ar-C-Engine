---
phase: 12-lod-detail-transition
plan: 02
subsystem: engine-render / engine-render-wgpu (generic API) and planetary-terrain uploader (no-target values)
tags: [lod, geomorph, vertex-layout, shader]
requires: [12-01]
provides: [VertexPosNormalUvMorph.morph_normal, VertexPosNormalUvMorphColor.morph_normal/morph_surface, pack_snorm16_normal, shader blend by draw.params.x]
requirements: [VIS-02, VIS-05]
completed: 2026-12-03
---

# Phase 12 Plan 02: Generic morph normal and surface word

Precondition checked: the last line of 12-01-SUMMARY.md is `Wave0 verdict: A1 CONFIRMED | ...`.

## What changed

- `engine-render/src/backend.rs`: `morph_normal: [i16; 4]` (snorm16, normal at blend 1) appended to both morph vertex structs; `morph_surface: [u8; 4]` (alpha 255 = present) appended to the colour struct. Strides 52 -> 60 (+8 bytes per vertex) and 84 -> 96 (+12 bytes per vertex). Offsets `[0,12,24,32,44,52]` and `[0,12,24,32,44,52,56,60,72,76,80,84,92]`. Encoders write the new fields after the old bytes. New `pack_snorm16_normal` (re-exported from engine-render and engine-sdk). Both layouts got `morph_normal` because the 12-01 verdict names the normal as the dominant pop term and the palette (non-colour) path also shows normals.
- `pipeline.rs`: `Snorm16x4` at location 5 (vs_morph) and 11 (vs_morph_color), `Unorm8x4` at 12; attribute test updated.
- `lit_textured.wgsl`: `vs_morph` and `vs_morph_color` mix the normal toward `morph_normal` by `t = draw.params.x`; `vs_morph_color` mixes `aux.xy` toward `morph_surface.xy` by `t`. Both use branch-free `select` (zero target / alpha 0 = no target); `aux.zw` unchanged.
- `planetary-terrain/src/uploader.rs`: fills `morph_normal: [0;4]` and `morph_surface: [0;4]` (no target), so no image changes.
- New GPU tests in `gpu_lit.rs`: `morph_normal_follows_draw_factor`, `zero_morph_normal_is_no_target`, `morph_surface_present_flag` (the last also checks that alpha 255 does change the image, as the control).

## Edits caused by the stride change (existing tests, no weakening)

- `crates/engine-render/src/backend.rs` unit tests: strides, offsets, encoded lengths (renamed `..stride_52/84` to `..stride_60/96`, `..52_bytes..` to `..60_bytes..`).
- `crates/engine-render/tests/null_backend.rs`: `3 * 52` -> `3 * 60`, comment 156 -> 180.
- Struct literals gained `morph_normal: [0; 4]`: `gpu_lit.rs` (`morph_quad`), `image_diff.rs` (`morph_quad`), `engine-sdk/tests/morph_fog.rs` (`vtx`), `uploader.rs` (both paths).

## Results

See the final report for command results. Goldens: none re-recorded; image_diff, gpu_lit (with --ignored), atmosphere_ring, terrain_relief pass unchanged.

## Deviations from Plan

1. The existing gpu_lit tests are `#[ignore]` (no ARC_REQUIRE_ADAPTER hook in that file), so the three new tests follow the same convention and run with `--include-ignored`; the plan's verify command without `--ignored` runs none of them. I ran them with `--include-ignored`.
2. `pack_snorm16_normal` returns `[0,0,0,0]` for a zero input naturally; the test helper maps an all-zero target to `[0;4]` explicitly.

## Known Stubs

The planetary side sends no target values by design (plan 05 supplies them).

## Self-Check: PASSED
