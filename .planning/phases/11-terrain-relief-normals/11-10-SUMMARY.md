---
phase: 11-terrain-relief-normals
plan: 10
subsystem: verification
requirements-completed: [TERR-01, TERR-02, TERR-03, TERR-04, TERR-05, TERR-06]
completed: 2026-12-03
---

# Phase 11 Plan 10: Gate, invariance audit, final cost, bookkeeping

Full local gate green on the final tree; TERR-01..06 ticked (TERR-04 with the Linux golden committed locally, push 2 pending the user).

## Step 0: approval not stale
`Flight verdict: APPROVED "phase 11 is approved" | terrain.rs blob c4ca397e...` equals the current `git hash-object` of terrain.rs.

## Gate results
| # | Step | Result |
|---|------|--------|
| 1 | cargo fmt --check | pass |
| 2 | clippy workspace -D warnings | pass |
| 3 | cargo test --workspace --locked (ARC_REQUIRE_ADAPTER=1 ARC_REQUIRE_GOLDENS=1) | pass, 158 result lines ok, no flakes |
| 4 | check-deps + 4 negative fixtures | pass, all 4 rejected |
| 5 | check-canary + canary-leak fixture | pass, fixture rejected |
| 6 | debug-overlay clippy + lib/overlay_toggle/free_flight_app | pass (77, 13, 2) |
| 7 | cargo deny bans licenses sources advisories | pass locally (CI fails on yanked sha2 0.11.2 via planetary-bake: Phase 13 item, Cargo.lock untouched) |
| 8 | invariance | pass, scoped (see deviation) |
| 9 | final cost | pass |

## Invariance audit
Plan text diffs `BASE..HEAD` (BASE a7d2730). Master has since received 107 commits from other phases (14-17, quick tasks) that legitimately changed `crates/` and `cell_payload.rs`, so the literal command is not meaningful. Audit scoped to the 37 `(11-` commits: they touch no file under `crates/` and not `cell_payload.rs`; no `-` line mentions `GOLDEN_` or `.png`; golden files changed in them are only additions (`A`): v2_mesh_golden.rs, v3_mesh_golden.rs, windows and linux terrain_relief_v3.png. Result: no generic render API, shader or canary golden change, D-01 held.
Sanctioned test edits (11-07-SUMMARY): validation test (plan 02); relief_v3.rs / surface_v3.rs calibration bands re-measured after the approved mountains retune (SLOPE_P99_BAND_L8 2.5->2.0, plains 0.90->0.92, partial-rock 0.005->0.001); free_flight_app expects `generator: v3`; lookahead.rs, terrain_stream.rs, streaming_lag.rs, morph_handover.rs, reselect_equality.rs pinned to `demo_v2()`.

## Final cost (re-measured on the final tree)
`MESH RATIO PASS` after fresh `cargo bench -p planetary-core --bench mesh --locked`: gen3/gen2 hexagon 0.915, pentagon 0.870, cube L4 1.105, cube L10 1.109 (limit 1.5).
`--bench-descent --frames 600 --budget-ms 8 --strict --generator 3` hex: `RESULT: PASS`.

| Band | v3 p95 ms | v2 p95 ms |
|------|-----------|-----------|
| >1000 km | 0.59 | 0.60 |
| 100-1000 km | 1.04 | 1.05 |
| 10-100 km | 3.79 | 2.34 |
| 1-10 km | 4.13 | 4.05 |
| 100 m-1 km | 4.19 | 4.36 |
| <100 m | 4.07 | 4.25 |

`streaming_lag` (16 passed) and `app_headless` (4 passed): rendering never blocks on generation.

## TERR-04 and Linux golden (11-09)
Linux terrain_relief_v3.png is committed locally (9c3e282). CI dispatch run 47038581849 passed image-diff on ubuntu/windows/macos and all three build jobs (v3 height and mesh goldens match on all platforms). Origin CI stays red on Linux until push 2, which the user has not authorised. TERR-04 is ticked on that basis.

## Wording nuance (D-01)
TERR-03/TERR-04 text says normals are "carried"/"derived"; normals already existed in payload v4 and the shader, so these are satisfied by verification plus new tests (seam/cross-LOD tolerance, image-diff golden), not new payload fields. REQUIREMENTS.md requirement text not edited.

## Notes
- No VALIDATION.md created for Phase 11; Phase 13 closes the validation debt.
- Known gap (from 11-07): v3 has no coverage for descent streaming bounds, morph handover and reselect-skip scenarios (tests pinned to v2); v3 converges in 25 frames vs v2-tuned bound 20. Follow-up item.
- Phase 13 item: cargo-deny yanked sha2 0.11.2 on CI.

## Deviations
1. [Scope] Invariance audit scoped to Phase 11 commits (reason above).
2. [Bookkeeping] STATE.md position left on the current Phase 16 work (it is the live project position); only a Phase 11 completion decision line was added.
3. Commit trailer session id taken from the invoking instruction, not the plan text.
