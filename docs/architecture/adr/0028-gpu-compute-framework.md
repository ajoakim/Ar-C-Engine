# ADR-0028: GPU compute framework, capability negotiation and GPU culling

- Status: proposed
- Date: 2026-11-29
- Requirement/Phase: Phase 16 (GPU offload), plan 16-02

## Context

The user goal is to move CPU work to the GPU. Plan 16-01 profiled first (`.planning/research/gpu-offload-profile.md`): main-thread CPU is about 7 ms per frame, the GPU only 2.3 to 3.7 ms, and the data-parallel slices are small. The engine runs on wgpu: Vulkan, DX12 and Metal have compute and indirect draws, GL has limits.

## Decision

1. **Core, not planetary.** `engine-render` holds backend-agnostic types (`GpuCapabilities`, `CullFrame`, `CullBound`) and the CPU twin of each kernel (`cull_visible`, the same `f32` arithmetic as the shader). `engine-render-wgpu::compute` holds the wgpu side: capability negotiation from the adapter and device (`compute`, `indirect`, `timestamp_query`, indirect first instance, multi-draw, workgroup and storage limits, `software`), a non-blocking `AsyncReadback` ring, and the `GpuCuller` kernel (`shaders/cull.wgsl`). Pass timings use the timestamp ring of plan 16-01 (`gpu_cull_ms`).
2. **Capability negotiation and fallback.** `RenderBackend::capabilities()` (default: nothing) reaches apps through `SceneState::caps`. An app uses a GPU path only if `caps.gpu_cull()`; otherwise its CPU path runs unchanged. The null backend and adapters without compute report nothing.
3. **The CPU stays the truth.** The cull kernel only decides what to draw. It feeds nothing back; selection, residency, streaming and collision stay on the CPU. Parity is tested: GPU against the `f32` twin (0 differences in 24000 seeded items), and GPU against the exact `f64` CPU test on real hex cells (never culls a cell the exact test keeps; 0.27 percent extra cells kept at the horizon edge, from a `2e-6` cosine slack and a 4 m sphere pad).
4. **First workload: `--gpu-cull` (off by default).** `SceneState::cull_bounds` and `cull_frame` carry one static bound per item; the backend runs one compute pass writing indexed indirect arguments (instance count 0 or 1) and the scene pass draws with `draw_indexed_indirect`. The terrain system skips its CPU horizon and frustum test when the flag is on and the adapter can run the kernel.
5. **No-regret CPU changes found by the profile (default on):** one batched write of the per-draw uniforms instead of one `write_buffer` per draw, and skipping redundant `set_pipeline` and `set_index_buffer` calls. `ARC_PER_DRAW_UNIFORMS=1` restores the old upload for A/B.

## Consequences

- Measured (Arc B580, `flight.path`, 60 Hz real-time replay): batched uniforms cut the per-draw upload from 0.99 to 0.08 ms per frame. `--gpu-cull` is a net loss: the kernel is 0.011 ms on the GPU, but without the CPU test the app submits every selected piece (731 draws instead of 237 on average), so scene encode rises from 0.10 to 0.26 ms, `queue.submit` from 0.98 to 1.69 ms and the GPU scene pass from 0.28 to 0.49 ms. Standalone, the kernel beats the CPU twin only above about 2000 items (0.013 vs 0.013 ms at 2000; 0.019 vs 0.136 at 20000). The flag stays off.
- GPU culling pays only when it removes CPU draw work, that is with pooled vertex/index buffers and `multi_draw_indexed_indirect` (native, optional; the CPU loop is the fallback). That is the recorded follow-up.
- Limits: the kernel needs compute and indirect execution (most GL adapters lack them); one pass with indexed draws only; cull statistics read back a few frames late; the horizon test is conservative by a slack, so at ground level it keeps cells up to a few km beyond the true horizon.
- Software adapters (WARP, lavapipe) are skipped by the GPU tests with a message; the HDR pipeline is known to crash WARP.
