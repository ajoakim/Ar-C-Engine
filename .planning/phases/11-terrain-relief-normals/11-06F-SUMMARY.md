---
phase: 11-terrain-relief-normals
plan: 06F
subsystem: planetary-core terrain
tags: [terrain, generator-v3, belt-envelope, voronoi, plate-boundary, gap-fix]
requires: [11-06E]
provides: [spine_envelope (belt field), belt_lipschitz, belt_jacobian_bound, BELT_* constants]
key-files:
  created:
    - extensions/planetary/planetary-core/tests/belts_v3.rs
  modified:
    - extensions/planetary/planetary-core/src/terrain.rs
    - extensions/planetary/planetary-core/src/lod/model.rs
    - extensions/planetary/planetary-core/tests/crease_v3.rs
    - extensions/planetary/planetary-core/tests/height_dist_v3.rs
    - extensions/planetary/planetary-core/tests/normals_v3.rs
    - extensions/planetary/planetary-core/tests/relief_scale.rs
    - extensions/planetary/planetary-core/tests/relief_v3.rs
    - extensions/planetary/planetary-core/tests/surface_v3.rs
    - docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md
requirements: [TERR-01]
---

# Phase 11 Plan 06F: v3 belt envelope Summary

The v3 range envelope is no longer a level-set band of isotropic noise but a plate-boundary belt field (jittered cellular points, belts along the cell borders, asymmetric sharp-front profile, gaps, taper at junctions), so at 400 to 3000 km altitude the ranges read as elongated curved belts with plains between them instead of blobs, worms and soft halos.

## What was built (generator >= 3 only, v1/v2 bit-identical)
Only the envelope `E` of `S = E * M * T` changed (11-06E: domain warp, ridged multifractal, round_abs crease, range height `M`, `relief_scale`, amplitudes all kept).
- `E = ps * omega * P * along`, every factor in `[0, 1]`, exact ops, pure function of the direction. Cell points: 4 per unit direction (about 1600 km), jitter confined to `[0.28, 0.72)` of the cell, domain-warped (frequency 4, up to 510 km) so the bisector arcs curve. `x = (F2 - F1) / 2` signed (positive on the larger-hash side). Profile: sharp front (55 km), crest zone, gentle back with spur-modulated width; `ps` = per-border strength (a quarter of the borders carry no belt); `omega` tapers belts to nothing at cell vertices; `along` mild peaks and saddles.
- LodModel `dE` re-proved (`from_terrain` documentation, ADR-0020 item 11): coordinate Jacobian, 1-Lipschitz `F_i`, per-factor slopes, continuity at pair swaps (`F1 <-> F2` flips the sign of `x`, `F2 <-> F3` at `omega = 0`), `F1`/`F2` exact in the 3 x 3 x 3 block, `F3` clamped at 1.28 (advisor-found hole: a third point outside the block made `F3` discontinuous at cell faces; the clamp makes it exact and continuous).
- Cost: one-round lattice hash instead of the four-finaliser `hash3` for the belt lattice, the vector warp (one hash per corner for all three components, also used by the 11-06E mountain warp) and the mountains noises; per-axis bound that skips cells which cannot be among the three nearest; early return where the profile is exactly 0. First implementation failed the gate (hexagon 1.58 / pentagon 1.64).
- Retune: range-height centre 0.55 -> 0.75, mask gate 0.42..0.72 -> 0.30..0.60 (the narrow gate clipped belts into continent-shaped blobs).

