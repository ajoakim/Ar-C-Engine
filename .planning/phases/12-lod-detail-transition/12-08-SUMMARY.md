---
phase: 12-lod-detail-transition
plan: 08
subsystem: gate and bookkeeping
tags: [gate, invariants, requirements]
requires: [12-07]
requirements: [VIS-02, VIS-03, VIS-04, VIS-05, VIS-06]
completed: 2026-12-03
---

# Phase 12 Plan 08: Full local gate, invariants, VIS-02..06 bookkeeping

Precondition: last line of 12-01-SUMMARY.md is `Wave0 verdict: A1 CONFIRMED | ...` (checked). Phase base = parent of `2e289dc` (the 12-01 test commit). All runs used `CARGO_TARGET_DIR=C:/development/gate-target`.

## Gate (final tree)

| Step | Result |
|---|---|
| `cargo fmt --all -- --check` | pass |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | pass (re-run after the fix, pass) |
| `ARC_REQUIRE_ADAPTER=1 ARC_REQUIRE_GOLDENS=1 cargo test --workspace --locked --no-fail-fast` | one real failure, fixed (below); every other target ok |
| `check-deps` + 4 negative fixtures | OK (22 packages); all four fixtures rejected |
| `check-canary` + canary-leak fixture | OK (310 packages, none planetary); fixture rejected |
| debug-overlay clippy | pass |
| debug-overlay tests (`--lib --test overlay_toggle --test free_flight_app`) | 77 + 13 + 2 passed |
| `cargo deny check bans licenses sources advisories` | advisories ok, bans ok, licenses ok, sources ok (the CI-only `sha2 0.11.2` yanked failure is a Phase 13 item, Cargo.lock untouched) |

## Failure found and fixed

`planetary-app --test sdk_only` `no_wall_clock_in_planetary_crates` failed: `tests/appearance_handover.rs` (12-01) used `HashMap`, which the determinism lint bans in planetary sources. Fix in the owning file (commit `2d90166`): the two maps became `BTreeMap` (same API, no iteration used for results). No test weakened, no T constant touched. Re-ran `sdk_only` (8 passed) and `appearance_handover` (6 passed, 454 s); the workspace run had already passed every other target, so a second full run was not repeated.

## Invariants vs phase base

- (a) no removed `const GOLDEN` line in `extensions`/`crates`: none.
- (b) no new planetary word under `crates/` (planet, terrain, hex, cube-sphere, dataset, rough, slope): none.
- (c) `demo_v2()` present in morph_handover.rs, streaming_lag.rs, reselect_equality.rs; all three unchanged since base.
- (d) `const T_` lines in appearance_handover.rs (2) and appearance_handover_colour.rs (1) unchanged since the 12-01 commit.

## Requirements

VIS-02..VIS-06 ticked (checkbox and traceability). VIS-01 stays Pending (human flight, plan 09). The Phase 12 milestone line is not ticked. STATE.md untouched.

## Flaky tests

None observed.

## Open items

- Linux confirmation of the new v8 goldens needs a CI run, which needs an explicitly authorised push. Nothing is pushed.
- Multi-level arrivals stay counted (ADR-0031 limit).
- cargo-deny `sha2 0.11.2` yanked (CI only): Phase 13.

## Deviations from Plan

**[Rule 1 - Bug] HashMap in appearance_handover.rs** broke the determinism lint; fixed as above (commit 2d90166).

## Known Stubs

None.

## Self-Check: PASSED
