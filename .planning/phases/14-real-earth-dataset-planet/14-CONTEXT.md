# Phase 14: Real Earth: dataset-backed planet - Context (reconciled 2026-12-03)

Source of truth for what is delivered and what is open. Written by reconciling ROADMAP.md (Phase 14 section and the delivered-plans list), the 14-0x summaries, ADR-0021 (status still `proposed`) and the code under `extensions/planetary/{planetary-dataset,planetary-bake,planetary-terrain,planetary-app,planetary-core}`.

## Goal

A planet as close to the real Earth as practical (real elevation, coast, ice, land-cover colour), baked offline from open datasets into a cube-face tile pyramid and streamed through the same LOD and streaming path as generated terrain. Procedural generation stays for fictional planets. Design: `.planning/research/real-earth-data.md`, `docs/architecture/adr/0021-dataset-backed-planets.md`.

## Locked decisions (user, 2026-11-28; ADR-0021 "Accepted decisions")

D-01 1-2 km first, then about 460 m global, 90/30 m land only as optional regional bakes; disk budget about 10 GB.
D-02 Sphere datum (6 371 000 m), no ellipsoid.
D-03 GEBCO (public domain) heights, NASA Blue Marble style colour.
D-04 Non-commercial and share-alike data (FABDEM, OSM-derived, GSHHG) excluded from shipped assets; local-bake option only, off by default.
D-05 Build locally; no baked packs in git, only tiny public-domain fixtures.
D-06 Flat water with depth tint, no seabed geometry.
D-07 Invented detail allowed, capped amplitude, diagnostics label.
D-08 Antarctica and Greenland show the ice surface.
D-09 Rivers and borders are not needed for the first public milestone (deferred, must not be planned).
D-10 Class palette first, then per-vertex RGB.
D-11 Pure-Rust LZ4 only.
D-12 Phase 14 goes ahead of procedural terrain tuning.
Pending user veto (ADR "Open items"): fixed epoch September 2004; snow comes from the photograph, not the climate model.

## Requirement IDs

ROADMAP lists `DATA-*` and REQUIREMENTS.md defines none. Plan 14-07 adds them to REQUIREMENTS.md; the IDs used by plans 14-06 onward are:

| ID | Statement |
|----|-----------|
| DATA-01 | Deterministic offline bake of a global raster into a cube-face pyramid (1 and 4 workers identical bytes) |
| DATA-02 | Dataset arm of `PlanetTerrain` streams through the existing LOD path, both topologies, engine core unchanged |
| DATA-03 | Real surface colour and water/land classes (colour sidecar, water sidecar) |
| DATA-04 | Bounded tile cache with telemetry and a missing-tile fallback that never blocks or errors on the frame path |
| DATA-05 | Descent on the dataset arm meets the same budget as generated terrain, enforced by a gate |
| DATA-06 | Licences recorded (`THIRD_PARTY_DATA.md`), no dataset committed |
| DATA-07 | Real-Earth plausibility validated (hypsometric test, goldens) |
| DATA-08 | Relief and bathymetry scale settings; ice-surface poles |
| DATA-09 | ADR-0021 accepted after a human flight |

## Delivered (evidence)

| Item | Where | Evidence |
|------|-------|----------|
| Pyramid format, codec, index, builder, reader, `planetary-bake` skeleton | 14-01 | `14-01-SUMMARY.md`; `planetary-dataset/{tile,codec,index,build,reader}.rs`, `planetary-bake` |
| Dataset arm in `PlanetTerrain`, both topologies, `--dataset`, cell bounds from index, 1/4-worker payload equality | 14-02 | `14-02-SUMMARY.md`; `planetary-app/tests/dataset_planet.rs`, `planetary-dataset/tests/dataset_terrain.rs` |
| Colour sidecar (`bake-colour`), payload v5, depth ramp | 14-03 | `14-03-SUMMARY.md`; `planetary-dataset/src/colour.rs` |
| About 460 m global height bake (GEBCO level 6, 0.6 km nodes, sparse 1.54 GB), `sparsify`, Catmull-Rom reads, 500 m colour, payload v6, fragment detail, detail on by default (cap 120 m), invented detail capped | 14-05 | `14-05-SUMMARY.md`; `planetary-bake/src/sparsify.rs`, `planetary-dataset/src/interp.rs` |
| Bounded tile cache (16-shard LRU, byte budget 256 MB per layer, hit/miss counters), one-time warning plus counter for a lookup missing at every level | 14-05 | `planetary-dataset/src/cache.rs`, `reader.rs` (`cache_stats`, `missing_lookups`); `tests/pyramid.rs` (reads independent of cache size), `tests/sparse.rs` |
| Water/land class sidecar (`bake-water`), negative land, lakes, detail by distance | 14-05b | `14-05b-SUMMARY.md`; `planetary-dataset/src/water.rs`, `planetary-bake/src/water_bake.rs`, `planetary-bake/tests/water*.rs` |
| Dataset descent benchmark run ad hoc (hex 4.58 ms, cube 1.57 ms worst p95, strict 8 ms) | 14-02, 14-03, 14-05 | summaries only; not a repeatable gate |
| Ice-surface source (`gebco2026-ice` in the bake catalogue) | 14-01 | `planetary-bake/src/catalog.rs` |
| Licence strings per source in the catalogue and bake `ATTRIBUTION.txt` | 14-01/14-03 | `catalog.rs` (`licence`, `attribution` fields) |

