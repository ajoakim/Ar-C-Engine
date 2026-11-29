---
phase: 14-real-earth-dataset-planet
plan: 05
subsystem: planetary-dataset, planetary-bake, planetary-core, planetary-terrain, engine-render, engine-render-wgpu
tags: [dataset, level-6, sparse-pyramid, bicubic, detail-synthesis, blue-marble-500m, streaming-bake, fragment-detail, colour-morph]
requires: [14-03]
provides: [GEBCO level 6 pack (sparse), `planetary-bake sparsify`, bicubic Catmull-Rom reads, sharded byte-budget tile cache, streaming 500 m colour bake (`bake-colour --source` repeated), cell payload v6, colour vertex layout with anchor and geomorph colour, fragment albedo and bump detail, detail on by default]
requirements: [DATA-* (not yet defined)]
---

# Phase 14 Plan 05: a surface that holds up close, Summary

User feedback on 14-03: "from orbit it looks good, surface looks super low res". Cause: 1.2 km heights read bilinearly (faceted), a 2 km colour image interpolated bilinearly (blur), no detail below the data, flat white snow, a colour step at every level change. After 14-05 the descent from 100 km to 100 m reads as terrain (forest, rock, snow, fjords, desert) instead of mush on both topologies. What is still not credible is listed plainly at the end.

## What was built
- **Heights, level 6.** GEBCO 2026 re-baked at level 6 (0.6 km nodes) into a new directory in 7 min 35 s on 30 workers (2.76 GB, 32 766 tiles). Level 7 was not baked: the source is 15 arc-seconds (about 460 m), so level 7 (0.3 km) would store an upsample for four times the bytes. `planetary-bake sparsify --from-level 6` (1.7 s) drops the payload of every finest tile that lies entirely at or below sea level (15 182 of 32 766 tiles, 1 226 MB): the pack is 1.54 GB. The index keeps min, max and mip error of the absent tiles (`FLAG_ABSENT`), so every bound equals the full pack's (tested); the reader serves an absent tile from the nearest present ancestor, cut at sea level, deterministically.
- **Bicubic (Catmull-Rom).** Replaces bilinear for heights and for colour (colour: gamma-2 linear light, clamped to the cell's own node range, so no ringing at snow and lake edges). Nodes come back bit for bit, shared edges stay identical, face edges use row extrapolation, a missing neighbour tile falls back to bilinear. Bounds carry the cubic deviation (0.5 times the subtree's largest node difference).
- **Tile cache.** 16-shard LRU with a byte budget (default 256 MB per layer) replaces the sixteen-tile FIFO under one mutex; reads are bit-identical for any cache size (tested with one byte); one-time warning plus a counter for a lookup that finds no tile at any level.
- **Detail synthesis, on by default (`DetailConfig::recommended`, cap 120 m, `--dataset-detail 0` off).** Amplitude from the local relief character (two pyramid levels over the node spacing), damped on ice and sand by the land cover read from the colour layer, ridged on rugged ground (centred to zero mean), floor for flat land, nothing over water, cap never exceeded (tested), bounds include the cap.
- **500 m colour.** Eight NASA Blue Marble GeoTIFFs, September 2004, 2 498 556 972 bytes, pinned by size and SHA-256 in the catalogue, same credit text as 14-03 (re-read on the NASA page 2026-11-28), downloaded in about a minute. `bake-colour --source` (repeated) streams window by window: each finest colour tile reads the pixels its footprints touch plus a margin that makes the result independent of the cutting (a four-piece mosaic baked this way equals the whole-image reference tile for tile, and the test fails with a one-pixel margin), classifies them with the pack's heights, builds land and water images, averages. Both layers are built in one pass with one level-2 subtree per worker in memory.
- **Colour morph.** Vertices carry the colour one pyramid level coarser; the vertex shader blends colours by the draw's morph factor like positions (payload v6, layout 84 bytes).
- **Fragment detail.** Eight octaves (2 km to 3.4 m) of periodic value noise with analytic gradient on a world-fixed coordinate (draw origin modulo 2^17 m per vertex plus local position, no texture, no per-frame state), each octave weighted by how many pixels its wavelength spans (cross-faded, no popping, no aliasing); albedo multiplied by `1 + k n` (zero mean, class by cover read from the colour: snow, sand, vegetation, rock; scaled by relief character), hue shift, steep slopes shed snow and vegetation, sand gets ripples and 256 m dune lines, the noise gradient perturbs the normal, a soft knee stops lit snow clipping. Snow no longer reads flat white (lit snow pixels sit at about 240 to 248 with texture).

## Sizes, times, costs (this machine: Ryzen 9 5950X, 128 GB, Intel Arc B580)
- New disk under `target/earth`: `gebco-l6s` 3.3 GB (heights 1.54 GB, colour 1.72 GB land plus 0.26 GB water, indexes). Download cache `target/earth-cache/bmng500` 2.5 GB. Total new about 5.8 GB (budget 10), new downloads 2.5 GB (budget 4). The intermediates `gebco-l6` (2.76 GB full pack) and a test directory were deleted; `gebco-l5` and `target/earth-cache/{gebco-mirror,bmng}` were not touched.
- Bake times: heights level 6 7 min 35 s; sparsify 1.7 s; 500 m colour 43 min 16 s (30 workers, 24 576 finest tiles per layer, 2 layers). Honest note: the colour bake is slower than it should be. Worker seconds by phase were read 61 595, classification 7 300, land/water images 2 445, footprints 558, averaging 530: the source GeoTIFFs store one 21 600-pixel row per deflate strip, so every window decodes whole rows it mostly throws away. A decoded-row cache shared by neighbouring tiles would cut the read phase by an order of magnitude; not done (the bake is one-off). An in-memory copy of the compressed files (tried) did not change the rate.
- Descent benchmark `--bench-descent --dataset target/earth/gebco-l6s --strict --budget-ms 8` (whole frame CPU; the GPU time of the fragment shader is not included): hex worst band p95 4.58 ms (14-03: 4.87), cube 1.57 ms (14-03: 1.58); no stalls over 100 ms. Procedural strict gate: hex 4.10 ms, cube 2.99 ms. `mesh-ratio-check 3 2 1.5`: 0.876, 0.861, 1.112, 1.117 (PASS). Per-frame prepare cost was not profiled separately from the frame.
- Reader cost: the pack read path did not become the bottleneck at the bench's cache size; the stencil does up to 16 reads per sample (about 0.8 microseconds per height sample in the bake's classification loop).

