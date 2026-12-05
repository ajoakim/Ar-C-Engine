---
phase: 19-generated-planet-selection-and-rocky-airless
plan: 04
requirements-completed: [ARCH-04, ARCH-01]
---
# 19-04 Summary: review routine and the render-and-look pass

- `planetary-app/tests/generated_review.rs`: ignored test `generated_review` (env `ARC_GEN_SEED`, `ARC_GEN_ARCHETYPE`, `ARC_GEN_DIR`, `ARC_GEN_SIZE`, `ARC_GEN_SOFTWARE`, plus `ARC_GEN_ONLY`, `ARC_GEN_ALT_M`, `ARC_GEN_CRATER_SCALE`, `ARC_GEN_NOMORPH`, `ARC_GEN_CONTROL` for debugging). Four poses per run through `AppSettings::set_generated`; sanity asserts (not black, orbit corners black).
- `docs/planet-review-routine.md`: command, variables, poses, rocky-airless checklist; reused by Phases 20 and 21.
- Final PNGs (seeds 1, 2, 3; orbit, limb, near_surface, terminator each, all opened with the Read tool): `C:/development/gate-target/review19/rocky-airless_{1,2,3}_{orbit,limb,near_surface,terminator}.png` (12 files). `planetary_flight --planet-seed 1 --archetype rocky-airless --headless 30` exits 0.

## What the executor saw and fixed

| First render | Cause | Fix |
|--------------|-------|-----|
| Orbit showed one tiny hexagon; limb, near surface and terminator were pure star field | `sea_level` of -1e9 broke the LOD height range and the normalised height (`max_relief - sea_level`) | `rocky_airless` floors the range just below the lowest height (procedural bound plus crater depth) |
| After that: planet covered by hex-shaped tone patches of different brightness at every distance | Morph targets re-derive the palette attribute with the generator-v3 climate inverse, which does not match the airless column | Linear airless column in `uv_v2` with its inverse in `v1_uv` (mesh.rs) |
| Near surface at 2 km: no craters smaller than 16 km, flat terrain | Crater LOD error was not in the residual (refinement stopped) and smallest bin too large for a 5000 km planet | Crater term in the LOD residual (`craters::residual_bound_m`), fourth tiny bin (3 to 8 km on a 5000 km world) |
| Limb pose showed only sky | Pitch -10 is above the horizon at 0.15 radius altitude; sun behind the limb | Pitch -32, sun high behind the camera |
| Seed 3 near surface: camera inside a crater rim, only skirts visible | Altitude was measured from the nominal radius | Pose altitudes are above the terrain under the camera |
| Hard terraces at palette row boundaries (nearest row lookup) | Albedo variation carried by rows | Variation carried by a continuous column shift from the seeded mask; rows only a gentle tint |

Final look: grey Moon-like surface with soft albedo variation and bowl-and-rim craters of mixed sizes, black starry sky, no haze, clouds or blue limb, sharp terminator with a black night side, clean limb.

## Known limitation (not fixed)
- Seed 2 near surface shows a straight, slightly darker wedge on the flank of a very large crater (a cell-edge normal step between LOD levels on a steep wall). It is geometry (persists with geomorph off), minor, and not at the limb. Craters of the large bin are deep (depth/radius 0.08 as planned) and could be flattened in a later pass.
- Quick-checked only: the hexagon patterns are gone, but no side-by-side with the previous LOD seam behaviour on Earth-like planets (those paths are unchanged and their suites pass).

## Deviations
- Added a fourth crater bin and the crater term in the LOD residual (not in the plan), found by the render pass.
- Test names: terrain tests and review test take extra debug variables.
