---
phase: 31
plan: 03
---

# 31-03 Summary

Parity, fallback, flag and benchmark (COL-02, COL-03). `tests/gpu_colour_parity.rs`: the kernel matches the CPU twin per channel (`GPU_COLOUR_PARITY`, abs 2 byte levels) on synthetic extreme inputs (all cover classes, steep slopes, shorelines, texel sizes 0.01 m to 3 km) and on earthlike/rocky/desert/ice patches (levels 1 to 18): measured max difference 1 on the Intel Arc B580 (Vulkan), 0 on WARP (Dx12); storage texture and buffer outputs agree (max 1 byte, 0 on WARP); a changed rule value is followed by GPU and CPU together and changes the output. `tests/gpu_colour_fallback.rs`: `ARC_GPU_COLOUR` off by default, no compute, all-off caps (buffer output) and a failed dispatch return the CPU twin with `gpu colour: CPU fallback (reason)`; inputs are never mutated. `tests/gpu_colour_bench.rs` (release, `ARC_GPU_COLOUR_BENCH=1`): CPU 0.74 to 0.81 ms per 64x64 tile; Arc B580 end-to-end 2.5 ms (batch 1, first dispatch), 0.87 (batch 1 warm), 0.16 (8), 0.08 (32) per tile, kernel 0.03 / 0.008 / 0.006 ms; WARP 6 to 7 ms per tile. Verdict: a win of 5x to 10x on hardware at batch 8 and over, a loss at batch 1 and on software; `DEFAULT_ON = false` until Phase 32 consumes tiles non-blockingly.
