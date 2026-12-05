---
phase: 19-generated-planet-selection-and-rocky-airless
plan: 02
requirements-completed: [ARCH-01]
---
# 19-02 Summary: airless palette

- `palette_rgba8_airless(seed)` in `planetary-terrain/src/palette.rs`: neutral grey (faint warm bias), luminance 0.07..0.55 along the height axis, seeded per-row albedo offset of +-25% (maria versus highland rows).
- `palette_for` gained a `seed` argument; `Surface::Airless` (non-dataset) returns label `planet-palette-airless`, 8 rows; debug palette still wins; callers pass `cfg.world_seed`.
- Test `airless_palette_is_neutral_grey_and_seeded` plus the existing palette tests pass (21 lib tests).
