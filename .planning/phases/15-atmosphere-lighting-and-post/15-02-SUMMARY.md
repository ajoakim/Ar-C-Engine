---
phase: 15-atmosphere-lighting-and-post
plan: 02
status: complete
---

# 15-02 Summary: physically based atmosphere

Engine side landed in the 15-01 commit (same composite pass); this commit adds the review-driven tuning, tests, ADR-0022 and limitations.

- Model: Rayleigh + Mie + ozone, Earth-like numbers from Hillaire 2020 table 1, transmittance and multiple-scattering tables (fragment passes, so they run on WARP), one per-pixel march for sky, limb and aerial perspective, sun disc with physical penumbra (soft terminator), stars fade against bright sky.
- Verified: transmittance table vs CPU 1.2 percent; zenith sky and nadir aerial perspective vs CPU single scattering (GPU 1.1 to 1.6 times: the multiple-scattering term); altitude independence above the atmosphere; no NaN from 2 m to 50000 km; hardware adapter and WARP.
- Cost (Arc B580, 1280x720, GPU timestamps): atmosphere pass about 0.5 ms, bloom 0.3 ms, tone map 0.06 ms. Descent gate (`--bench-descent --strict`) PASS, worst band p95 4.5 ms (post is off in headless runs).
- Defaults: exposure -0.7 EV, saturation 1.2 for the planetary app.
- Review sheet: scratchpad `orbit15\sheet_15-02.png` (12 poses).

## Honest comparison with the photographs

Right now: black space with stars, a thin blue limb band grading to pink-gold toward the sun, soft terminator and dark night side, plausible sunrise/sunset skies, aerial perspective, oblique Himalaya reads like the orbital photographs.
Still fake: ocean is a flat dark blue (no Fresnel, no glint, no waves); no clouds, so no white weather and no shadows; terrain light is not reddened at sunrise and ground at sunrise is lit neutrally with dune ripple artefacts; coasts at 9000 km are whole hexagons (mesh level 2) and surface colour is blocky/pixelated in mid-range (terrain LOD, not atmosphere); the night side has no city lights or airglow; the Sahara oblique view is milky pink.
