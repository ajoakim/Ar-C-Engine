---
gsd_state_version: 1.0
milestone: v1.1
milestone_name: Visual Fidelity & Flight
status: planning
last_updated: "2026-11-27T19:53:13.839Z"
last_activity: 2026-11-27
progress:
  total_phases: 5
  completed_phases: 0
  total_plans: 0
  completed_plans: 0
  percent: 0
---

# Project State

## Project Reference

See: .planning/PROJECT.md (updated 2026-11-27)

**Core value:** The engine core stays general-purpose and independent of any specialized capability (planetary, physics, scripting).
**Current focus:** Milestone v1.1 roadmap ready (Phases 9-13); next /gsd-discuss-phase 9

## Current Position

Phase: 14 (Real Earth: dataset-backed planet) - user-prioritised next, 14-05 and 14-05b complete (14-04 still open). Phase 11 (Terrain Relief & Normals) is paused at 5/15 plans
Plan: 11-06G complete (gap fix: irregular clustered belts, continents, plateaus, drainage valleys and a v3 land-cover palette; realism measured against published Earth statistics; LodModel re-proved; bands recalibrated and documented in ADR-0020 item 12; remaining gaps recorded for 11-06H); terrain.rs changed again, so the user must re-fly the 11-06 checkpoint (--generator 3 --relief 1, 2, 3)
Status: Executing Phase 14 (user decision 2026-11-28: real Earth goes ahead of further procedural terrain tuning)
Last activity: 2026-11-29 - Completed 16-03 (GPU tile generation spike: kernel 30x faster per tile, end to end 1.5x at 256 tiles, not the default path); before that 16-02 (compute framework, ADR-0028, `--gpu-cull` measured a net loss and stays off, batched uniforms win 0.9 ms); before that 16-01 (GPU offload profile: runtime, backend and GPU timestamp telemetry, per-tile stage bench, ranked table in `.planning/research/gpu-offload-profile.md`); before that Completed 15-05 (cloud weather map with vortices, fronts, cells and cirrus; half-resolution cloud pass; auto exposure; shelf water and glint core; far relief; dune fix; ADR-0025); before that 15-04 (clouds: procedural GPU cover map, shell march with multiple scattering, cloud shadows, --no-clouds/--cloud-quality/--cloud-map; ADR-0024); before that 15-03 (surfaces lit from the atmosphere: sun extinction, sky irradiance table, ocean Fresnel and Cox-Munk glint; ADR-0023); before that 15-01 and 15-02 (HDR post chain, physical atmosphere); before that Completed 14-05b (water class sidecar `bake-water`: land below sea level that the sea does not reach is land with real negative heights, lakes flat at their level, LOD bounds re-proved on both topologies; fragment and geometry detail fade with distance and follow relief and cover); before that 14-05 (credible close-up surface: level 6 sparse heights, bicubic, detail on by default, 500 m colour with a streaming bake, colour morph, fragment albedo and bump detail; reviewed 100 km to 100 m on hex and cube); before that 14-03 (real Blue Marble colour for the dataset Earth: colour sidecar, bake-colour, per-vertex land/water colour, inspected renders); before that 14-02 (dataset arm of PlanetTerrain, real GEBCO pack renders as a recognisable Earth on hex and cube, --dataset); before that 14-01 (planetary-dataset and planetary-bake); before that 11-06G (v3 irregular belts, continents, colour; render-reviewed at 5000 km to 0.3 km, relief 1/2/3, hex and cube)

## Performance Metrics

**Velocity:**

- Total plans completed: 80
- Average duration: -
- Total execution time: -

**By Phase:**

| Phase | Plans | Total | Avg/Plan |
|-------|-------|-------|----------|
| 1 | 4 | - | - |
| 2 | 6 | - | - |
| 3 | 6 | - | - |
| 4 | 8 | - | - |
| 5 | 10 | - | - |
| 6 | 6 | - | - |
| 7 | 10 | - | - |
| 07.1 | 27 | - | - |
| 8 | 12/12 | - | - |
| 10 | 3/3 | - | - |

## Accumulated Context

### Roadmap Evolution

