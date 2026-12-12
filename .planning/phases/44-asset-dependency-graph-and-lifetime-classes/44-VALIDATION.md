---
phase: 44
name: Asset dependency graph and lifetime classes
validated: 2026-12-12
status: validated
---

# Phase 44 validation

Every test named below was checked to exist in the tree on 2026-12-12; the crates' test suites were re-run in Phase 51 (see STATE.md for the gate). "Verified" means a named automated test or reading of the named document supports the requirement; it does not mean exhaustive.

| Requirement | Evidence | Status |
|---|---|---|
| AST-01 | closure_is_dependencies_first_and_stable, cycles_and_unknowns_rejected, a_very_long_chain_does_not_overflow_the_stack | verified |
| AST-02 | release_class_keeps_shared_asset_with_live_dependent, release_class_orders_dependents_first | verified |
| AST-03 | post_load_runs_once_in_dependency_order | verified |
| AST-04 | ADR-0059 (amended), docs/limitations.md | verified (document) |

## Gaps

No cascade across lifetime classes; edges untyped. Wiring to residency is covered by Phase 49 (ManagedAssets), not by this phase's tests.

Review findings and their fixes: 44-REVIEW.md.
