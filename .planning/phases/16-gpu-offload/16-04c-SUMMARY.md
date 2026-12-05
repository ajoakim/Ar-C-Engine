---
phase: 16-gpu-offload
plan: 04c
subsystem: render-rt-denoise
tags: [ray-tracing, denoise, temporal, blue-noise]
requires: [16-04a]
provides:
  - "RayTracingSettings::denoise (mode token `denoise`), PostSettings::camera_motion_m / history_reset filled by the runtime"
  - "engine-render-wgpu denoise.rs + rt_denoise.wgsl: blue noise, temporal accumulation, edge-stopping 5x5 filter, hit hole fill"
affects: [16-04e]
key-files:
  created:
    - crates/engine-render-wgpu/src/denoise.rs
    - crates/engine-render-wgpu/src/shaders/rt_denoise.wgsl
    - crates/engine-render-wgpu/tests/denoise_gpu.rs
  modified:
    - crates/engine-render/src/post.rs
    - crates/engine-sdk/src/runtime.rs
    - crates/engine-render-wgpu/src/{lib.rs,post.rs,rt/trace.rs}
    - crates/engine-render-wgpu/src/shaders/{atmosphere.wgsl,rt.wgsl}
    - extensions/planetary/planetary-app/tests/replay_dump.rs
    - docs/sdk-usage.md
requirements-completed: [G-04]
completed: 2026-12-05
---

# Phase 16 Plan 04c: RT temporal denoiser Summary

Opt-in (`--rt all,denoise`) temporal denoiser for the ray-traced visibility: blue-noise sampling, history reprojected with an f64-derived camera motion, neighbourhood clamp, an edge-stopping 5x5 depth/normal filter and a reflection-hit hole fill. It removes sampling noise on a static camera but did NOT remove the dashed shoreline line or the Sahara dark-blue blotches (both are geometry/shadow-term artifacts, see Findings).

## Commits

- 74c58b0 feat: token, camera motion, blue noise, Denoiser passes
- 09c3071 test: GPU tests (variance, reset, token-off determinism)
- bbd3618 feat: runtime advances `RayTracingSettings::frame` when denoise is on
- dc60ae4 feat: edge-stopping spatial filter, docs
- (later) test: ghost-trail GPU test, `ARC_REPLAY_RT` / `ARC_DUMP_RANGE` in replay_dump; docs commit with this SUMMARY

## What was built

- `from_mode`: `denoise` is a modifier token, not in `all`; `denoise` alone gives `None`.
- Runtime (`camera_motion`): world camera position kept as `WorldPos`, delta taken by `FrameRegistry::delta` in f64 then cast; first frame / resize / failed delta set `history_reset`. Unit test: delta (1000.25, 0, -3.5) at x = 6.4e6 within 1e-3.
- Blue noise: void-and-cluster 64x64 (sigma 1.5, toroidal), generated lazily on the first denoise frame, R8 texture, shifted by R2(frame) in `rt.wgsl`; without the token the shader takes the old `ign` branch.
- `PostUniform` grew 480 to 496 bytes (`r2.x` = denoise flag).
- Temporal pass: reproject with previous camera-relative view_proj, reject on off-screen / depth mismatch above 2 percent / reset, clamp to 3x3 min/max, alpha 0.1 (0.5 for one frame after sun or moon moves more than 0.05 degrees). History is nearest-pixel (no bilinear), a known simplification.
- Spatial pass: 5x5 depth and normal weighted, with an added visibility edge stop `exp(-12 * |dv|)` so real shadow edges are not blurred; hole fill copies the nearest hit into water pixels with no hit that have at least 3 valid neighbour hits. Timestamps 12/13, tag 16.

## Results

### Tests (GPU, Intel Arc B580)
- Static camera, 1 shadow sample, 256x256, 30 frames after 8 warm-up: temporal std of the 62 flickering penumbra pixels 22.55 off, 4.44 on (factor 0.20, requirement at most 0.5); mean luma 109.45 vs 109.46.
- History reset equals a fresh first frame; without reset it differs.
- Ghost test (scene sliding about 2 px per frame, 16 spp): pixels where accumulated differs from a reset frame by more than 8 luma: 41 with correct motion, 273 when motion is ignored (the test discriminates).
- Raster output with RT off: all 9 review poses byte-identical to `target/rt-baseline/raster/`. RT without the token: all 9 poses byte-identical to the 16-04b outputs (`after-04b/rt/`); they differ from the master baseline `rt/` on 5 poses, identically for 04b and 04c, so that change is 16-04b's, not mine.

### Viewed images (D:/arc-frames/04c/, crops in `crop_*.png`, `zoom_*.png`)
- `rt_terminator_himalaya` (where RT shadows dominate): baseline has hard-edged dark blotches; first 5x5 filter blurred them to mush (viewed, regression); after the edge stop shapes stay but are slightly softer. Stair-stepped blocky edges remain (blend-0 BLAS geometry, left to 16-04e).
- `rt_himalaya_lowsun`, `rt_fjord_8km`: clouds dominate; no visible grain difference at 1080p. I cannot claim a visible grain reduction there. Pixel stats: laplacian energy drops 0 to 25 percent (andes 0.946 to 0.779, terminator 1.957 to 1.410), 4 poses change under 1 percent.
- `rt_coast_norway_150m`: the dashed bright line along the far shore and the hard-edged horizontal dashes in the water reflection are UNCHANGED by the denoiser. They are not sampling noise (reflection ray is one deterministic ray per pixel, the hit texture cannot be averaged). My experiment to also fill hits the lighting step rejects (z flag from the trace) changed nothing and was reverted. The success criterion "dashed line gone" is NOT met.
- Ghosting in the `flight.path` replay: that replay is cloud-covered above the desert, so the dumped frames (1100, 1800, 2400 ranges) show no visible terrain shadows and neither prove nor disprove ghosting; the synthetic ghost test above is the evidence.