- Phase 07.1 inserted after Phase 7: Hex-Grid Planet Topology & Descent Performance (user flight found detail not streaming in, descent crash/stutter, no telemetry; H3-inspired hex topology chosen) (URGENT)

### Decisions

- Open decisions (rendering API, ECS, spatial backend, LOD transition) to be settled via prototype/benchmark ADRs; WS-05 closes in Phase 8 but ADRs are written as each spike lands.
- Crate layout conflict (separate `engine-render-backend` vs folded into `engine-render`): decide in Phase 1.
- 07.1-25: generator v2 (`generator_version`, ridge layer) is the app default; rock-slope thresholds calibrated to measured slopes (LO 1e-5, HI 1e-4); v2 costs about +23 % worker time (hex stream +23 %, descent p95 hex 13.7-15.4 ms), flagged for plan 26+.

- 07.1-26: present mode setting (default Fifo/2) with pure fallback selection; startup info and title via SDK host; windowed run: Fifo frames 31 ms with 11 ms CPU (present-bound), Immediate 4.6 ms, Mailbox unsupported on the Arc B580; default unchanged (ADR-0016).
- 07.1-27: hex prepare profiled per scope (footprint 2.8 us/call was the cost); per-thread footprint memo, range memo, faster pieces and request planning, provably safe selection reuse (SelectSlack), all output-identical with equality tests; hex worst-band prepare p95 9.8-11.1 -> 3.6-3.75 ms, descent p95 10.9 -> 4.1 ms; no bound or default changed; frames-to-detail gain on adaptive runs only (generator-bound otherwise).
- 14-01: Real-Earth pyramid format and bake tool built (ADR-0021, still proposed). Accepted user decisions 2026-11-28 recorded in ADR-0021 and ROADMAP Phase 14 (GEBCO base, 1-2 km first, sphere datum, flat water, LZ4, build-locally, no packs in git). Next: 14-02 PlanetTerrain dataset arm. User must run the first real bake (instructions in 14-01-SUMMARY.md).
- 14-02: PlanetTerrain dataset arm (HeightProvider now in planetary-core; pyramid level a pure function of mesh level; flat water with depth tint; cell bounds local and index-derived, residual 0; invented detail off by default and capped). planetary_flight --dataset target/earth/gebco-l5 works on hex and cube; dataset descent bench worst p95 4.75 ms hex, 1.62 ms cube; renders reviewed (summary lists colour, coast, faceting and water limitations). Next: 14-03 colour and per-vertex RGB decision, 14-04 tile cache.
- 14-03: Real surface colour (ADR-0021 notes added). NASA Blue Marble base map, September 2004 (plain, 2 km, pinned in the bake catalogue), baked by `planetary-bake bake-colour` as a sidecar (`colour.*` land layer, `colour_water.*` water layer, both RGB8, level 4, about 140 MB) beside the unchanged height pack; coasts classified by the heights so no rim; cell payload v5 and a new colour vertex layout with a land/water mask selected per fragment (procedural paths and goldens untouched). Gates pass (dataset descent hex 4.87 ms, cube 1.58 ms). Not done: sea ice (not in the source), colour morph, colour texture, 500 m source, haze tuning. Next: 14-04 tile cache and telemetry for both layers.
- 14-05: Close-up surface (ADR-0021 notes added). GEBCO re-baked at level 6 (0.6 km, 2.76 GB, 7.6 min) and sparsified (ocean tiles at the finest level dropped, 1.54 GB), bicubic Catmull-Rom reads with cubic-deviation bounds, sharded LRU tile cache, 500 m Blue Marble colour (8 pinned GeoTIFFs, 2.5 GB) baked by a streaming window builder in 43 min (colour pack 2.0 GB), colour morph, payload v6, 84-byte colour layout, fragment detail (world-fixed noise, cover classes, slope rock exposure, bump, dunes), detail on by default (120 m cap). Gates pass; dataset descent hex 4.58 ms, cube 1.57 ms. Not credible: flat water (reef and sea featureless below 3 km), rounded peaks, procedural dunes; the colour bake read phase is slow. Next: 14-04 cache telemetry and streaming, water shading.
- 14-05b: Water classes and detail by distance (ADR-0021 notes added). `planetary-bake bake-water --pack target/earth/gebco-l6s` (about 2 min 20 s, 12 GB, 9.5 MB plus 0.8 MB index) writes `water.idx` and `water.pack` beside the unchanged pack from its own heights and colour layers: ocean is the below-sea-level region connected to the global ocean, a depression the sea does not reach is land with negative heights, lakes are found by colour and flat at their level. Bounds, LodModel minimum height and the colour source follow the classes; a pack without the sidecar keeps the old rule. Fragment detail fades with the metres per pixel (full below 2.5 m, gone at 45 m) and follows relief and cover; geometry detail varies by district and is warped. Not done: Death Valley and Qattara floors in absent sparse tiles read from the level-5 ancestor (a re-sparsify with the class layer would keep them), slope-aligned detail, Ontario level, Great Salt Lake. Branch plan-14-05b.
- 10-free-flight: free-flight is the PlanetaryApp default, F toggles planet-aligned, Z/X roll, controller lives in planetary-app (no generic-crate change).

