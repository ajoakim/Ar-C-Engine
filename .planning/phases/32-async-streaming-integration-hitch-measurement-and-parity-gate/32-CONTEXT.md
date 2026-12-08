# Phase 32: Async streaming integration, hitch measurement and parity gate - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** Autonomous run (no user available); decisions from ROADMAP Phase 32, REQUIREMENTS STRM-01..06, PAR-01..04, TER-02/03 (partial), RES-04, backlog 999.5, HLD 12.8, ADR-0035 (compute framework), ADR-0044 (residency), ADR-0045 (program runner, resident outputs), ADR-0046 (tile arrays). Baselines are confirmed green before any edit and logged in the 32-01 summary.

<domain>
## Phase Boundary

Wire the milestone's GPU paths into the render-thread streaming loop as budgeted, non-blocking batches that promote only when ready, measure the hitch effect, and gate the milestone on one parity table and an all-CPU fallback. The CPU path stays the source of truth: every cell is built and drawn by the CPU first; a GPU result only replaces the position and normal of the grid vertices of an already drawn CPU mesh when its fence has signalled. Engine core stays planet-independent (`engine-render` GPU-type-free, `cargo xtask check-deps`); planetary code stays in the extension.
</domain>

<decisions>
## Implementation Decisions

- **Reach.** The app talks to the backend through `RenderBackend` (SDK-only guard). A new GPU-free trait `engine_render::ComputeHost` (generic: submit a `ComputeProgram` set under a key and name, poll a fence, scatter a kept buffer into a vertex buffer, release, kernel timings) is reached by `RenderBackend::compute_host()` (default `None`, so the null backend and `ARC_GPU_CAPS=none` mean CPU). `Resources::compute_host()` exposes it. `WgpuBackend` implements it.
- **Non-blocking promotion (STRM-01).** `engine_render::PromotionQueue<K>` (pure, tested): request, budgeted batch take (batch size, in-flight batches, submit bytes per frame, resident bytes with LRU eviction), submitted-with-fence, `poll` with a non-blocking fence state, promote on ready, cancel, `device_lost`/failure falls every key back to CPU. Readiness is `Queue::on_submitted_work_done` into an atomic flag, collected by `device.poll(Poll)`; no `Wait` and no `map_async` wait exist on the stage path.
- **No wait on the render thread (STRM-02).** A counter in the blocking helpers (`map_wait`, `PollType::Wait`) proves a delta of zero over flown frames with every flag on; a source scan test (style of `banned_ops.rs`) bans `PollType::Wait`/`map_wait` outside the allowed blocking tool APIs; the failure path is injected (`disable` hooks, an out-of-budget submit, a lost fence) and the frame continues on CPU tiles.
- **Integration shape (cube topology only).** `Topology::gpu_patch(cell) -> Option<PatchId>` (default `None`; cube returns it; hex stays CPU, ADR-0046 and no hex tiling). `planetary-terrain::gpu_stage` (render thread, called at the end of `gpu_frame`): enqueue newly held cells, take a budgeted batch, hand ids to ONE prep worker thread that builds the `PatchBatch` (CPU preparation, 1.3 to 4.5 ms per tile, never on the render thread), submit resident programs through the host, poll fences, on ready scatter positions and normals into the first `(n+1)^2` vertices of the held mesh's vertex buffer (grid vertices come first in `CellMesh`, skirts and morph targets stay CPU). A cell evicted or destroyed before ready is cancelled and its resident set released.
- **Binding resident buffers into the draw vertex (TER-02/03).** Vertex buffers created while compute is available get `STORAGE | COPY_DST` usage; the generic kernel `vertex_scatter.wgsl` (`ScatterSpec`: count, destination stride and offset in words, source stride and offset) writes a kept f32 stream into the interleaved draw vertex on the GPU. Tested by rendering the CPU mesh against the scattered mesh (image diff) on hardware and WARP. Morph targets and uv remain CPU produced (TER-03 stays partial for those fields and says so).
- **Colour.** The colour tile kernel is submitted in the same batch (`colour` flag) and kept in a tile array (timed, resident, budgeted); the app's draw path does not sample it (Phase 31 deferral stands, `fs_color` is the draw colour); this is stated as partial. `decode` has no consumer for cube/hex cells (they are not quantised tile payloads); its stream row is measured on dataset tiles in a bench.
- **Flags (STRM-06).** `--gpu-gen=decode,detail,colour` (also `none`, `all`) and `ARC_GPU_GEN` with the same list; precedence: `ARC_GPU_CAPS=none` beats everything, then the flag, then `ARC_GPU_GEN`, then the legacy per-path variables (`ARC_GPU_TERRAIN`, `ARC_GPU_COLOUR`, `ARC_GPU_DECODE=0`), then defaults. Default stays all-CPU unless STRM-03 says otherwise. Runtime settings: `--gpu-batch N` (tiles per batch) and `--gpu-upload-kb N` (submit bytes per frame), defaults recorded.
- **Hitch measurement (STRM-03).** `telemetry::hitch_count(frame_ms)` is a pure function (frames over 2x the median); `tiles-to-detail latency` is frames and ms between the CPU mesh drawn and the GPU promotion. A real wgpu run (headless adapter) of the scripted descent on `--topology cube` records CPU-only, detail, detail+colour, cold and warm cache; the stream-row for decode comes from the dataset bench. Results go to `.planning/research/gpu-streaming-hitch.md` with the verdict that fixes each flag default. Hex is recorded as CPU-only.
- **Timings and overlay (STRM-05, RES-04).** `BackendTimings` gains named kernel timings (decode, detail, colour, scatter ms and a notice) from per-name program timing (the old single pending slot is replaced by a per-name map); snapshot, overlay lines and CSV columns (appended at the end) show them; resident bytes now and peak are reported.
- **Parity table (PAR-01).** `engine_render::KernelParityRow` rows next to `CULL_PARITY` for the core kernels; planetary rows in `planetary-core::gpu_parity`; a test fails when a kernel is missing; the full table is in ADR-0047. Adapters run are recorded from a test that prints the adapter summary.
- **Fallback gate (PAR-02).** The descent goldens and the goldens the earlier phases protect run with default caps and `ARC_GPU_CAPS=none`; `dataset_descent_gate` and the appearance suites are run this time (release where slow) or reported not run.
- **CI (PAR-03).** GPU tests skip with a stated message on software and paravirtual adapters (and WARP for the detail-kernel parity); a test reads the workflow file and asserts the GPU parity step is not the only evidence (the hardware run is recorded in VERIFICATION, with `--nocapture` and no SKIP lines).
- **ADR-0047** records tile payload version, residency, f32 camera-relative rule, tolerance policy, promotion-on-ready, what stays CPU, and the verdicts.

### Claude's Discretion
Default batch sizes, queue depths, counter names, dump file names.
</decisions>

<deferred>
## Deferred Ideas
Skipping the CPU build when the GPU result exists (needs CPU stages ported); hex GPU tiling; GPU-resident vertex output without a CPU copy; pooled buffers with multi-draw; sampling colour tiles in the draw path.
</deferred>
