# ADR-0031: Appearance morph (normal and surface attributes follow the geomorph factor)

- Status: proposed (accepted only after the human flight verdict, plan 12-09)
- Date: 2026-12-03
- Requirement/Phase: VIS-01..VIS-06 / Phase 12
- Extends ADR-0014

## Context

ADR-0014 morphs position and uv with one per-draw factor `m`, but leaves the shading normal (and, on the colour layout, roughness and slope) unmorphed: a child cell shows its own normal from its first frame while its position is still on the parent surface. Phase 12 measured that step before changing anything (12-01, procedural v3 descent and the dataset colour path; T = sqrt(B * R) per term, B the v1.0 step, R the residual of the shipped construction):

| term | baseline B (max / p99) | residual R | T |
|---|---|---|---|
| normal, hex, v3 | 0.9552 / 0.0701 deg | 0.014957 deg | 0.1195 deg |
| normal, cube, v3 | 1.6515 / 0.0435 deg | 0.002009 deg | 0.0576 deg |
| normal, Earth pack (colour path) | 17.9034 / 2.6874 deg | 0.001463 deg | 0.164 deg |
| rough, Earth pack | 255 / 107 byte | point-sampled target 255 / 41 (not separable) | none |
| slope, Earth pack | 71.0 / 9.0 byte | derived from morph normal 33.5 / 2.0 (not separable) | none |
| colour, Earth pack | 159.5 / 30.0 byte | already morphs (`morph_land`) | - |

The normal is the dominant, separable term (Wave0 verdict A1 CONFIRMED). On procedural v3 the pop is real but rare and small (about 0.01 % of vertices above 0.5 deg, p99 below 0.1 deg); on the dataset path it is large (p99 2.7 deg, max 17.9 deg). Source: 12-01 SUMMARY.

## Decision

1. Both morph vertex layouts carry `morph_normal` (snorm16 x4, the normal at blend 1) and the colour layout also `morph_surface` (u8 x4: rough, slope, unused, present flag). The shader blends `normalize(mix(normal, morph_normal, m))` and the surface word with the same per-draw factor `m` as position and uv (no separate appearance factor). `engine-render` knows a second normal, a second surface word and a per-draw factor; nothing about terrain.
2. The targets are the INTERPOLATED parent mesh value at the child vertex, with exactly the weights of the position target, built in the worker's `build_mesh` (12-04): the parent's drawn normal (border-face-independent on the border, stencil in the interior), the parent roughness byte, and the parent slope byte (12-05). A point-sampled parent-level target was measured and rejected (rough max 255 stays 255). A vertex without a target, and every legacy payload, gets identity (own value).
3. Payload V8 (uncoloured, 64 B per vertex) and V9 (coloured, 83 B per vertex) carry the targets with strict decoding; v4..v7 still decode as identity. The slope target is its own byte in V9 because the slope of an interpolated normal differs from the interpolation of slopes (max 33.5 vs 1.0 byte).
4. The CPU metric (VIS-03) is the acceptance proof: blended step against the parent as drawn at its own surface, bounded by the calibrated T for the normal and by 2 bytes for rough and slope.

## Alternatives Considered

- Cross-fade or dither of two meshes (parent and child both drawn): doubles the overdraw and draw count in exactly the frames that are tightest, needs both resident, and still pops at its end if the target differs; rejected.
- Second pass (re-shade from the parent in a separate pass): extra pass and attachment for a per-vertex quantity that already has a factor; rejected.
- Separate appearance factor: a second per-draw value and its own state machine for no measured benefit, and it would let appearance and position disagree; rejected, the same `m` keeps them locked.
- Per-level fade: a time-based fade needs per-cell state and still steps at the end; rejected.
- Point-sampled parent-level rough/slope target, slope derived from the morph normal: measured not separable (12-01, 12-04); replaced by interpolated per-vertex bytes.

## Consequences

