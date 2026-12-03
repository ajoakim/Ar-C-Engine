---
phase: 12-lod-detail-transition
plan: 07
subsystem: cost gate and ADR
tags: [lod, adr, bench, cost]
requires: [12-06]
provides: [final-tree cost numbers, ADR-0031 (proposed)]
requirements: [VIS-04, VIS-06]
completed: 2026-12-03
---

# Phase 12 Plan 07: Cost re-check and ADR-0031

Precondition checked: last line of 12-01-SUMMARY.md is `Wave0 verdict: A1 CONFIRMED | ...`. No source changed; measurement and docs only.

## Cost on the final tree (CARGO_TARGET_DIR=C:/development/gate-target, fresh `mesh_build` criterion dir)

`cargo bench -p planetary-core --bench mesh --locked` then `scripts/mesh-ratio-check.sh 3 2 1.5`: **MESH RATIO PASS**

| case | gen1 ms | gen2 ms | gen3 ms | ratio gen3/gen2 (limit 1.5) |
|---|---|---|---|---|
| hex hexagon l8 n16 | 3.355 | 5.008 | 4.451 | 0.888 |
| hex pentagon l8 n16 | 2.551 | 4.033 | 3.517 | 0.872 |
| cube L4 n32 | 1.571 | 1.903 | 2.113 | 1.110 |
| cube L10 n32 | 1.587 | 1.961 | 2.200 | 1.120 |

Phase 11: 0.87 to 1.11. Unchanged.

Strict descent, hex, 600 frames, budget 8 ms, p95 ms per band (>1000 km / 100-1000 km / 10-100 km / 1-10 km / 100 m-1 km / <100 m):

| generator | p95 per band | worst | stalls | result |
|---|---|---|---|---|
| 3 `--strict` | 0.59 / 0.99 / 3.69 / 4.68 / 4.08 / 4.05 | 4.68 | 0 | RESULT: PASS, exit 0 |
| 2 (comparison) | 0.63 / 0.98 / 2.21 / 4.02 / 4.29 / 4.20 | 4.29 | 0 | RESULT: PASS |

Phase 11 hex descent p95 <= 4.19 ms; now worst band 4.68 ms (1-10 km), within the 8 ms budget (pending 0 in every band). v3 is 0.4 ms above the Phase 11 figure in that band; v2 in the same run set is 4.29 ms.

## Docs

ADR-0031 written (Status proposed, Extends ADR-0014) with the 12-01 pop terms and T, the technique, +8/+12 B GPU and V8 64 B / V9 83 B payload cost, bench numbers above, before/after CPU numbers (12-04/12-05), GPU series (not separating, 12-06), rejected options and open limits. ADR-0014 decision 6 and Known limits point to it; README row and WS-05 sentence added; ROADMAP 12-07 ticked.

## Deviations from Plan

None. The ADR also states that the visual pop verdict is pending human flight (12-09).

## Known Stubs

None.

## Self-Check: PASSED
