# Phase 54: CPU renderer performance - Context

**Gathered:** 2026-12-12
**Status:** Planned
**Mode:** Autonomous run; ROADMAP Phase 54, REQUIREMENTS PERF-01..03, ADR-0061/0063/0067. Preceded by a debt fix demanded by the standing no-workarounds rule: the 32-level reference parity bound of Phase 53.

<domain>
## Phase Boundary
`conventional-3d` (`lab.rs`, `lab_mesh.rs`, new `lab_bvh.rs`, `lab_gpu.rs`, `lab_pbr.wgsl` for the coverage test only, `lab_live.rs`, example `material_lab`), tests, ADR-0068 and ADR-0069, docs.
</domain>

<decisions>
- Parity debt first: root-cause, fix, restore the 2-level bound (ADR-0068): integer silhouette coverage on both renderers; the full-size sheet is checked against a measured CPU-vs-CPU noise floor.
- Threads through `engine-jobs` (no rayon): bands of 16 rows, `Arc` inputs, `render_sheet` stays the single-thread reference.
- BVH on the CPU only; the GPU keeps its brute-force loop and the 20 000 triangle cap.
- Timing only in `tests/lab_perf_bench.rs`.
</decisions>

<deferred>
GPU BVH, tile-based work stealing finer than bands, mips and environment lighting (Phase 55).
</deferred>