## Render iterations (offscreen software adapter, 1280x720, hex)
Field scans of `E` on equirect and orthographic maps first (seconds per iteration), then GPU renders. Rounds (orbit looks are the criterion):
1. Voronoi belts, FB 3, ps .35/.65, taper .07: first elongated belts; clipped by the mask gate (belts only visible on the gate islands). Gate widened.
2. FB 4..5 / back .12..0.3 / taper .1..0.2 sweeps: taper 0.2 gave isolated ovals, taper .07 pinwheels at vertices, fat back lobes (0.26) gave leaf-shaped blobs again at 1100 km, ps .1/.35 gave a cracked-mud network. Settled on FB 4, ps .25/.5, back .25, crest .07, taper .22.
3. Cost gate failure; lattice hash + vector warp; re-check; relief/crease/plains bands recalibrated.
4. Final renders (relief 1/2/3; 3000, 1100, 400, 200, 100, 20, 6.7, 1.2 km and 300 m; mountain, plain, coast; 4 orbit sites) and `replay_dump` of `flight.path` (106 frames). Every PNG of the final batch was read.
Sheets (absolute): `C:\Users\Arpa\AppData\Local\Temp\claude\C--development-Ar-c-engine\6313538b-fdb3-47ea-acfa-fa8e7e203d5d\scratchpad\f\FINAL_sheet_orbit.png` (3000 / 1100 / 400 km, relief 1/2/3, 4 sites), `...\FINAL_sheet_regional.png` (200, 100, 20, 6.7 km), `...\FINAL_sheet_local.png` (1.2 km, 300 m, plain, coast, 20 km relief 1 and 3), `...\FINAL_sheet_replay.png` (flight.path frames). Raw PNGs in `...\scratchpad\f\H\` and `...\scratchpad\f\replay\`; harness texts `zz_look.rs.txt`, `zz_belt_scan.rs.txt` in the same folder (not committed).
Verdict: blobs, worms and halos are gone at orbit; ranges are curved belts with a sharp front on one side, gaps and plains. Honest remaining weaknesses below.

## Recalibrated bands (before = 11-06E, after = 11-06F; no soundness test and no cost gate loosened)
| Band | Before | After | Justification |
|------|--------|-------|---------------|
| mountain share of land | gate only `g > 0.5`: 0.15..0.35 (0.340) | belt `E > 0.3` and `g > 0.5`: 0.06..0.25 (0.13) | the belt, not the gate, places ranges; gate-only share is now 0.69 |
| plains share (slope < 1 deg) | 0.20..0.60 (0.535) | 0.20..0.78 (0.71; 0.64 to 0.72 over layouts tried) | sparse belts with plains between; Earth land mostly low-slope |
| land skew | 0.3..1.5 | 0.3..2.0 (1.5) | longer tail from plains; Earth hypsometry right-skewed |
| normals relief-present median | > 0.5 deg | > 0.4 deg (0.55 to 0.61) | follows the plains share |
| rock-ramp partial share | >= 0.05 | >= 0.03 (0.04 to 0.06) | steep land is a sparse set of belts |
| relief-scale range growth at scale 2 | >= 1.7x | >= 1.65x (1.70) | relief-1 range grew |
Kept and passing unchanged: land p99 above sea 1.3x v2 (x1.34), range 1.5x v2 (x1.71), max_relief 10950 m (9..11 km), land slope p99 bands, crease ratios (test sites now selected on belts, `E > 0.3`), crest mean 0.5..0.85, looseness pin 35 (hex L12 34.63), cross-LOD normal gate, 2000-pair soundness at relief 1/2/3 on cube and hex, v1/v2 residual pins, v2 mesh golden, GOLDEN_HEIGHTS.
`relief_scale.rs` fingerprint re-recorded 0x19dc9248780bc01c -> 0x148b15261af46e9b (relief 1 output changed by design).

## Gates (final code, terrain.rs blob 4c0c6aff9335d501b53e2ed2c08a0683b9b47ae7)
- `cargo fmt --all -- --check` clean; `cargo clippy -p planetary-core -p planetary-app --all-targets --locked -- -D warnings` clean.
- `cargo test -p planetary-core --locked` 36 test binaries ok (35 + new `belts_v3`), `cargo test -p planetary-app --locked` 16 ok, `cargo test -p xtask --locked` ok.
- `bash scripts/mesh-ratio-check.sh 3 2 1.5` after `rm -rf target/criterion/mesh_build` and a fresh bench: hexagon 1.234, pentagon 1.295, cube L4 0.969, cube L10 0.907 PASS (an earlier run with another build running concurrently read 1.44 / 1.51 on inflated timings and was repeated on a quiet machine; the first implementation measured 1.58 / 1.64 and was fixed, not loosened).
- Strict descent (`--bench-descent --generator 3 --budget-ms 8 --strict`) worst-band p95 relief 1 / 2 / 3: hex 4.16 / 4.04 / 3.82 ms, cube 3.72 / 4.07 / 4.18 ms, all PASS.
- `belts_v3`: envelope zero on 60 percent of the sphere, above 0.5 on 12 percent, above 0.95 on 2.5 percent, median longest/shortest run ratio from belt points at least 3, worst `dE` / proved bound 0.16.

## Deviations from Plan
- [Rule 1] Advisor-found soundness hole: `F3` was claimed to be inside the 3 x 3 x 3 block; it is not guaranteed, so a belt could jump at a cell face. Clamped at 1.28 (exact and continuous), proof and code comments updated.
- [Rule 3] Cost gate failed with the first belt implementation; cheaper hash, bound-skipped cell search, early returns, vector warp. Mask gate widened 0.42..0.72 -> 0.30..0.60 and range-height centre 0.55 -> 0.75 as render/band retunes.
- Bands recalibrated as tabulated; `crease_v3` site selection changed to belt sites (the intent of the test is "mountains term active").

## Honest remaining weaknesses
- At 1000 to 3000 km the cell-border structure still shows: belts end at junctions and sometimes radiate from one vertex (3 to 4 arms), some are lens or wedge shaped (the back lobe is cut by the plane where the second and third points swap), and straight-ish segments between kinks read as a lattice rather than a continuous orogen.
- Belt width reaches about 500 km at the widest spur lobe (brief: 50 to 300 km); the interior of a belt is uniformly rough (no dominant crest line with tributary spurs, spurs are statistical lobes only).
- The harness mountain site sits on a belt flank at relief 1 and 2, so the 1.2 km and 300 m views read as rolling green hills; steep faces need relief 3 or a crest site.
- Plains and coast remain flat and featureless (pre-existing); plains share 0.71.
- Results depend on the world-seed layout (plains share 0.64 to 0.72 across layouts tried; hex L12 looseness 34.63 against the 35 pin leaves little margin).
- The LOD residual stays very loose for v3 (proof is conservative).

## Not done on purpose
No flight verdict, no default flip, no v3 goldens, no requirement ticks, no push. `terrain.rs` changed, so any flight approval is void; re-fly `planetary_flight --generator 3 --relief 1`, `2`, `3`. ADR-0020 stays proposed. `free_flight.rs` untouched.

## Known Stubs
None.
