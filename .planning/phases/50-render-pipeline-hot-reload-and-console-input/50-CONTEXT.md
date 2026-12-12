# Phase 50: Render pipeline hot reload and console input - Context

**Gathered:** 2026-12-12
**Status:** Executed (HOT-02 deferred)
**Mode:** Autonomous run; ROADMAP Phase 50, REQUIREMENTS HOT-01..03, ADR-0057, the Phase 47 deviation note (the lab shows a compute kernel's output, so HOT-03 covers the compute pass and the quad's lit pipeline).

<domain>
## Phase Boundary
`engine-render-wgpu` (`shader_reload.rs`, `pipeline.rs` `RenderSources`, `backend.rs`, `compute.rs`), `engine-sdk` (`ComputeRunner`), `conventional-3d` (`lab_live`), ADR-0065, docs. No planetary code, no new dependency.
</domain>

<decisions>
- Table pipelines (lit, unlit) reload; other render caches stay restart-only and are listed.
- Kernels built from concatenated files reload by containment.
- Directory list in the same env var; programmatic `watch_shaders` for tests and tools.
- Software adapters run the swap tests; the old skip was stale (WARP passes with FXC).
- Console widget (HOT-02, optional) dropped: the platform delivers no text input.
</decisions>

<deferred>
HOT-02 console widget (needs `InputEvent` text, overlay host routing, an app hook); render caches of post, fog, AO, TAA, shadow, OIT; per-file error line caps beyond 6.
</deferred>
