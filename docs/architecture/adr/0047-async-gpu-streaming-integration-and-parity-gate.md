# ADR-0047: Async GPU streaming integration, hitch measurement and parity gate

- Status: accepted
- Date: 2026-12-07
- Requirement/Phase: STRM-01 to STRM-06, PAR-01 to PAR-04, TER-02, TER-03, RES-04 / Phase 32
- Related: ADR-0035 (compute framework), ADR-0044 (tile payload, residency), ADR-0045 (terrain detail kernel), ADR-0046 (colour synthesis, tile arrays)

## Context

Phases 29 to 31 added GPU kernels (tile decode, terrain detail and normals, colour synthesis) that ran only in tests and benchmarks behind blocking readbacks. Phase 32 puts them in the render loop without ever blocking a frame, measures hitches, and closes the milestone with one parity table.

## Decision

**Promotion queue (engine-render, GPU-type-free).** `PromotionQueue<K>` requests keys, hands out budgeted batches (`StageBudget`: batch 4, 2 in flight, 1 MiB submitted per frame, 64 MiB resident, LRU eviction), tracks fences and counts latency in frames. `ComputeHost` is the trait the backend implements: `submit` returns a `FenceId`, `fence` polls it, `scatter` copies kept output into a vertex buffer, `release`, `set_budget`, `prepare` (compile kernels at load). The wgpu backend implements fences with `Queue::on_submitted_work_done` writing an atomic flag and `Device::poll(Poll)`; nothing on this path waits (`no_wait_guard.rs` pins every blocking wait to tool and test APIs, and a runtime counter reports waits).

**Promotion on ready.** A batch is prepared on a worker thread, submitted at most once per frame, and its output is scattered into the drawn cell's vertex buffer only after its fence signals. Until then, and after any failed fence, refused submission or lost device, the CPU mesh stays on screen; the stage falls back to CPU for the rest of the run and reports why. CPU is truth: every cell is still built and drawn by the CPU path.

**What goes on the GPU.** Cube-sphere cells only (`Topology::gpu_patch`): detail positions and normals (words 0 and 3 of the interleaved vertex) via `vertex_scatter.wgsl`, a strided f32 copy. Vertex buffers get `STORAGE | COPY_DST | COPY_SRC` when compute exists. Colour tiles are produced, timed and kept resident but not yet sampled by the draw path; decode has no consumer in the cell path. Morph targets and uv remain CPU-produced, so TER-03 is partial for those fields. Hex is CPU-only.

**f32 camera-relative rule.** The GPU kernels output f32 positions relative to the patch origin, as in ADR-0045; the draw path keeps the f64 camera subtraction on the CPU. No f64 reaches the GPU.

**Flags.** `--gpu-gen <decode,detail,colour|all|none>`, `--gpu-batch`, `--gpu-upload-kb`, env `ARC_GPU_GEN`; precedence: `ARC_GPU_CAPS=none`, flag, `ARC_GPU_GEN`, the Phase 30/31 per-path variables, default none.

**Parity table and tolerance policy.** `engine_render::CORE_KERNEL_PARITY` and `planetary_core::gpu_parity::PLANETARY_KERNEL_PARITY` list every v1.5 kernel: shader, CPU twin, tolerance constant, adapters measured, test file. `parity_table.rs` fails if a milestone shader has no row, a file is missing, or a parity test has no `SKIP` path. Tolerances stay per-field `abs + rel * |cpu|` with a bad-fraction allowance only at decision thresholds. Tests skip on software, paravirtual and WARP adapters where the limitation is recorded; nothing passes silently.

**Measurements and verdict.** See `.planning/research/gpu-streaming-hitch.md`: no hitches, zero waits, residency within budget, latency 2 frames for detail, but no end-to-end win because the CPU mesh is still built. All GPU paths stay default off.

## Consequences

The stage is safe to enable and measured, but the GPU result duplicates CPU work until mesh construction itself moves to the GPU. Later phases can drop the CPU mesh for promoted cells once morph targets and uv have kernels.
