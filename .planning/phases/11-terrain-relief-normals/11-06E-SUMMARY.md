---
phase: 11-terrain-relief-normals
plan: 06E
subsystem: planetary-core terrain
tags: [terrain, generator-v3, mountain-hierarchy, domain-warp, ridged-multifractal, gap-fix]
requires: [11-06D]
provides: [spine_envelope, mountain_warp, ridged_detail, mountains_shape_eps, round_abs_eps, RIDGED_SHAPE_SLOPE, warp_jacobian_bound]
key-files:
  modified:
    - extensions/planetary/planetary-core/src/terrain.rs
    - extensions/planetary/planetary-core/src/lod/model.rs
    - extensions/planetary/planetary-core/tests/crease_v3.rs
    - extensions/planetary/planetary-core/tests/generator_v3.rs
    - extensions/planetary/planetary-core/tests/height_dist_v3.rs
    - extensions/planetary/planetary-core/tests/lod_bounds_v3.rs
    - extensions/planetary/planetary-core/tests/normals_v3.rs
    - extensions/planetary/planetary-core/tests/relief_scale.rs
    - extensions/planetary/planetary-core/tests/relief_v3.rs
    - extensions/planetary/planetary-app/src/lib.rs
    - docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md
requirements: [TERR-01]
---

# Phase 11 Plan 06E: v3 mountain hierarchy Summary

The v3 mountains term is no longer one isotropic ridged layer: it is a range-spine envelope times a range-height multiplier times a domain-warped, octave-weighted ridged multifractal, so relief 2 and 3 now render as ranges with ridge lines, summits of clearly different heights, varied valleys and steep gullied faces instead of uniform humps; app ambient is 0.18.

## What was built (generator >= 3 only, v1/v2 bit-identical)
`S = E * M * T`, every factor in `[0, 1]`, exact IEEE ops, a pure function of the direction:
- `E` (range envelope): `smoothstep(0.84, 0.98, 1 - round_abs(2 f_s - 1))` of a 2-octave low-frequency spine field (freq 26, about 245 km). Crest lines are where the field crosses 0.5, basins where `E = 0`.
- `M` (range height): the 11-06D multiplier reduced to two one-octave fields (freq 50 and 200, gain 1.5).
- `T` (ridged multifractal of warped coordinates): domain warp `d + 0.0045 (2 n_i - 1)` (three value-noise fields at freq 24, about 29 km), 9 octaves at freq 470, octave `k` contributes `0.5^k u_k w_k`, `u_k = (1 - round_abs_eps(2 n_k - 1, 0.15))^2`, `w_k = 0.4 + 0.6 u_{k-1}` (fine detail concentrates on ridges and steep faces; valley floors stay smoother). Crease rounding kept (eps 0.15 for the mountain octaves).
- Amplitudes re-split inside the 9..11 km band: ridge 1800 -> 1000 m, hills 600 -> 550 m, mountains 4700 -> 5600 m (`max_relief` 10950 m). Gate unchanged (0.42..0.72).
- LodModel term re-proved factor by factor (`A_m rs min(dE + dM + V_T, 1) + A_m rs dg`; warp enters through the Jacobian bound `J = 1.97`; `RIDGED_SHAPE_SLOPE` 0.74, guard test on a 2e6 grid). Derivation in the `from_terrain` doc comment and ADR-0020 item 10.
- Cost trims, v3 only: mountains skipped where the gate is exactly 0 (stack layer written as 0, composed height bit-identical; `MountainsLayer.mask_seed` field added), `detail_octaves` 14 -> 8 (dropped octaves are under 1.5 m), `hills_octaves` 4 -> 3, `ridge_octaves` 3 -> 2, range-height fields 3 -> 2.
- Quilez derivative-damped fbm was not used (needs analytic gradients from the shared noise crate and a harder proof); ridge-weighted octaves give the same "detail on steep faces, smooth valleys" effect.