## Open (reconciled against the ROADMAP list)

| Old ROADMAP item | State | Remaining |
|------------------|-------|-----------|
| 14-04 streaming + tile cache | Cache and missing-tile fallback delivered in 14-05; streaming path delivered in 14-02. NOT delivered: cache telemetry surfaced in app telemetry and bench output (counters exist but nothing reads them; the cache size is untuned), test of the missing-tile fallback at the app level, descent benchmark as a gate | plans 14-06, 14-10 |
| 14-05 global bake | Delivered (level 6, GEBCO) under the 14-05 wording. Roughness layer superseded by the derived relief-character byte. Not delivered: optional 90/30 m regional bakes (hole bakes unsupported by the builder), re-sparsify keeping dry depression tiles | plan 14-13 (needs downloads) |
| 14-06 land cover, ice, snow line, relief/bathymetry scale | Land cover and snow come from the photograph (decision pending veto); `relief_scale` exists for land; ice-surface source exists but no test; no bathymetry scale (the 6000 m depth ramp is a constant `OCEAN_DEPTH_FULL_M`) | plans 14-09, 14-12 |
| 14-07 coast refinement from public-domain vector data | Not started; needs a download and a decision | plans 14-12, 14-13 |
| 14-08 validation, licences, hypsometric test, goldens, ADR acceptance, flight | Nothing done: no `THIRD_PARTY_DATA.md`, no hypsometric test, ADR still proposed | plans 14-07, 14-08, 14-11, 14-14 |

Known visual limits recorded in the summaries (not new scope unless the user asks): flat featureless water below 3 km, rounded peaks, procedural dunes, no sea ice, September 2004 only, sparse tiles dropping dry depressions (Qattara, Danakil), Great Salt Lake not found.

## Constraints for the remaining plans

- Engine core unchanged; no trigonometry in the runtime or deterministic path (ADR-0008); trig only in `planetary-bake` and the flight example's `--target`.
- Real packs live in `target/earth/{gebco-l5,gebco-l6s,...}` (untracked); tests use the committed fixture and skip the real pack with a message when absent.
- Cargo target dir `C:/development/gate-target`; never `cargo bench --benches`.
- The reference game of `local-research/` is never named in code, docs, commits or planning files.
- No push.

## Plan map (new plans, waves continue the phase numbering; 14-05b was wave 5)

| Plan | Wave | Autonomous | Subject |
|------|------|-----------|---------|
| 14-06 | 6 | yes | Tile cache telemetry and missing-tile fallback test |
| 14-07 | 6 | yes | `THIRD_PARTY_DATA.md`, DATA-* requirements, no-dataset-in-git guard |
| 14-08 | 6 | yes | Hypsometric plausibility test |
| 14-09 | 7 | yes | Bathymetry scale setting, ice-surface check |
| 14-10 | 8 | yes | Descent gate on the dataset arm |
| 14-11 | 7 | yes | Goldens, phase validation, ADR-0021 acceptance checklist |
| 14-12 | 8 | no | Decision: snow line / land cover / coast refinement |
| 14-13 | 9 | no | Regional 90/30 m bakes, dry-depression re-sparsify, coast refinement (downloads, long bakes) |
| 14-14 | 9 | no | Human flight and ADR-0021 acceptance |
