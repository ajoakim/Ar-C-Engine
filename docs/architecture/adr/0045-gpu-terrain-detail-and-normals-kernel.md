# ADR-0045: GPU terrain detail and normals kernel

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: TER-01 to TER-06 / Phase 30
- Related: ADR-0020 (generator v3 and height-derived normals), ADR-0021 (dataset detail), ADR-0035 (compute framework), ADR-0044 (tile payload and residency)

## Context

The CPU mesh builder (`build_patch_data`) is the truth: collision, `surface_radius_at`, caches and every golden call it. A GPU path may only be cosmetic and must match it within a stated tolerance, fall back to it on any failure, and justify its default by measurement.

## Decision

**Scope (TER-01).** `planetary-core::gpu_detail` (WGSL in `gpu_detail.wgsl`) evaluates only the local, separable layers: mode 0, generator v3 `detail` (14 octave fBm) and `hills` (4 octaves) with the CPU terms folded into one per-node constant `c0` (`height = max(c0 + detail*w_d + hills*w_h, sea) + offset`); mode 1, the dataset arm's warped, ridged invented detail over the CPU gate (the district field is computed on the GPU). Both modes also produce origin-relative positions and height-derived normals (grid stencil inside, face-independent border stencil with 4 tap nodes per border vertex). Base, mask, ridge, mountain belts, craters, basins, lineae, dataset sampling and gating, uv, colour and morph targets stay on the CPU. Generator versions below 3 are left to the CPU.

**Precision.** No f64 in WGSL. u64 hashing is emulated on `vec2<u32>` (identical integer hash, 24-bit unit floats instead of 53). Noise coordinates are double-single (hi/lo) pairs formed on the CPU in f64, octave scaling is exact. Heights are carried relative to a per-tile reference (the centre node's `c0`); positions are `rel0 + h_rel * d` with `rel0 = (R + href) * d - origin` formed on the CPU in f64. A GPU-side error-free product was tried and dropped: WGSL `fma` need not be fused and compilers fold the split.

**Program runner (TER-02, TER-06).** `engine-render` gains GPU-free `ComputeProgram`, `ProgramBuffer`, `ProgramPass`, `ProgramRun`; `WgpuBackend` gains `run_program` (blocking), `submit_program_resident` (non-blocking, outputs kept under a byte budget with `STORAGE | VERTEX | COPY_SRC | COPY_DST`, no readback), `program_resident_read`, `program_resident_release`, `program_resident_stats`, `program_timing` and `program_supported`. `Kernel` takes an entry-point name (`KernelCache::get_entry`). `ARC_GPU_CAPS=none` disables programs.

**Parity table (TER-03).** `GPU_DETAIL_PARITY`: height abs 0.005 m + rel 2e-6; position abs 0.01 m + rel 4e-7; normal abs 1e-3 plus `NORMAL_HEIGHT_ERR_M / spacing` (`parity_table`). Measured on the software adapter (WARP) and the Intel Arc B580 (Vulkan), which agree: procedural arm (earthlike, rocky, desert, ice, levels 0 to 22, face edges) height at most about 0.002 m, normal at most 1.4e-3 on earthlike and 2e-2 at level 22 (0.02 m spacing, inside the scaled tolerance); dataset arm (fixture and real `gebco-l6s`, invented detail up to 18 m) height at most 0.00024 m, normal at most 1e-6. Offscreen lit renders of CPU against GPU grids (orbit, limb, near; earthlike, rocky, desert, ice; both adapters) differ by at most 1 channel level (4 on one WARP orbit frame), zero pixels above the test threshold; they were viewed (`target/phase30/`). Not produced by the GPU: morph targets (parent-level CPU data) and uv.

**Benchmark and verdict (TER-05).** Intel Arc B580, release, best of 3, per tile (n = 32 procedural, n = 16 dataset): CPU `build_patch` data 3.7 ms (earthlike), 5.6 to 6.1 ms (rocky), 3.1 to 3.4 ms (dataset). GPU path, preparation + dispatch + readback, batch 32: 2.5 ms (earthlike), 4.5 to 4.7 ms (rocky), 2.7 to 2.9 ms (dataset); batch 1: 4.7 to 6.6 ms (dispatch latency dominates). Kernel only: 0.036 ms per tile (procedural), 0.003 to 0.006 ms (dataset). The CPU preparation of the non-ported layers is 1.3 to 4.5 ms per tile and is the remaining cost. Verdict: the kernel is cheap but the end-to-end win is 1.2x to 1.5x at batch 32 and a loss at batch 1, and it adds a blocking wait in this API. **`DEFAULT_ON = false`**; `ARC_GPU_TERRAIN=1` opts in. Revisit when the non-blocking resident path is wired into streaming (Phase 32) and more layers are ported.

**Flag and fallback (TER-06).** `generate_grids` runs through `run_with_fallback` and returns a `GpuDetailReport` with `gpu terrain: CPU fallback (reason)` for flag off, no compute, unsupported generator or a failed dispatch; the CPU twin output is returned unchanged.

## Consequences and limitations

TER-04 holds: the only edit to existing arithmetic is a pure split of `DatasetArm::detail_at` (identical operation order); goldens are unchanged. TER-02 is partial: resident outputs exist, but binding them into the interleaved `PosNormalUv` vertex needs uv and colour (Phases 31 and 32). TER-03 is partial: morph targets and uv are CPU only. Nothing is wired into streaming.