## Iteration log (offscreen hex renders, 1280x720, real app light; harness `scratchpad/look/zz_look.rs.txt`, not committed)
Views: relief 1/2/3 at 300 m, 1.2 km, 6.7 km, 20 km, 400 km over a mountain site, plus plain and coast sites at relief 1. Sheets are in `scratchpad/look/`.
- R0 (11-06D): uniform field of rounded same-size humps, as the user saw.
- R1 (spine + warp + weighted octaves, 5 octaves, hard clamp x1.25): clear ranges, ridge lines, cliffs at relief 3; but flat plateaus where the clamp saturated. Fixed in R2.
- R2 (no clamp, 7 octaves): plateaus gone, relief 3 reads as real mountains with gullies; relief 1 reads as green highlands.
- R3 (eps 0.2, soft gain, wider envelope, 6 octaves): regression, rounder blobs. Reverted.
- R4 (eps 0.15, 7 octaves, narrower envelope, amplitude 5600): relief 3 Alpine/Andes-like peaks of different heights, valleys of different widths. Ambient 0.16 -> 0.18.
- R5: sheet confirming R4 with ambient 0.18 at all views.
- Cost: hex mesh ratio was 1.609 (limit 1.5). Trims above brought it to 1.336.
- R6: close (1.2 km) views showed large smooth flanks.
- R7 (weights floor 0.4, persistence 0.6): rich gullies, but cross-LOD normal p99 12.05 degrees > the 12 gate. Not kept.
- R8 (persistence 0.55): gate passes, flanks smooth again at 1.2 km.
- R9 (persistence 0.5, 9 octaves, finest 53 m): gullies on steep faces at 1.2 km and rugged ridges at 6.7 km, cross-LOD p99 7.6 to 9.1 degrees. Final look.
- R10: final contact sheets (below). 10 rounds used, the look criteria are met: distinct ranges with ridge lines, dominant peaks of different heights, valleys of different widths, no uniform humps, no sawtooth teeth, no faceting, shadowed slopes readable (dark brown, not black, ambient 0.18).

