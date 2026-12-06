---
phase: 21-ice-archetype
status: passed
verified: 2026-12-05
---
# Phase 21 verification

| Criterion | Evidence | Result |
|-----------|----------|--------|
| 1. Bright ice palette, visible specular, long ridges, few craters | `ice_terrain.rs` (6 tests: bounded deterministic ridge lines, crests persist over a quarter radian, few shallow craters, floor and relief bounds), `ice_palette_is_bright_white_blue_with_brown_stains_and_seeded`; 12 PNGs in `C:/development/gate-target/review21/final/` (seeds 1-3, four poses) viewed after the last code change; specular A/B on orbit seed 1: up to 70 levels over about 5500 pixels, only with `ICE_SPECULAR` on | pass |
| 2. No atmosphere, sky and terminator match | ice has `AtmosphereLevel::None`, so the airless forcing applies (`set_generated_builds_an_ice_planet_with_airless_forcing_and_specular`); limb test asserts a black sky (`generated_review`, mean < 8); renders show black sky with stars and a sharp terminator at every pose | pass |
| 3. Images viewed and corrected; rocky and desert unchanged; seed with no archetype picks one of three | 21-04 table; `rocky_golden` and `desert_golden` (CPU hash and 3 images each) green with ARC_REQUIRE_GOLDENS=1, goldens never regenerated after 21-01; `a_seed_with_no_archetype_still_picks_all_three_and_each_builds` (seeds 0..64) | pass |

Gate: see 21-05-SUMMARY.md.

## Deviations
- The specular touches `crates/` (`DirectionalLight.specular`, one shader branch, default 0), against the CONTEXT note "planetary extension and example app only". The only existing glint code is behind the atmosphere composite, which airless worlds do not use. Engine-render, engine-render-wgpu and engine-sdk tests were added to the gate.
- Phase 20 had no desert golden, so 21-01 captured one first.

## Limitations
- Image goldens and review renders are hardware-adapter output (WARP crashes on this pipeline here); the CPU hash goldens are the strict portable guard.
- The near-surface pose is usually a plain with nothing in view; ridges read as colour bands from orbit, limb and altitude (seed 4 at 40 km).
- Phase 20's open issue (grey-beige desert basin floors under haze) was not touched: any fix changes desert pixels, which the unchanged-desert requirement forbids.
- Not implemented: frozen-sea polygons, subsurface leads, plumes, a thin-atmosphere ice variant.
