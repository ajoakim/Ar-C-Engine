# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-06
**Milestone:** v1.3 Renderer foundations
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule for every requirement below: GPU-facing types stay in `engine-render-wgpu`, the graph and framework traits stay GPU-type-free in `engine-render`, nothing here depends on planetary topology (the planetary extension is only a consumer), and no ECS, physics or scripting is introduced. Every GPU path keeps a CPU fallback and is off by default until a benchmark shows a win. Design sources: `.planning/research/advanced-engine-roadmap.md` (GC1, GC3, GC4, GC12, GC13, A1, A2) and `.planning/research/engine-architecture-review.md` (section 2.1).

## v1.3 Requirements

### GRAPH: Render graph carries the real frame (Phase 22, backlog 999.16)
- [x] **GRAPH-01**: A developer declares each render pass in the graph with its read and write resources, and the graph is the only way a pass is scheduled
- [ ] **GRAPH-02**: Graph resources carry size, format and a lifetime class (transient, persistent, imported, history); transient textures are pooled and reused across passes (partial after Phase 22: the planner realises sharing only for the glare/bloom levels, see ADR-0034)
- [x] **GRAPH-03**: HDR post, atmosphere, bloom and composite run as declared graph passes, migrated one pass at a time with image-diff goldens unchanged
- [x] **GRAPH-04**: The GPU cull pass and the ray tracing passes are declared graph passes; history resources are available to a temporal denoiser
- [x] **GRAPH-05**: A pass can be disabled by a per-pass flag, and passes whose outputs nobody reads are culled from the compiled graph
- [x] **GRAPH-06**: GPU timing is reported per graph pass name in the diagnostics snapshot and overlay

### CAP: Capability negotiation (Phase 23, backlog 999.3)
- [x] **CAP-01**: One place requests optional wgpu features and limits at device creation and exposes a capabilities struct
- [x] **CAP-02**: Each optional capability (timestamp queries, multi-draw indirect, subgroups, ray query) has a defined fallback, and the default path never requires a native-only feature
- [x] **CAP-03**: The overlay and telemetry report the adapter, backend and negotiated capabilities

### COMP: Compute framework and parity harness (Phase 23, backlog 999.3)
- [x] **COMP-01**: A compute-pass abstraction (pipeline cache, bind groups, buffer pool, dispatch and indirect dispatch, scratch allocator) lives in the render backend and the Phase 16 GPU cull kernel is ported onto it
- [x] **COMP-02**: A parity harness runs a seeded input through a CPU function and its GPU twin on the headless software adapter and asserts a per-field tolerance table
- [x] **COMP-03**: Compute workloads declare a CPU fallback trait and degrade to it when the capability is missing, without changing results beyond the tolerance

### PROF: GPU profiler (Phase 23, backlog 999.3)
- [ ] **PROF-01**: Timestamp queries wrap every graph pass and compute dispatch and feed the diagnostics snapshot (partial after Phase 23: every pass and the cull dispatch; the RT and denoise internal dispatches are timed only within their graph pass)
- [x] **PROF-02**: When timestamp queries are unsupported, the profiler falls back to CPU timers and says so in the overlay

### DRAW: GPU-driven rendering (Phase 24, backlog 999.4)
- [x] **DRAW-01**: A developer submits many instances of one mesh and material through a CPU instancing path that issues one draw per bucket
- [x] **DRAW-02**: Frustum and distance culling run in compute and write an indirect draw buffer, with a CPU twin for fallback and parity tests (`draw_indexed_indirect` as the portable baseline)
- [x] **DRAW-03**: Multi-draw indirect is used only when the capability is present, and is benchmarked against per-bucket indirect draws before being enabled by default
- [x] **DRAW-04**: A depth pyramid (HZB) is built from the reversed-Z depth buffer and a two-phase occlusion cull uses it, off by default
- [x] **DRAW-05**: The conventional reference scene renders at least 100k instances through the GPU-driven path, with timings published per pass, and the result matches the CPU path within tolerance

## Future Requirements

- GPU culling for planet terrain patches beyond the Phase 16 kernel, pooled vertex/index buffers (16-04f)
- GPU generation and streaming, GPU simulation and skinning (backlog 999.5, 999.6)
- Dynamic BVH, debug draw, material variant strategy, shader hot reload (backlog 999.17 to 999.19, 999.26)
- Shadows, PBR, TAA and the rest of the remaining 999.x backlog

## Out of Scope

| Feature | Reason |
|---------|--------|
| Async compute / second queue | No portable second queue in wgpu (GC2) |
| Cluster / virtualized geometry | Long-term research (999.11) |
| ECS, physics, scripting | Remain out of scope; ADR-0017 |
| GPU results in golden hashes | Float order differs across vendors; CPU stays the truth |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| GRAPH-01, GRAPH-03 to GRAPH-06 | Phase 22 | Complete |
| GRAPH-02 | Phase 22 | Partial (declared resources and slot plan done; pooling realised for glare/bloom only) |
| CAP-01 to CAP-03 | Phase 23 | Complete |
| COMP-01 to COMP-03 | Phase 23 | Complete |
| PROF-01 | Phase 23 | Partial |
| PROF-02 | Phase 23 | Complete |
| DRAW-01 to DRAW-05 | Phase 24 | Complete |

**Coverage:** 19 requirements, 19 mapped, 0 unmapped.
