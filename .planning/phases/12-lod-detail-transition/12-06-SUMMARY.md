---
phase: 12-lod-detail-transition
plan: 06
subsystem: planetary-app tests (GPU frame series, image check)
tags: [lod, appearance-handover, gpu-series, after-images]
requires: [12-05]
requirements: [VIS-01, VIS-03]
completed: 2026-12-03
---

# Phase 12 Plan 06: GPU series and pose images after the blend

Precondition checked: last line of 12-01-SUMMARY.md is `Wave0 verdict: A1 CONFIRMED | ...`.

## GPU frame series (same script, 20 km to 300 m, 838 frames, 1280x720, post and clouds off, Intel Arc B580, same target lat 29.469 lon -139.441)

Pop score = max |second difference| over flagged frames / p95 over quiet frames.

| series | | L | R | G | B | S |
|---|---|---|---|---|---|---|
| hex | before (12-01) | 30.8 | 160.9 | 26.3 | 53.9 | 2.90 |
| hex | after | 29.97 | 124.73 | 24.37 | 57.13 | 1.89 |
| cube | before (12-01) | 36.3 | 123.9 | 30.5 | 47.0 | 5.35 |
| cube | after | 32.95 | 119.92 | 38.60 | 49.40 | 2.40 |

Flagged frames after: hex 182/838, cube 168/838 (same as before). Raw after: hex L flagged max 2.50e-4 (quiet p95 8.3e-6), S 4.41e-6 (2.33e-6); cube L 4.68e-4 (1.42e-5), S 6.32e-6 (2.64e-6). Per-frame PNGs: `C:/development/gate-target/phase12-review/series-after/` (hex), `series-after-cube/`.

## Threshold decision

Separation rule (before max >= 2 x after max for L or S): L is 1.03x (hex) and 1.10x (cube); S is 1.53x (hex) and 2.23x (cube). Only cube S passes the 2x test and hex S does not, and the S numerators are about 4e-6 to 6e-6 of linear luminance, the same order as the quiet noise (the 12-01 sensitivity limit). Decision: the GPU series is NOT a separating metric on both topologies; no G constant and no assert were added (T-12-17: no threshold chosen to pass). The test stays ignored/diagnostic; only its doc comment was updated. The CPU metric of 12-05 stays the VIS-03 proof.

Numbers for ADR-0031 (plan 07): GPU series above, plus the 12-05 note that the asserted CPU bound uses the parent at its own surface and the "as drawn" gap is open (cube slow 0.1767 deg, hex slow 0.0566 deg).

## After-images (outside git; compared with the 12-01 before-images)

Before: `C:/development/gate-target/phase12-review/before/`; after: `.../after/`. Pose `sahara_3km` (heading 90, pitch -25, sun local), post and clouds off; procedural at `29.469,-139.441`, Earth pack at the pose's own place. All 12 PNGs were opened.

Observations (this is NOT a flight verdict):
- Earth 20 km: hazy sand, faint streaks toward the horizon; before and after look the same.
- Earth 2 km: mottled blurry sand relief; look the same.
- Earth 300 m: crisp dune ripples in the foreground, softer toward the horizon; look the same.
- Procedural 20 km / 2 km / 300 m: smooth haze, then a uniform olive field with no visible relief; look the same. No seam, faceting or new artefact seen in any of them.
- Pixel diff before vs after (settled stills): Earth max 3 to 5 of 255 and mean 0.01 to 0.16, at most 0.02 % of pixels above 2; procedural max 1. This is expected: a settled still has no parent/child handover in flight, so the blend should not change it. The stills therefore say only that the fix introduced no visible still-frame artefact; they do not show whether the pop is gone.

Visual verdict: pending human flight (plan 12-09)

## Deviations from Plan

- No threshold added (see decision above); the plan allows this.
- The after procedural/Earth renders used `ARC_ORBIT_ONLY=sahara_3km` and `ARC_ORBIT_SUFFIX=_proc_<alt>km` / `_earth_<alt>km` to match the before file names.

## Known Stubs

None.

## Self-Check: PASSED