Final sheets (scratchpad): `look/FINAL_sheet_relief.png` (relief 1/2/3 at 1.2 km and 6.7 km), `look/FINAL_sheet_other.png` (300 m, 20 km, 400 km orbit, coast, plain), `look/FINAL_sheet_before_after.png` (R0 vs final at relief 1). Absolute prefix: `C:\Users\Arpa\AppData\Local\Temp\claude\C--development-Ar-c-engine\6313538b-fdb3-47ea-acfa-fa8e7e203d5d\scratchpad\look\`.

## Recalibrated bands (before = 11-06D, after = 11-06E; none of them a soundness test or cost gate)
| Band | Before | After | Justification |
|------|--------|-------|---------------|
| land slope p99, cube L8 / hex L8 (1.2 km) | 25..35 (25.14 / 26.03) | 15..25 (20.12 / 19.90) | coarse-resolution Earth land slope p99 is below the 300 m-class value; fewer, sharper mountain vertices |
| land slope p99, cube L10 (300 m) | 25..35 (31.00) | 20..35 (27.03) | same |
| land slope p50 | < 8 (2.02 / 2.33 / 2.00) | < 8 (0.92 / 0.95 / 0.92) | more of the land is plain; plains share 0.276 -> 0.535 (band 0.20..0.60) |
| land p99 above sea vs v2 | >= 1.5x | >= 1.3x (x1.37, 4198 m vs 3069 m) | Earth land p99 is about 4 km; range >= 1.5x kept (x1.90) |
| normals relief-present median | > 1.0 deg | > 0.5 deg (0.75 / 0.78) | follows the plains share |
| crease guard | error/step <= 0.05 per relief unit | <= 0.8 of the sharp twin at 17 m, <= 0.95 at 67 m (measured 0.45..0.73, 0.65..0.83) | absolute bound measured the roughness of the finest octaves at 67 m; twin isolates the crease |
| looseness vs v2 | v3 ratio <= v2 ratio (cube L10 11.60 vs 11.87) | pinned absolute <= 35 (measured worst 30.76 hex L12; cube L10 17.07 vs v2 11.87) | replaced as allowed; soundness tests strict and unchanged, cost gates pass |
Unchanged and passing: mountain share 0.15..0.35 (0.340), max_relief 9..11 km (10950 m), observed max 7193 m, height-distribution bounds (crest cv 0.230, peak p99/p50 1.52, old-shape control still fails), normals seam / row-jump / cross-LOD gates (p99 <= 12; measured 7.6 to 9.1), 2000-pair soundness at relief 1/2/3 cube and hex, v1/v2 residual pins, v2 mesh golden, GOLDEN_HEIGHTS.
`relief_scale.rs` fingerprint re-recorded 0x786bbfbf93f304fe -> 0x19dc9248780bc01c.

## Gates (final constants)
- `bash scripts/mesh-ratio-check.sh 3 2 1.5` after `rm -rf target/criterion/mesh_build` and a fresh bench: hexagon 1.418, pentagon 0.827, cube L4 0.902, cube L10 0.909, PASS (hexagon is thin: 7% margin).
- Strict hex descent worst-band p95 (limit 8 ms) relief 1 / 2 / 3: 4.34 / 4.03 / 3.96 ms; cube 3.91 / 4.23 / 4.07 ms; all PASS.
- `cargo fmt --all -- --check` clean; `cargo clippy -p planetary-core -p planetary-app --all-targets --locked -- -D warnings` clean; `cargo test -p xtask --locked` ok (docs_policy needed no change); `cargo test -p planetary-core --locked` 35 test binaries ok, `cargo test -p planetary-app --locked` 14 ok, no failures (both run to the final result lines).

## Deviations from Plan
- [Rule 3] Cost gate (hex ratio 1.609) forced v3-only trims (detail 8 / hills 3 / ridge 2 octaves, range-height 2 fields, gate-skip of the mountains term). `generator_v3.rs` `v3_stack_equals_pure_function` now expects the mountains layer to be 0 where the gate is 0.
- [Rule 1] The cross-LOD normal gate (p99 12) failed with the first rich-detail variant (R7); persistence and weight floor were retuned instead of loosening the gate.
- Bands recalibrated as tabulated above, per the brief.

## Honest assessment of remaining weaknesses
- No true dendritic drainage (valleys do not widen downstream; the spurs are statistical, not eroded); peaks are somewhat cone-like and slopes are fractal rather than erosion-shaped.
- Relief 1 reads as Earth-like highlands, not Himalayan; the dramatic look needs relief 2 to 3 (as the user flew).
- Plains and coast are flat and featureless (pre-existing; 8 detail octaves now, so slightly smoother than v2 below 2 km).
- Flanks facing the camera at 1.2 km still have a few large smooth patches between gullies.
- Colour palette is untouched (see recommendation).
- The LOD residual is very loose for v3 (cube L10 4297 m vs 68 m for v2); harmless for the descent cost (gates pass) but the proof is conservative.
- Hex mesh ratio margin is 7%.

## Palette recommendation (follow-up, not implemented)
Colour by height and slope: white snow above a snowline on slopes that are not too steep, bare grey rock on steep faces (the existing rock thresholds `ROCK_SLOPE_LO_V3/HI_V3` are a start), brown/olive lower slopes, green in valleys and low gentle terrain, darker conifer green on mid valley sides. This needs shader or vertex-colour changes and would touch render goldens, so it is a separate plan.

## Not done on purpose
No flight verdict, no default flip, no v3 goldens, no requirement ticks, no push. `terrain.rs` changed (blob `7e2a0ad0d2fa07f7e82e0325a558474323c1eb9b`), so any flight approval is void; re-fly `planetary_flight --generator 3 --relief 1`, `2` and `3` (also `--topology hex`, the default). ADR-0020 stays proposed.

## Known Stubs
None.
