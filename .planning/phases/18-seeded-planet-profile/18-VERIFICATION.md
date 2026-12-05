---
phase: 18-seeded-planet-profile
verified: 2026-12-05
status: human_needed
score: 4/4 success criteria verified locally; cross-platform part of SC3 unconfirmed
gaps: []
human_verification:
  - test: "Run the profile golden tests on Linux and macOS (hosted CI)"
    expected: "tests/profile.rs golden_hashes and golden_values_bit_exact pass unchanged"
    why_human: "Goldens were produced and run on Windows x86_64 only; no hosted CI run exists yet (ADR-0008 policy)"
---

# Phase 18: Seeded Planet Profile - Verification

**Goal:** A seed (and optionally an archetype) deterministically yields a complete planet profile, verifiable by tests alone with no rendering.

## Commands run

- `CARGO_TARGET_DIR=C:/development/gate-target cargo test --release -p planetary-core`: every binary reported ok, no failures. Profile suite: 5 passed, 1 ignored (`dump`, a golden regeneration helper).
- `cargo run --locked -p xtask -- check-deps`: `check-deps: OK (22 workspace packages checked)`.
- `grep -rln PlanetProfile crates/`: no match.

## Success criteria

| # | Criterion | Status | Evidence |
|---|-----------|--------|----------|
| 1 | `from_seed(seed, None)` picks a weighted archetype; `Some(a)` forces it; profile carries all required fields | VERIFIED | `profile/mod.rs` `from_seed`; `profile/table.rs` weights 14:14:8; `PlanetProfile` has radius, mass, gravity, rotation, tilt, star temperature/colour/distance, atmosphere level/thickness/colour, clouds, water; `distribution` test passes |
| 2 | Changing one parameter's stream leaves every other parameter unchanged | VERIFIED | `independence` test overrides each non-archetype stream via `from_seed_with_stream` over 3 seeds x 3 archetypes, asserts all non-owned fields bit-identical and the owned field changed |
| 3 | Goldens pin fixed seed set byte-for-byte; same at different thread counts and on CI platforms | PARTIAL | `golden_hashes`, `golden_values_bit_exact` and `thread_counts_and_order_invariant` (1/2/8 threads, forward/reverse order, also pinned to goldens) pass. Goldens were produced on Windows x86_64 only. The code uses only integer hash and `+ - * /` (no transcendental ops, banned_ops test green), so cross-platform identity is expected but not demonstrated. Needs hosted CI |
| 4 | ADR records scheme and limitations; check-deps green; no planetary type in generic crates | VERIFIED | `docs/architecture/adr/0033-seeded-planet-profile.md` has scheme, table, golden policy and a Limitations section covering gas giants, rings, lava, ocean worlds, RON file, menu picker, star systems; check-deps OK; no `PlanetProfile` under `crates/` |

## Requirements

| Requirement | Status | Evidence |
|-------------|--------|----------|
| GEN-01 independent streams | SATISFIED | `profile/stream.rs` per-parameter `layer_seed`; `independence` test |
| GEN-02 byte-identical across platforms and threads, golden-enforced | SATISFIED locally, cross-platform unconfirmed | Golden and thread-count tests pass on Windows x86_64; Linux/macOS not run |
| GEN-03 weighted archetype table | SATISFIED | `table.rs` 14:14:8; `distribution` test |
| GEN-04 profile fields | SATISFIED | `PlanetProfile` struct fields and `to_bytes` (124 bytes) |
| DOC-01 ADR with limitations | SATISFIED | ADR-0033 |

## Gaps

None blocking. The only open item is cross-platform confirmation of the goldens (human/CI), so status is `human_needed`.

## Notes

- REQUIREMENTS.md still shows GEN-01..04 and DOC-01 as Pending and the ROADMAP plan checkboxes unticked; bookkeeping for the orchestrator.
- ADR-0033 point 4 says goldens are "pinned by plan 18-03"; they are, in `tests/profile.rs`.
