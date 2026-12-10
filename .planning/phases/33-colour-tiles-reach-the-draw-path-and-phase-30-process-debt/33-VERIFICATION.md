# Phase 33 verification

| Requirement | Status | Evidence |
|---|---|---|
| DRAW-01 | complete | `vertex_pack_scatter.wgsl`, `PackScatterSpec`, `pack_scatter_cpu`, `ComputeHost::scatter_pack` (refusing default); `engine-render` twin tests; `engine-render-wgpu/tests/stage_gpu.rs::pack_scatter` bit-identical to the twin on WARP and the Intel Arc B580; `CORE_KERNEL_PARITY` row (checked by `parity_table.rs`) |
| DRAW-02 | complete for dataset cells with the colour layout | `gpu_stage::promote` and `colour_pack_spec` (unit test), fake-host test (procedural meshes counted as skipped, no pack scatter), real-backend `gpu_colour_draw_render.rs`: 228 colour tiles promoted, 0 skipped, 0 fallbacks on the Earth dataset descent (Arc B580) |
| DRAW-03 | complete | `planetary-app/tests/gpu_colour_draw.rs`: 3267 grid vertices of three real level-6 patches, worst colour byte difference 0 on WARP and on the Arc B580 (limit 1), alpha and all other words unchanged |
| DRAW-04 | complete at vertex rate (partial against the original wording) | six CPU/GPU frame pairs and difference images viewed (`target/phase33/`, local): mean shift 2.7 to 3.3 levels, no pixel over 24 levels, no seam or handover step beyond the CPU image; the descent views are hazy ocean and cloud, so fine detail was not judged; `ARC_GPU_CAPS=none` and the flag off keep the CPU colours (tests skip or assert zero promoted); limitation recorded in ADR-0048 and `docs/limitations.md` |
| PROC-01 | complete | `30-VERIFICATION.md` and five rewritten Phase 30 SUMMARY files with `requirements-completed` |

Partial or not done:

- The consumer is at vertex rate; per-fragment sampling of the tile array is deferred (needs a tile binding in the golden-protected lit shader).
- Only dataset cells with a colour layer consume the tile; procedural cells, hex, the water colour, the morph colours and the shoreline field stay CPU.
- The render review needs the local dataset `target/earth/gebco-l5`, so CI skips it; the mesh-level pair comparison does not need it and runs on the software adapter in CI.
- No end-to-end win is claimed; the CPU still builds and draws first. Measurement is Phase 35.
- The mesh-level comparison runs on procedural patches (vertex colours from the palette); the dataset path is covered by the render test only.
- No `33-VALIDATION.md`, no code review.

Gate (all exit 0): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask check-deps` (22 packages); tests of engine-render, engine-render-wgpu, engine-sdk, xtask (docs_policy), planetary-terrain, planetary-core, and of planetary-app the lib (109) and `parity_table`, `sdk_only`, `gpu_colour_draw`, `telemetry`, `app_headless`, `frame_baseline_planet` (goldens unchanged), `gpu_stage_render` (3 worlds, detail scatter unchanged), and `gpu_colour_draw`, `gpu_colour_draw_render`, `gpu_stage_render` again under `ARC_GPU_CAPS=none` (CPU path, skip lines, no promotion). Not run: `appearance_handover*`, `appearance_series`, `dataset_descent_gate` and the rest of the planetary-app debug suite (slow; Phase 35 runs them). Hardware: Intel Arc B580 (Vulkan) and WARP; the disk filled once during the gate (target/debug/incremental was removed and the failed link re-run, no code effect).
