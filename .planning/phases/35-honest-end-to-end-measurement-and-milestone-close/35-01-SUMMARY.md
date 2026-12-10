---
phase: 35
plan: 01
requirements-completed: [E2E-01]
---
# 35-01 summary

`gpu_stream_bench.rs` now selects rows with `GPU_BENCH_ROWS` (cube, hex, dataset; cpu, detail, colour, cell, all). Ten rows run cold and warm, twice. Result: no GPU path lowers render-thread or total CPU time, the dataset `all` row costs +23 % CPU, nothing hitches or waits. See `.planning/research/gpu-e2e-measurement.md`. Deviation: worker CPU time is derived from process CPU time (no per-thread timer).
