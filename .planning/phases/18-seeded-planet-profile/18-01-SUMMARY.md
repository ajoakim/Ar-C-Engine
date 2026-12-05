---
phase: 18-seeded-planet-profile
plan: "01"
subsystem: planetary-core
tags: [profile, seed, streams]
requires: []
provides: [ProfileParam streams, Archetype/AtmosphereLevel/PlanetProfile types]
key-files:
  created:
    - extensions/planetary/planetary-core/src/profile/mod.rs
    - extensions/planetary/planetary-core/src/profile/stream.rs
  modified:
    - extensions/planetary/planetary-core/src/lib.rs
metrics:
  completed: 2026-12-05
---

# Phase 18 Plan 01: Profile types and seeded streams Summary

Per-parameter seeded streams (`layer_seed("profile.<param>", version 1)` + splitmix64/unit_f64, integer hash only, `+ - *` arithmetic) and the plain-data profile types, exported from planetary-core. No `from_seed` or archetype table yet (18-02).

- Task 1 `e9801be`: `stream.rs` with `ProfileParam` (9 params, `ALL`, `name()`), `stream_seed`, `stream_unit`, `stream_range`, plus `stream_unit2` (second value from `stream_seed ^ 1`, own stream, for params needing two numbers such as atmosphere hue). 4 unit tests.
- Task 2 `39d9c98`: `Archetype` (`name`/`from_name` exact match returning `Option`), `AtmosphereLevel`, `PlanetProfile`, exports in `lib.rs`. 1 round-trip test.
- Verify: `CARGO_TARGET_DIR=C:/development/gate-target cargo test --release -p planetary-core --lib profile` -> 5 passed, 0 failed.

## Deviations
- `stream_unit2` was added beyond the listed functions (the plan's action text requires a second value per stream; this is the helper for it).
- Task 1 commit alone does not compile (`stream.rs` is wired in by `mod.rs` in the Task 2 commit); the build and tests were run on the final state.
