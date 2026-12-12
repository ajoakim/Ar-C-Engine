# ADR-0064: Asset graph drives residency, scene asset check, lab wiring

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: WIR-01..03 / v1.9 Phase 49
- Related: ADR-0058, ADR-0059 (both amended), ADR-0063

## Context

ADR-0059 left `AssetGraph` unconnected to `ResidencyManager`, and ADR-0058 scene loads accepted any asset uuid. ADR-0063 made scene ids and lab ids the same `AssetId` of the path below `assets/` but nothing resolved them.

## Decision

1. **`ManagedAssets` (WIR-01).** A wrapper in `engine-assets` owning an `AssetGraph` and a `ResidencyManager`; neither type changed beyond `AssetGraph::contains`. `add` tracks in both. `request_closure(id)` requests the unloaded part of the closure, dependencies first. `begin_generating` returns `AssetError::DependencyNotReady` while a direct dependency has no CPU data, so loads respect closure order. `evict` returns `HasDependents` under a resident dependent. `release_class(life)` takes the graph's release set (dependents first, shared assets kept) and frees each through residency: in-flight loads are cancelled, `CpuReady`/`GpuResident` go through `begin_evict`/`finish_evict`, then the asset is untracked, so byte accounting returns to zero.
2. **Scene check (WIR-02).** `engine_world::load_scene_checked(text, frames, exists)` runs `load_scene`, then reports every asset uuid for which `exists` is false as one `SceneError::MissingAssets(Vec<Uuid>)` (sorted, deduplicated). engine-world takes a closure over `Uuid`, so it does not depend on engine-assets.
3. **Lab (WIR-03).** `conventional_3d::lab_assets::load_sheet_assets` registers each named material (`materials/<name>`) and each model slot (`models/<file>`) with `Lifetime::Level`. A model wearing a named material depends on it. A model whose file has no material discovers that dependency after loading and adds it then. Loads run `Requested`, work, `begin_generating` with the real byte count, `CpuReady`; a failing load leaves the asset `Failed` and the error is the typed `LabError`. `load_sheet_slots` is now a thin wrapper. The live viewer keeps the `LoadedSheet` and releases it before the next sheet loads. `LoadedSheet::resolver` is a resolver for `load_scene_checked`, so a scene and a sheet that name the same file agree (ADR-0063).
4. `engine-sdk` re-exports `ManagedAssets`, `ResidencyManager`, `ClassBudget`, `AssetClass`, `ResidencyState`, `Uuid` and the scene functions, so extensions stay SDK-only.

## Alternatives Considered

- Folding the graph into `ResidencyManager`: still rejected (ADR-0059), the wrapper keeps both testable alone.
- Resolving scene ids against files on disk in engine-world: would put filesystem knowledge in a core crate.

## Consequences

- GPU upload steps (`try_begin_upload`, `complete_upload`) are reachable through `residency_mut` and are not coupled to the graph; the lab has no GPU residency of its own (the pass packs buffers per run).
- `release_class` drops graph nodes before freeing residency; a residency error leaves later ids untracked-in-graph but still tracked in residency.
- A sheet that names the same file in two slots loads the file twice (once tracked).

## Evidence

`engine-assets` `managed::tests` (closure order and wait, dependency kept under dependent, release through residency with a shared asset surviving and accounting at zero, in-flight cancel); `engine-world` `checked_load_reports_every_missing_asset_once`; `conventional-3d` `tests/lab_assets.rs`.
