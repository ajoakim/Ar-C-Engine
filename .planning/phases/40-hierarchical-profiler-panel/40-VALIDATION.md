---
phase: 40
name: Hierarchical profiler panel
validated: 2026-12-12
status: partial
---

# Phase 40 validation

Every test named below was checked to exist in the tree on 2026-12-12; the crates' test suites were re-run in Phase 51 (see STATE.md for the gate). "Verified" means a named automated test or reading of the named document supports the requirement; it does not mean exhaustive.

| Requirement | Evidence | Status |
|---|---|---|
| SPAN-01 | spans::tests ring_is_bounded_and_keeps_newest, threads_are_separate_roots, evicted_parent_makes_a_root, disabled_records_nothing, stopping_keeps_records, nesting_depth_and_aggregation | verified |
| SPAN-02 | engine-sdk tests/profiler_spans.rs frame_stages_are_spans; debug-ui span_rows_indent_and_show_times, profiler_rows_draw_only_when_present. Partial: render passes are not spans (requirement left unticked in v1.7) | partial |
| SPAN-03 | tests/span_ring_bench.rs ring_cost_per_span_is_within_budget (budgets asserted in debug builds) | verified |

## Gaps

Render passes are not spans. span_ring_bench.rs and profiler_spans.rs were not read line by line in this review.

Review findings and their fixes: 40-REVIEW.md.
