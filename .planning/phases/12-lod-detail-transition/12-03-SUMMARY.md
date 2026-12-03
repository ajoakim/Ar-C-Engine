---
phase: 12-lod-detail-transition
plan: 03
subsystem: planetary-core payload, planetary-terrain source
tags: [lod, payload, v8, v9]
requires: [12-02]
provides: [MorphVertex.normal, VertexColour.morph_rough, encode_cell_payload_v8, payload V8/V9]
requirements: [VIS-01, VIS-04]
completed: 2026-12-03
---

# Phase 12 Plan 03: Payload V8/V9 carrying appearance morph targets

Precondition checked: last line of 12-01-SUMMARY.md is `Wave0 verdict: A1 CONFIRMED | ...`.

## What changed

- `MorphVertex.normal: [f32;3]` and `VertexColour.morph_rough: u8`, identity values (own normal, `rough`). `MorphTargets::to_vertices(origin, own_vertices)` takes the mesh vertices to fill the identity normals (smaller change than a new `MorphTargets` field); the hex and cube builders pass them.
- Payload V8 = v4 + morph normal (3 x f32): 64 B per vertex. V9 = v7 + morph normal + morph_rough byte: 82 B per vertex (+12 and +13 over the legacy vertex). `encode_cell_payload_v8` writes V8/V9; `encode_cell_payload` still writes the exact v4/v7 bytes. Decoder accepts v4..v9, exact length, finiteness, class and padding checks kept, new `PayloadError::BadNormal` for a non-unit (|len-1| > 1e-3) morph normal; legacy versions decode to identity targets. Field layout (plain per-vertex normal and byte) fits plan 04's interpolated-parent-mesh targets.
- `source.rs produce` writes V8/V9; estimates: V8 size, colour adds V9 - V8 = 18 B per vertex.
- New `tests/cell_payload_v8.rs`: V8 and V9 round trips with non-identity targets, legacy identity decode, truncation/extra byte/NaN/short/zero normal/version 10 rejection.

## Edits to existing tests (each caused by the new fields or sizes)

- `planetary-core/tests/hex_topology.rs`: lossless round trip uses `encode_cell_payload_v8`.
- `planetary-core/tests/shore_field.rs`: `morph_rough: 17` in the literal.
- `planetary-core/tests/morph.rs` (not in the plan's list): two `to_vertices` calls pass `&m.vertices` (signature).
- `planetary-terrain/tests/terrain_stream.rs`: `estimate_matches_real_payload` now `CELL_VERTEX_BYTES_V8 == 64`, formula with 64, v8 encoder; upload test encodes with v8.

No golden constant or golden test file changed.

## Results

fmt, clippy -D warnings (core, terrain, dataset, app, all targets), tests of planetary-core, planetary-terrain, planetary-dataset and planetary-app (descent, streaming_lag, app_headless) all pass.

## Deviations

None beyond the `morph.rs` test signature edit above. No byte-budget assertion needed changing.

## Self-Check: PASSED
