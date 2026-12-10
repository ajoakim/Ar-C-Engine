---
phase: 30
plan: 4
requirements-completed: [TER-05, TER-06]
commit: 0b302c9
---

# 30-04 Summary

Flag, fallback, benchmark and verdict.

**Built.** `ARC_GPU_TERRAIN` flag, `generate_grids` / `gpu_patch_vertices` through `run_with_fallback` with a `GpuDetailReport` notice (`gpu terrain: CPU fallback (reason)`) for flag off, no compute, unsupported generator or a failed dispatch; benchmarks `planetary-core/tests/gpu_detail_bench.rs` and `planetary-dataset/tests/gpu_detail_bench.rs`; the viewed render comparison `planetary-app/tests/gpu_detail_review.rs`.

**Numbers (ADR-0045, Arc B580, release, best of 3, per tile).** CPU `build_patch` data 3.7 ms (earthlike), 5.6 to 6.1 ms (rocky), 3.1 to 3.4 ms (dataset). GPU preparation + dispatch + readback: batch 32 2.5 ms (earthlike), 4.5 to 4.7 ms (rocky), 2.7 to 2.9 ms (dataset); batch 1 4.7 to 6.6 ms. Kernel only 0.036 ms per tile (procedural), 0.003 to 0.006 ms (dataset); CPU preparation of the non-ported layers 1.3 to 4.5 ms dominates.

**Verdict.** 1.2x to 1.5x at batch 32, a loss at batch 1, and a blocking wait in this API: `DEFAULT_ON = false`, `ARC_GPU_TERRAIN=1` opts in.
