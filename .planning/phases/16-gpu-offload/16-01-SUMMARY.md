# 16-01 SUMMARY (G-01): profile first

Done. Full tables and method in `.planning/research/gpu-offload-profile.md`.

Delivered
- Runtime stage timers (`engine-sdk` `FrameTimings`, `SceneState::timings`), backend CPU stage timers and a non-blocking 3-slot GPU timestamp ring (`engine-render-wgpu/src/gpu_timing.rs`; scene pass plus the post passes, also used by `post_timings()` which no longer blocks the frame path), `RenderBackend::timings()` (default zero for backends that do not measure), `gpu_frame` scopes in `planetary-terrain`.
- 22 new perf CSV columns appended (`rt_*`, `be_*`, `gpu_*`, `gf_*`); existing columns unchanged. Unattributed frame time fell from about 40 percent to under 3 percent.
- `cargo bench -p planetary-dataset --bench tile_stages`: per-tile stage costs (procedural about 4 ms per cell, dataset 12 to 22 ms).

Findings
- Real-time replay (60 Hz, 1280x720 default window): main-thread CPU about 7 ms per frame (procedural), 5 ms (dataset); GPU 2.3 to 3.7 ms (clouds and sky 70 percent); the rest is the present wait.
- Hitches are in the present path, not in any engine stage (stage times equal the average in hitch frames; no lazy pipeline compile).
- GPU culling of the selected cells can win at most about 0.2 to 0.3 ms per frame; draw submission (uniform writes, `queue.submit`, encode: about 2.5 ms) is the main GPU-addressable CPU slice; selection and set building (2.8 ms) stay on the CPU; per-tile generation is the one large parallel workload (latency and cores, not frame ms).
- The unpaced (`immediate`) replay is not a valid benchmark: the camera outruns streaming and the workload changes run to run. Use `fifo` with `--replay-step 0.016667`.

Deviations: none from the plan; the glare edits of another session in the working tree of `engine-render-wgpu/src/post.rs` were not committed with this plan (this plan was committed from a clean worktree).
