# Phase 22: Render graph carries the real frame - Context

**Gathered:** 2026-12-05
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 22, REQUIREMENTS GRAPH-01..06 and `.planning/research/engine-architecture-review.md` section 2.1. No user prompts.

<domain>
## Phase Boundary

Every pass of the real frame (HDR post, atmosphere, bloom, composite, GPU cull, ray-tracing passes) is a declared render-graph pass with typed resources. `engine-render` stays free of GPU API types (only `engine-render-backend`/wgpu crates touch wgpu). Engine core stays planet-independent.
</domain>

<decisions>
## Implementation Decisions

- Migrate passes one at a time; after each migration the image-diff goldens for the reference views must be unchanged. Image goldens are per-machine hardware-adapter output here (WARP crashes on the planetary pipeline), so compare against goldens captured on this machine BEFORE the first migration, plus the CPU-side hashes.
- Transient texture pooling and a history resource that survives across frames (for the later denoiser).
- A pass disabled by flag removes itself and any pass that only fed it, with no validation errors (dead-pass culling by reachability from outputs).
- GPU time per graph pass name feeds the existing overlay.
- Keep it simple: no abstractions without a current user (CLAUDE.md); no new dependencies; no ECS.

### Claude's Discretion
Graph API shape, resource handle types, file layout, test layout; research doc section 2.1 is the design guide.
</decisions>

<code_context>
## Existing Code Insights
Existing render graph skeleton in `crates/engine-render`, wgpu backend in `crates/engine-render-wgpu`, frame passes in planetary-app and the HDR chain from Phase 15, GPU cull and RT from Phase 16. Cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/ anywhere.
</code_context>

<specifics>
## Specific Ideas
Capture the golden baseline first (plan 22-01) before any migration.
</specifics>

<deferred>
## Deferred Ideas
Compute framework and capability negotiation (Phase 23), GPU-driven rendering (Phase 24), denoiser itself.
</deferred>
