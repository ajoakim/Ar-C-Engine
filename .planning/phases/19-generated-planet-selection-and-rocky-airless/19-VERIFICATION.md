---
phase: 19-generated-planet-selection-and-rocky-airless
verified: 2026-12-05
status: passed
score: 4/4 success criteria verified
gaps: []
---

# Phase 19: Generated Planet Selection and Rocky Airless - Verification

**Goal:** The user can start `planetary_flight` on a generated planet from a seed and fly a Moon/Mercury-like airless world, with the offscreen review routine established.

## Commands run
- `cargo test -p planetary-core -p planetary-terrain`: all binaries ok (existing goldens unchanged; new `craters` suite 7 tests).
- `cargo test -p planetary-app`: lib, generated_planet (5), example tests and every integration binary ok; `appearance_handover` passes alone (610 s). `sdk_only` had failed on the Phase 18 profile child modules (`stream`, `table`) and was fixed in the allowlist.
- `cargo clippy -p planetary-core -p planetary-terrain -p planetary-app --all-targets -- -D warnings`: clean.
- `cargo run -p xtask -- check-deps`: OK (22 packages).
- CLI: `--archetype nope` exit 1 naming `rocky-airless, desert, ice`; `--archetype ice --dataset x` exit 1 naming `--dataset`; `--planet-seed 1 --archetype rocky-airless --headless 30` exit 0.
- Review: `ARC_GEN_DIR=... cargo test --release -p planetary-app --test generated_review -- --ignored` for seeds 1, 2, 3.

## Success criteria
| # | Criterion | Status | Evidence |
|---|-----------|--------|----------|
| 1 | Flags start a generated planet; unknown name or `--dataset`/`--generator` conflict exits with a clear error | VERIFIED | `parse_generated`, `set_generated`, example arg handling; tests in `tests/generated_planet.rs`; manual runs above |
| 2 | Rocky airless: grey palette with craters, black sky with stars, sharp terminator, atmosphere and clouds off | VERIFIED | 12 PNGs viewed (19-04-SUMMARY); `with_clock` forces flags; zero ambient |
| 3 | Real-time sun, F1 menu and RT options still work | VERIFIED (menu and settings by test) | Rows atmosphere, haze, clouds, cloud_quality disabled with "airless world"; sun, exposure, RT rows unchanged (test). RT hardware not exercised (no RT device run) |
| 4 | Offscreen images rendered, viewed and mismatches fixed | VERIFIED | `docs/planet-review-routine.md`, `generated_review.rs`, fix table in 19-04-SUMMARY |

## Notes
- Known minor visual limitation: a LOD cell-edge normal step on steep walls of very large craters near the surface (seed 2).
- Hardware ray tracing and the windowed F1 menu were not driven interactively (autonomous run); covered by unit tests only.
