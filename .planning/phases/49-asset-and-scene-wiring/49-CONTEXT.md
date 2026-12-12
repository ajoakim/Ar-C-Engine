# Phase 49: Asset and scene wiring - Context

**Gathered:** 2026-12-12
**Status:** Executed
**Mode:** Autonomous run; ROADMAP Phase 49, REQUIREMENTS WIR-01..03, ADR-0058/0059/0063.

<domain>
## Phase Boundary
`engine-assets` (`managed.rs`, `AssetGraph::contains`, `DependencyNotReady`), `engine-world` (`load_scene_checked`), `engine-sdk` re-exports (plus the `uuid` dependency, already in the lock), `conventional-3d` (`lab_assets.rs`, `lab_live`), ADR-0064 and amendments of 0058 and 0059. No GPU code, no planetary code.
</domain>

<decisions>
- Wrapper type instead of changing `ResidencyManager` or `AssetGraph` (ADR-0059 rationale kept).
- Scene check takes `Fn(Uuid) -> bool` so engine-world needs no engine-assets dependency; optional by a separate function.
- Lab materials and models are `Lifetime::Level` assets; the viewer releases the previous sheet before loading the next.
</decisions>

<deferred>
GPU upload coupling to the graph; hard versus soft dependencies; resolving scene ids against files on disk; `Lifetime::Global` for starter materials.
</deferred>
