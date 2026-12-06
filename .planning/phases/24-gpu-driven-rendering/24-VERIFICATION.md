---
phase: 24-gpu-driven-rendering
status: passed_with_gaps
verified: 2026-12-06
---
# Phase 24 verification

| Criterion | Evidence | Result |
|-----------|----------|--------|
| 1. 100k instances of a mesh render in the conventional scene with a bounded number of draw calls | `crates/engine-sdk/tests/instancing_gpu.rs::a_hundred_thousand_instances_take_one_draw` on Intel Arc B580 (Vulkan), 960x540: total 100000, 1 draw call (`instance_draws`), drawn 77671 after culling; PNGs viewed: `C:/development/gate-target/phase24/png/instances_100k_gpu.png`, `instances_100k_gpu_hdr.png`, `instances_100k_cpu.png`, `conventional_100k_gpu.png`. `conventional-3d/tests/headless_instancing.rs`: 100k instances reach the backend as one bucket with zero per-item draws | pass |
| 2. GPU cull output matches the CPU twin; flag off falls back to the CPU path | `tests/instance_cull_parity.rs`: 0 of 5000 decisions flipped, with and without a distance limit, on WARP and on hardware; frame level: plain, CPU path and GPU path images identical (max channel difference 0) for 900 cubes, also on the all-off device; 100k GPU vs CPU image compared in the 100k test; `InstanceSettings::gpu_cull` false is the default | pass |
| 3. Multi-draw only with the capability and when a benchmark justifies it | `set_multi_draw` (default off) needs `indirect_first_instance && multi_draw_indirect`; `tests/draw_modes_bench.rs` numbers in ADR-0036 and 24-04-SUMMARY: equal GPU time, up to 0.027 ms less CPU encode time at 256 buckets; not justified, left unused | pass |
| 4. HZB occlusion culls hidden instances in a test scene and is off by default | `occlusion_hides_what_the_wall_hides_without_changing_the_picture`: 588 drawn with occlusion off, 35 with it on, images pixel-identical, 2 draws (two phases); also on the all-off device; PNGs viewed: `hzb_off.png`, `hzb_on.png`; `InstanceSettings::occlusion` defaults to false | pass |
| 5. Per-pass GPU timings for cull, depth pyramid and draw are published | `gpu_report` rows in the overlay snapshot and the PNG viewed: `instances_overlay.png` (gpu `instance-cull`, `depth-pyramid`, `instance-draw`, `occlusion-cull`, `instance-draw-late`, plus instance counters); `the_overlay_shows_cull_pyramid_and_draw_times` asserts the names; `gpu_report` unit tests cover the CPU-timer fallback | pass |

## Requirements
DRAW-01, DRAW-02, DRAW-03, DRAW-04 satisfied. DRAW-05 satisfied on the SDK-built 100k scene; see the gap on the windowed example.

## Gaps and limits
- The `basic_scene` example (`--instances 100000 --gpu-instancing [--hzb]`, F3 with `--features egui-overlay`) was built, clippy-clean and run headless on the null backend; it was not run in a real window. The offscreen GPU renders above use the same SDK API and app structure.
- Phase 22/23 baselines: the "before" run of the planetary half compiled while the first additive engine-render edits were being made (additive only; results identical before and after).
- PROF-01 stays partial (unchanged): the new kernels have per-graph-pass stamps; the RT/denoise internals are still timed within their graph pass only.
- The 100k scene re-uploads 6.4 MB of instance matrices per frame; the CPU path's cull time was not measured separately.
- Occlusion test scene is synthetic (a wall and a field); no moving-camera visual review.
- The benchmark's K = 1 row (0.137 ms) is likely a clock ramp and is unexplained.

## Gate
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (also `--all-features`), `cargo xtask check-deps`, `cargo test --workspace` (log `C:/development/gate-target/phase24/workspace-test2.log`), xtask docs_policy tests (included in the workspace run), baselines (frame_baseline raytracing, both gpu_cull, image_diff, frame_baseline_planet, desert and rocky goldens, overlay_pass_times) before, after the wgpu work and at the end: green, bit-identical. `docs/sdk-usage.md` names `--instances`, `--gpu-instancing`, `--hzb`, the `egui-overlay` feature and the API. No `cargo bench --benches`; nothing pushed.

## Deviations
- Planning ran without researcher and plan-checker subagents (the plans are short and the code was explored directly).
- DRAW-03 threshold tightened to an absolute saving (0.1 ms or 10 percent GPU) after seeing the numbers; disclosed in 24-04-SUMMARY.
- `headless_lit` asserted four registered pipelines; the runtime now registers a fifth (instanced), the assertion was updated.
