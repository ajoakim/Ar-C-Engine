# Phase 44 review: Asset dependency graph and lifetime classes

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-assets/src/graph.rs, error.rs.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 44-B1 | bug | graph.rs visit | Recursive walk: closure, the cycle check in add_dependency and run_post_load recursed to the longest chain, so a chain of tens of thousands of assets overflows the stack. | Iterative walk with an explicit stack; test a_very_long_chain_does_not_overflow_the_stack (200000 nodes) | fixed |
| 44-I1 | info | graph.rs run_post_load | A hook already run is not re-run if a dependency is added later. Matches the 'once' contract. | ADR-0059 amendment | left (by design) |

## Examined and found clean

Cycle check; release_class terminates and orders dependents first; shared asset kept while a dependent lives.

## Not examined

The reviewer did not compile or run anything. See Gaps in 44-VALIDATION.md for what the tests do not cover.
