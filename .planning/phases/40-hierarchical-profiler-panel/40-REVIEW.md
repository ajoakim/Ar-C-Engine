# Phase 40 review: Hierarchical profiler panel

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-diagnostics/src/spans.rs, init.rs, crates/debug-ui profiler rows, tests/span_ring_bench.rs, engine-sdk tests/profiler_spans.rs.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 40-W1 | warning | init.rs | ARC_PROFILER=1 appended ',engine_jobs=trace' to the filter even when the filter was empty (leading comma; EnvFilter behaviour on that was not verified). | Empty filter now gives 'engine_jobs=trace' only | fixed (hardening; no failing case demonstrated) |
| 40-I1 | info | debug-ui profiler rows | The panel stops at 40 rows, so a large main-thread tree can hide worker-thread job rows. | none | left |

## Examined and found clean

Span ring bounded with drop count, per-thread roots, evicted parent becomes a root, disabled path is one relaxed atomic load.

## Not examined

The reviewer did not compile or run anything. See Gaps in 40-VALIDATION.md for what the tests do not cover.
