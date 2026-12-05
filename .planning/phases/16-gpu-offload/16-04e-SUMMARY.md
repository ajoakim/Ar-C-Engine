---
phase: 16-gpu-offload
plan: 04e
subsystem: render-rt-morph-blas
tags: [ray-tracing, geomorph, blas, compute-kernel]
requires: [16-04b, 16-04c, 16-04d]
provides:
  - "RayTracingSettings::morph_blas (mode token `morph_blas`, default off, not in `all`)"
  - "rt/morph.rs + shaders/rt_morph.wgsl: geomorph position kernel, CPU twin, size-checked dispatch"
  - "RtScene: per-vertex-buffer position buffers (STORAGE | BLAS_INPUT), blend-threshold rebuilds inside the 16-04b cap, RtStats::blas_rebuilt"
affects: []
key-files:
  created:
    - crates/engine-render-wgpu/src/rt/morph.rs
    - crates/engine-render-wgpu/src/shaders/rt_morph.wgsl
  modified:
    - crates/engine-render/src/post.rs
    - crates/engine-render-wgpu/src/{backend.rs,rt/mod.rs,rt/scene.rs,rt/gpu_tests.rs}
    - extensions/planetary/planetary-app/tests/orbit_review.rs
    - docs/architecture/adr/0029-experimental-ray-tracing.md
    - docs/limitations.md
requirements-completed: [G-04]
completed: 2026-12-05
---

# Phase 16 Plan 04e: Morph-aware BLAS Summary

With `morph_blas` in the RT mode list, morph-layout meshes are traced against the surface the raster draws (`mix(position, morph_position, blend)`), written per mesh by a compute kernel into a STORAGE | BLAS_INPUT buffer and rebuilt when the blend moves more than 0.05. It works and is tested on the Arc B580; the visible gain on stills is small (viewed), and the cost is +10 to +13 MB and about +0.1 to +0.2 ms mean GPU AS time in a flight.

## Commits

- e18dfd9 feat: morph-aware BLAS (token, kernel, CPU twin, rebuild policy, three GPU tests)
- 70848db docs: ADR-0029 addendum and limitations for 16-04a..e, `orbit_review` prints the morph-cell counts

## Results

### Research assumption A1 settled
A buffer created `STORAGE | BLAS_INPUT`, written by a compute pass, feeds a BLAS build in the same encoder and a ray query hits the written quad at distance 3.0 within 1e-4, and misses outside it (test `a_compute_written_buffer_feeds_a_blas_in_the_same_encoder`, Arc B580, Vulkan). The direct path is the design; no copy fallback was needed.

