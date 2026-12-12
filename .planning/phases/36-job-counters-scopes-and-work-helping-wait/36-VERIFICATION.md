# Phase 36 verification

| Requirement | Status | Evidence |
|---|---|---|
| JOB-01 | complete | `tests/counters.rs` `counter_reaches_zero_for_every_ending`, `counter_releases_when_queue_is_dropped_unrun`, unit test in `counter.rs` |
| JOB-02 | complete | `job_waits_for_children_on_one_worker` (wait_counter and wait_helping inside a job on one worker), `wait_counter_progresses_on_a_paused_pool` |
| JOB-03 | complete | `map_keeps_input_order_when_completion_order_differs`, `map_panicking_item_is_none_and_others_survive`, `map_of_nothing_is_empty` |
| JOB-04 | complete | `JobStats` and counts asserted in the same tests; span field `helped`; ADR-0051 accepted; SDK re-exports; `docs/sdk-usage.md`, `docs/limitations.md` |

Gate (all exit 0): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask check-deps` (22 packages), `cargo test -p engine-jobs -p engine-assets -p engine-streaming -p engine-sdk`, `sdk_only` of planetary-app and conventional-3d.

Limits: helping can run a long unrelated job and ignores pause; no borrowed-data scope; thread budget against rayon is a documented rule, not enforced; per-job timing belongs to Phase 40; no benchmark was taken (counter cost is one mutex lock per counted job).
