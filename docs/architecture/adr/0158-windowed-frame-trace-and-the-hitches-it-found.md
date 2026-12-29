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

## Cross-vendor A/B (v1.45, same binary, same trace tool, same `walk.ron`, 1920x1080 window)

AMD Radeon RX 6700 XT (RADV, Mesa 25.2.8, Ubuntu 24.04, X11 through Xwayland), Immediate (`--profile`), three plain runs and one with `xdotool` moving the pointer over the window at about 500 Hz, 88 s each (frames after the first 100):

| run | frames | p50 wall | p99 wall | max wall | wall > 25 ms | `queue.submit` > 15 ms | `queue.submit` max | between-redraw > 25 ms |
|---|---|---|---|---|---|---|---|---|
| AMD 1 | 6195 | 14.2 | 18.9 | 24.1 | 0 | 0 | 9.6 | 0 |
| AMD 2 | 6190 | 14.2 | 19.0 | 22.7 | 0 | 0 | 7.1 | 0 |
| AMD 3 | 6189 | 14.2 | 18.8 | 21.5 | 0 | 0 | 6.6 | 0 |
| AMD pointer | 6195 | 14.2 | 18.7 | 21.0 | 0 | 0 | 6.5 | 0 (max 0.3) |
| Intel B580, Windows (six of the earlier runs) | 4200 to 8000 | 10.2 to 20.3 | 19 to 30 | 48 to 782 | 22 to 322 | 3 to 11 | 38 to 60 | 0 to 12 (max 17 to 771) |

Result: the 30 to 60 ms `queue.submit` stalls and the 25 to 780 ms redraw gaps do not occur on AMD/Linux with the same code (about 25 000 frames, no frame over 25 ms, `queue.submit` never over 10 ms, no gap). They are specific to the Intel/Windows path (driver, WDDM or the Windows message loop). On Intel the stalled submits cluster at 30 to 35 ms (a fixed wait, not a spread of work), independent of draws, uploads (39 or 40 per frame, 5.9 MiB or 0.3 MiB with the instance upload off), instance count and `hdr_compile`, and a quarter of them follow a shadow-redraw frame. Nothing in our own counters predicts them, so no fix in this code was proven; none was made.

Limits of this comparison: the rig's desktop session was locked, so the compositor throttled a Fifo window to 1 frame a second (the Fifo arm is not valid and was not run (a second attempt after the session was unlocked was cut short when it locked again; no headless Wayland compositor, sway or weston, is installed on the rig and installing one needs sudo, so the Fifo arm is still open)), and the pointer arm may not have reached a locked session; the Immediate arm presents nothing the compositor shows. The offscreen GPU-side numbers (62.7 fps, max 21 ms) agree with the windowed AMD numbers. The Intel side was not re-run in this pass (the user's machine stays free).

## Timer overlay

`tour m:ss.t  wall m:ss.t  frame N` is drawn by the engine's screen text labels (top left) in `--live` (default on, `.` toggles, `--no-timer` off) and in stills with `--shot --timer` (`tour` only); the title bar keeps it too.

Addendum (timer fix): the first version showed wall time since the Village was created, which includes startup and runs ahead of the camera (the tour clock adds the engine `dt`, clamped to 250 ms per frame), so a reported time could not be matched to a tour second. `tour` is now the simulation clock the camera and the trace `tour_t` column use (`--time` offset included, free-fly too); wall time is a second, labelled field and equals the trace `t_s` column. Tested with an injected wall value in `trace::tests`; no sleeps.

## Honest limits

Nothing in this ADR fixes a hitch. Persistent instance buffers, the tighter walk test, occlusion culling, instanced plants, the windowed close test and the texture flutter and tall-wall shimmer reports were not started in this pass (v1.45 stays open on them).
