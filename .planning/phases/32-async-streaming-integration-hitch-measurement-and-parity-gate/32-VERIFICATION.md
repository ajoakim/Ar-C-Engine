# Phase 32 verification

| Requirement | Status | Evidence |
|---|---|---|
| STRM-01 | complete | `PromotionQueue` tests, `planetary-terrain/tests/gpu_stage.rs` (10 fake-host tests: budgets, ready-after-N polls, failed fence, lost device, refused submission), real-backend `gpu_stage_render.rs` |
| STRM-02 | complete | `no_wait_guard.rs` (pinned wait counts, stage and host impl have none), runtime blocking-wait counter 0 in every bench row |
| STRM-03 | complete | `gpu_stream_bench.rs`, `tile_decode_stream_bench.rs`, `.planning/research/gpu-streaming-hitch.md` (hitches, latency, cold and warm, verdicts) |
| STRM-04 | complete | peak resident bytes reported (8.85 MB of 64 MiB), resident-budget fake-host test, tile store budget asserted in the decode bench |
| STRM-05 | complete | overlay kernel times and gauges (`overlay_snapshot` test), CSV columns `gpu_decode_ms` to `gpu_submitted` (`telemetry.rs` tests) |
| STRM-06 | complete | `--gpu-gen`, `--gpu-batch`, `--gpu-upload-kb`, `ARC_GPU_GEN`; flag parser and usage tests; docs/sdk-usage.md |
| PAR-01 | complete | `CORE_KERNEL_PARITY`, `PLANETARY_KERNEL_PARITY`, `parity_table.rs` |
| PAR-02 | complete | `ARC_GPU_CAPS=none`: dataset_descent_gate (2), descent and app_headless suites, gpu_stage_render (skips with the CPU path), all passed; goldens unchanged |
| PAR-03 | complete | every parity test file has a `SKIP` path (checked by `parity_table.rs`); hardware run without SKIP lines on the Arc B580 |
| PAR-04 | complete | ADR-0047 and index |
| TER-02 | complete for positions and normals | scatter into the drawn vertex buffers, `stage_gpu.rs` bit-exact, render comparison at most 1 channel level |
| TER-03 | partial | morph targets and uv stay CPU-produced; colour tiles not sampled by the draw path |
| RES-04 | complete | named per-dispatch timings in overlay and CSV |

Partial or not done: colour tiles have no draw consumer; decode has no cell-path consumer; hex is CPU-only; the render comparison descends mostly over flat and ocean views; WARP skips detail parity (limitations.md); appearance_handover and appearance_series suites not run in this phase.

Gate: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask check-deps` exit 0; tests for engine-render, engine-render-wgpu, engine-sdk, planetary-core, planetary-terrain, planetary-dataset, xtask, planetary-app listed in the final report.