Cost (bytes). Vertex: palette layout 52 to 60 B (+8), colour layout 84 to 96 B (+12) on the GPU (12-02). Payload: V8 64 B per vertex (+12 over v4), V9 83 B per vertex (12-03, 12-05). No new draw, pass, or main-thread work: targets are computed in the worker.

Cost (time), re-measured on the final tree (12-07 SUMMARY):
- Mesh build, generator 3 over 2 (`scripts/mesh-ratio-check.sh 3 2 1.5`, limit 1.5): hex hexagon 0.888, hex pentagon 0.872, cube L4 1.110, cube L10 1.120: MESH RATIO PASS (Phase 11: 0.87 to 1.11). Absolute gen3: 4.45 ms (hexagon l8 n16), 3.52 ms (pentagon), 2.11 ms (cube L4 n32), 2.20 ms (cube L10 n32).
- Strict descent bench, hex, generator 3, 600 frames, budget 8 ms: RESULT: PASS, p95 per band 0.59 / 0.99 / 3.69 / 4.68 / 4.08 / 4.05 ms (>1000 km .. <100 m), no stall over 100 ms, pending 0 in every band. Generator 2 back to back: p95 0.63 / 0.98 / 2.21 / 4.02 / 4.29 / 4.20 ms. Phase 11 hex descent p95 was <= 4.19 ms; the worst band is now 4.68 ms, still far inside 8 ms. Rendering still never blocks on generation.

Measured effect (12-04, 12-05), Earth pack, 512 parent/child pairs, 142573 vertices, max / p99:

| term | before (v1.0) | after | bound |
|---|---|---|---|
| normal (deg) | 17.9034 / 2.6874 | 0.002564 / 0.001245 | T = 0.164 |
| rough (byte) | 255 / 107 | 0.528 / 0.500 | <= 2 |
| slope (byte) | 71.0 / 9.0 | 1.0 / 0.500 | <= 2 |

Procedural v3 normal, parent at its own surface (asserted): hex 0.9552 to 0.014957 deg (T 0.1195), cube 1.6515 to 0.002133 deg (T 0.0576).

GPU frame series (12-06; 838 frames, 20 km to 300 m, Intel Arc B580): NOT a separating metric. Pop score S before/after: hex 2.90 / 1.89, cube 5.35 / 2.40; L: 30.8 / 29.97 hex, 36.3 / 32.95 cube. Only cube S passes a 2x separation and the numerators (4e-6 to 6e-6 linear luminance) are the order of the quiet noise, so no GPU threshold was set; the CPU metric stays the proof. Before/after stills (settled) differ by at most 3 to 5 of 255 and show no new artefact; they cannot show a handover.

Open limits:
- Multi-level (coarse-fallback) arrivals are counted, not hidden or blended to the ancestor beyond the drawn-ancestor measurement: fast runs hex 102 (max 0.0772 deg), cube 256 (max 0.0048 deg); slow hex 5, cube 24.
- The asserted CPU bound uses the parent at its own surface. The as-drawn gap while the parent is itself still morphing (`m_parent > 0` in about 40 % of refine events) is open: cube 0.1767 deg and hex 0.0566 deg on the slow approach, the same kind of bounded gap the position morph has.
- Snorm16 normal quantisation and 8-bit surface bytes bound the residual (above).
- Older v3 streaming tests are still pinned to demo_v2 where they were written; the v3 coverage lives in the Phase 12 tests.
- The visual pop verdict is pending the human flight (plan 12-09). This ADR stays proposed until then.

## Evidence

12-01 (Wave 0 baseline, T calibration), 12-04 and 12-05 (before/after CPU metric, bytes), 12-06 (GPU series, stills), 12-07 (final-tree mesh ratio and strict descent bench, `cargo bench -p planetary-core --bench mesh --locked`, `planetary_flight --bench-descent --frames 600 --generator 3 --budget-ms 8 --strict`). All numbers are from those SUMMARY files and logs of this phase.
