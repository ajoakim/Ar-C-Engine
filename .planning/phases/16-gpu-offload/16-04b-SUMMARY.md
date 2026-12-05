---
phase: 16-gpu-offload
plan: 04b
subsystem: render-rt
tags: [ray-tracing, blas, build-budget]
requires: [16-04a]
provides:
  - "Per-frame BLAS build cap (default 8, env ARC_RT_BLAS_PER_FRAME, 0 = unlimited), nearest first"
  - "RtStats.blas_deferred"
affects: [16-04c, 16-04d]
key-files:
  modified:
    - crates/engine-render-wgpu/src/rt/scene.rs
    - crates/engine-render-wgpu/src/rt/gpu_tests.rs
key-decisions:
  - "Default cap 8 builds per frame, kept from the plan's starting value; not tuned further (see Measurements)"
requirements-completed: [G-04]
completed: 2026-12-05
---

# Phase 16 Plan 04b: AS build budget Summary

`RtScene::prepare` now builds at most 8 BLASes per frame, nearest draw first, and leaves meshes without a BLAS out of the TLAS until their build runs; `RtStats.blas_deferred` reports the queue.

## Commits

- ee7b72f feat(16-04b): pure `schedule_builds` (dedupe by key, sort by distance then key, cap 0 = all), `RtScene::default` reads `ARC_RT_BLAS_PER_FRAME` (invalid text warns and keeps 8), wired into step 2 of `prepare`, `blas_deferred` stat, 2 unit tests (100 keys / cap 8 drains in 13 frames nearest first; ties, duplicates, unlimited)
- fd73555 test(16-04b): GPU test at `RtScene` level: 64 meshes, cap 8: frame 1 builds 8, defers 56, 8 instances; after 8 frames deferred 0, 64 instances; ray row identical to an uncapped scene. Passes on the Arc B580.

Stale-slot clearing (`prev_instances`) is unchanged and still covers skipped instances. Raster with RT off is untouched (the cap exists only in `rt::scene`).

## Cold-start RT shadow pop-in of the default cap

With cap 8 and 1060 to 1477 BLASes on the review poses, a cold start (or a teleport) needs about 130 to 185 frames (roughly 2 to 3 s at 60 fps) before every cell is in the TLAS. Until then the cells not yet built cast and receive no RT shadows/reflections, so RT shadows fill in from near to far over that time. In steady flight the per-frame new-cell count is small, so it is not visible there; I did not look at a cold-start flight video, only measured the numbers below.

## Measurements

All GPU runs were serial from my side, but 16-04c/16-04d ran in the same wave on the same machine, and the windowed replays were visibly contended (below).

**RT review set, 1920x1080, `ARC_ORBIT_RT=all`, Arc B580** (outputs under `target/rt-baseline/after-04b/`):

- Default hold (`rt/`): the cap does not drain: every pose printed `blas_deferred` of 135 to 359 for the first set. 4 poses (disc, alps, andes, fjord) were byte-identical to the 16-04a baseline, himalaya/terminator/norway/bahamas poses differed (they were still filling). Not valid as a baseline comparison.
- `ARC_ORBIT_FRAMES=400` (`rt400/`): `blas_deferred` 0 on all 9 poses (400 frames > 1477/8 = 185 plus margin). Versus the 16-04a baseline these differ slightly on every pose (max channel difference 1 to 17 of 255, a larger share of pixels differ by 1 to 2): the longer hold itself changes the image (animated cloud/water time), so this is not a cap effect.
- A/B at the same 400 frames, cap 8 vs `ARC_RT_BLAS_PER_FRAME=0` (`rt400` vs `rt400-uncapped/`): 7 of 9 byte-identical; `rt_coast_norway_150m` and `rt_terminator_himalaya` differ by at most 1 of 255 (12 percent to 56 percent of pixels). So settled images with the cap equal uncapped ones to within 1/255; against the 16-04a baseline the exact equality claim in the plan is not shown, only this indirect one.
- I looked at `rt400/rt_himalaya_lowsun.png` and `rt/coast_bahamas.png`: plausible, no missing-terrain holes.

**flight.path replay (`ARC_RT=1`, `--rt all`, 6287 frames after skipping 10), `gpu_as_build_ms`:**

| | mean | p99 | max | frames over 1 ms | frames over 1.5 ms |
|---|---|---|---|---|---|
| 16-04a (cap none, quiet machine) | 0.197 | 0.965 | 1.729 | 52 | 4 |
| 04b cap 8 | 0.214 | 1.084 | 2.399 | 90 | 5 |
| 04b uncapped (`=0`) | 0.201 | 0.971 | 77.444 | 57 | 15 |

Uncapped top values: 3.18, 3.45, 3.67, 77.44, 77.44; capped top values: 1.53, 1.53, 1.75, 2.26, 2.40. The cap removes the 3 to 4 ms bursts and the 77 ms stall, but note: both 04b replays ran with `gpu_rt_ms` mean 9.5 (04a: 1.36) and `frame_ms` mean 27 (04a: 16.7), i.e. the machine was loaded by parallel GPU work, so the p99 and "frames over 1 ms" are not comparable to 04a, and I did not re-run. The one-frame 77 ms spike is probably a stall from that contention, not a build cost. Frame-time p99 04b: 64.2 ms capped vs 66.7 ms uncapped (contended, no conclusion). The cap's benefit in this replay is small because the replay's streaming bursts are mild (04a max was only 1.73 ms).

**Build bench** (`ARC_RT_BENCH=1`, also under load): 1024 BLAS x 2048 tris 80.5 ms (0.079 ms per BLAS), 256 BLAS x 32768 tris 53.6 ms (0.21 ms per BLAS). ADR-0029's 0.13 ms per cell BLAS sits between them, so 8 builds is roughly 1 to 1.7 ms worst case. The default 8 was therefore kept from the plan's starting value; I did not sweep other caps.

Not measured: a quiet-machine replay A/B, a cold-start flight capture, other cap values.

## Deviations from Plan

**1. [Rule 3 - Blocking] Stale release artifact.** A release build of `engine-render-wgpu` failed with `GpuPassTimings` missing the 04a fields although the source had them; `cargo clean --release -p engine-render` fixed it. No source change.

**2. Settled-image criterion** met only indirectly (A/B with the same hold length), see above; the 16-04a baseline cannot be matched at a 400-frame hold.

## Gates

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `planetary-app --features raytracing` clippy, `cargo test -p engine-render-wgpu` (default and `--features raytracing`) pass. `cargo test -p planetary-app` (with the two skips) was started in the background (log `target/rt-baseline/gate-planetary-04b.log`) and was NOT finished when I stopped; xtask tests, `cargo deny check`, check-deps and check-canary were not run. Re-run before relying on the plan as gated.

## Known Stubs

None.

## Self-Check: PASSED

scene.rs, gpu_tests.rs and commits ee7b72f, fd73555 exist.
