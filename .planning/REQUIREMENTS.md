# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-09
**Milestone:** v1.6 GPU cell completion and debt cleanup (SHIPPED 2026-12-10, archive: milestones/v1.6-REQUIREMENTS.md)
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule for every requirement below (unchanged from v1.5): the CPU function stays the single source of truth for collision, gameplay, goldens and cache contents, and existing CPU goldens stay unchanged; a GPU result is cosmetic and must match its CPU twin inside a stated per-field tolerance (`Tolerance`/`compare_field`, ADR-0035), never entering a golden hash; generation and streaming stay asynchronous and render never waits on them (HLD 12.8); GPU-facing types stay in `engine-render-wgpu` and `engine-render` stays GPU-type-free; planet-specific rules live only in the planetary extension crates, generic helpers enter the core compute framework only when they have no planet types; positions are reduced to camera-relative f32 on the CPU before dispatch; every GPU path is off by default until a recorded benchmark shows a win, has a CPU fallback (`ARC_GPU_CAPS=none` gives the all-CPU path) and every GPU test skips on software and paravirtual adapters instead of failing.

Scope note: v1.6 closes the v1.5 carry-over (audit `milestones/v1.5-MILESTONE-AUDIT.md`, backlog 999.35). The hex-topology GPU kernel stays out (cube only, as in v1.5) unless a phase finds it cheap.

## v1.6 Requirements

### DRAW: Synthesised colour reaches the draw path (Phase 33, closes COL-04)
- [x] **DRAW-01**: A generic compute kernel in `engine-render-wgpu` (no planet types) samples a kept packed-RGBA8 tile output at the grid vertices of a drawn mesh and writes the rgb bytes into one `Unorm8x4` vertex attribute on the GPU, leaving the alpha byte and every other word of the vertex untouched, behind a `ComputeHost` method with a default that refuses (fakes and the null backend are unaffected)
- [x] **DRAW-02**: The planetary GPU stage promotes a ready colour tile into the land-colour attribute of the drawn cell's vertex buffer when the mesh has the colour layout (dataset cells), after its fence signalled and never on a replaced buffer; meshes without that layout keep the CPU colour and count as skipped; nothing waits on the GPU
- [x] **DRAW-03**: A mesh-level pair comparison builds a real cell, runs the GPU colour tile and the pack-scatter, reads the vertex buffer back in a test, and compares every grid vertex colour with the CPU twin (`synth_tile` sampled at the same texel) within the stated tolerance; alpha (shoreline field) and all non-colour words are unchanged; the test skips on software, paravirtual and WARP-crashing adapters
- [x] **DRAW-04** (vertex rate; see ADR-0048): A reviewed offscreen render of the same views with CPU vertex colours and GPU-scattered colours is viewed by the executor and shows no seams and no LOD handover regression; the limitation that colour is consumed at vertex rate (not per fragment) is recorded in an ADR and `docs/limitations.md`; `ARC_GPU_CAPS=none` and the flag off give the unchanged CPU colours

### PROC: Process debt of v1.5 (Phase 33)
- [x] **PROC-01**: Phase 30 has a `30-VERIFICATION.md` (requirement table with evidence from ADR-0045, tests and later gates, partials named) and its five SUMMARY files carry real content (what was built, files, numbers, deviations) with `requirements-completed` frontmatter

### CELL: GPU-built cells (Phase 34, closes TER-03)
- [x] **CELL-01**: Morph targets (position and normal at the parent level) of a cube-sphere cell are produced by a GPU kernel from the same inputs as the CPU `morph` module, with a CPU twin and a per-field tolerance table, a parity test on software and hardware adapters, and the CPU morph output unchanged
- [x] **CELL-02**: The surface attribute (`uv`, the v1/v2/v3 climate and ramp rule) of grid vertices is produced by a GPU kernel from one shared rule table, with a CPU twin, tolerance and parity test
- [ ] **CELL-03** (partial, see ADR-0049: the whole-buffer comparison and the GPU-built buffer are done, the CPU mesh build is not skipped): With morph, uv, position, normal (and colour from Phase 33) all GPU-produced, a cell can be drawn from a GPU-built vertex buffer without the CPU mesh build for its grid vertices; a mesh-level pair comparison of the whole vertex buffer (every field) against the CPU `CellMesh` passes within the table; skirts and indices stay CPU
- [ ] **CELL-04** (partial: recorded reason, no consumer, see ADR-0049): A decode consumer: the dataset arm's quantised tile payload decoded by the Phase 29 kernel feeds the height input of the GPU cell build for dataset cells (or a recorded reason that it cannot), with the CPU decode as truth and the fallback on any failure

### E2E: Honest measurement (Phase 35)
- [x] **E2E-01**: The hitch and latency harness runs the scripted descent with CPU-only, GPU stage (Phase 32) and GPU-built cells, cold and warm, on cube and on a dataset, with render-thread CPU time per frame, worker CPU time and tiles-to-detail latency reported in `.planning/research/`, and the verdict states which flags (if any) become default
- [x] **E2E-02**: `appearance_handover*` and `dataset_descent_gate` run (release where slow) against both the CPU and GPU-built paths, or are reported not run with the reason
- [x] **E2E-03**: v1.6 closes with an audit; every v1.6 requirement is verified or recorded partial with its reason; ADRs for the milestone are accepted

## Future Requirements

- Per-fragment sampling of the colour tile array in the lit shader (needs a tile binding in the planetary draw pass), virtual texturing (999.11), KTX2 transcoding
- Hex-topology GPU kernels (no tiling of the hex lattice yet)
- GPU-resident vertex output without any CPU copy for skirts and indices, pooled buffers with multi-draw (16-04f)
- GRAPH-02, AO-01, VOL-02, sky-view table, per-archetype crater layouts (999.34)

## Out of Scope

| Feature | Reason |
|---------|--------|
| Replacing the CPU generator or making GPU output authoritative | CPU is the truth for collision, gameplay and goldens (ADR-0035) |
| GPU results in golden hashes or cache files | Float order differs across vendors |
| f64 in shaders | Core WGSL is f32 only; positions are reduced camera-relative on the CPU |
| GPU tree selection, LOD set building, streaming requests | Branchy, needs same-frame results |
| Blocking readback on the render path | Violates HLD 12.8 (tests may read back) |
| Changing the lit fragment shader's detail synthesis | Hand-tuned, golden-protected; v1.6 consumes colour at vertex rate only |
| Unrelated carry-over debt (AO-01, VOL-02, GRAPH-02, 999.34) | Not part of GPU cell completion |
| ECS, physics, scripting, editor | Remain out of scope; ADR-0017 |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| DRAW-01 to DRAW-04 | Phase 33 | Complete (DRAW-04 at vertex rate; per-fragment sampling deferred) |
| PROC-01 | Phase 33 | Complete |
| CELL-01, CELL-02 | Phase 34 | Complete |
| CELL-03 | Phase 34 | Partial (GPU-built vertex buffer verified word by word; the worker still builds the CPU mesh and the CPU draws first) |
| CELL-04 | Phase 34 | Partial (no decode consumer; reason recorded from source in ADR-0049) |
| E2E-01 to E2E-03 | Phase 35 | Complete (verdict: every --gpu-gen path stays default off, ADR-0050) |

**Coverage:** 12 requirements, all mapped to exactly one phase. Shipped 2026-12-10: 10 satisfied, 2 partial (CELL-03, CELL-04); see milestones/v1.6-MILESTONE-AUDIT.md.
