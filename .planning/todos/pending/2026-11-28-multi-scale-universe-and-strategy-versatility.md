---
created: 2026-11-28
title: Multi-scale universe (system -> planet -> surface) and strategy-game versatility
area: engine-core / planetary extension / new extension
status: pending
backlog: 999.2
---

## User words (paraphrased; commercial titles the user named are deliberately not recorded here)

The engine should render several scales: a solar system at grand scale with parallax to give a sense of size, the
planet level being built now, and a surface level like a standard first-person game. Movement between them should be
seamless, in the manner of single-player space-exploration games. The engine should also be versatile enough to serve
as the base of a real-time or grand-strategy map game.

## Candidate milestone A: multi-scale

- Core (general-purpose): multi-scale frames of reference with origin rebasing; direction-only impostors for distant
  bodies so parallax comes from camera motion; stable depth range from metres to AU.
- Extension: orbits (on-rails, no solver); body LOD dot -> sphere -> terrain patches; space -> atmosphere -> ground
  handoff with terrain prefetch.
- Surface mode: FPS character controller, sampled terrain collider, local gravity frame. Small, not a full physics
  engine.
- Target (user confirmed "seamless"): continuous movement from system to planet to surface with no loading screen,
  cut or teleport. The camera, frames of reference and streaming hand off continuously; atmosphere and haze may hide
  the LOD swaps, but nothing may cut. Scope stays at single-player space exploration (one player, on-rails bodies, no
  server-scale multiplayer simulation).

## Candidate milestone B: strategy-game versatility

- Third reference app: a strategy globe map on the existing hex planet grid, to validate that the core stays
  general-purpose (HLD 5.1, 22.4).
- Map as data (provinces / hex tiles, ownership, fog of war); instanced units; picking; text and UI layer; a
  deterministic simulation tick separate from rendering; strategy camera. Revisit ECS by benchmark.

## Update 2026-11-28 (user)

"Rts will have a map not generated. Also I would like to simulate earth so that won't be generated from a seed."

- Milestone B map is authored or imported data (province/tile definitions, ownership, borders), not procedural. The
  engine loads a map file; generation is optional tooling, not a dependency.
- New candidate C: a real Earth. Terrain, coastlines, bathymetry and surface colour come from open datasets, not from
  the seed generator. Planet sources become a choice: procedural (seed) or dataset-backed. Candidate sources, all
  public-domain or permissive (verify licence per dataset before use): NASA SRTM / GEBCO / NOAA ETOPO for elevation
  and bathymetry, Natural Earth for coastlines and borders, NASA Blue Marble for colour. Avoid share-alike data
  (e.g. OSM ODbL) in the shipped asset set unless the project accepts those terms.
- Architecture note: the on-disk tile cache is the natural fit. A build tool bakes a dataset into a height/colour tile
  pyramid; the runtime streams tiles exactly as it streams generated ones, so the LOD and streaming code stays shared.
  This needs a height-source abstraction in the planetary extension (procedural vs tiles), kept out of the core.
- Status 2026-11-28: candidate C is promoted to Phase 14 (Real Earth: dataset-backed planet), user-prioritised next in
  `.planning/ROADMAP.md`; research in `.planning/research/real-earth-data.md`, design in ADR-0021.
- This reverses the P0 "no geospatial ingestion" scope line for a later milestone only; record an ADR when it starts.

## Prerequisites (shared)

GPU-driven instancing and an on-disk tile cache. These also address the streaming hitches and late detail seen in
Phase 11 flights.

## Constraints

Engine core stays free of planetary and system specifics; scope discipline; Rust only.

## Proposed order

0. Phase 14 real Earth (candidate C), user-prioritised ahead of further procedural terrain tuning
1. Finish v1.1 (terrain, LOD detail transition, streaming lookahead)
2. Instancing and tile cache
3. Core multi-scale frames
4. Surface mode
5. Solar-system extension
6. Simulation + UI layer and the strategy reference app

## Update 2026-12-30 (user)

Compared the intended mode change to a well-known space game that switches its rendering regime between surface,
orbit and deep space, with a load time in between. The user likes the illusion of seamless travel from that
approach but does NOT want the load time. Design consequence: regimes (system impostors, orbital sphere, surface
terrain) switch on camera distance with hysteresis; the destination's coarse terrain must be prefetched before the
swap so the handoff never waits; acceptance test = an orbit-to-ground flight with zero blocking waits (no_wait_guard)
and no visible pop beyond what haze hides. Route named by the user: lift off from Earth, travel to the Moon, Mars,
Jupiter, Saturn (gas giants and rings are not built yet). Orbit scale (real vs compressed) is still an open decision.
