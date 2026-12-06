# 24-06 Summary: timings, example, docs, gate

- `engine_sdk::gpu_report` builds the overlay snapshot rows for any app: capability notes, `instances`, `instances drawn`, `instance draw calls` and one row per graph pass (GPU time, or CPU encode time with a notice without timestamp queries). Unit tests for both clocks.
- Example `basic_scene`: `--instances <n>`, `--gpu-instancing`, `--hzb`, F3 overlay behind the new feature `egui-overlay` of `conventional-3d`; `conventional_3d::instances::grid_batch`; headless test with 100k instances on the null backend (one bucket, zero per-item draws).
- Executor checkpoint (done): 100k instances with occlusion on and the overlay drawn, VIEWED: `C:/development/gate-target/phase24/png/instances_overlay.png` shows `instances 100000`, `instances drawn 75336`, `instance draw calls 2` and the GPU rows `instance-cull 0.15 ms`, `scene`, `instance-draw 0.32 ms`, `depth-pyramid 0.04 ms`, `occlusion-cull 0.02 ms`, `instance-draw-late`, `overlay`. The test `the_overlay_shows_cull_pyramid_and_draw_times` asserts those names.
- Docs: ADR-0036 (+ index), `docs/sdk-usage.md` (all three flags, the feature, the API), `docs/limitations.md`.
- Gate and requirement bookkeeping: see 24-VERIFICATION.md.
