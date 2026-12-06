# Phase 24: GPU-driven rendering - Context

**Gathered:** 2026-12-05
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 24, REQUIREMENTS DRAW-01..05, Phase 22 (frame graph, ADR-0034) and Phase 23 (caps, compute `Kernel`, GPU timing, ADR-0035). No user prompts.

<domain>
## Phase Boundary

Many instances render with a handful of draws: CPU instancing first, then GPU frustum/distance culling into indirect draws, optional multi-draw, and HZB occlusion (off by default). The conventional scene (not the planet) is the showcase: 100k instances of a mesh with a bounded draw count. Engine core stays planet-independent; `engine-render` GPU-type-free; no ECS.
</domain>

<decisions>
## Implementation Decisions

- Order: CPU instancing and instance data first (DRAW-01), then GPU cull into an indirect draw buffer built on the Phase 23 `Kernel`/`ComputeWorkload` with CPU twin and parity test (DRAW-02, flag off falls back to CPU path), then multi-draw indirect only when the capability exists AND a benchmark justifies it (DRAW-03; if the benchmark does not justify it, keep it unused and record the numbers), then HZB depth pyramid and occlusion culling, off by default (DRAW-04), then per-pass GPU timings for cull, depth pyramid and draw published (DRAW-05).
- All new passes are declared frame-graph passes (Phase 22); capabilities with fallbacks come from `caps.rs` (first-instance, multi-draw, subgroups were declared in Phase 23 and are now consumed).
- Existing planet and conventional goldens must stay bit-identical unless a plan deliberately changes a path, which it must not by default (new features are off or additive).
- Simplicity (CLAUDE.md): no abstractions without a current user; no new dependencies; no ECS.
- Benchmarks: criterion benches may be added; never run `cargo bench --benches`.

### Claude's Discretion
Instance data layout, cull kernel shape, HZB format, test scene, file layout.
</decisions>

<code_context>
## Existing Code Insights
`crates/engine-render` (graph, GPU-type-free), `crates/engine-render-wgpu` (backend, frame_graph.rs, caps.rs, compute Kernel, gpu_timing.rs, overlay.rs), conventional example `basic_scene`. Cargo target dir C:/development/gate-target; no push by agents; never name the reference game of local-research/ anywhere.
</code_context>

<specifics>
## Specific Ideas
Confirm Phase 22/23 baselines first. Render and VIEW the 100k-instance scene and an HZB test scene.
</specifics>

<deferred>
## Deferred Ideas
Virtualized geometry (999.11), GPU generation (999.5), surface props and foliage (999.8), GPU simulation (999.6).
</deferred>