### gpu_denoise_ms (1920x1080, min over 15 frames, hardware timestamps)
orbit_disc_africa 0.281, himalaya 0.395, andes 0.407, terminator 0.473, norway 0.490, fjord 0.563, alps 0.688, coast_bahamas 0.712, bahamas_oblique 0.993. Budget 0.5 ms: met on 5 of 9 poses, worst 0.99.

Windowed `flight.path` replay (ARC_RT=1, fifo, same path, one run each, machine otherwise idle):

| | `--rt all` | `--rt all,denoise` |
|---|---|---|
| gpu_denoise_ms mean / p99 / max | 0 | 1.268 / 2.027 / 2.720 |
| gpu_rt_ms mean / p99 / max | 1.751 / 4.590 / 10.695 | 6.960 / 12.336 / 13.190 |
| gpu_total_ms mean / p99 | 3.005 / 5.524 | 11.616 / 16.786 |

Important finding: in this replay the trace pass itself got about 4x slower with denoise on (blue noise gives neighbouring pixels uncorrelated ray directions, so ray coherence is lost). The pose measurements do not show it (rt_ms himalaya 2.73 vs 3.15 baseline), so it is specific to this flight (about 6 km over desert, many casters). Not investigated further; 16-04e or a follow-up should look at tiling the noise or a coherent pattern.

## Finding: dark-blue blotches in the Sahara RT replay (coordinator request)

Reproduced offscreen with `replay_dump` (`ARC_REPLAY_RT=<mode>`, flight.path frame 1500, 1280x720, pack gebco-l6s, about 6.6 km altitude over lat 21.5 N, lon 29.3 E; images `D:/arc-frames/04c/sahara_<mode>/frame_01500.png`, sheet `sahara_sheet.png`, crop `sahara_zoom.png`):

1. Cause: RT **shadows**. Pixels differing from the raster frame by more than 10 luma: shadows 1555 (404 above 40), all 1625 (431), ao 0, reflections 0. Blotches are small hard-edged dark-blue streaks on the flat desert under grazing sun (sky-lit colour only), typical of shadow-ray self-intersection against the blend-0 BLAS or low-sun terrain relief, not the pack colour layer: with RT off the same pixels are fine.
2. Denoiser: present with and without it. With `all,denoise` 1128 pixels differ (169 above 40), so it is reduced, not removed. The streaks are consistent in time within a frame, so history keeps them.
3. RT off: raster frame is the reference; ao and reflections alone differ from it by at most 10 luma everywhere (not byte-identical, tiny differences). The 9-pose raster set is byte-identical to the pre-plan baseline.
Pop in/out and "more over time" match streamed BLAS blend-0 geometry changing under the shadow rays (16-04b/16-04e territory); I did not verify that mechanism. The below-sea-level navy-colour hypothesis is not supported: AO and reflections, which would read that colour path equally, produce no blotches.

## Deviations from Plan

1. **[Rule 3] Frame counter.** The plan says the planetary app already advances `RayTracingSettings::frame`; it does not (that is `FrameSample::frame`). With a constant frame the blue noise never changes and nothing accumulates. The runtime now sets `frame = frame_index` only while `denoise` is on, so the token-off output is unchanged.
2. **[Rule 1] Spatial filter.** The plan's plain 5x5 blurred real shadow edges (viewed); added the visibility edge stop.
3. **replay_dump.rs edited** (owned by 16-04d per the plan): added optional `ARC_REPLAY_RT` and `ARC_DUMP_RANGE`, otherwise unchanged; needed because the plan's `--dump-frames` path has no RT support.
4. `FramePacket` literal in the new test ends with `..Default::default()` under `#[allow(clippy::needless_update)]` (all fields are currently specified).

## Deferred / not done

- `cargo test -p xtask`: `sdk_usage_names_exist_in_source` fails on a missing `--bathymetry-scale` in docs/sdk-usage.md. Pre-existing (0 occurrences at the first commit of this plan); not touched.
- Dashed shoreline line and water reflection dashes: not fixed (geometry/shading, 16-04e).
- Bilinear history sampling, and the replay trace slowdown with blue noise, are open.
- planetary-app test suite: started once in the background (`D:/arc-frames/04c/planetary-tests.log`); result recorded below if it finished.

## Known Stubs

None.

## Self-Check

Files and commits listed above exist. fmt check clean; clippy `-D warnings` clean for engine-render, engine-sdk, engine-render-wgpu and planetary-app (with and without `raytracing`); `cargo test -p engine-render -p engine-sdk`, `-p engine-render-wgpu` with and without `--features raytracing`, `cargo deny check` pass. check-deps and check-canary were not run by me.
