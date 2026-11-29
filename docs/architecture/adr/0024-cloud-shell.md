# ADR-0024: Global Cloud Shell

- Status: proposed (until the user has flown it)
- Date: 2026-11-29
- Requirement/Phase: Phase 15 plan 04 (user-prioritised)

## Context

Every reference photograph of Earth from orbit is mostly cloud, with soft shadows on the ocean. After [ADR-0023](0023-deferred-surface-lighting-and-ocean-shading.md) the planet had physical light and water but a clear sky.

## Decision

1. **Clouds live in the atmosphere composite pass** (`AtmosphereSettings::clouds`: a shell between two heights above the ground, a cover map, an extinction, a quality), so one pass shades sky, surface, aerial perspective and cloud and there is no seam between the ground view (cloud as a sky layer, seen from below) and the orbit view (a shell). The planetary extension only supplies Earth-like numbers and the animation time.
2. **Cover** is an equirectangular map (2048x1024, red = cover, green = convective) generated on the GPU when the atmosphere is first drawn, from a latitude climatology (wet equatorial band, dry subtropics, storm tracks near 55 degrees, domain-warped fractal noise for swirls) and 3D value noise sampled by direction (no seam in the source field). An app can supply a real cover map instead (`CloudMap`, `--cloud-map`, 8-bit PGM so the engine needs no image codec). The licence of a candidate real cloud composite (NASA Visible Earth) could not be verified in this plan, so none is fetched or shipped.
3. **Density** is the map cover modulated by mesoscale noise (tens of kilometres) and eroded by three octaves of 3D noise (4 km, 1 km, 250 m), each faded by the pixel footprint. When the 4 km octave is not resolved the density falls back to a smooth mean-field opacity of the cover, so far views grade from clear through thin veil to overcast instead of saturating, and near views have the covered area fraction the map says.
4. **Shading** per pixel: a march over the shell segments along the ray (8, 14 or 24 base steps, up to twice that on grazing segments, per-pixel jitter), Beer-Lambert extinction, a dual-lobe Henyey-Greenstein phase (1941) and the three-octave multiple-scattering approximation of Wrenninge ("Production Volume Rendering", 2012), sun light through the transmittance table (white tops, grey bases, warm and dim at the terminator), the sky irradiance table for ambient. The result is composited with the aerial perspective between the camera and the cloud.
5. **Shadows**: the surface direct sun is multiplied by the transmittance of the shell along the sun direction (five samples per segment of the coarse density); shadows are never black (half the optical depth).
6. **Animation**: the cover drifts about the polar axis with `time_s` (default 2e-6 rad/s); the app passes its sim clock.

## Consequences

- Cost (Intel Arc B580, 1920x1080, a planet filling the frame, GPU timestamps): the sky pass goes from 1.6 ms to 4.2 (low), 5.1 (medium) and 6.9 ms (high). Half-resolution cloud rendering with an upsample is the obvious next step if it must be cheaper (15-05).
- Cloud shadows use the unresolved coarse density, so near the ground they do not match the eroded cumulus outlines exactly.
- The software adapter crashes compiling the HDR pipeline of the colour layout (second render target), so the two surface and cloud render tests skip there; the map and table tests run on it.
