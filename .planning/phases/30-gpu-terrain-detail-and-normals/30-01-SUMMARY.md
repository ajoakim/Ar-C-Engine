---
phase: 30
plan: 1
requirements-completed: [TER-02, TER-06]
commit: 8e0ab57
---

# 30-01 Summary

Generic compute program runner and resident outputs (no planet types).

**Built.** GPU-free `ComputeProgram`, `ProgramBinding`, `ProgramBuffer`, `ProgramPass`, `ProgramRun`, `ResidentStats` in `engine-render`; on `WgpuBackend`: `run_program` (blocking), `submit_program_resident` (non-blocking, outputs kept under a byte budget with `STORAGE | VERTEX | COPY_SRC | COPY_DST`, no readback), `program_resident_read`, `program_resident_release`, `program_resident_stats`, `program_timing`, `program_supported`. `Kernel` takes an entry-point name (`KernelCache::get_entry`); existing kernels untouched. `ARC_GPU_CAPS=none` reports programs unsupported.

**Files.** `crates/engine-render/src/program.rs`, `crates/engine-render-wgpu/src/program.rs`, `backend.rs`, `compute.rs`, SDK re-exports, `crates/engine-render-wgpu/tests/program_gpu.rs` (scale-add test kernel against its CPU computation on the software and hardware adapter, budget refusal, release, timing notice).

**Deviations.** None recorded. Evidence for the verdicts: ADR-0045 (program runner paragraph).
