# ADR-0166: Colour discipline of the village: muted plaster, a village-only grade, amber windows, calmer sky and night, sharper street focus

Status: accepted

## Context

The village render "felt off". An expert panel named colour discipline as the largest cause: saturated cyan-cobalt plaster, an indigo sky and near-white clipped windows and sunlit walls competed in every frame. The lighting review of the six-times-of-day sheet added a cyan-green cast at noon and green-tinted hills at night, and the street shots had a soft foreground and a sharp midground (the focus was the shot's target, 30 m or more down the street). Everything here is in the village app (`apps/village-demo`) and its options. No engine crate, shader or planetary setting changed, so the planets are byte-identical by construction (no engine-render, engine-render-wgpu or engine-sdk file is touched; the planetary replay was therefore not run).

## Decisions

1. **Plaster palette** (`look::wall_paint`): chroma cut about 40 per cent and hue moved to teal-grey for the blue (linear `[0.11, 0.27, 0.40]`, HSV S of the sRGB paint about 0.45); ochre, peach, sage, cream, oxblood rose and the plain wash retuned the same way. The five washes the palette already had stay in `Surface::PALETTE` with the same weights (blue stands in 2 of 10 houses, so 1 in 5, already under the panel's 1 in 4; the palette array is unchanged so the seeded house assignment and the other agent's town geometry are untouched). Not done: large-scale (1 to 3 m) tonal variation and grime at the base and the eaves (the wall bake already has blotches and streaks, and a new term would change the bake's cache key and the shared normal and orm maps).
2. **Highlights and windows.** A village-only colour look-up table (`sky::village_lut`, 33^3, handed to `GradeSettings::lut`, so no shader or engine change): saturation 0.9, a smooth shoulder from 0.72 that maps 1.0 to 0.96 (slope 1 at the knee), black point 0.02 and a faint teal-violet tint in the shadows only (weight falls to zero at mid grey). The day grade saturation went from 1.05..1.25 to 1.0..1.1. The sun key on surfaces is half a stop down (`sky::sun_key`, 0.71) at and below the golden hour and returns to 1 by 20 degrees: the clipped sunlit wall of the user's screenshot is the sun's key (warm colour times intensity 1) through ACES at +0.6 EV, not the exposure, so only the key moved and the shade and lamps did not. Window emissive `[2.6, 1.25, 0.42]` to `[1.7, 0.65, 0.15]` (deeper amber, about 4 times scene white after the exposure). Bloom strength 0.22 to 0.18; there is no bloom threshold in the engine (the pass adds a fraction of the blurred image), so none was added. Lamps keep their glow.
3. **Sky and time of day.** Blue-hour Rayleigh factors `[0.06, 0.05, 4.0]` to `[0.28, 0.13, 3.3]` (zenith about 30 per cent less saturated, a brighter peach horizon); day factors `[0.5, 1.15, 1.3]` to `[0.85, 1.05, 1.25]` (the cyan cast of the sky and of the haze over the hills); night and blue-hour environment stops no longer lead with green; `sky::cool_night` moves the ambient 80 per cent to a cool grey at night; the far-hill forest colour is 25 per cent less saturated; the water body is bluer.
4. **Depth of field and lens.** `--dof` default 2 to 1 (about 1.25 px at 900 lines); an eye-level shot (eye less than 3 m over the ground) focuses at most 10 m out; `--grain` 0.05 to 0.01; `--aberration` 0.003 to 0.0004 (about 0.3 px at the corner of a 1600 px picture; it is radial by construction). Flare ghosts: the village never enabled `sun_streaks`, so there is nothing to cut. Live and tours still have no focus.

## Alternatives Considered

- A filmic curve in the engine's tone map: rejected, it would change every planetary frame. The grade LUT is an existing, app-owned hook.
- Lowering the exposure by 0.5 EV: darkens the shade and the lamp-lit streets, which were not the problem.
- A bloom threshold: needs an engine and shader change and a parity test for no village need.

## Consequences

- `docs/sdk-usage.md` names the new defaults. The test `noon is brighter than dusk` in `gpu_village.rs` went from 1.5 to 1.3 times: the dusk picture is brighter by a quarter (peach horizon, black point), measured on the barn at 640x360: noon 78.6 to 78.7, dusk 44.1 to 55.3, ratio 1.78 to 1.42. The village has no image goldens (its tests assert properties), so none were regenerated.
- Looks worse or unfinished: the blue hour zenith now reads pale lavender rather than blue; the aerial and noon pictures are hazier and lower in contrast (the black point and saturation); the cobbles are still blue with pink flecks and the street-eye shot is still mostly blue plaster and grey stone; the noon hills and the river are still teal-green, less so than before; the horizon band of the tower shot is yellow-cream rather than peach.

## Evidence

Same camera, 1600x900 (the aerial times at 1280x720), Intel Arc B580, before = commit `9384b9c` build, after = this ADR. Share of pixels with any channel at 250 or more, mean HSV saturation of the frame, and the mean saturation of pixels with a blue hue (a mask that includes sky and shade, so only a relative figure):

| shot | clipped before | clipped after | frame S before | frame S after | blue-hue S before | after |
|---|---|---|---|---|---|---|
| street-eye | 1.40% | 0.00% | 0.360 | 0.291 | 0.638 | 0.416 |
| square | 1.55% | 0.00% | 0.378 | 0.295 | 0.428 | 0.310 |
| market | 2.22% | 0.00% | 0.378 | 0.309 | 0.446 | 0.334 |
| tavern | 3.12% | 0.00% | 0.438 | 0.356 | 0.494 | 0.351 |
| aerial | 0.04% | 0.00% | 0.463 | 0.328 | 0.512 | 0.465 |
| tower | 0.01% | 0.00% | 0.443 | 0.341 | 0.508 | 0.460 |
| roofs | 0.00% | 0.00% | 0.443 | 0.366 | 0.478 | 0.413 |

Luminance p99 of the street shots fell from 243-248 to 228-234; a street-eye blue wall pixel went from (26, 90, 155) to about (60, 85, 115) and a lit window from (255, 250, 223) to (233, 229, 194). Night hill (aerial, -6 degrees): (11, 34, 27) to a blue-led grey; the noon hill (84, 110, 120) to (91, 104, 116). Before/after sheets: `scratchpad/grade` (`before_*`, `after_*`, `sheet_shots_*.png`, `sheet_times_before_after.png`).