### Pending Todos

None yet.

### Quick Tasks Completed

| Date | Task | Commit | Notes |
|------|------|--------|-------|
| 2026-11-27 | 261127-upl record and replay flight paths | cdf5cbd | `--record-path` / `--replay-path` in planetary_flight |
| 2026-11-27 | smooth free-flight speed | 7c7d2a2 | altitude smoothing, boost ramp |
| 2026-11-28 | 20261128-streaming-lookahead | e8370ac | velocity lookahead prefetch (low priority) and per-frame upload byte cap; replay `drawn != wanted` 30% to 6% (GPU) |
| 2026-11-28 | 20261128-fetch-partial-download | (this commit) | planetary-bake fetch: .part + resume + size check, never hash a partial file |
| 2026-11-29 | 20261129-shoreline-cloud-bands | (this commit) | smooth shorelines (per-vertex shoreline field, payload v7, ADR-0026) and cloud stripes at some window sizes (integer depth texel in the half-resolution cloud pass) |
| 2026-11-29 | 20261129-sun-follow-pole | (this commit) | follow sun continuous over the poles; real-time sun and moon ephemeris (`--sun utc`, `--utc`, `--time-scale`), `--sun cycle`, moon disc and moonlight, ADR-0027 |
| 2026-11-29 | 20261129-sun-glare | (this commit) | wide veiling glare around the sun (power-law PSF pyramid), `--sun-glare`, `--sun-size`, `--sun-streaks`; about 0.18 ms at 1080p |
| 2026-12-01 | 20261201-master-test-fixes | (this commit) | streaming_lag regression from a7310c0 (gpu_frame scope probes advanced the SimClock, throttling the adaptive budget), payload v7 and gpu_lit test updates |
| 2026-12-01 | 20261201-engine-review-backlog | (this commit) | docs only: engine architecture review (`.planning/research/engine-architecture-review.md`), backlog 999.16-999.33, stale section 0 of the advanced roadmap corrected |

### Blockers/Concerns

- Local rustc is 1.69; the stack needs Rust >= 1.95 (blocks Phase 1).
- Research flags: Phase 3 (wgpu 30 API, software-adapter CI), Phase 6 (scheduler, determinism level), Phase 7 (LOD crack spike, precision), Phase 8 (egui/wgpu alignment).

## Session Continuity

Last session: 2026-11-26T23:59:00.000Z
Stopped at: Completed 14-05b-PLAN.md; 11-06 re-flight still pending but Phase 14 is user-prioritised next
Resume file: None

## Deferred Items

Items acknowledged and deferred at milestone close on 2026-11-27:

| Category | Item | Status |
|----------|------|--------|
| todo | 2026-11-27-post-phase8-visual-feedback | pending (see PROJECT.md Next Milestone Goals) |
| tech_debt | IN-01, IN-02, IN-03, 03-VALIDATION, Nyquist 01-05, macOS goldens | open (see v1.0-MILESTONE-AUDIT.md) |
