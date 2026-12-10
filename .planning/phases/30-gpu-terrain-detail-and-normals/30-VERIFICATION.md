# Phase 30 verification

Written retroactively in v1.6 Phase 33 (the original close had none). Evidence is ADR-0045, the Phase 30 commits (cffa0ec to 78add70), the test files named below and the later gates that kept the goldens unchanged (Phases 31 and 32 verifications). Numbers are copied from ADR-0045; nothing here is a new measurement.

| Requirement | Status | Evidence |
|---|---|---|
| TER-01 | complete | `planetary-core/src/gpu_detail.rs` and `gpu_detail.wgsl` (generator v3 detail and hills, dataset invented detail over the CPU gate); ADR-0045 "Scope" |
| TER-02 | complete for positions and normals (finished in Phase 32) | resident outputs and `submit_program_resident` (`engine-render-wgpu/tests/program_gpu.rs`); the binding into the draw vertex came with the Phase 32 scatter (`32-VERIFICATION.md`) |
| TER-03 | partial | `GPU_DETAIL_PARITY` and `planetary-core/tests/gpu_detail_parity.rs`, `planetary-dataset/tests/gpu_detail_parity.rs`: height, position and normal pass on WARP and the Arc B580 (height at most about 0.002 m procedural, 0.00024 m dataset); morph targets and uv are not produced by the GPU (v1.6 Phase 34) |
| TER-04 | complete | the only edit to existing arithmetic is the pure `detail_at` split (identical operation order); rocky, desert, dataset and mesh goldens unchanged in this phase and in the Phase 29, 31 and 32 gates |
| TER-05 | complete (verdict, no win) | `gpu_detail_bench.rs` in core and dataset; ADR-0045 "Benchmark and verdict": kernel 0.036 ms per tile, end-to-end 1.2x to 1.5x at batch 32, a loss at batch 1; `DEFAULT_ON = false` |
| TER-06 | complete | `run_with_fallback` and `GpuDetailReport` notice for flag off, no compute, unsupported generator, failed dispatch; `ARC_GPU_CAPS=none` reports programs unsupported; all-CPU runs in the Phase 32 gates |

Partial or not done:

- TER-03: morph targets and uv stay CPU-produced.
- WARP skips detail parity since 78add70 (its shader compiler crashes on the kernel; `docs/limitations.md`); only the Arc B580 runs the full set, so CI cannot show a parity pass.
- A dedicated shared-border seam unit test was not added; seams were checked on the viewed multi-patch renders (orbit, limb, near; `target/phase30/`, local, not in git).
- Hex topology has no GPU kernel (the flag prints a notice and changes nothing).
- No `30-VALIDATION.md`, no code review (REVIEW.md) for this phase.

Gate recorded at the time of the close (d47e35b, from the plan's must-haves): fmt, clippy -D warnings, `cargo xtask check-deps`, xtask docs_policy and the crate tests; goldens re-run after the final edit. This file does not re-run them.
