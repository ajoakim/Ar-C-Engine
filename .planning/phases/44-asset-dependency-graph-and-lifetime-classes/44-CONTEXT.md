# Phase 44: Asset dependency graph and lifetime classes - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 44, REQUIREMENTS AST-01..04, backlog 999.27.

<domain>
## Phase Boundary
`engine-assets` (new `graph` module), SDK re-export, docs, ADR-0059. No new dependencies, no change to `ResidencyManager`, no loading or I/O.
</domain>

<decisions>
## Implementation Decisions
- Separate `AssetGraph` over `AssetId` with BTree collections for stable order (AST-01).
- `Lifetime` {Global, Level, Transient} is not `AssetClass` (budget); `release_class` is a dependents-first fixpoint and never cascades across classes (AST-02).
- Post-load: `mark_loaded` + `run_post_load(hook)`, once per asset, dependencies first (AST-03).
- ADR-0059 records the model (AST-04).
</decisions>
