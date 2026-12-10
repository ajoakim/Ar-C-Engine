# End-to-end GPU generation measurement (Phase 35, E2E-01)

Harness: `extensions/planetary/planetary-app/tests/gpu_stream_bench.rs` (rows selected by `GPU_BENCH_ROWS`, for
example `dataset:all`), scripted orbit-to-surface descent, 520 frames at a 60 Hz pace, release, Intel Arc B580
(Vulkan), 640x360 offscreen, 4 workers, generator v3, cube topology. "cube" is the generated earth-like planet;
"dataset" is the real `target/earth/gebco-l6s` pack (GEBCO l6 sparse heights, 500 m colour, water classes).
One process per row, cold (fresh backend, pipelines compile during the run) then warm (second app on the same
backend) inside the process. A PowerShell driver read process CPU time and peak working set (polled every 200 ms);
the worker pool has no per-thread timer, so "worker CPU" below is process CPU minus the CPU-only row of the same
shape (both runs of a row together, render thread included: the render thread time is 1 to 1.5 s of the total).
Two complete passes were run (the second is tabulated; the first agreed within noise, dataset:all 91.2 s vs 91.1 s).
Run-to-run noise on the cube rows is about 1 to 2 s of CPU and 0.2 ms of average frame time.
Hitch = frame over twice the median; "work" is the render-thread time of `Runtime::frame`; "paced" hitches (frame
period including the sleep) were 0 in every row.

## Descent, render thread (ms), hitches, latency (second pass)

| Row | Work avg / p95 / max cold | Work avg / p95 / max warm | Work hitches cold / warm | Promoted (detail / colour / cell) | Latency to GPU data | Peak stage bytes | Waits |
|---|---|---|---|---|---|---|---|
| cube cpu | 2.46 / 3.35 / 3.75 | 2.44 / 3.42 / 6.00 | 0 / 1 | - | n/a | 0 | 0 |
| cube detail | 2.80 / 4.07 / 12.64 | 2.74 / 3.66 / 6.26 | 6 / 4 | 288 / - / - | 2.0 frames (33 ms) | 8.85 MB | 0 |
| cube colour | 2.49 / 3.47 / 5.12 | 2.71 / 3.88 / 20.54 | 0 / 2 | - / 288 / - | n/a (no consumer on procedural cells) | 4.16 MB | 0 |
| cube cell | 2.79 / 4.20 / 11.39 | 3.01 / 4.59 / 9.74 | 11 / 9 | - / - / 288 | 2.3 to 2.5 frames | 13.3 MB | 0 |
| cube all | 2.73 / 3.75 / 9.89 | 2.74 / 3.78 / 11.03 | 4 / 2 | 86 / 86 / 86 | 15 frames (250 ms), max 26 | 8.9 MB | 0 |
| dataset cpu | 1.58 / 2.57 / 3.69 | 1.71 / 2.83 / 9.09 | 9 / 10 | - | n/a | 0 | 0 |
| dataset detail | 1.72 / 2.89 / 5.85 | 1.71 / 2.76 / 4.73 | 11 / 11 | 41 / - / - | 14.4 frames (241 ms), max 33 | 1.43 MB | 0 |
| dataset colour | 1.77 / 2.78 / 4.41 | 1.75 / 2.75 / 3.62 | 5 / 3 | - / 37 / - | 33 frames (552 ms), max 62 | 0.61 MB | 0 |
| dataset cell | 1.72 / 2.94 / 5.49 | 1.75 / 2.86 / 5.02 | 15 / 10 | - / - / 37 | 26 frames (432 ms), max 60 | 1.93 MB | 0 |
| dataset all | 2.02 / 3.53 / 6.43 | 2.03 / 3.40 / 7.48 | 15 / 12 | 40 / 40 / 40 | 45 frames (757 ms), max 151 | 4.14 MB | 0 |

Work-hitch counts are small-number noise on a 2 to 3 ms median (a 5 ms frame already counts); the 12 to 20 ms
maxima appear in single frames (once in cpu-adjacent rows too) and are not tied to one path. No row had a paced
hitch, fallback or blocking wait. Kernel times: detail 0.29 to 0.31 ms per batch (cube), 0.03 ms (dataset),
colour 0.045 ms, cell not individually named in the timing table.

## CPU and memory (both runs of the row, one process each)

| Row | Process CPU s (pass 2 / pass 1) | Delta vs cpu row (pass 2) | Peak working set MB |
|---|---|---|---|
| cube cpu | 24.8 / 26.9 | - | 239 |
| cube detail | 25.7 / 25.6 | +0.9 | 255 |
| cube colour | 24.3 / 27.1 | -0.5 | 241 |
| cube cell | 25.7 / 26.6 | +0.9 | 256 |
| cube all | 26.7 / 25.6 | +1.9 | 256 |
| dataset cpu | 73.9 / 73.8 | - | 326 |
| dataset detail | 78.1 / 77.8 | +4.1 (+6 %) | 335 |
| dataset colour | 80.6 / 81.1 | +6.7 (+9 %) | 332 |
| dataset cell | 79.9 / 79.9 | +6.0 (+8 %) | 271 |
| dataset all | 91.1 / 91.2 | +17.2 (+23 %) | 335 |

## Do GPU-built cells save CPU work?

No. The worker still builds the full CPU mesh and in addition prepares the GPU inputs (grid records, the parent
lattice, the colour tile samples, the quantised payload), so process CPU time is equal on the procedural cube
(within noise) and 6 to 23 % higher on the dataset (the dataset height and colour reads are the base cost; the GPU paths add input preparation on top, and
`all` also includes `decode`, which re-encodes every tile to the quantised payload on the worker). Render-thread time is equal or 0.1 to
0.4 ms higher (more bookkeeping, a scatter per promoted cell). Peak working set is within 3 to 7 % of CPU-only
(the dataset:cell row is 55 MB lower, which is cache timing noise, not a saving). The GPU result also arrives 2 to
45 frames after the CPU mesh was already drawn, and on the dataset only 36 to 41 of the visited cells were promoted
within a 520-frame run because the batch budget and worker order lag the descent, so most of the descent is drawn
from CPU data anyway.

## Verdict on defaults

Every `--gpu-gen` path stays off by default (`decode`, `detail`, `colour`, `cell`, `all`). None reduces render
thread time, none reduces worker CPU time, none shortens time-to-detail (the CPU mesh is drawn first and the GPU
data replaces it later), and `all` raises dataset CPU by 23 % and latency to 45 frames. Correctness is not the
issue (parity tests and renders pass); there is simply no win to buy. The GPU paths remain opt-in with the CPU
fallback (`ARC_GPU_CAPS=none`). What a win would need, in order: (1) skip the CPU mesh build and the CPU parent
sampling for promoted cells (inputs produced on the GPU from the detail output), (2) a pack that stores the
quantised payload plus a cross-tile bicubic kernel so the dataset height read leaves the worker, (3) per-fragment
colour sampling so the colour tile is not duplicated at vertex rate, (4) higher batch budgets while descending.
