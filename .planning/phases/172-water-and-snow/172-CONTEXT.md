# Phase 172: water banding and snow by face

Goal: gaps 1 and 2 of the brief (ADR-0148).

## Decisions

- The stripes were not aliasing at the shot's range (a 0.9 m wave over 0.1 m pixels is resolved): the surface was three near-equal-steepness sinusoids. Five waves from scattered directions with falling steepness, village amplitude 0.014 m; and a footprint band limit (`WaterSettings::band_limit`, off by default) for what a pixel cannot resolve.
- CPU twin `water_normal_at` / `water_shade(.., footprint_m)` / `water_footprint`; row in `parity_table.rs` updated; `water_gpu` compares with the limit off and on.
- Snow: `horizon_tone` takes the surface normal's y; no shader. Planets untouched (replay_dump byte-identical).
