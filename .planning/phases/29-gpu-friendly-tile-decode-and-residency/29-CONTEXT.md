# Phase 29: GPU-friendly tile decode and residency - Context

**Gathered:** 2026-12-06
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 29, REQUIREMENTS DEC-01..05 and RES-01..04, backlog 999.5 (GC10), Phase 16 (GPU offload notes, `Kernel` first users), Phase 14 (ADR-0021 pack and codec), Phase 23 (compute framework, ADR-0035), Phase 28 (lazy compute modules, WARP-safe shaders). No user prompts. Baselines confirmed green before any edit: `engine-render-wgpu` `frame_baseline`, `instance_cull_parity`, `compute_parity` with default caps and with `ARC_GPU_CAPS=none`, planetary-app `frame_baseline_planet`, `cargo xtask check-deps`; dataset goldens re-run at the end of the phase.

<domain>
## Phase Boundary

A versioned quantised tile payload next to the existing pack codec, a generic decode kernel with a CPU twin in the compute framework, and generic slot residency (byte budget, array limit, LRU). The CPU output stays the truth: the LZ4 codec, packs, caches and every golden are unchanged. Nothing is wired into streaming yet (Phase 32); the new paths are building blocks that are off unless called. The engine core stays planet-independent and `engine-render` stays GPU-type-free.
</domain>

<decisions>
## Implementation Decisions

- **Where things live.** Payload format, CPU twin, tolerance helper and the `TileDecodeWorkload` are in `engine-render::tile_payload` (generic samples, no planet types, no GPU types). Pure slot bookkeeping is `engine-render::residency::SlotTable`. The kernel, `TileStore` (slot arrays as storage buffers) and timing are `engine-render-wgpu::tile_decode`, built lazily on `Kernel`/`KernelCache`/`BufferPool`. The dataset arm (`planetary-dataset::quant`) only maps `Tile` (i16 metres) to and from the payload with base = tile min and scale 1 (lossless). `engine-sdk` re-exports the payload API so the planetary app stays SDK-only.
- **DEC-01 payload.** Header `ATQT`, version 1, mode, nodes, f32 base and scale, data length; mode 0 absolute u16, mode 1 per-row u16 start plus i8 steps (only when every step fits, else mode 0). Fixed block layout padded to u32 words. A reader refuses unknown versions. No pack or index change: old packs load and hash unchanged by construction; a pack that stores the payload is deferred.
- **DEC-02/03 kernel and parity.** One invocation per row, workgroup y = tile, storage loops only (WARP-safe), no f64. Tolerance table with one field: abs `2^-22 * max|h|`, rel 0, no bad fraction; the only expected difference is FMA contraction. Round trip: seeded property test, error at most `scale / 2`. GPU tests run on the software adapter and on hardware, skipping on software/paravirtual for the hardware test, `let Some(..) = .. else { return; }`.
- **RES-01..03 residency.** Slots = budget / slot bytes, spread over arrays of `min(256, storage binding / slot bytes)` slots; a configurable `max_array_slots` makes the span testable on any device. LRU skips pinned slots and slots granted this frame; per-frame upload cap; linear LRU scan (documented shortcut). Property test against invariants (budget, no shared slot, pin respected).
- **RES-04 timing.** `dispatch:tile_decode` has its own timestamp pair (one pair per touched array, summed), read with a non-blocking poll. Without timestamp queries the same call yields CPU encode time with the visible notice `timing: CPU timers (no timestamp queries)`. A `disable_kernel_timestamps` hook simulates it in tests.
- **Flags.** The GPU decode is optional: `ARC_GPU_CAPS=none` and `ARC_GPU_DECODE=0` select the CPU twin; `decode_tiles` also falls back on kernel-limit, invalid payload or run failure through `run_with_fallback`.
- **DEC-04 benchmark.** `planetary-dataset/tests/tile_decode_bench.rs` on real `target/earth/gebco-l6s` tiles (fixture fallback): bytes, CPU decode (LZ4 codec and quantised twin), GPU decode per batch and per tile, hardware and software; dumps height and normal PNGs of CPU and GPU decode and a difference image that the executor views.
- **DEC-05.** `GpuCapabilities::texture_bc` and `texture_astc`, optional device features, shown with the fallback `uncompressed textures` in the capability lines (fallback list grows from 5 to 7 entries; the two tests that count them are updated). No consumer or encoder.
- **Deviations accepted up front.** No `proptest` dependency (seeded generators as in `compute_parity`); slots are buffer ranges, not texture-array layers; one tile size per store.
- **Docs.** ADR-0044, `docs/sdk-usage.md` (API, `ARC_GPU_DECODE`, `ARC_GPU_CAPS`, benchmark command), `docs/limitations.md`.

### Claude's Discretion
Header byte layout, workgroup size, descriptor layout, test sizes and seeds.
</decisions>

<code_context>
## Existing Code Insights
`crates/engine-render-wgpu/src/compute.rs` (`Kernel`, `KernelCache`, `BufferPool`, cull kernel as pattern), `backend.rs` (`run_cull_kernel` standalone run, `cull` with `run_with_fallback`), `gpu_timing.rs` (`ticks_ms`), `caps.rs`, `crates/engine-render/src/compute.rs` (`ComputeWorkload`, `Tolerance`, `compare_field`), `extensions/planetary/planetary-dataset/src/codec.rs` and `tile.rs` (i16 metre tiles, 257 nodes), `tests/compute_parity.rs` and `tests/support/mod.rs` (adapter skip rules).
</code_context>

<specifics>
## Specific Ideas
View: CPU and GPU decoded height and normal images and their difference of a real tile.
</specifics>

<deferred>
## Deferred Ideas
A pack or cache format that stores the payload, smaller payloads (8-bit with a row base, bit packing), texture-array layer slots, BC/ASTC encoders, wiring into streaming and promotion on ready (Phase 32), terrain detail kernel (Phase 30).
</deferred>
