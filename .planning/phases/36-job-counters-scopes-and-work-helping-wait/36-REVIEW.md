# Phase 36 review: Job counters, scopes and work-helping wait

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-jobs/src/counter.rs, scheduler.rs, tests/counters.rs.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 36-I1 | info | scheduler.rs help_one / wait_helping | A helping caller runs an unrelated queued job on its own thread; if the caller holds a lock that job takes, it deadlocks. Undocumented before. | documented in docs/limitations.md (job helping wait); no code change (inherent to work helping) | left (documented) |

## Examined and found clean

Counter guard releases exactly once for complete, cancel, panic and drop-unrun; run_entry orders stats before the counter release so stats are final when wait_counter returns; pool shutdown and Drop; map ordering; no lost wakeups found.

## Not examined

The reviewer did not compile or run anything. See Gaps in 36-VALIDATION.md for what the tests do not cover.
