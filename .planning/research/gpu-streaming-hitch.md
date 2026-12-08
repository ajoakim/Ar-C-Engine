# GPU streaming hitch and latency measurement (Phase 32)

Harness: `extensions/planetary/planetary-app/tests/gpu_stream_bench.rs` (cube descent, 520 frames at a
fixed 60 Hz pace, release, Intel Arc B580 on Vulkan, 640x360 offscreen) and
`extensions/planetary/planetary-dataset/tests/tile_decode_stream_bench.rs` (48 real `gebco-l6s` tiles,
2 tiles per frame). Hitch = frame over twice the median (`telemetry::hitch_count`). "work" is the render
thread time of `Runtime::frame` only; "paced" is the frame period including the sleep.

## Descent (cube topology, earthlike generated planet)

| Row | Hitches paced / work | Work avg / p95 / max (ms) | Tiles promoted | Latency | Peak resident | Waits |
|---|---|---|---|---|---|---|
| CPU only, cold | 0 / 0 | 2.56 / 3.56 / 5.00 | 0 | n/a | 0 | 0 |
| CPU only, warm | 0 / 0 | 2.58 / 3.71 / 5.45 | 0 | n/a | 0 | 0 |
| GPU detail, cold | 0 / 8 | 2.74 / 4.12 / 7.42 | 288 | 2.0 frames (33 ms) | 8.85 MB | 0 |
| GPU detail, warm | 0 / 6 | 2.78 / 4.03 / 6.34 | 288 | 2.0 frames | 8.85 MB | 0 |
| GPU detail+colour, cold | 0 / 2 | 2.68 / 3.61 / 7.78 | 130 (130 colour) | 5.3 frames (88 ms), max 11 | 6.46 MB | 0 |
| GPU detail+colour, warm | 0 / 1 | 2.66 / 3.65 / 21.06 | 130 (130 colour) | 5.3 frames | 6.46 MB | 0 |
| Hex, `--gpu-gen detail` (no kernel) | 0 / 0-1 | 3.6-4.1 / 5.6-6.0 / 6.6-11.6 | 0 | n/a | 0 | 0 |

Kernel dispatch time: detail 0.29-0.31 ms per batch, colour 0.045 ms per batch.

Before the kernels were compiled at load (`ComputeHost::prepare`) the first run had one 802 ms frame
(pipeline compilation inside the first batch); preparing at setup removed it (max 7.4 ms).

## Decode stream (real tiles, 257 x 257, 2 tiles per frame)

| Row | Hitches | Render-thread work median / max | Tiles to resident | Waits |
|---|---|---|---|---|
| CPU decode inline | 0 | 0.12 / 0.19 ms | n/a | 0 |
| GPU decode cold | 0 | 0.40 / 6.3 ms | 1.0 frame | 0 |
| GPU decode warm | 0 | 0.50 / 1.4 ms | 1.0 frame | 0 |

## Verdicts

- No row hitches in either mode and nothing ever waits for the GPU (blocking-wait counter stays 0).
- The GPU paths do not make the frame faster: the CPU still builds and draws every cell (the GPU result
  rewrites the vertex data after a fence), so the work column is equal or slightly higher (more draw-side
  bookkeeping, 1 to 2 frame latency before the GPU data replaces the CPU data). The decode stream costs more
  render-thread time than the 0.12 ms CPU decode of the bench tiles.
- Resident bytes stayed inside the 64 MiB budget (peak 8.85 MB).
- Defaults: `--gpu-gen` stays `none` for `decode`, `detail` and `colour`. Detail is correct (render matches
  the CPU within 1 channel level) and available as opt-in; colour output has no consumer in the draw path
  yet; decode has no consumer in the cell path. Revisit when the CPU mesh build is removed for GPU-built
  cells (which needs morph targets and uv on the GPU).
- Hex topology is CPU-only (no kernel); the flag prints a notice and changes nothing.
