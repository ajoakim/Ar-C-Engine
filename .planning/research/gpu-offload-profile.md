# GPU offload profile (plan 16-01, G-01: profile first)

Status: measured 2026-11-29 on the development machine (Ryzen 9 5950X, 32 threads; Intel Arc B580, Vulkan). Numbers are from this machine only. Nothing here is a claim about other hardware.

Purpose: decide, with measurements, which CPU work is worth moving to the GPU before any compute code is written. The user goal is "offload work from the CPU to the GPU". The result is that the largest slices of main-thread CPU time are not data-parallel work (selection, set bookkeeping, streaming requests), the draw-submission slice is better attacked by batching and a pooled-buffer multi-draw design than by GPU culling, and the one big parallel workload is per-tile mesh generation on the worker threads.

## 1. What was measured and how

New instrumentation (all off the hot path, always on, appended to the existing perf CSV; no existing column changed):

| Probe | Where | What it measures |
|---|---|---|
| `FrameTimings` (update, tick, gpu_frame callback, extract, packet build, submit) | `engine-sdk` `Runtime::frame_with`, `SceneState::timings` | CPU ms of each runtime stage of the previous frame. Before this, about 40 percent of the frame was not attributed to any scope. |
| `BackendTimings` (uniform writes, scene encode, post encode, `queue.submit`, acquire plus present, HDR pipeline compile) | `engine-render-wgpu` `WgpuBackend::timings` | CPU ms inside `submit`. |
| GPU timestamps of the scene pass and the post passes (sky, bloom, composite, clouds) | `engine-render-wgpu/src/gpu_timing.rs`, a 3-slot non-blocking ring (`TIMESTAMP_QUERY`, pass-boundary writes, results mapped a frame later and collected with `device.poll(Poll)`; never waits) | GPU ms per pass, a few frames old. `None` on devices without timestamp queries (CPU timers remain). |
| `gpu_frame` scopes (`Upload`, `Effective`, `Draws`, `Bookkeeping`) | `planetary-terrain` `Scope`, `TerrainSystem::gpu_frame_with` | CPU ms of the stream update with uploads, effective cut, per-piece draw loop, morph/handover bookkeeping. |
| Per-tile stage costs | `planetary-dataset/benches/tile_stages.rs` (plain timer, not criterion, so the `mesh_build` group the ratio gate reads is untouched) | Single-thread ms per cell for sampling, colour, build without morph, build with morph, payload encode. No timers in worker code (the `sdk_only` guard stays). |

Note: the old `gpu_frame_ms` column is the CPU time of the app's `gpu_frame` callback (uploads plus draw list), not GPU time. It is kept for compatibility; real GPU time is `gpu_total_ms` and the `gpu_*_ms` columns.

Workloads (all `flight.path`, the recorded 105 s descent, hex topology, generator 3 relief 2, default 1280x720 window (the client size was not logged), HDR post chain with atmosphere and clouds on):

- Procedural: `planetary_flight --replay-path flight.path --replay-step 0.016667 --present-mode fifo --perf-log ...`
- Real Earth: the same plus `--dataset target/earth/gebco-l6s` (the replay flies over the dataset planet).

Method note that matters: a windowed replay advances one path step per rendered frame. With `--present-mode immediate` the frames take 3 to 7 ms, so the camera flies 5 to 10 times faster than the streaming can follow and the workload differs from run to run (mean draws per frame 95 to 154 for the same input). Those runs are not comparable and are not used for ranking. The ranking uses `fifo` (60 Hz) with `--replay-step 0.016667` (real time): two runs per arm gave identical draw counts (236.6 draw items per frame on both procedural runs, 222 on both dataset runs) and 6186/6223 and 2728/2744 tiles uploaded.

The machine is shared with other work (a second session was building and running during the measurement), so CPU stage times move 10 to 30 percent between identical runs; both runs are shown.

## 2. Per frame, real-time replay (ms per frame, mean / p99, two runs per arm)

Frame budget at 60 Hz is 16.67 ms. `acquire+present` is the wait for the display, not work.