## Tests that matter
`planetary-dataset`: Catmull-Rom exact at nodes and within the documented deviation, continuity across tile boundaries and face edges, reads independent of cache size, sparse pack (absent set equals the all-water subtrees, bounds unchanged, fallback deterministic and never above sea level, no missing lookups), index bounds contain every bicubic sample, cache LRU, morph colour equals the parent-level colour, payload v6 round trip and corruption, detail terms zero-mean and bounded, cover factor bounded. `planetary-bake`: streaming mosaic bake equals the in-memory reference (fails with a one-pixel margin), worker determinism, verify of both layers. `engine-render-wgpu` (ignored, needs a GPU): fragment detail is mean-preserving within 10 percent, bounded, anchored. Real-pack soundness tests also run on `gebco-l6s` when present. 768 tests pass in the touched crates; fmt, clippy `-D warnings --all-targets`, `cargo test -p xtask --locked`, `cargo deny check`, `check-deps`, `check-canary` pass.

## Visual review (offscreen, real pack, hex and cube, eight sites at 100 km, 30 km, 10 km, 3 km, 1 km, 300 m, 100 m)
Files (session scratchpad, not committed): `earth14_05\after\sheet_<site>_<hex|cube>.png` are before/after pairs at identical poses (left 14-03 code with the level 5 pack, right 14-05); single images `earth14_05\after\a_<topo>_<site>_<alt>m.png` and `earth14_05\before\b_...`. Sites: himalaya, alps, andes, sahara, amazon, fjords, greenland, gbr. Earlier iterations in `t1` to `t9` show the problems fixed on the way (thin bright ridge lines from over-eager rock shedding, flat Amazon canopy, over-dark rock domes, Himalaya too round at a 60 m cap).
- Credible: Alps, Norwegian fjords, Andes and Himalaya from 100 km to 1 km read like aerial photographs (forest, scree, snow fields, shaded slopes, lake and fjord shores), the same on hex and cube. Greenland ice reads as a textured ice sheet at every altitude (it was a white void). Sahara reads as sand with mottling, ripples and dune lines. The Amazon reads as forest canopy mottle. Shore lines and fjord walls hold up to 100 m.
- Not credible, plainly:
  - The sea is a flat blue sheet below about 3 km (decision 6: flat water). The Great Barrier Reef shows reef flats and cays only from 10 to 30 km and above; at 3 km and below it is featureless water, and the cays are dark slivers. Haze still washes out the 100 km views (unchanged).
  - Mountains read as rounded domes. The data is 0.6 km nodes (the source 0.46 km); everything finer is invented noise capped at 120 m, which gives craggy texture and a rough silhouette but no real arete, cliff or gorge. The Himalaya summit shots show a smooth dark dome with scalloped mottling (rock showing where the slope is steep) at 1 km to 100 m.
  - Snow and rock mottling can look like camouflage on the Andes at 10 to 30 km; the rock/snow split follows slope plus noise, not the real snow line.
  - Sand: the dune lines are procedural contours and read as fingerprints at 3 km; no real dune forms exist in the data. Vegetation is mottling, not trees. Detail is invented and repeats every 131 km (periodic lattice).
  - 100 m views over snow are textured white; over sand and forest the ground is a texture, not individual stones or stems.
  - A faint straight line crosses the water in the GBR 30 km cube view (not explained); no seam was found elsewhere.
  - No sea ice (the source has none), September 2004 only.

## Deviations and decisions
- `VertexLayout::PosNormalUvMorphColor` was extended in place (84 bytes, new attributes at locations 7 to 10) instead of adding a variant: it has one user and the uv fields are now unused. The legacy 14-03 GPU test still passes (strength 0 skips the detail).
- The ridged term is centred (the first version had a mean of 0.39); the detail cover classes use only exact-op arithmetic.
- `compute_bounds` widens lo and hi by the subtree maximum node difference (a child's gradient bound can exceed its parent's), not the tile's own.
- Pixel classification in the colour bake is by groups of columns near the poles (pure function of the row); within a few degrees of the poles this differs slightly from 14-03.
- `--dataset-detail` now defaults to on (120 m); `DetailConfig::default()` stays off so the "off is the plain dataset" tests keep their meaning.

## Not done
Level 7 (not supported by the source); per-frame prepare cost profiling and the 14-04 streaming telemetry; a decoded-row cache for the colour bake; water shading (waves, glint); trees; real snow line; gebco-l5 and the 14-03 colour are untouched and still load.

## Next
14-04: tile cache telemetry and streaming for both layers on the new pack; then water surface shading and a faster colour bake if the user wants to rebake colour often.
