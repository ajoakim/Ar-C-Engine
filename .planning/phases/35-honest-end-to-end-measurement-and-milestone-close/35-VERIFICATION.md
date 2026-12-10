# Phase 35 verification

| Requirement | Status | Evidence |
|---|---|---|
| E2E-01 | complete | `gpu_stream_bench.rs` (rows by `GPU_BENCH_ROWS`; cube and dataset; cpu, detail, colour, cell, all; cold and warm; two passes), process CPU and peak working set from a driver, `.planning/research/gpu-e2e-measurement.md`; verdict in ADR-0050: no flag becomes default |
| E2E-02 | complete (see limits) | release runs on the Arc B580, exit 0: planetary-terrain (all suites, terrain_stream 38 passed), planetary-dataset (gpu_detail_parity, gpu_cell_parity, gpu_colour_parity ran with the Arc B580 and the WARP software test, appearance_handover_colour 2 passed, benches), planetary-app (whole crate: appearance_handover 6 passed, dataset_descent_gate 2 passed incl. the real pack, flicker, descent, morph_handover, dataset_goldens, gpu_cell_vertex_buffer 4, gpu_colour_draw*, gpu_stage_render, parity_table, planet_shadows, reselect_equality). `appearance_series` (diagnostic, asserts nothing) run with `--ignored` on the cube: pop scores printed. |
| E2E-03 | complete | `.planning/milestones/v1.6-MILESTONE-AUDIT.md`; ADR-0048, 0049, 0050 accepted |

Limits, stated plainly:

- `appearance_handover*` and `dataset_descent_gate` run on the null backend with CPU data: they exercise the CPU path. The GPU-built path is covered by `gpu_stage_render` (render against the CPU render, at most 1 channel level), `gpu_cell_vertex_buffer`, `gpu_colour_draw*` and the stream bench, not by the handover metric itself. No hardware handover run with `--gpu-gen all` exists.
- Worker CPU time is process CPU minus the CPU-only row (no per-thread timer); single process per row, two passes, noise about 1 to 2 s on the cube.
- Debug-profile versions of the slow suites were not run (release only, as authorised); no golden failed in release.
- No code changes beyond the bench harness; no test weakened.

Gate: fmt, clippy `-D warnings` and `check-deps` exit codes in the final commit message of the phase.