| Stage | Procedural run A | Procedural run B | Dataset run A | Dataset run B |
|---|---|---|---|---|
| update (sim, camera, terrain prepare) | 2.64 / 4.98 | 3.07 / 7.28 | 1.91 / 3.96 | 2.34 / 4.60 |
| . prepare: select | 1.25 / 2.25 | 1.44 / 3.15 | 0.87 / 1.50 | 1.06 / 1.70 |
| . prepare: set build | 0.82 / 2.29 | 0.96 / 3.21 | 0.56 / 1.81 | 0.70 / 2.12 |
| . prepare: requests | 0.40 / 0.71 | 0.47 / 0.96 | 0.28 / 0.50 | 0.34 / 0.55 |
| . prepare: closure | 0.12 / 0.54 | 0.14 / 0.77 | 0.12 / 0.54 | 0.16 / 0.62 |
| . prepare: score | 0.03 / 0.06 | 0.03 / 0.09 | 0.02 / 0.06 | 0.03 / 0.06 |
| gpu_frame callback | 2.20 / 4.26 | 2.64 / 6.02 | 1.57 / 3.13 | 1.89 / 3.51 |
| . effective cut + stale destroy | 1.03 / 1.69 | 1.23 / 2.89 | 0.78 / 1.33 | 0.93 / 1.49 |
| . morph/handover bookkeeping | 0.50 / 0.85 | 0.60 / 1.31 | 0.36 / 0.69 | 0.45 / 0.80 |
| . per-piece draw loop (morph, horizon, frustum, item) | 0.42 / 0.84 | 0.50 / 1.29 | 0.29 / 0.59 | 0.35 / 0.65 |
| . stream update + uploads | 0.23 / 1.58 | 0.29 / 2.03 | 0.11 / 1.00 | 0.13 / 1.10 |
| extract + packet build | 0.03 / 0.05 | 0.04 / 0.28 | 0.03 / 0.07 | 0.03 / 0.06 |
| submit: per-draw uniform writes | 0.97 / 1.74 | 1.14 / 3.51 | 0.97 / 1.84 | 1.22 / 2.13 |
| submit: `queue.submit` | 1.05 / 1.72 | 1.31 / 4.16 | 1.05 / 1.74 | 1.20 / 1.84 |
| submit: scene + post encode | 0.20 / 0.39 | 0.27 / 0.89 | 0.21 / 0.39 | 0.24 / 0.44 |
| submit: acquire + present (wait) | 9.37 / 15.62 | 7.82 / 15.74 | 10.67 / 15.00 | 9.49 / 15.14 |
| GPU total (timestamps) | 2.63 / 6.75 | 2.26 / 5.95 | 3.65 / 9.60 | 2.88 / 5.71 |
| . scene pass | 0.22 / 0.59 | 0.19 / 0.54 | 1.01 / 4.53 | 0.82 / 2.47 |
| . sky + atmosphere | 0.91 / 2.47 | 0.80 / 2.04 | 1.24 / 3.39 | 0.94 / 2.00 |
| . clouds | 1.33 / 3.40 | 1.12 / 2.99 | 1.24 / 3.06 | 0.98 / 1.95 |
| . bloom + composite | 0.17 / 0.45 | 0.15 / 0.38 | 0.16 / 0.42 | 0.13 / 0.28 |
| frame (wall) | 16.67 / 20.97 | 16.97 / 24.40 | 16.68 / 21.11 | 16.67 / 21.88 |

Also: 236 draw items per frame on average (procedural), 222 (dataset); 0.99 uploads and 57 KB uploaded per frame (procedural), 0.44 uploads and 33 KB (dataset); 59 tiles/s (procedural) and 26 tiles/s (dataset) streamed over the flight.

Reading the table:

- Main-thread CPU work per frame is about 7 ms (procedural: update 2.6 + gpu_frame 2.2 + submit work 2.3 + extract/packet 0.03) and about 5 ms (dataset). The rest of the 16.67 ms frame is the present wait.
- The GPU is not the bottleneck: 2.3 to 3.7 ms of GPU time per frame (14 to 22 percent of the budget). Clouds and the sky/atmosphere pass are 70 percent of it. The scene (terrain) pass is 0.2 ms procedural and about 1 ms on the dataset arm. So there is roughly 13 ms of idle GPU per frame to absorb offloaded work, and offloaded CPU work reduces frame time only through the CPU slice.
- Unattributed time is now below 3 percent of the frame (the runtime stages sum to the frame within event-loop overhead), down from about 40 percent.

## 3. Hitches

Hitch = frame over 24 ms at 60 Hz. Counts in 6287 frames: procedural run A 5, run B 69 (worst 780 ms), dataset run A 12 (worst 124 ms). In every hitch frame the engine stage times are the same as in an average frame: for example dataset run A hitches have `acquire+present` 21.8 ms versus 10.7 on average with update, gpu_frame and queue.submit unchanged; zero uploads or task starts were in flight at the time in most of them; HDR pipeline compile time is 0.00x ms in all frames (so lazy pipeline creation is not the cause); the earlier 100 to 210 ms spikes seen in the unpaced run were at different places in each run. Conclusion: the hitches are in the present path (display, compositor, driver) or caused by other load on this shared machine; no CPU stage of the engine is responsible and none can be offloaded to fix them. The first 5 to 10 frames (pipeline and table creation, 60 to 130 ms) are start-up cost and are excluded from the tables.

