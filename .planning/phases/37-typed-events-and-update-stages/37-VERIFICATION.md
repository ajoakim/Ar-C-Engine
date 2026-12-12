# Phase 37 verification

| Requirement | Status | Evidence |
|---|---|---|
| EVT-01 | complete | `engine-core` `events::tests` (order, two-frame visibility, exactly-once cursor, missed count, registry swap) |
| EVT-02 | complete | `engine-sdk/tests/stages.rs` (`callbacks_run_in_declared_stage_order`, `events_from_every_stage_arrive_once_and_none_are_lost`, `early_exit_still_swaps_once`); ADR-0052; `docs/sdk-usage.md`; `Runtime::stage()`; `tests/timeline.rs` unchanged and green |
| EVT-03 | complete | `tests/events_bench.rs`: world 88.9 ns/entity (1.78 ms/frame at 20k entities), queue 11.7 ns/event (0.023 ms/frame at 2k events); recorded in ADR-0052 as input to the ADR-0017 follow-up |

Gate (all exit 0): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask check-deps` (22 packages), `cargo test -p engine-core -p engine-sdk`, `sdk_only` of planetary-app and conventional-3d.

Limits: single-threaded queues; no ordering across event types; stages are labels, not a scheduler or per-stage callbacks; a reader that skips more than a frame loses events (counted); typed per-entity data (rest of 999.21) stays backlog; benchmark is single-machine, no timing gate.
