---
phase: 20-desert-archetype
plan: 02
status: complete
requirements: [ARCH-02]
---
# 20-02 Summary: desert terrain and palette

- `Surface::Desert`, `Surface::has_craters()`, `TerrainParams::desert` (relief k = 0.35, `crater_scale` 0.35, `sea_level` below basin plus crater depth), new `basins.rs` (seeded flat-floor depressions, `basin_depth_max_m`, `basin_residual_bound_m`), `LayerSeeds::basins`.
- One private `surface_offset` (basins then craters) used by both `sample` and `patch_samples`; LOD residual includes basins; `uv_v2` and `v1_uv` share the `has_craters()` column branch.
- `palette_rgba8_desert` (basalt, iron-oxide, tan; red > green > blue everywhere) and the `planet-palette-desert` branch in `palette_for`.
- Tests: `desert_terrain.rs` (5), desert palette test in system.rs; full core and terrain suites green (hex_coverage takes about 4 minutes in debug); clippy -D warnings clean; `rocky_golden` (CPU and image) unchanged.