## 4. Per tile (one worker, one cell, hex n = 16, 1119 vertices, median of 15)

`cargo bench -p planetary-dataset --bench tile_stages` (needs `target/earth/gebco-l6s` for the dataset rows). ms per cell:

| Arm | level | sample (heights of the lattice) | colour | build without morph | build with morph | morph targets | normals, uv, misc | encode | payload |
|---|---|---|---|---|---|---|---|---|---|
| procedural gen 3 | 3 to 14 | 0.74 | 0 | 1.80 to 1.87 | 3.56 to 3.98 | 1.76 to 2.13 (about 52 %) | 1.04 to 1.13 | 0.012 | 57 KB |
| procedural gen 3, relief 2 | 3 to 14 | 0.74 to 0.76 | 0 | 1.81 to 1.85 | 3.68 to 4.01 | 1.83 to 2.18 | 1.07 to 1.09 | 0.012 | 57 KB |
| dataset l6s, detail on | 3 | 1.12 | 5.72 | 9.36 | 12.26 | 2.90 | 2.52 | 0.04 | 75 KB |
| dataset l6s, detail on | 9 | 1.31 | 6.64 | 11.54 | 14.68 | 3.14 | 3.58 | 0.04 | 75 KB |
| dataset l6s, detail on | 12 to 14 | 3.68 | 4.40 to 4.53 | 14.67 to 14.87 | 21.5 to 21.7 | 6.81 to 6.86 | 6.45 to 6.80 | 0.04 | 75 KB |

(The "sample" and "colour" columns are stand-alone timings of those sub-stages over the lattice directions; the build columns include the border-normal stencils, which sample heights again, so the stages do not add up exactly.) The first (cold) build of a cell is within 0.5 to 1.5 ms of the warm median, so tile reads and decoding are not a significant cost in this setup; the pack is read with positional reads and decoded tiles are cached.

Per-tile cost: procedural about 4 ms, dataset 12 to 22 ms. Demand in the replay is 59 and 26 tiles/s, so workers spend about 0.25 core (procedural) and 0.4 core (dataset) of 32 hardware threads. The streaming capacity benchmark (`--bench-stream --fast`, a fast descent that wants 2200 to 2400 leaves per second) delivers only about 85 to 110 tiles/s in both arms (throughput ratio 0.04 to 0.05, frames-to-detail up to 130 to 378 frames): in that stress the limit is the per-frame upload budget (384 KiB default for flights, adaptive caps; up to 932 KB and 16 uploads in one frame observed), not worker throughput, because 32 workers at 4 ms per tile could produce thousands per second. So faster tile generation alone would not raise tiles/s in a fast flight; it would shorten the time from request to ready tile and free worker cores.

## 5. Reference gates (pure CPU, NullBackend, `--bench-descent --strict --budget-ms 8`)

Procedural hex: p95 per altitude band 0.60 to 4.20 ms, max 4.80 ms, PASS. Dataset hex: p95 1.03 to 4.34 ms, max 5.48 ms, PASS. (Band p95 of the 1 to 10 km and 100 m to 1 km bands is 3.96 to 4.34 ms, dominated by select 2.5 to 3.0 ms in `--bench-stream`.)

## 6. Ranked table: where the CPU time goes and what can move

Ranked by CPU ms per frame on the main thread (procedural, real-time replay, mean of the two runs) unless stated. "GPU-able" is a judgement about data-parallel work that the CPU does not need back within the frame.

