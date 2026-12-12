---
phase: 37
name: Typed events and update stages
validated: 2026-12-12
status: validated
---

# Phase 37 validation

Every test named below was checked to exist in the tree on 2026-12-12; the crates' test suites were re-run in Phase 51 (see STATE.md for the gate). "Verified" means a named automated test or reading of the named document supports the requirement; it does not mean exhaustive.

| Requirement | Evidence | Status |
|---|---|---|
| EVT-01 | events::tests order_and_two_frame_visibility, per_frame_cursor_delivers_each_event_once, events_sent_after_a_read_in_the_same_frame_are_not_lost, skipping_two_frames_reports_missed, registry_swaps_every_type_once_and_clones, late_cursor_from_the_queue_misses_nothing | verified |
| EVT-02 | engine-sdk tests/stages.rs callbacks_run_in_declared_stage_order, events_from_every_stage_arrive_once_and_none_are_lost, early_exit_still_swaps_once; events::tests::stages_are_ordered | verified |
| EVT-03 | tests/events_bench.rs queue_cost_against_world_update_cost (numbers recorded in ADR-0052; single machine, no timing gate) | verified (measurement, not a gate) |

## Gaps

No per-queue capacity. Single-threaded queues only. events_bench.rs and stages.rs were not read line by line in this review.

Review findings and their fixes: 37-REVIEW.md.
