---
phase: 14-real-earth-dataset-planet
plan: "09"
subsystem: planetary-core, planetary-app, planetary-dataset
tags: [bathymetry, depth-tint, settings, ice-surface]
requires: [14-05b, 14-06]
provides: ["TerrainParams::bathymetry_scale", "AppSettings::set_bathymetry_scale", "--bathymetry-scale flag", "ice_surface test"]
key-files:
  created: [extensions/planetary/planetary-dataset/tests/ice_surface.rs]
  modified:
    - extensions/planetary/planetary-core/src/heights.rs
    - extensions/planetary/planetary-core/src/terrain.rs
    - extensions/planetary/planetary-app/src/lib.rs
    - extensions/planetary/planetary-app/examples/planetary_flight.rs
    - extensions/planetary/planetary-app/tests/free_flight_app.rs
decisions:
  - "bathymetry_scale lives in TerrainParams (0.1..=10), validated in PlanetTerrain::with_dataset; procedural generators ignore it"
metrics:
  tasks: 2
  completed: 2026-12-03
---

# Phase 14 Plan 09: Bathymetry scale and ice-surface test Summary

`--bathymetry-scale` / `AppSettings::set_bathymetry_scale` scale the depth at which the ocean tint saturates (6000 m times scale, colour only, water stays flat); a real-pack test confirms the poles and Greenland read the ice surface.

## What changed
- `depth_tint_scaled(depth, full_m)` added; `depth_tint` delegates with `OCEAN_DEPTH_FULL_M` (bit-identical, unit test on 1000 depths). `DatasetArm` carries `tint_full_m` and uses it at all three tint sites.
- `TerrainParams.bathymetry_scale` (default 1.0), `BATHYMETRY_SCALE_MIN/MAX` = 0.1/10; non-finite or out-of-range rejected in `with_dataset`.
- `set_bathymetry_scale` validates like `set_relief_scale`; `set_generator` and `set_dataset` preserve it, so setters commute (test added).
- Example: flag, usage string, doc header; non-finite or out-of-range is a usage error.
- `ice_surface.rs`: Dome A 4048 m, South Pole 2829 m, central Greenland 3104 m, Vostok 3497 m, all above thresholds; skips with a message without the pack.

## Deviations from Plan
- [Code over plan] heights.rs line numbers differed; the tint is applied through `DatasetArm` (`classify`), so `DatasetArm::new` gained a `bathymetry` argument rather than changing call sites near 646-665. `depth_tint` kept its signature (public export) with a new `depth_tint_scaled`.
- [Code over plan] Bathymetry validation is in `PlanetTerrain::with_dataset`, not `TerrainParams::validate` (which only covers procedural v3; the dataset path has its own relief check).
- ATTRIBUTION.txt only says "GEBCO 2026 Grid" and does not name "ice surface" explicitly; the test asserts it names GEBCO (the default GEBCO grid is the ice-surface product).
- Commit messages: trailers lack a blank line before them (they sit in the subject paragraph); not amended to avoid rewriting under a parallel executor.

## Verification
- `cargo test --release -p planetary-core -p planetary-app -p planetary-dataset`: all pass; banned_ops passes; `cargo fmt --check` clean.
- clippy on lib/bin/examples/other tests clean; `-D warnings --all-targets` fails only on pre-existing `clippy::no_effect_replace` in `planetary-app/tests/dataset_goldens.rs:62` (not touched, out of scope).
- Not visually inspected: no render check of tint at non-default scale (colour-only change; default is bit-identical).

## Self-Check: PASSED