| # | CPU work | Mean ms/frame | p99 | GPU-able? | Expected win if offloaded | Risk |
|---|---|---|---|---|---|---|
| 1 | Draw submission: per-draw `write_buffer` (1.05), `queue.submit` validation of about 236 draws (1.18), encode (0.24) | 2.5 | 4 to 8 | Partly. The uniform uploads are fixed by one batched write on the CPU (no GPU needed). The `submit` and encode cost scales with draw calls: a pooled vertex/index buffer plus `multi_draw_indexed_indirect` with per-draw data in a storage buffer collapses 236 draws into one or a few. | up to about 2 ms per frame (about 30 percent of the CPU frame) | M to H: shader and bind-group change for every pipeline, goldens, native-only multi-draw (CPU loop fallback) |
| 2 | Select (1.35), set build (0.89), requests (0.43), closure (0.13), score (0.03) = 2.8 | 2.8 | 6 to 9 | No. Output feeds streaming requests and the selection of this frame; readback latency of 1 to 3 frames forbids a GPU version; branchy tree traversal with budgets. | 0 (CPU algorithmic work only, for example the existing reselect skip) | n/a |
| 3 | Draw-list building: effective cut (1.13), bookkeeping (0.55), per-piece loop (0.46) = 2.1 | 2.1 | 4 to 6 | Only the horizon and frustum test inside the piece loop (a fraction of 0.46). The rest is ordered-set bookkeeping (handover, morph hysteresis, residency LRU) with state the CPU must keep. | at most 0.2 to 0.3 ms (about 3 percent) | L to M (precision of horizon test in f32) |
| 4 | Stream update and uploads on the main thread | 0.26 mean, 1.6 to 2.0 p99 | | Partly (GPU-side generation would replace the 57 to 75 KB payload upload by a small parameter record) | small mean; shrinks the p99 upload spikes | M |
| 5 | Per-tile generation on workers (not main thread): 4 ms procedural, 12 to 22 ms dataset | 0.25 to 0.4 core | | Yes, data parallel per vertex: morph targets 52 % (procedural) and 25 to 32 % (dataset), colour 25 to 40 % (dataset), normals and uv 25 to 30 %, height sampling 19 to 25 percent (a bicubic fetch on the dataset arm). | Tile latency 4 to 22 ms down to under 1 ms of GPU time per tile; frees about 0.25 to 0.4 core; no main-thread frame change | H: determinism rule (CPU stays the truth), collider must keep CPU heights, procedural v3 noise is a large kernel to port |
| 6 | Extract and packet build | 0.03 | | No need | 0 | |

## 7. Plan ranking (what G-02 and G-03 should do)

Facts that decide it:

- GPU culling of the selected cells (the stated first candidate) can win at most the horizon and frustum part of the per-piece loop, about 0.2 to 0.3 ms of a 7 ms CPU frame (3 to 4 percent), and the CPU still has to build the same ordered sets for the draw partition. It is ranked low. It is still worth building as a framework user and a benchmark with an honest verdict, because the same kernel and the same indirect draw buffer are the building blocks of rank 1.
- The biggest main-thread slice that scales with draw count is submission (rank 1). The cheap, no-regret part is CPU-only: one batched uniform upload instead of 236 `write_buffer` calls, and skipping redundant `set_pipeline` and `set_index_buffer` calls. That is done in G-02 regardless of the GPU path and is measured separately so the GPU path is compared against the best CPU path.
- Selection, set building and streaming requests (rank 2) are not GPU work and stay on the CPU.
- Per-tile generation (rank 5) is the only large parallel workload, but the frame does not wait on it; the win is latency and cores, not frame ms. It is a spike (G-03), kept behind a flag, with the verdict decided by numbers.

| Plan | Item | Expected win | Risk | Decision |
|---|---|---|---|---|
| G-02 | Compute framework, capability negotiation, async readback, CPU-fallback trait, timestamps in telemetry | enables everything below | L | do |
| G-02 | Batched uniform upload and redundant-state skipping (CPU, default on) | about 0.8 to 1 ms per frame | L | do, measured |
| G-02 | GPU horizon plus frustum cull writing indirect draw arguments, `--gpu-cull` (off by default) | 0.2 to 0.3 ms at best; likely a loss at about 240 draws | L to M | do, benchmark honestly, default off unless it wins |
| later | Pooled vertex/index buffers plus `multi_draw_indexed_indirect` with a storage-buffer draw table, fed by the cull kernel | up to about 2 ms per frame | M to H | recorded as the follow-up that makes GPU culling pay off |
| G-03 | GPU cell generation spike (dataset arm first: bicubic from textures, normals, colour, morph; procedural v3 noise primitives where feasible) | tile latency and worker cores, not frame ms | H | spike behind a flag, verdict from numbers |

## 8. Reproduce

- Per frame: `cargo build --release -p planetary-app --example planetary_flight`, then `target/release/examples/planetary_flight --replay-path flight.path --replay-step 0.016667 --present-mode fifo --perf-log out.csv [--dataset target/earth/gebco-l6s]` (windowed; about 105 s). New CSV columns: `rt_*`, `be_*`, `gpu_*`, `gf_*` (previous-frame values; GPU pass times are a few frames old).
- Per tile: `cargo bench -p planetary-dataset --bench tile_stages`.
- Streaming capacity: `planetary_flight --bench-stream --fast [--dataset ...]`.
