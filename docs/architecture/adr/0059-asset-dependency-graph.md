# ADR-0059: Asset dependency graph and lifetime classes

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: AST-01 to AST-04 / v1.8 Phase 44 (backlog 999.27)
- Related: ADR-0058 (scene asset references are plain uuids), `.planning/research/engine-architecture-review.md`

## Context

`ResidencyManager` tracks one asset at a time with a budget class. A composite (model = mesh + material + texture) had no way to say what it needs, when it may be freed, or when its post-load step should run.

## Decision

1. **Separate CPU graph.** `AssetGraph` (engine-assets) is bookkeeping over `AssetId`: nodes with a `Lifetime`, dependency edges, loaded and post-load flags. It loads and frees nothing; callers act on the ids it returns. It is not wired into `ResidencyManager`, so budgets and residency states are unchanged.
2. **Edges (AST-01).** `add_dependency` rejects unknown ends, self edges and cycles with `AssetError`. `closure(id)` is the id and its transitive dependencies, dependencies first, siblings in `AssetId` order, so the result is stable.
3. **Lifetime classes (AST-02).** `Global`, `Level`, `Transient`, distinct from `AssetClass` (a memory budget class). `release_class(life)` releases every asset of the class whose dependents are all released too (fixpoint), returned dependents first. An asset with a live dependent outside the released set stays until a later call. Release never cascades into other classes.
4. **Post-load hook (AST-03).** `mark_loaded` then `run_post_load(hook)` calls the hook once per asset, after every one of its dependencies' hooks, in closure order. Assets not yet ready wait for a later call.
5. **Reference patching by id** is not needed: references are `AssetId`s and stay valid across loads.

## Alternatives Considered

- Reference counts on handles: hides cycles and makes release order depend on drop order; not deterministic.
- Folding edges into `ResidencyManager`: couples budgets and residency state machine to composition before a consumer exists.

## Consequences

- Callers keep the graph and the residency manager in step (add on track, release the returned ids through `begin_evict`).
- Closure recursion depth equals the longest dependency chain.
- Untyped edges: no distinction between a hard and a soft dependency.

## Evidence

`engine-assets` `graph::tests`: stable dependencies-first closure, cycle/unknown/has-dependents errors, shared asset surviving a class release, dependents-first release order, post-load once and in order.
