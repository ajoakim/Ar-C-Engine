---
phase: 19-generated-planet-selection-and-rocky-airless
plan: 01
requirements-completed: [ARCH-01]
---
# 19-01 Summary: crater layer and rocky airless parameters

- `planetary-core/src/craters.rs`: `crater_height(seed, radius_m, d)` sums bowl-plus-rim craters from three jittered 3D-lattice size bins (27 neighbour cells each), polynomial profile, only `+ - * /` and `sqrt`; output clamped to `[-crater_depth_max_m, crater_rim_max_m]`.
- `terrain.rs`: `Surface { Earthlike, Airless }`, `TerrainParams.surface` and `crater_scale`, `TerrainParams::rocky_airless(radius_m)`, `LayerSeeds.craters`, `max_relief()` includes the rim bound. The crater term is added in both `PlanetTerrain::sample` and `patch_samples` (the mesh builder uses the latter), only for `Airless`.
- Tests: `tests/craters.rs` (7 tests); the whole existing `planetary-core` suite stays green, no golden changes; clippy clean.

## Deviation
- `crater_height` takes `radius_m` (plan signature was `(seed, d)`): crater metres scale with the planet radius so any archetype radius works. Depth/rim limits are fractions of radius (`CRATER_DEPTH_MAX_FRAC`, `CRATER_RIM_MAX_FRAC`).
- `rocky_airless` uses `sea_level = -1.0e9` (behaviour text) rather than `-1.0e6`.
