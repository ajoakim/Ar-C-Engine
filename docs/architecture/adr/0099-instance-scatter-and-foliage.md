# ADR-0099: Instance scatter and foliage

Status: accepted (Phase 83, SCT-01..04)

## Context

The two demonstration scenes need thousands of trees, grass tufts and rice clumps. The engine already draws instance batches (ADR-0036: one draw per bucket, CPU or GPU cull) and has `grid_batch`, which lays a square grid; it has no way to lay content out the way land looks (irregular, masked by height, slope and water) and no foliage geometry.

## Decision

`conventional-3d::scatter` places instances; `conventional-3d::foliage` builds the meshes. Both are CPU, deterministic and need no GPU type; the draw path is the existing instance batch, so culling, GPU parity and the instance counters come for free.

- **Layout.** A jittered grid. Each cell holds at most one candidate, placed inside the cell shrunk by half the minimum spacing on every side, so two kept points are never closer than `min_spacing` (cell edge minus spacing is the jitter range). That is a construction, not a search: no neighbour query, `O(cells)`, and a test checks every pair. Poisson-disc sampling was not chosen because its output depends on the order of insertion and needs a neighbour grid for a property the shrunk cell gives directly.
- **Determinism.** A splitmix64 chain of `(seed, cell x, cell z, stream)`; the layout is a function of the settings and nothing else (no RNG state, no thread, no libm in the hash). Same seed, same bits.
- **Masks.** One function `ground(x, z) -> Option<height>`: `None` excludes a point (water, a road, outside a map). Slope comes from central differences of the same function and is tested against `max_slope`; `height_range` and `density` thin the rest. A layout above `max_count` is refused (`TooMany`), never cut, because a silent cut would favour the first rows of the map.
- **Foliage.** Meshes read their colour from a 4 x 1 palette texture: `uv.x` picks bark, leaf or tip, and along a blade the run of `uv.x` gives a root-to-tip gradient, so one batch and one material draw one species (the lit vertex layout has no colour). The lit pass culls back faces, so blades are written with both windings and their own normals. A conifer and a broadleaf tree are under 400 triangles, a tuft under 100.
- **Rendering.** `tests/gpu_scatter.rs` draws a meadow of about 8 900 instances in four batches on hardware and on the software adapter, checks that the GPU cull equals the CPU cull, that foliage changes the picture, and writes `docs/images/meadow-scatter.png`.

## Not done

- Wind and any vertex animation: the lit shader has no per-instance or time input; a sway needs a shader change and its own parity test (backlog).
- Billboards and impostors for the far field: mesh LOD (Phase 84) comes first.
- Per-instance colour: batches carry transform only; tint by species through the palette.
- Alpha-cut leaves: cards are opaque; the silhouette is the geometry.
- Poisson-disc and clustering (clumps of grass around trees): only uniform density, thinned by masks.
- Scatter on a streamed or planetary surface: the ground function is a plain closure over a local frame.

## Consequences

The grid shows no visible rows once yaw, scale and jitter are applied, but a very low density with a small spacing still looks regular; a larger cell with a lower density is the answer. The test count of triangles is a budget, not a measure of cost: grass is drawn as overlapping blades and overdraw dominates on a software adapter.
