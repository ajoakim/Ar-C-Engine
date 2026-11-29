---
phase: 15-atmosphere-lighting-and-post
plan: 04
status: complete
---

# 15-04 Summary: clouds

## What was built

- `AtmosphereSettings::clouds` (`CloudSettings`: base and top height, coverage, extinction, gain, quality low/medium/high, time and drift, optional `CloudMap`) in `engine-render`, with validation and tests.
- `clouds.wgsl` (ADR-0024): procedural equirectangular cover map generated on the GPU (latitude climatology, domain-warped fractal noise; deterministic), mesoscale clustering and three erosion octaves faded by pixel footprint, mean-field opacity for unresolved views, a per-pixel march over the shell segments (sky layer from below, shell from above, one code path), Beer-Lambert, dual-lobe Henyey-Greenstein, three-octave multiple scattering, sun through the transmittance table, ambient from the irradiance table, compositing with the aerial perspective, analytic cloud shadows on the surface and sea.
- `planetary-app`: `--no-clouds`, `--cloud-quality <low|medium|high>`, `--cloud-map <file.pgm>` (a real cover map, 8-bit PGM, no image codec needed), sim-clock drift; `AppSettings::{clouds, cloud_quality, cloud_map}`; docs literals in `docs/sdk-usage.md` and the app README; the review harness takes `ARC_ORBIT_CLOUDS=0` and `ARC_ORBIT_QUALITY`, with three new poses.
- Real cloud data: not shipped. The Visible Earth licence text could not be verified in this plan, so nothing was downloaded; `--cloud-map` is the hook (convert any composite to PGM).

## Verification

- `cloud_map_is_deterministic_bounded_seamless_and_climatological` (two devices identical, mean cover 0.32, no seam at the longitude wrap, equator 0.46 against subtropics 0.07; also passes on the software adapter), `clouds_render_from_orbit_and_from_the_ground_and_report_their_cost` (clouds change the image, camera at 3 km inside the layer and at 50000 km both render), PGM parser tests, settings tests.
- GPU cost, Arc B580, 1920x1080, planet filling the frame (timestamp queries): sky pass 1.6 ms without clouds, 4.2 ms low, 5.1 ms medium, 6.9 ms high (so +2.6, +3.5, +5.3 ms). The descent gates run without post and are unaffected.

## Honest comparison with the photographs

Recognisable Earth from space, but not yet indistinguishable from the photographs. What works: the full disc over Africa and the Atlantic is recognisable Earth with white cloud masses over blue ocean and lit Sahara; the 100 km and 400 km oblique views show sunlit cumulus fields with dark gaps and a bright glint through them; the sunset sky has clouds underlit orange.
Still fake: cloud masses have fractal-noise outlines and no spiral frontal structure (no real weather); cloud fields look statistically uniform across large areas (a map from real data would fix this, `--cloud-map`); from the ground the cloud bases show dithering at their edges (per-pixel jitter with few steps); no cirrus; shadows on the ground are soft blobs; the glint column from orbit is a pale broad streak; coasts at orbital distance are still hexagons; Sahara is orange but smooth, with no relief shading from orbit; ocean is a uniform blue (no turquoise shallows: the Bahamas pose shows none because the dataset carries no depth colour); no night lights; the `iss_med_terminator` pose is dark because the terminator leaves little lit surface in view.
Cost is high for what it is: 3.5 ms at 1080p on a B580 at the default quality; a half-resolution cloud pass would be the next optimisation (15-05).

## Review sheets

Full pose table: C:\Users\Arpa\AppData\Local\Temp\claude\C--development-Ar-c-engine\6313538b-fdb3-47ea-acfa-fa8e7e203d5d\scratchpad\orbit15b\sheet_e.png ; tuned disc, limb and photograph look-alike poses: C:\Users\Arpa\AppData\Local\Temp\claude\C--development-Ar-c-engine\6313538b-fdb3-47ea-acfa-fa8e7e203d5d\scratchpad\orbit15b\sheet_f.png

## Not done

15-05 (colour grading, flare tuning, comparison sheets) was not reached. No night lights and no real cloud data (the NASA Visible Earth page redirected during the licence check and its terms were not read, so that is unverified, not a verdict).

## Notes

The `surface_lighting_follows_the_sun_and_the_sea_differs_from_land` test added in the 15-03 commit has no software-adapter guard and crashes there; this commit adds the guard.

The software adapter crashes (STATUS_ILLEGAL_INSTRUCTION) rendering the HDR colour-layout pipeline (the dataset terrain layout with a second render target), even with a trivial fragment entry; the plain-layout HDR pipelines and all table and map passes run on it. The two render tests for surface lighting and clouds skip on `ARC_SOFTWARE=1`.
