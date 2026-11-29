---
phase: 14-real-earth-dataset-planet
plan: 02
subsystem: planetary-core, planetary-dataset, planetary-terrain, planetary-app
tags: [dataset, planet-terrain, lod-bounds, level-rule, palette, real-earth]
requires: [14-01]
provides: [PlanetTerrain::with_dataset, HeightProvider (planetary-core), DatasetSource, DetailConfig, palette_rgba8_earth, AppSettings::set_dataset, planetary_flight --dataset/--dataset-detail/--target]
requirements: [DATA-* (not yet defined)]
---

# Phase 14 Plan 02: dataset arm of PlanetTerrain Summary

A planet can now be generated from a baked pack instead of a seed. `planetary_flight --dataset target/earth/gebco-l5` flies the real Earth (GEBCO, about 1.2 km) through the unchanged streaming and LOD path, on both topologies. Procedural planets are untouched (all goldens and the cost gates pass unchanged).

## What was built
- `planetary-core/src/heights.rs`: the `HeightProvider` trait (moved here from `planetary-dataset`, the original ADR draft, so core never depends on the format crate), `LocalBound`, `DatasetHeights` (Arc handle with Debug/PartialEq), `DatasetSource`, `DetailConfig`, the level rule (`level_offset`), the depth tint, and the private `DatasetArm`.
- `PlanetTerrain::with_dataset`, `sample_lv`, `surface_point_lv`, `is_dataset`; `sample` / `height_at_dir` read the finest level (collision, camera altitude). Cube and hex meshes, border-normal stencils, parent samples of the geomorph targets and the cell origin are level-aware; a dataset terrain samples the parent vertex at the parent level instead of copying the child's own.
- Dataset attribute path (`uv_dataset`, `earth_moisture`): water in column 0 with the depth tint in the ramp row; land with the v3 climate column and slope ramp and a latitude-only moisture. `palette_rgba8_earth` (planetary-terrain) is the v3 land palette plus an eight-row ocean ramp.
- Bounds: `Dataset` derives per-tile `LocalBound { err_sub, grad, lo, hi }` from the index on open; every dataset cell mesh carries a range that bounds the cell and all its descendants; `LodModel` residual is 0 for dataset planets.
- Wiring: `TerrainConfig::dataset`, `AppSettings::set_dataset` / `dataset_dir`, `planetary_flight --dataset <dir>`, `--dataset-detail <metres>`, `--target <lat,lon>` (`DescentScript::retarget`; dataset descents default to the Himalaya, the demo point is open ocean), dependency guard and docs updated.

## Tests that matter (`planetary-dataset/tests/dataset_terrain.rs`, `planetary-app/tests/dataset_planet.rs`; fixture always, real pack when present)
Cube vertices equal the pyramid nodes of level `L + e`, water exactly flat; a mesh is a pure function of the level (cache churn does not change it); same-level neighbours share border positions, normals and uv (cube including a face edge, hex); level-mismatch cracks stay inside the skirts (cube mesh edges: real pack worst 7 percent of the skirt; pyramid-level difference at a direction, both topologies: at most 16 percent cube and 30 percent hex); random descendant cells and their primary-parent ancestors on both topologies stay inside the carried bound at tolerance 1e-6 m with heights recomputed at exact f64 directions (real pack, relief 1 and 3, detail off and on; excursions up to 2.2 km beyond the ancestor's samples, hex cells overhanging their primary parent, so the widening is exercised); cube geomorph targets equal the parent mesh at coinciding vertices; ocean cells carry an exact sea-level range; detail never exceeds its cap, never touches native levels, is zero over water and zero-mean; relief scales land only; payload bytes identical at 1 and 4 threads on a cold pack (fixture and real pack, cube and hex); scripted descent drawn cut identical at 1 and 4 workers; a missing pack leaves settings unchanged.

## Gates
`cargo fmt --check`, `clippy -D warnings --all-targets` (core, dataset, terrain, app, bake), `cargo test` for those crates, `cargo test -p xtask --locked`, `cargo deny check`, `cargo xtask check-deps` and `check-canary` pass. `mesh-ratio-check 3 2 1.5`: 0.88, 0.88, 1.09, 1.11. Strict 8 ms descent gate (procedural): hex worst band p95 4.25 ms, cube 3.39 ms.

## Dataset descent benchmark (release, headless, real pack, descent ending over the Himalaya)
Worst band p95: hex 4.75 ms (the strict 8 ms budget and the 16.7 ms default both pass), cube 1.62 ms; no stalls over 100 ms; max held meshes 755 (hex) and 154 (cube) against 591 and 362 procedural. Tile reads happen on workers; the render thread never touches the pack.

## Visual review (real baked Earth, offscreen, relief 1, hex and cube)
Contact sheets and single images are in the session scratchpad `earth` folder (not committed): `sheet_a_*` orbit and 2000/500/100 km sites, `sheet_b_*` oblique, `sheet_c_*` close, `sheet_d_*` close with 40 m detail. Verdict: recognisably the real Earth from orbit and at every scale tried (coastlines, the Himalaya, Andes and Alps, the Mariana and mid-ocean ridges in the ocean tint, shelves, Amazon and Mississippi deltas, Antarctica and Greenland as ice). What is wrong or ugly is listed below.

## Known problems and what is not done
- Colour: land is a latitude and altitude palette (no land cover): Africa and Asia read as olive/tan, the Amazon and Congo are not much darker than the Sahara, Tibet is mostly white. A thin intermediate-colour rim (olive/brown) follows coasts next to bright ice (per-vertex interpolation between the water column and the snow column); per-vertex RGB (decision 10) is the fix.
- Cube coasts at coarse levels are visibly stair-stepped from orbit (cell-sized); hex is smoother. At 100 km coasts are one-cell blocky (native resolution 1.2 km).
- Close to the ground (a few km) terrain is faceted (1.2 km triangles) and plains and water are featureless; invented detail (`--dataset-detail 40`) adds fine crinkle on steep ground only.
- Water is height <= 0: the Caspian and Dead Sea shores, Qattara and other land below sea level draw as water, raised lakes (Great Lakes, Titicaca) as flat land; no sea ice (the Arctic Ocean is open water).
- The existing atmosphere haze washes out views from about 100 km altitude downward (not changed here).
- Levels coarser than the coarsest pyramid level (mesh levels 0 to 3 with 16 or 32 cells per edge) are point-sampled; bicubic sampling not done (bilinear); the pack reader still uses the 14-01 sixteen-tile FIFO cache under one mutex (14-04); no regional bakes; no pinned GEBCO checksum.
- A tile missing at every pyramid level silently reads as height 0 (water); the one-time warning of ADR-0021 item 9 is 14-04.
- Geomorph: cube targets of vertices that coincide with a parent vertex equal the parent mesh exactly; hex targets are checked only statistically (92 to 96 percent inside the parents' sample range), there is no exact hex oracle.
- `planetary_flight --target` uses libm trigonometry for the command-line camera placement (outside the deterministic path; documented in dependency-direction.md).
- The review harness had to raise the stream caps (`max_starts_per_frame` and friends) to settle deep views in 60 frames; the flight example's adaptive caps stream the same cells over more frames.

## Next
14-03: colour (per-vertex RGB if the palette is not enough, ocean mask and ice, Blue Marble style base) and further inspected renders; 14-04: tile cache and streaming telemetry on the dataset arm.
