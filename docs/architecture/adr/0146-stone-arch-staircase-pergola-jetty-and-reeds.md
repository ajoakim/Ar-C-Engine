# ADR-0146: Stone arch with a walk, exterior staircase, rose pergola, jetty with a boat and reeds

Status: accepted (v1.33)

## Context

The commercial baseline screenshots show things the village lacked: stone arches spanning lanes with a balustraded walk on top, exterior stone staircases with landings, trellis arches covered in roses, and a moored wooden rowing boat at a jetty by the mill with reeds at the bank.

## Decision

- All of it is generated kit geometry in `conventional_3d::kit::structures` using existing surfaces (Ashlar, Stone, Paving, Timber, Plank, Leaf, Flower): no new material, no shader, no engine or renderer change, so no CPU twin or parity row applies and planets are untouched.
- One shared `balustrade(a, b)` (turned balusters every 0.3 m, plinth, handrail, capped newels) serves the arch walk and the stair, level or climbing.
- `lane_arch` reuses the town kit's `arched_wall` (made `pub(super)`); `exterior_stair` is solid steps (riser at most 0.21 m, tread 0.29 m) in two flights and a landing, `stair_length` gives its footprint.
- The features are `world::Kind` entries produced by `lane_features`, so footprints feed the existing tests: overlap, camera in a wall, wall ahead of the lens, vegetation exclusion (`built`). The first placement failed them twice (wings 13 m wide hit the south road's houses on the east; the stair there too) and led to a 7.4 m arch and the stair on the west.
- The jetty stands on `WATER_LEVEL` (the ground under it is a bank with a 0.7 m per metre fall); its start and the reed clumps are fixed coordinates found once from the height field and pinned by a test, because scanning the terrain inside `buildings()` (called per query) would be slow.
- Cost: arch 4 720 triangles, stair 5 484 (6-sided balusters), pergola 5 988 (blobs), jetty with its boat 944, a reed clump about 170 (measured); one of each, so the 140 MB mesh budget is unchanged to within a percent. No new GPU test: the three shots join the existing `the_gallery_shots_draw` loop (same shard).

## Consequences

- Two new constants a map change must keep in step: `JETTY_AT` and `REEDS`.
- Roses are blobs with cube blooms, not the vine leaf cards of the vine rows.
- Not done (gaps 2 and 4 to 5 of the milestone brief): sloped streets with stepped kerbs, sand paths with worn edges blended into grass, ground rose beds, moss at the foot of stone walls, tuning the courtyard lime and the snow-only-on-upward-faces peak, tower scaffolding.
