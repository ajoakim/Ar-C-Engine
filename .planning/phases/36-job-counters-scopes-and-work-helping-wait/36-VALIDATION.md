---
phase: 36
name: Job counters, scopes and work-helping wait
validated: 2026-12-12
status: validated
---

# Phase 36 validation

Every test named below was checked to exist in the tree on 2026-12-12; the crates' test suites were re-run in Phase 51 (see STATE.md for the gate). "Verified" means a named automated test or reading of the named document supports the requirement; it does not mean exhaustive.

| Requirement | Evidence | Status |
|---|---|---|
| JOB-01 | counter_reaches_zero_for_every_ending, counter_releases_when_queue_is_dropped_unrun (tests/counters.rs); counter::tests::guard_counts_and_releases | verified |
| JOB-02 | job_waits_for_children_on_one_worker, wait_counter_progresses_on_a_paused_pool | verified |
| JOB-03 | map_keeps_input_order_when_completion_order_differs, map_panicking_item_is_none_and_others_survive, map_of_nothing_is_empty | verified |
| JOB-04 | JobStats asserted in the same tests; docs/sdk-usage.md and docs/limitations.md; ADR-0051 | verified (docs by reading; no benchmark of counter cost was taken) |

## Gaps

No test for a helping caller that holds a lock a queued job needs (documented hazard). No benchmark of one mutex lock per counted job. Thread budget against rayon is a rule, not enforced.

Review findings and their fixes: 36-REVIEW.md.
