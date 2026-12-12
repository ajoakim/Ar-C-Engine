# 49-01 Summary

Shipped:
- `engine_assets::ManagedAssets`: graph and residency in step (closure requests, `DependencyNotReady`, `HasDependents` guard on evict, `release_class` through residency with accounting back to zero).
- `engine_world::load_scene_checked` and `SceneError::MissingAssets` (all unknown ids, sorted, once).
- `conventional_3d::lab_assets` (`load_sheet_assets`, `LoadedSheet::{resolver, release, state}`); `load_sheet_slots` delegates; the live viewer releases the old sheet's assets on each load; `LabError::Asset`.
- ADR-0064, amendments to ADR-0058 and ADR-0059, sdk-usage.

Gaps: no GPU-upload coupling to the graph; a file used by two slots is parsed twice; a residency error in `release_class` can leave the two structures out of step.
