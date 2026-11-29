---
phase: 15-atmosphere-lighting-and-post
plan: 03
status: complete
---

# 15-03 Summary: surfaces lit from the atmosphere, ocean shading

## What was built

- Deferred surface lighting (ADR-0023): the HDR scene pass writes unlit albedo plus a second target with the shading normal and a material id (0 lit already, 1 land, 2 water); `fs_sky` lights each surface pixel with the sun irradiance times the transmittance table along the sun direction and the sun-disc visibility (the penumbra), a new sky-irradiance table (hemispherical integral, 32x32 over sun zenith and radius, built by a fragment pass from the same tables) with a hemisphere mix and ground bounce, and a starlight floor. LDR pipelines, the no-post path and post without the atmosphere are unchanged (`frame.light_dir.w` switches the lit shader between forward and deferred); every golden is untouched.
- Ocean: Schlick Fresnel (F0 0.02) with the atmosphere's sky radiance along the mirror ray (a second march), a Cox-Munk (1954) slope-distribution sun glint (`AtmosphereSettings::ocean_wind_mps`, default 3 m/s), body colour from the dataset's water vertex colour times `1 - F`, and four octaves of wave normals (4 to 256 m) in the forward water branch faded by pixel footprint.
- Land colour: saturation 1.45 and gain 0.82 in the lighting step (the dataset colours are a pale composite).
- Water tagging uses the colour layout's selector (`sel >= 0.5`, height <= 0 from the dataset); the 14-05b water-class sidecar was not in `git log` when this was written and can replace the selector.
- `engine-render` also gained the cloud settings types (`CloudSettings`, `CloudQuality`, `CloudMap`, `AtmosphereSettings::clouds`), which 15-04 uses.

## Verification

- `sky_irradiance_table_is_finite_monotone_and_blue_by_day` (noon: 0.036, 0.074, 0.167 per unit sun irradiance in r, g, b; night 0), `surface_lighting_follows_the_sun_and_the_sea_differs_from_land` (colour-layout sphere: day, dusk, night, sea), all earlier atmosphere and post GPU tests, on the hardware adapter and on WARP; unit tests, fmt, clippy -D warnings.
- Review sheets (C:\Users\Arpa\AppData\Local\Temp\claude\C--development-Ar-c-engine\6313538b-fdb3-47ea-acfa-fa8e7e203d5d\scratchpad\orbit15b\sheet_a.png and sheet_b.png in the same folder).

## Honest comparison with the photographs

Better: sunset ocean shows a believable orange glint path with resolved waves and a lit-by-twilight horizon (before: black ground); the Sahara reads orange-brown instead of milky cream; the terminator on the disc is a soft gradient, no hard band; the ground is lit warmly at sunrise; the night side is dark but not a void.
Still fake: no clouds (15-04); the glint from orbit is a pale broad column with no sparkle; coasts at 9000 km are whole hexagons (terrain LOD: a per-pixel land mask needs a texture binding on the scene pipelines and a bake, follow-up); the land has little relief shading from orbit and looks smooth; ocean colour is one flat dataset blue (no turquoise shallows, no depth); no night lights (no licence-verified dataset yet).

## Notes for the 14-05b owner

`ground_sunrise_sahara` shows concentric contour-like rings under low sun. They match the dune term of `lit_textured.wgsl` (`dphase = anch.x * (512 / PERIOD) + 1.6 * nlo`, a sinusoid of one world axis warped by `nlo`, and its `dgrad` normal tilt, which shows at grazing light). Zeroing `dw` verifies it. Not fixed here (that file's detail block belongs to 14-05b); this plan only added the `color_core` wrapper at the head and tail of `fs_color` and the water branch.
