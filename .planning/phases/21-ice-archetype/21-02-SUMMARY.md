---
phase: 21-ice-archetype
plan: 02
status: complete
requirements: [ARCH-03]
---
# 21-02 Summary: ice terrain in core

- `Surface::Ice` (has_craters), `TerrainParams::ice` (relief k = 0.12 x radius/Earth, `crater_scale` 0.12, `sea_level` floor below the deepest trough and crater cap), `LayerSeeds::lineae`.
- New `planetary-core/src/lineae.rs`: ten seeded, gently bent great-circle double ridges with a central trough and a smooth fade at both ends (only `+ - * /` and `sqrt`), `lineae_height`, `lineae_stain` (smooth colour field), crest/trough/crater-cap bounds and an LOD residual bound (added in `lod/model.rs`). One `surface_offset` serves `sample` and `patch_samples`; `max_relief` includes the crest height.
- `craters::crater_height_bins` (the old `crater_height` delegates with all four bins, bit-identical): ice keeps the two largest classes only.
- Ice palette column in `uv_v2` with exact inverse in `v1_uv` (smooth stain field, mottling, gentle height term; no steep height gain).
- Tests: `tests/ice_terrain.rs` (6: determinism and bounds, long crests, floor and relief bounds, few shallow craters, patch equals point samples, mesh column range). Rocky and desert goldens unchanged.
