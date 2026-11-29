# ADR-0023: Deferred Surface Lighting from the Atmosphere and Ocean Shading

- Status: proposed (until the user has flown it)
- Date: 2026-11-29
- Requirement/Phase: Phase 15 plan 03 (user-prioritised)

## Context

After [ADR-0022](0022-hdr-post-chain-and-physical-atmosphere.md) the sky, limb and aerial perspective were physical, but the terrain was still lit by the app's constant sun colour and ambient: ground at sunset was black, sunlight was never reddened, the terminator was a hard cosine band and the ocean was a flat dark blue.

## Decision

1. **Light surfaces in the atmosphere composite pass, not in the forward shader.** The forward shader has no access to the transmittance tables, the planet centre or the world position; the composite pass has all of them plus the depth buffer. The HDR scene pass therefore writes unlit albedo to the first target and a thin G-buffer to a second Rgba16Float target: shading normal (xyz) and a material id (w: 0 already lit, 1 land, 2 water). HDR pipelines (compiled lazily, separate from the LDR ones) get a second colour target and `fs_*_hdr` entry points; `frame.light_dir.w` tells the lit shader whether the composite lights surfaces (it does when the physical atmosphere is on). LDR pipelines, the no-post path, post without atmosphere and every golden are unchanged.
2. **Sun at the surface** is the sun irradiance times the transmittance table along the sun direction (extinction and reddening for free) times the sun's disc visibility (the physical penumbra). **Sky ambient** is a third small table, the cosine-weighted hemispherical integral of the single plus multiple scattered sky radiance per unit sun irradiance over (sun zenith, radius), built by a fragment pass from the same tables (cosine-weighted directions, 64 rays of 16 quadratically spaced samples per texel); the lit normal gets a hemisphere mix of it and a small ground-bounce term. A starlight floor keeps the night side from being void.
3. **Ocean** (the water selector of the colour layout, `sel >= 0.5`) is lit like land by its body colour times `(1 - F)`, plus `F` times the sky radiance along the mirror ray (a second atmosphere march from the surface point) with Schlick Fresnel (F0 0.02), plus a sun glint from the isotropic Gaussian slope distribution of Cox and Munk (1954, "Measurement of the roughness of the sea surface from photographs of the sun's glitter", slope variance `0.003 + 0.00512 W`) in a microfacet specular with that distribution (`AtmosphereSettings::ocean_wind_mps`, default 3 m/s). Wave normals (four octaves of the land detail's periodic value noise, 4 to 256 m) are computed in the forward water branch, where the per-vertex anchor gives metre precision, and fade with the pixel footprint like the land detail so far water is the smooth normal and the glint width is the slope variance.
4. **Land colour** gets a small saturation boost and gain in the lighting step: the dataset colours are a pale composite with haze already baked in, and with the physical atmosphere on top the Sahara read milky pink.

## Consequences

- One extra Rgba16Float target (8 bytes per pixel) and an extra pass-through write per fragment in the scene pass; the water branch adds a second atmosphere march (about 0.3 to 0.5 ms at 720p on the measured GPU).
- The ocean has no depth-dependent colour of its own beyond what the dataset's water vertex colour carries; the 14-05b water-class sidecar can replace the selector.
- Night lights are not implemented (no licence-verified dataset yet).
- Coasts at orbital distance are still whole hexagons (terrain LOD, a per-pixel land mask needs a texture binding on the scene pipelines and a bake: follow-up).
