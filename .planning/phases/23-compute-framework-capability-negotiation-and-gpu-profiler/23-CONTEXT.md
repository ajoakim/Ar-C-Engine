# Phase 23: Compute framework, capability negotiation and GPU profiler - Context

**Gathered:** 2026-12-05
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 23, REQUIREMENTS CAP-01..03, COMP-01..03, PROF-01..02, Phase 22 outputs (ADR-0034, frame graph, name-keyed GPU timing) and `.planning/research/engine-architecture-review.md`. No user prompts.

<domain>
## Phase Boundary

One compute-pass abstraction, one place that negotiates optional GPU features with fallbacks, and per-pass/per-dispatch GPU timing, so later phases (24: GPU-driven rendering) are measured. Engine core stays planet-independent; `engine-render` stays GPU-type-free; wgpu types stay in `engine-render-backend` / `engine-render-wgpu`.
</domain>

<decisions>
## Implementation Decisions

- Capabilities struct negotiated once at device creation (timestamps, ray query, indirect-first-instance, multi-draw, etc.), each with an explicit fallback; visible in telemetry and the overlay. The default path must start on an adapter lacking every optional feature (test with a forced all-off capability set).
- Compute abstraction: a small compute-pass type that plugs into the Phase 22 frame graph; the Phase 16 GPU cull kernel is migrated onto it with unchanged output (bit-identical vs its CPU twin and Phase 22 baselines).
- Parity test: a GPU kernel vs its CPU twin on the headless software adapter within a documented tolerance. Note WARP crashes on the planetary pipeline here; the compute parity test must use a compute-only path that works on the available software adapter, or skip with a printed notice if none works (record it).
- Profiler: per-pass and per-dispatch GPU timings in the snapshot; when timestamps are unsupported fall back to CPU timers with a visible notice in the overlay.
- Simplicity (CLAUDE.md): no abstractions without a current user; no new dependencies.
- Goldens are per-machine hardware output (Intel Arc B580); Phase 22 baselines must stay bit-identical.

### Claude's Discretion
API shape, file layout, test layout, which capability flags are negotiated beyond those used today.
</decisions>

<code_context>
## Existing Code Insights
Phase 22 frame graph in `crates/engine-render` and `crates/engine-render-wgpu` (`frame_graph.rs`, `gpu_timing.rs`, `overlay.rs`); GPU cull from Phase 16 (`run_cull_kernel`, currently outside the graph, tests and benches only). Cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push by agents; never name the reference game of local-research/ anywhere.
</code_context>

<specifics>
## Specific Ideas
Capture/confirm baselines first, as in Phase 22 plan 22-01.
</specifics>

<deferred>
## Deferred Ideas
GPU-driven rendering (Phase 24), multi-adapter and macOS verification, transient pooling beyond glare/bloom (GRAPH-02 remainder).
</deferred>
