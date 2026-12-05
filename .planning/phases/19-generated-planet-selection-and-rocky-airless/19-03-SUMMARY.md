---
phase: 19-generated-planet-selection-and-rocky-airless
plan: 03
requirements-completed: [CLI-01, CLI-02, ARCH-01]
---
# 19-03 Summary: CLI flags and airless forcing

- `planetary_app::parse_generated(seed, archetype)` (exact-name match, error lists `rocky-airless, desert, ice`), `DEFAULT_PLANET_SEED = 1`, `AppSettings::set_generated` (errors for a dataset and for not-yet-implemented desert/ice), `AppSettings.generated`.
- `PlanetaryApp::with_clock` forces atmosphere, haze and clouds off for an airless profile; clear colour black and ambient light zero (black unlit side, sharp terminator); F1 rows atmosphere, haze, clouds, cloud_quality disabled with "airless world".
- `planetary_flight`: `--planet-seed`, `--archetype`; conflicts with `--dataset` / `--generator` exit with an error naming the flag. `user_settings.rs` drops file `dataset`/`generator` keys with a warning when either flag is on the CLI.
- Checked: `cargo test -p planetary-app --lib --test generated_planet --example planetary_flight` green; `--archetype nope` and `--archetype ice --dataset x` exit 1 with the expected text; `--planet-seed 1 --archetype rocky-airless --headless 30` exits 0.

## Deviation
- The airless forcing is in `with_clock` and `apply_camera` rather than a single clear-colour gate; no ambient/hemisphere term existed beyond `scene.light.ambient`, now zeroed for airless.