### Kernel parity
`morph_kernel_matches_the_cpu_formula`: seeded `PosNormalUvMorph` (stride 60) and `PosNormalUvMorphColor` (stride 96) meshes, 1000 vertices, coordinates up to +-5000 m, blends 0, 0.37, 1: worst absolute error 4.88e-4 m, which is exactly one f32 ulp at 4096 to 8192 (operands of opposite sign lose a bit to the GPU's operation order). The plan's 1e-4 m bound is below one ulp for coordinates over about 1 km, so the test asserts 5e-4 (1 ulp of 5 km). A source buffer smaller than `stride * count` or a destination smaller than 12 bytes per vertex is refused (nothing recorded; also filtered out before scheduling), as the threat model asks.

### Morph rebuild test
`morph_blas_traces_the_blended_surface_and_rebuilds_past_the_threshold`: quad whose morph position is 1 m above. Blend 0.6 gives a hit at 2.4 (within 1e-3, the CPU surface); blend 0.62 rebuilds nothing and the stale BLAS still hits at 2.4; blend 0.9 rebuilds one BLAS (hit at 2.1); flag off traces the blend-0 mesh (3.0); `forget_buffer` drops the position buffer. The 16-04b scheduling tests and the capped-settle GPU test pass unchanged.

### Review set (1920x1080, clouds off, BLAS cap off, steady state; baseline = `all`, morph = `all,morph_blas`)
Files: `D:/arc-frames/04e/{raster,base,morph,morphdn}/*.png` and logs (C: has no space).

Mid-morph poses: the plan named `rt_fjord_8km` and the Himalaya pose, but they are not mid-morph: drawn cells with 0 < morph < 1 are fjord 1 of 900, himalaya_lowsun 0 of 900, coast_bahamas 0, norway 0. The poses with mid-morph cells are `bahamas_oblique` (327 of 898 at 0.2..0.8), `orbit_disc_africa` (250 of 685), `rt_terminator_himalaya` (259 of 746), `rt_alps_lowsun` (79) and `rt_andes_lowsun` (71). So fjord and Himalaya cannot show a geomorph effect and indeed differ by 0.000 percent of pixels.

Metric: RT-affected pixels = pixels where the baseline RT image differs from the RT-off raster image by more than 8/255 (shadow, AO and reflection effect; the harness has no sun-visibility debug output, so this is the stand-in). Share of those that differ between baseline and morph by more than 8/255:

| pose | RT-affected % of frame | differ base vs morph, % of frame | share of RT-affected that differ |
|---|---|---|---|
| rt_terminator_himalaya | 0.10 | 0.046 | 44.3% |
| rt_andes_lowsun | 2.55 | 0.073 | 2.8% |
| rt_alps_lowsun | 0.75 | 0.009 | 1.1% |
| rt_himalaya_lowsun, rt_fjord_8km | 2.2, 3.2 | 0.000 | 0.0% |
| coast_bahamas, norway, orbit_disc | | 0 (byte-identical) | 0 |
| bahamas_oblique | 0.00 | 0.000 (not byte-identical) | |

Viewed (`D:/arc-frames/04e/crop_rt_andes_lowsun.png`, `crop_rt_terminator_himalaya.png`; raster, baseline, morph, diff in four quadrants): in the terminator view the baseline RT image carries scattered blue speckle patches on distant terrain (false shadow from the blend-0 mesh sitting below the drawn surface); the morph-aware image does not, and is closer to the raster. In the Andes view the differences are a few bands along mid-morph ridges where the shadow edge moves by a few pixels. What remains: the stair-stepped shadow edges on the Andes crop are the same with and without `morph_blas` (and with `denoise`, `crop_andes_dn.png`), so they are not a geomorph effect and I did not fix them. I did NOT see a clearly visible acne reduction on the fjord or Himalaya crops (the plan's wording), because those poses have no mid-morph cells. Measured improvement is therefore: speckle removal at orbital distance, small edge shifts elsewhere.

Cost (min of 15 frames in the held pose hides rebuild frames; the replay below is the real number): position buffers add 10.0 to 13.3 MB over 9 poses (about 12 bytes per vertex of 900 cells; baseline 454 to 556 MB). Frames that rebuild 50 to 80 BLASes (about 62 to 90k triangles) cost 0.8 to 1.25 ms of CPU record time versus 0.1 to 0.35 ms; `blas_rebuilt` per frame at the last frame of each pose: orbit_disc 0, bahamas_oblique 0, coast_bahamas 79, himalaya 79, alps 51, andes 55, fjord 61, terminator 0, norway 77 (the morph factor of cells is still moving then; the pose is held, not frozen). `gpu_rt_ms` unchanged (differences under 1 percent).

### flight.path replay (6287 frames, windowed, fifo, ARC_RT=1, `--rt all` vs `--rt all,morph_blas`, first 10 skipped)
Taken back to back in the machine state where the replay is vsync-bound (frame_ms 16.67; see the gpu_rt_ms section: the other state doubles or quintuples GPU times):

| | `all` (m_head_1) | `all,morph_blas` (m_morph_1) | `all,morph_blas` repeat (m_morph_2) |
|---|---|---|---|
| gpu_as_build_ms mean / p99 / max | 0.177 / 0.475 / 4.82 | 0.363 / 1.142 / 2.07 | 0.273 / 1.180 / 2.47 |
| gpu_rt_ms mean / p99 | 1.440 / 3.10 | 1.601 / 3.24 | 1.293 / 3.10 |
| gpu_total_ms mean / p99 | 2.649 / 4.20 | 3.498 / 5.17 | 2.687 / 4.50 |
| prepare_ms mean | 3.48 | 3.13 | 3.57 |

The AS span grows by 0.1 to 0.2 ms mean and its p99 by about 0.7 ms (the rebuilds, inside the cap). Run-to-run noise is about the size of the difference in the other columns. (`D:/arc-frames/04e/m_*.csv`; one more `all,morph_blas` run in the other machine state, `replay_morph.csv`, read 0.716 / 4.09 / 6.72 for as_build against 0.387 to 0.486 for `all` in that state.)

### gpu_rt_ms 1.4 ms (16-04a) to about 9 ms (16-04b onward): machine state, not a regression
Windowed `flight.path` replay, `--rt all`, ARC_RT=1, 6287 frames, first 10 skipped, release builds; 16-04a code from a temporary detached worktree at c97d5de (removed afterwards, its target dir too), current HEAD from the main tree. gpu_rt_ms mean:

| run | 16-04a (c97d5de) | HEAD |
|---|---|---|
| back-to-back pair, 1st | 1.862 (frame_ms 16.66) | 1.460 (16.67) |
| back-to-back pair, 2nd | 1.570 (16.67) | 1.434 (16.67) |
| earlier in the session, other machine state | 3.057 (31.5), 1.432 (16.73) | 2.591 (31.4), 3.014 (30.8), 8.754 (25.7), 8.745 (25.7) |

The same binary yields 1.4, 2.6 to 3.0 or 8.75 ms depending on the minute, and frame_ms tells which state the machine was in: 16.67 ms (vsync-locked, GPU well fed) gives 1.4 to 1.9 on both commits (HEAD is not slower: 1.45 and 1.43 against 1.86 and 1.57); 25 to 31 ms frames (the present cadence fell off 60 Hz, the GPU idles between frames and runs at low clocks or shares the GPU with other desktop clients: warp, firefox, steam and spotify were running throughout, and a leftover planetary-app test suite from 16-04d was running during part of the session) give 2.6 to 8.75 ms. 16-04b/c/d numbers of about 9 ms are the slow state; 04d's own replay had frame_ms 25.7 and gpu_rt 8.67 to 9.00, which matches my slow-state HEAD runs (25.7 / 8.75) exactly. I did not find a code cause and did not look for one beyond comparing the two commits in matching states; the "idle machine" the task asked for was not achievable (other desktop applications run constantly and I was not allowed to stop foreign processes), so the pair above is the evidence. Recommendation for later plans: always report frame_ms next to gpu_rt_ms and only compare runs whose frame_ms is vsync-locked.

### Planetary-app suite
Two runs exist:
1. The 16-04d suite, still running when this plan started (a leftover process, not started by me; I was not allowed to stop it), finished during this plan at the 16-04d code: `D:/arc-frames/04d/planetary-tests.log`: 27 test binaries, all `test result: ok`, 0 failed (appearance_handover 612 s, flicker 350 s, descent 172 s ...). It ran concurrently with part of my work, which is another reason for the noisy timings above (the review renders were taken with it running; they are images, not timings).
2. Run on the final 04e code in the background: log `D:/arc-frames/04e/planetary-tests.log`. FINISHED, exit code 0 (about 28 minutes): every test binary `test result: ok`, 0 failed (`cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module`). So the suite is now confirmed green for the 16-04a..e code.

## Deviations from Plan

1. **[Rule 1] Kernel tolerance 5e-4 m instead of 1e-4 m.** 1e-4 m is below one f32 ulp for operands over about 1 km; measured worst error is one ulp of 5 km (4.88e-4). Documented in the test and the ADR addendum.
2. **[Rule 3] Pose choice.** Fjord and Himalaya contain no mid-morph cells (see above); the metric and views were made on bahamas_oblique, terminator, alps, andes and the disc. As 16-04a suggested, I added the morph-cell counts to `orbit_review` (committed).
3. **Shadowed-pixel metric** is "RT-affected pixels vs raster" (no sun-visibility debug render exists), a stand-in.
4. **Renders in `D:/arc-frames/04e/`** (C: has 370 MB free), not `target/rt-baseline/after-04e/`; with clouds off and the BLAS cap off, as in 16-04d, so variants are comparable; no 3-casters run (16-04d did not recommend it).
5. `blas_built` no longer counts rebuilds (they are in `blas_rebuilt`); identical for the default path.
6. The position buffer is shared by all pieces of a vertex buffer, but a rebuild of one piece does not force the others (the cap may rebuild them in later frames); each BLAS keeps the blend it was built at. Pieces built in one frame always share one written blend.

## Deferred / not done

- 16-04f (pooled buffers, multi-draw-indirect): untouched, by plan.
- Stair-stepped shadow edges in the Andes crop: not caused by geomorph, not investigated.
- `xtask sdk_usage_names_exist_in_source` (missing `--bathymetry-scale` in docs/sdk-usage.md) and `engine-render-wgpu` `denoise_gpu::a_moving_camera_leaves_no_ghost_trail` without the `raytracing` feature fail as before (pre-existing, noted in 16-04c/d, not touched).
- `ARC_ORBIT_RT_CASTERS=1` third render run: not taken.
- The CRLF warnings on commit come from the working copy's line endings; I did not change `.gitattributes`.

## Known Stubs

None.

## Threat flags

None beyond the plan's register (kernel indexing guarded by the invocation bound and the CPU size checks; rebuild storm bounded by threshold and cap; no new RT API beyond BLAS build from a buffer).

## Self-Check

Gates on the final tree: fmt check, clippy `-D warnings` workspace-wide with and without `planetary-app/raytracing`, `cargo test -p engine-render -p engine-sdk`, `cargo test -p engine-render-wgpu` with `raytracing` (all pass including the three new GPU tests) and without (the one known failure), xtask (one known failure), `cargo deny check`, check-deps and check-canary all OK. Commits e18dfd9 and 70848db exist; rt/morph.rs and rt_morph.wgsl exist.
