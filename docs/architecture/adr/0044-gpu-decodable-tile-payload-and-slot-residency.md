# ADR-0044: GPU-decodable tile payload, decode kernel and slot residency

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: DEC-01 to DEC-05, RES-01 to RES-04 / Phase 29
- Related: ADR-0021 (dataset pack and codec), ADR-0028 (GPU culling), ADR-0035 (compute framework and profiler), ADR-0008 (deterministic streaming)

## Context

Streaming decodes tiles on worker threads with the LZ4 + delta + byte-shuffle codec of the dataset pack. LZ4 cannot be decoded in parallel on a GPU, so any future GPU generation or upload path (Phases 30 to 32) needs a payload a compute shader can read. The CPU output is the source of truth: the existing codec, packs, caches and goldens must not change.

## Decision

**Payload version 1 (DEC-01).** A new payload beside the pack codec, defined in `engine-render::tile_payload` with no planet types: header (magic `ATQT`, version `u16 = 1`, mode `u16`, nodes `u32`, base `f32`, scale `f32`, data bytes `u32`, 24 bytes, little endian) then a data section padded to 4 bytes. `h = base + q * scale` with `q` a 16-bit unsigned value; scale 0 stores a constant tile. Mode 0 holds `nodes^2` absolute `u16`; mode 1 (`RowDelta8`) holds one absolute `u16` start per row then `nodes * (nodes - 1)` signed byte steps, chosen only when every step fits (otherwise the encoder writes mode 0). A reader refuses another version, an unknown mode, a bad length, a non-finite base or scale. `Quant::Auto` maps min and max to 0 and 65535 (error at most `scale / 2`); `Quant::Fixed` lets the caller pick (the dataset arm uses base = tile minimum, scale 1: lossless for whole-metre `i16` heights). The pack format, index, `codec.rs` and every golden are untouched: the payload is produced on demand by `planetary_dataset::quant_payloads` and a pack that stores it is future work. Packs written before this phase load unchanged because nothing in them changed.

**Decode kernel (DEC-02, DEC-03).** `shaders/tile_decode.wgsl`, one invocation per row, workgroup `y` = tile, three storage bindings (descriptors, payload words, f32 output) on `Kernel`/`KernelCache`. `decode_tile_payload` is the CPU twin with the same `f32` arithmetic. Integer decoding is exact on both sides; the only difference is a fused multiply-add, so the tolerance table is one field: `tile_sample`, absolute `2^-22 * max|h|` (two ulps at the tile's largest magnitude), relative 0, no bad fraction allowed (`tile_decode_tolerance`). Measured worst differences: 0 on the software adapter (WARP), 0.00049 m on the Intel Arc B580 at heights near 8000 m (one ulp). Encode then CPU decode stays within `scale / 2` by a seeded property test (600 cases, both layouts). The shader uses only storage loads and integer arithmetic, so it is safe on WARP.

**Residency (RES-01 to RES-03).** `engine_render::SlotTable` (pure CPU, generic key): slots are `byte_budget / slot_bytes`, numbered across arrays of at most `max_slots_per_array` (the 256-layer texture-array limit or the storage binding limit divided by the slot size, whichever is smaller), so a budget past the limit spans several arrays (tested with 600 slots over 3 arrays). LRU eviction skips pinned slots and slots handed out in the current frame, a per-frame cap limits new uploads, and a request for a resident key is free. Property test: resident bytes never exceed the budget, no two keys share a slot, a pinned key is never evicted. `WgpuBackend::tile_store_*` maps slots to ranges of storage buffers, one buffer per array allocated on first use; the decode writes straight into the slot, and nothing reads back on the render path (`tile_store_read` is for tests and dumps). Slots are fixed-size buffer ranges; texture-array layers are the same bookkeeping with another backing and stay future work until a draw path samples them (Phase 31).

**Timing and fallback (RES-04, criterion 5).** The decode dispatch has its own timestamp pair named `dispatch:tile_decode` (one pair per touched array, summed), collected with a non-blocking poll by `tile_decode_timing`. Without timestamp queries the same call returns CPU encode time with the visible notice `timing: CPU timers (no timestamp queries)`. The GPU decode is optional: `ARC_GPU_CAPS=none` and `ARC_GPU_DECODE=0` select the CPU twin (`WgpuBackend::decode_tiles` falls back to it too when the adapter lacks the kernel's limits or a payload is invalid), through `run_with_fallback` and `TileDecodeWorkload`. This closes PROF-01 for the kernels added in this milestone so far.

**Texture compression (DEC-05).** `GpuCapabilities` gains `texture_bc` and `texture_astc`, requested as optional device features by `caps` and shown in the capability lines with the fallback `uncompressed textures`. Nothing consumes them yet; there is no block encoder in this phase.

## Alternatives Considered

- Decode LZ4 on the GPU: serial format, no.
- Keep `i16` and a rice or bit-packed stream: smaller, but a variable-length stream needs a prefix scan; the fixed block layout was chosen so decode is one thread per row.
- Texture-array layers as the slot backing now: no consumer yet; buffers need no format negotiation and the bookkeeping is shared.
- A `proptest` dependency for the property tests: the repo uses seeded generators in tests (compute_parity); the same style avoids a new dependency.

## Consequences

- **The payload is bigger than the LZ4 codec.** On 16 real `gebco-l6s` tiles (257 x 257 nodes): LZ4 codec 85.7 KB per tile, quantised absolute 132.1 KB, quantised with delta where it fits 119.8 KB (the delta layout applied to 3 of 16 tiles; real relief steps by more than 127 m between neighbours). The gain is decode speed: median CPU decode per tile 0.216 ms (LZ4 codec) versus 0.050 ms (quantised CPU twin) versus 0.016 ms per tile in the kernel (0.26 ms per batch of 16, GPU timestamps, Intel Arc B580; WARP 0.069 ms per tile). Wall time of a standalone call including pipeline creation, upload and readback is 9 to 10 ms per batch, so the GPU decode pays off only when tiles stay resident and the result is consumed on the GPU (Phase 30 and 32), not for a decode followed by a readback. Smaller payloads (8-bit with a per-row base, bit packing) are open work.
- The store is single-size (one `nodes` per store).
- Phase 32 owns promotion on ready, hitch measurements and the flag defaults; this phase adds the building blocks, off unless called.

## Evidence

`crates/engine-render/src/tile_payload.rs` and `residency.rs` unit and property tests, `crates/engine-render-wgpu/tests/tile_decode_gpu.rs` (software and hardware parity, store spanning arrays, pins, budget, timing, CPU timers, `ARC_GPU_CAPS=none`), `extensions/planetary/planetary-dataset/tests/quant_payload.rs` (fixture tiles lossless, pack untouched), `extensions/planetary/planetary-dataset/tests/tile_decode_bench.rs` (numbers above; height and normal PNGs of the CPU and GPU decode are byte-identical and the difference image is empty, `target/phase29/`).
