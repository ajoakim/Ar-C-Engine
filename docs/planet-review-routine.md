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
| `ARC_GEN_ARCHETYPE` | `rocky-airless`, `desert` or `ice` (the last two fail until implemented) | `rocky-airless` |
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

Desert and ice checklists are added by phases 20 and 21.
