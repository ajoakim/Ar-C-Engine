# Generated planet review routine

Offscreen renders of a generated planet at four fixed viewpoints, so a visual feature is looked at
before anyone flies to it. Phases 19 (rocky airless), 20 (desert) and 21 (ice) all use it.

## Run

```
ARC_GEN_DIR=<out dir> ARC_GEN_SEED=<n> ARC_GEN_ARCHETYPE=<name> \
  cargo test --release -p planetary-app --test generated_review \
  --target-dir C:/development/gate-target -- --ignored --nocapture
```

| Variable | Meaning | Default |
|----------|---------|---------|
| `ARC_GEN_DIR` | output directory (required) | |
| `ARC_GEN_SEED` | planet seed | 1 |
| `ARC_GEN_ARCHETYPE` | `rocky-airless`, `desert` or `ice` | `rocky-airless` |
| `ARC_GEN_SIZE` | `WxH` | 1280x720 |
| `ARC_GEN_SOFTWARE` | `1` uses the software adapter | off |
| `ARC_GEN_ONLY` | comma list of poses | all four |
| `ARC_GEN_ALT_M`, `ARC_GEN_CRATER_SCALE`, `ARC_GEN_NOMORPH` | debugging: override altitude, scale or disable craters, disable geomorph | |

The planet is built through `AppSettings::set_generated`, the same entry point as `--planet-seed` /
`--archetype`. Files: `<dir>/<archetype>_<seed>_<pose>.png`. Altitudes are measured above the
terrain under the camera and scale with the planet radius.

| Pose | Camera | Sun |
|------|--------|-----|
| `orbit` | 1.5 radii above the surface, looking at the planet | 30 deg elevation, 60 deg off the view axis |
| `limb` | 0.15 radius up, heading 55, pitch -32 (horizon in view) | high, behind the camera |
| `near_surface` | 2 km up, pitch -20 | 20 deg elevation, side on |
| `terminator` | 0.05 radius up, pitch -15 | 1 deg elevation, side on |

The test itself only asserts the images are not black and that the `orbit` corners are black sky.
It is not a substitute for looking: open every PNG (Read tool or an image viewer) for at least
three seeds and fix mismatches before closing a phase.

## Checklist: rocky airless

- Grey palette with soft albedo variation (dark low ground, bright rims), no Earth colours.
- Bowl-and-rim craters of mixed sizes (large basins down to a few kilometres).
- Black sky with stars; no haze, clouds, blue limb or glow.
- Sharp terminator; the unlit side is black.
- No cracks or seams at the limb; no per-cell tone steps.
- Boulders near the ground (`ARC_GEN_ALT_M` 3, 20 and 200 with the `near_surface` and `terminator` poses): lit faces at low sun, sitting on the ground, none glowing on shadowed slopes (ADR-0179).

## Checklist: desert

- Iron-oxide red and orange palette with seeded albedo variation; no green, blue or grey Earth or Moon colours.
- Darker basalt in dry basins with flat floors and soft edges.
- Fewer and shallower craters than the airless world (low, eroded rims).
- No water, no sea-level line, no clouds.
- Thin butterscotch glow visible at the limb from orbit; pale warm sky near the surface.
- Visible terminator with a soft falloff (thin atmosphere, not black like airless).
- No cracks, hexagon tone patches or palette terraces; seeds visibly differ.

## Checklist: ice

- Bright white-blue ice, not grey or green; seeded blue-white mottling.
- A few long brown-red lineae (ridge lines with a darker central trough), up to a thousand kilometres, gently bent; no regular net of crossing lines.
- Few, shallow, flat-floored craters (only the two large size classes); a wide smooth plain between features.
- A visible specular highlight on the lit disc from orbit. Check it by A/B: set `ICE_SPECULAR` to 0 in `planetary-app/src/lib.rs`, render the orbit pose and compare; white Lambert shading alone is easy to mistake for it.
- No atmosphere: black sky with stars at every pose, no haze, glow or blue limb; sharp terminator with a black night side.
- The near-surface pose is a white-blue plain crossed by cracks and double ridges at several scales (ADR-0178), with no visible grid or repetition; large lineae appear only if a line passes under it; use `ARC_GEN_ALT_M=40000` on seed 4 to see a ridge band at the horizon.
