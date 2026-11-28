---
phase: 11-terrain-relief-normals
plan: 06G
subsystem: planetary-core terrain, planetary-terrain palette
tags: [terrain, generator-v3, belts, continents, plateaus, valleys, colour, earth-statistics]
requires: [11-06F]
provides: [spine_envelope_c, continent_factor, continent_pref, plateau_shape, valley_at, climate_column, climate_moisture, palette_rgba8_v3, tests/earth_stats_v3.rs]
key-files:
  created:
    - extensions/planetary/planetary-core/tests/earth_stats_v3.rs
  modified:
    - extensions/planetary/planetary-core/src/terrain.rs
    - extensions/planetary/planetary-core/src/mesh.rs
    - extensions/planetary/planetary-core/src/lod/model.rs
    - extensions/planetary/planetary-terrain/src/palette.rs
    - docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md
requirements: [TERR-01]
---

# Phase 11 Plan 06G: irregular belts, continents, land-cover colour Summary

Best verified increment, not the full target. The planet now has continents and oceans (land 28 percent), a land-cover palette with no white or cream flats, irregular clustered belts without the visible lattice, plateaus, drainage valleys, and a measured Earth-statistics test. Mountains are still weak and the terrain is far smoother than Earth. Full detail is in ADR-0020 item 12.

## Root causes found
- The near-white flats were a colour bug: the palette sampler repeats, sea-level vertices (height 0) sat on the texture edge and blended sand with snow; the relief light (about 2.0) also clipped any albedo above 0.5 to cream.
- Land was 81 percent of the sphere, so no continents; mountains were placed independently of continents.

## What was built (generator >= 3 only; v1/v2 bit-identical, goldens pass)
- Continent shift (1050 m, land 28 percent), `relief_scale` no longer raises land, mountains skipped in the deep ocean (cheaper), belt density biased onto continents.
- Envelope: max of major belts (coarse jittered partition seen through a 1150 km warp), minor side ridges inside the halo of an active major belt, hot-spot chains; density field clustering, per-border strength and width, gap field, age field; plateaus; drainage-valley field; smooth backbone plus ridged texture; soft gain.
- Colour: effective altitude with sin^6 latitude (snow line about 5 km at equator to sea level at poles), moisture (mask, subtropical dry belts), slope rock fading in over 80 m, water column off the sampler edge, v3 palette, morph-target inversion fix (found by surface_v3).
- Earth statistics (`tests/earth_stats_v3.rs`), targets from published general figures (NOAA/USGS land share 29.2 percent; Harrison et al. 1983, ETOPO1: mean land 840 m, about 25/10/3 percent of land above 1/2/4 km). Measured, seed 0x75eed20260011 relief 1: land 27.8 percent, mean 659 m, median 464 m, above 1/2/4 km 21.4/4.7/0.3 percent, p99 3.1 km, median slope over 2 km 0.18/0.28/2.1 deg (below 500 m / 500-2000 m / above 2 km), belt-core slope over 1 km p50 3.9 p90 11.2 p99 22.4 deg. Other seeds: land 29.3 and 12.5 percent. Relief 3: land 33 percent, 5.4 percent of land above 4 km.
- LodModel re-proved (documentation in `from_terrain`): smooth factors, continent factor and continental density bias added. Soundness tests unchanged and strict (2000 pairs, relief 1/2/3, cube and hex) pass. Looseness is about 6x worse than 11-06F (worst 202 at hex L12); the pin went 35 -> 230.

## Gates (terrain.rs blob 5a97e8deec1ca297c290727c71f2291080ce6661)
fmt clean; clippy -D warnings clean (planetary-core, -app, -terrain); core, app, terrain and xtask tests pass; mesh ratio hexagon 0.917, pentagon 0.868, cube L4 1.112, L10 1.111 (limit 1.5); strict descent worst-band p95 hex 5.20/6.01/6.14 ms and cube 3.84/4.83/4.12 ms at relief 1/2/3 (budget 8). Bands recalibrated with justification in ADR item 12; `relief_scale` fingerprint re-recorded (0xbcce07a038fca876). No render goldens changed.

## Visual review (own judgement)
Sheets in the scratchpad `g` folder: `FINAL_maps.png` (global maps, 3 seeds, relief 1 and 3), `FINAL_regional.png` (3000, 700, 190 km previews with exaggerated shading, relief 1 and 3), `FINAL_gpu_orbit.png` (GPU 5000/2000/800/250 km), `FINAL_gpu_local_r2.png` (100 km to 1 km), `FINAL_gpu_r1_r3.png`. Orbit and global views read as a plausible planet: continents, coasts, biomes, polar ice, no lattice, no white flats. They would not pass as real Earth. The GPU renders were taken before the last tweaks (relief-mean fix, coast rock fade, palette snow line); the final code was checked through CPU previews and tests only. Cube topology was not re-rendered on the GPU (descent gates pass for it).

## What still looks artificial
- Ranges are small spindles and short arcs (few hundred to about 2000 km); no long continuous chains; mountains are barely visible on global maps.
- Regional views are smooth plains with a few isolated massifs and a large smooth-edged plateau; interiors of belts are isotropic grainy rubble with an abrupt edge, no strike-aligned ridges.
- Land far too smooth (see slopes), mean land 659 m vs 840 m, above 4 km 0.3 percent vs 3 percent; land share varies 12 to 30 percent with seed.
- Coast has a faint tan rim; no bathymetry, shelves, trenches, sea ice, rifts, island arcs, foreland basins; local 1 km views at relief 2 are all snow; hex LOD facets visible at 250 to 800 km.
- relief_scale 3 still changes the land share (33 percent).

## Follow-up 11-06H (suggested)
Strike-aligned anisotropic ridges and chains longer than one cell; tighter LOD proof; slope/erosion-style detail for lowlands; bathymetry (needs `HeightRange.min` change); sea ice; seed-robust continent share. Real data (Earth tile pyramid of heights, bathymetry, land cover, drainage) would be needed to go much further.

## Not done on purpose
No push, no flight verdict, no default flip, no v3 goldens, no requirement ticks. Earlier flight approval is void: re-fly `--generator 3 --relief 1`, `2`, `3`.
