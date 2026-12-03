---
phase: 11-terrain-relief-normals
plan: 08
subsystem: planetary-app tests
tags: [image-golden, terrain-relief, ci]
requires: [11-07]
provides: [terrain_relief image test, Windows (WARP) golden]
key-files:
  created:
    - extensions/planetary/planetary-app/tests/terrain_relief.rs
    - extensions/planetary/planetary-app/tests/golden/windows/terrain_relief_v3.png
  modified:
    - .github/workflows/ci.yml
requirements: [TERR-04]
completed: 2026-12-02
---

# Phase 11 Plan 08: v3 terrain relief image golden

A real v3 level-8 cube patch (all-land, chosen by a deterministic 1500-direction Fibonacci search maximising the p95 vertex slope) is rendered through `LitTextured`/`PosNormalUv` with the app's `relief_light`, a 96x96 frame, a side-lit camera 50 km up at 35 degrees pitch, on the software adapter.

## Measured (Windows, WARP)

- v3 luminance std over land pixels: 5.48 of 255 (floor `RELIEF_STD_FLOOR` pinned at 2.7, half). Patch heights 3071..6137 m.
- Radial-normal control variance 0.27 vs 30.0 for height-derived normals (ratio 0.009, limit 0.5). The test palette is a nearly flat olive so the colour does not carry the variance.
- v2 patch of the same direction: std 0.25 (v3 over v2 factor pinned at 2.0).
- Golden: `tests/golden/windows/terrain_relief_v3.png`, from WARP only, 2/255 tolerance, 0.5 percent bad pixels. The compare negative control reports a 3-pixel change and a block over the cap.

## TERR-04 evidence note

Per D-01 the lit shader already consumed vertex normals. This plan supplies the image golden and the golden-independent assertions (std floor, radial-normal control, v3 vs v2) showing that relief reads under light on v3. REQUIREMENTS.md text not edited.

## Honest observation

At mesh resolution v3 relief under the app light is soft: the best of 1500 level-8 patches shows luma range 102..145 (std 5.5). Plain level-8 patches elsewhere are flatter (a level-10 mountain patch gave std 2.8). Sharper relief in flight comes from the colour-path fragment detail, not covered by this LitTextured test. Not a failure of the ROADMAP criterion (the control and v2 comparisons are strong), but the image is not dramatic.

## Deviations

- [Blocked] ci.yml: the "Verify terrain_relief image" step was added, but the edit adding the `terrain_relief` line to the "Update goldens (workflow_dispatch only)" run block was denied by the permission classifier and not applied. Plan 09 (or the user) must add `cargo test -p planetary-app --locked --test terrain_relief -- --nocapture --test-threads=1` after the atmosphere_ring line there before the Linux golden can be generated via CI.
- Camera is side-lit (looking east/west across the sun azimuth) and the camera target is the patch height midpoint; the plan left the framing open.
- tests are not run with the update flag on non-Windows paths; ROADMAP.md and STATE.md were not hand-edited (SDK tracking only).

## Open items

Linux golden pending (plan 09). Linux verify in CI will fail with `ARC_REQUIRE_GOLDENS=1` until it exists.

## Self-Check: PASSED

terrain_relief 5 tests green with `ARC_REQUIRE_ADAPTER=1 ARC_REQUIRE_GOLDENS=1`; fmt and clippy clean; atmosphere_ring still green; Windows golden viewed (soft shading visible on a lit patch).
