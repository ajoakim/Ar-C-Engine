# Phase 37 review: Typed events and update stages

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-core/src/events.rs, crates/engine-sdk/src/runtime.rs (stage wiring), tests/stages.rs, tests/events_bench.rs.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 37-W1 | warning | events.rs EventCursor::default | A default cursor on a queue that already swapped counted every earlier event as missed. | Added EventQueue::cursor() (oldest buffered event); regression test late_cursor_from_the_queue_misses_nothing | fixed |
| 37-I1 | info | events.rs EventQueue::send | No capacity bound: a host that sends events but never calls frame grows the queues. Unverified whether a minimised window stops frames. | ADR-0052 amendment | left (documented) |

## Examined and found clean

Runtime swaps once on every exit path (early exit included); read() arithmetic with base and cursor; stage ordering.

## Not examined

The reviewer did not compile or run anything. See Gaps in 37-VALIDATION.md for what the tests do not cover.
