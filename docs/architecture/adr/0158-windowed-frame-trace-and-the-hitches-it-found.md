# ADR-0158: A trace of the real window, and what it says about the hitches

Status: accepted (v1.45, partial; the hitch causes below are measured, not all fixed)

## Context

v1.44 could not reproduce the user's windowed hitches (236 ms worst frame) offscreen. The offscreen path has no window, no present and no message loop, so the question was answered with a measurement of the real path.

## Decisions

1. `village --live --trace <file> [--trace-secs s]` writes one CSV line per frame (columns in `docs/sdk-usage.md`). New measurements it needed: `BackendTimings::pace_wait_ms` and `poll_ms`, `SceneState::host_between_ms` / `host_redraw_ms` (time outside and inside a redraw, our own clock; the runtime's `dt` is clamped by the timeline and hides long frames), the window events of the loop (`engine_platform::EventStats`, off unless enabled) and a watchdog thread that reports when the whole process oversleeps. `--live` opened a 1280x720 window whatever `--size` said; it now uses `--size`.
2. Windowed walks (1280x720 and 1920x1080 requests, Intel Arc B580, Vulkan, `walk.ron`, 88 s, Fifo and Immediate with `--profile`), nine runs, show three kinds of long frame:
   - **Stalls inside `queue.submit`** of 30 to 60 ms (everything else in the frame normal, GPU time 7 to 11 ms, no pacing wait, no present wait). One to eight per 90 s run, at no fixed place on the path, more of them in the first 20 s; the offscreen walk shows the same at its early frames (queue submit 18 to 28 ms at frames 5 to 94). They do not depend on the 5.9 MiB instance upload: with that write skipped (experiment, removed) they stayed (8 and 14 frames over 30 ms in two runs). Cause not found: it is inside wgpu/the Intel driver; thread CPU time against wall time inside the call, DX12 against Vulkan, and per-frame resource-creation counters are the next measurements.
   - **Time between redraws, outside our code**: 25 to 780 ms gaps with 0.01 ms of our event handlers and a normal redraw. They appeared in two of three Immediate runs with the machine otherwise busy (GPU time 20 ms in the worst run against 8.6 in a quiet one) and in a run where a script moved the cursor over the window at 500 Hz (p99 of the gap 7 ms against 0.3 ms without; maxima 57 and 157 ms). Drawing from `about_to_wait` instead of waiting for `RedrawRequested` did not remove them (maximum 165 ms), so it is not paint-message starvation. Where in the loop the time goes is not known.
   - Shadow-cache redraw frames (4000 or more draws) cost 5 to 12 ms more CPU in `submit`; they are not hitches by themselves (25 to 31 ms walls).
3. The 236 ms frame was not reproduced; the closest are the 782 ms and 150 to 380 ms gaps in the message loop, which are not in the village's code path.

## Honest limits

Nothing in this ADR fixes a hitch. Persistent instance buffers, the tighter walk test, occlusion culling, instanced plants, the windowed close test and the texture flutter and tall-wall shimmer reports were not started in this pass.
