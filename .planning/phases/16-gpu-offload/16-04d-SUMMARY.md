---
phase: 16-gpu-offload
plan: 04d
subsystem: render-rt-casters
tags: [ray-tracing, shadow-casters, culling, rt-only-draws]
requires: [16-04a]
provides:
  - "RenderItem::with_rt_only, RenderScene::rt_only, FramePacket::rt_only_draws (generic, planet-agnostic)"
  - "planetary-core lod::caster (caster_frustum, caster_reach_m), TerrainSystem::set_raster_frustum"
  - "AppSettings::rt_casters, --rt-casters, ARC_ORBIT_RT_CASTERS, ARC_REPLAY_CASTERS"
  - "ray bias distance term 1e-4 (removes false hard-edged RT shadows on flat terrain)"
affects: [16-04e]
key-files:
  created:
    - extensions/planetary/planetary-core/src/lod/caster.rs
  modified:
    - crates/engine-render/src/{scene.rs,graph.rs,backend.rs,resources.rs}
    - crates/engine-render-wgpu/src/{backend.rs,shaders/rt.wgsl}
    - extensions/planetary/planetary-terrain/src/system.rs
    - extensions/planetary/planetary-app/{src/lib.rs,examples/planetary_flight.rs,tests/orbit_review.rs,tests/replay_dump.rs}
    - docs/architecture/adr/0029-experimental-ray-tracing.md
    - docs/sdk-usage.md
requirements-completed: [G-04]
completed: 2026-12-05
---

# Phase 16 Plan 04d: Caster-aware RT selection Summary

With `--rt ... --rt-casters` the planetary app keeps frustum culling on, relaxes the selection frustum along the sun and moon directions, and submits off-screen cells whose shadow can reach the view to the acceleration structure only (a generic RT-only draw list in the packet). It works and cuts raster draws and TLAS instances, but in the review poses off-screen casters change essentially no pixel (see Findings), and a separate fix to the ray bias removed the false hard-edged shadows reported on the Sahara frame.

## Commits

- 969ada7 feat: generic RT-only draw list (core, backend, GPU test)
- 0b08a52 feat: caster frustum (planetary-core) and RT-only partition in the terrain system
- e6a4ffe feat: `--rt-casters`, orbit_review / replay_dump switches, ADR-0029 addendum
- c9ef8f2 fix: ray bias distance term 1e-5 to 1e-4 (Sahara streaks, not in the plan)

## What was built

- Core carries only a bool and a list: `RenderItem::with_rt_only()`, `RenderScene::rt_only`, `FramePacket::rt_only_draws`; `validate_packet` checks them like pass draws (own cap `MAX_DRAWS_PER_FRAME`); the wgpu backend chains them into the TLAS draw collection (same `casts` filter), the raster loop never sees them; with RT off they are ignored. All `FramePacket` literals got `..Default::default()`.
- `caster_frustum(planes, to_lights, reach)`: `d' = d + reach * max(0, -(n . L))` per light; `caster_reach_m(relief, elevation) = relief / tan(max(elevation, 2 deg))` clamped 2 to 300 km. The app uses the lowest sun elevation visible from the camera (sub-camera elevation minus horizon angle), lights below the horizon of the whole view dropped, moon included when up.
- `TerrainSystem::set_raster_frustum(Some(strict))`: selection uses the relaxed planes, the draw loop keeps the strict horizon and frustum test; leaves failing it but passing the caster planes (no horizon test) are pushed `.with_rt_only()`. Report fields `rt_only_items`, `rt_only_dropped` (cap hit; no logging facility in that crate, so it is a counter, not a log line). `draw_items` now counts raster items only. GPU cull is disabled while a raster frustum is set.
- Flags: `--rt-casters`, `ARC_ORBIT_RT_CASTERS=1` (orbit_review prints `raster draws N rt-only M`), `ARC_REPLAY_CASTERS=1` (replay_dump). Default off. ADR-0029 addendum written (no GPU-driven TLAS in wgpu 30, CPU selection, generic contract, recommendation only).

## Results

### Tests
- Brute force (`lod::caster`, 200 seeded frusta, eyes 50 m to 2000 km up, random sun and moon, reach 1 to 300 km): 16000 caster checks, 0 misses. False keep: random points within 400 km of the eye lie in the strict frustum 9.8 percent of the time, in the caster frustum 30.7 percent (the relaxation is loose, as documented).
- GPU test `an_rt_only_plate_shadows_but_is_never_rasterised` (Arc B580): RT-only plate darkens the strip (77.9 vs 147.8 without), is not drawn (pixel under it 81.9 vs 137.2 when drawn), RT off equals the sphere alone.
- Terrain test: with a raster frustum set, `draw_items + culled + rt_only + dropped == drawn_leaves`, RT-only items occur.
- Raster goldens untouched; engine-render, engine-sdk, planetary-core, planetary-terrain, engine-render-wgpu (with and without `raytracing`) pass.

### RT review set, 1920x1080, clouds off, `ARC_RT_BLAS_PER_FRAME=0` (all BLASes built), steady state

Clouds off and the BLAS cap off because both made the three variants differ for unrelated reasons (cloud time depends on the frame count each variant needs to settle; the default 04b cap leaves pending BLASes). Raster / RT-only are the final-frame draw counts, `inst` the TLAS instances, `gpu_rt` the min of 15 frames (ms). Baseline = culling off (current code); cull = culling on, no casters; casters = `--rt-casters`.

| pose | base raster / inst / tris / gpu_rt | cull raster / inst | casters raster + rt-only / inst / tris / gpu_rt |
|---|---|---|---|
| orbit_disc_africa | 589 / 589 / 1.46M / 1.82 | 589 / 589 | 589 + 96 / 685 / 1.60M / 1.83 |
| bahamas_oblique | 758 / 758 / 1.98M / 1.65 | 175 / 175 | 175 + 40 / 215 / 0.55M / 1.63 |
| coast_bahamas | 762 / 762 / 1.56M / 6.01 | 519 / 519 | 519 + 75 / 594 / 1.48M / 6.52 |
| rt_himalaya_lowsun | 772 / 772 / 1.68M / 3.13 | 590 / 590 | 542 + 103 / 645 / 1.53M / 3.32 |
| rt_alps_lowsun | 765 / 765 / 1.80M / 5.14 | 456 / 456 | 398 + 245 / 643 / 1.63M / 4.78 |
| rt_andes_lowsun | 763 / 763 / 1.86M / 6.99 | 422 / 422 | 416 + 160 / 576 / 1.53M / 6.57 |
| rt_fjord_8km | 752 / 752 / 1.70M / 5.27 | 549 / 549 | 296 + 437 / 733 / 1.76M / 5.73 |
| rt_terminator_himalaya | 593 / 593 / 1.58M / 4.13 | 241 / 241 | 241 + 67 / 308 / 0.79M / 4.11 |
| rt_coast_norway_150m | 768 / 768 / 1.59M / 6.32 | 614 / 614 | 542 + 161 / 703 / 1.56M / 6.85 |

Raster draws fall in 8 of 9 poses (same in the orbit disc: everything is in view); TLAS instances fall in 8 of 9 (disc: 685 vs 589, because the caster path skips the horizon test and adds 96 cells behind the horizon that the baseline culls). gpu_rt does not improve on this hardware (differences within run noise, 16-04a measured up to 2x between identical runs); the saving is in raster draws and instances, not RT time. Triangles drop up to 70 percent (bahamas_oblique, terminator). Instances in `rt_fjord_8km` are near the baseline (733 vs 752) because most of its cells are casters.

### Image comparison (pixels differing more than 8/255 from the culling-off baseline)

| pose | cull | casters |
|---|---|---|
| bahamas_oblique, coast_bahamas, orbit_disc, terminator | at most 0.03% | at most 0.03% |
| himalaya | 0.64% | 0.61% |
| alps | 1.62% | 1.44% |
| norway | 0.48% | 0.24% |
| fjord | 7.00% | 1.93% |
| andes | 5.83% | 5.48% |

The 99.5 percent tolerance is NOT met in alps, andes, fjord (and himalaya at 99.39 percent). I looked at all four (`D:/arc-frames/04d/nc_crop_*.png`): the baseline (culling off) renders smoother colour and snow detail because the 900-leaf budget is spent on cells behind and beside the camera, while culling and casters give the view more detail; the culling-only image shows the same difference to the baseline. In the fjord the caster image sits closer to the baseline than the culling-only one because the relaxed selection frustum takes budget again. I.e. the residual is the LOD budget, not missing shadows.

Controlled test of the shadows themselves: same selection and pose with the RT-only items dropped from the TLAS (temporary local patch, reverted): himalaya, alps, andes 0.000 percent of pixels differ, norway 0.016, fjord 0.018. Off-screen ridges do not visibly shadow anything in this review set (low reach of visible relief, poses looking toward the sun side). So I could NOT confirm "off-screen ridge shadows exist in casters and are missing in cull" from these images; the evidence that the mechanism works is the GPU test (RT-only caster shadows the sphere), the brute-force test and the instance counts. A pose looking away from a low sun over a ridge behind the camera would show it; none exists in the set and I did not add one.

### flight.path replay (6287 frames, windowed, fifo, ARC_RT=1, `--rt all`, first 10 skipped; one run each)

| | base (culling off) | base repeat | `--rt-casters` |
|---|---|---|---|
| frame_ms mean | 25.7 | 26.3 | 16.67 (vsync) |
| prepare_ms mean | 4.32 | 4.54 | 1.89 |
| prep_select_ms | 2.43 | 2.56 | 0.88 |
| prep_closure_ms (caster sweep sits in selection) | 0.012 | | 0.125 |
| draw_items (raster) / leaves | 735 / 891 | | 233 / 497 |
| gpu_rt_ms mean / p99 | 8.67 / 15.5 | 9.00 / 16.2 | 1.25 / 2.73 |
| gpu_as_build_ms | 0.51 | 0.30 | 0.15 |
| gpu_total_ms mean | 14.8 | 15.2 | 2.31 |

CPU cost of the sweep: none visible; selection is cheaper than the culling-off baseline because far fewer nodes are visited (786 vs 1627). Important side finding: the culling-off baseline in this replay costs gpu_rt 8.7 to 9.0 ms, against 1.36 ms in 16-04a's replay (`replay_rt_04a.csv`). `replay_rt_04b_capped.csv` and `_uncapped.csv` already read 9.5, so the change came in with 16-04b (not with this plan: the cap was not the cause either); I did not investigate. With casters the replay is back at 1.25 ms because the TLAS holds fewer instances in view-dependent terrain; that is a comparison against a regressed baseline, not a speed-up over 04a.

## Sahara blotches (user-reported, frame 1500 of flight.path, 1280x720, pack gebco-l6s, `--rt shadows`)

Pixels differing from the raster frame by more than 10 in any channel (more than 40 in brackets):

| variant | differing |
|---|---|
| shadows, casters off (culling off) | 1555 (404), reproduces 16-04c exactly |
| shadows, `--rt-casters` | 2338 (503): casters make it WORSE (+50 percent; more casters, more false shadows) |
| `ARC_RT_BIAS=10` (ray bias x10), casters on | 11 (0) |
| `ARC_RT_BIAS=100` | 0 |
| distance term 1e-5 to 1e-4 (committed), casters off | 8 (0) |
| same, casters on | 14 (0) |

Cause: ray bias, not the terminator. The BLAS holds the blend-0 mesh whose faceting error grows with distance (screen-space-error LOD), and the bias grew by only `1e-5 * dist` (about 0.1 m at 10 km), so shadow rays from far flat ground hit neighbouring facets and make the hard-edged dark-blue dashes; they appear and vanish as streaming swaps LOD levels. I first tried a terminator/grazing-angle scaling (bias x up to 10 when `dot(n, sun) < 0.3`): zero change in the pixel counts, so it is not the grazing angle; reverted. Changing the distance coefficient to `1e-4` is a one-token shader change, kept. Effect on the poses (clouds off, casters): terminator himalaya 2.9 percent and andes 3.8 percent of pixels change, viewed side by side (`D:/arc-frames/04d/bias_*.png`): the old image has hundreds of hard-edged blue blotches on gentle terrain, the new one only the soft relief shadows; this is also what the 16-04c "blocky shadow edges" finding looked like. AO and water-mirror ray tmin use the same bias, other poses change by 0.1 percent or less (alps 1.1). Caveat: genuine small-scale shadows on far terrain below a few metres are suppressed (sub-pixel at those distances).

## Deviations from Plan

1. **[Rule 3] Comparison conditions.** The plan compares against `target/rt-baseline/rt/` and `rt-cull/`; those predate 16-04b/04c and the default BLAS cap, so I re-rendered all three variants on the current code, with `ARC_ORBIT_CLOUDS=0` and `ARC_RT_BLAS_PER_FRAME=0` (see above). Output is in `D:/arc-frames/04d/` (C: space), not `target/rt-baseline/after-04d/`.
2. **[Rule 1] Ray bias** (commit c9ef8f2), from the coordinator's Sahara request, not in the plan.
3. **Terrain report** has a counter `rt_only_dropped` instead of a log line (no logging in planetary-terrain).
4. **`rt_casters` only active with `ray_tracing.shadows`**: casters are meaningless without shadow rays.
5. Lookahead view (`predicted_view`) still uses the strict planes (streaming only).

## Deferred / not done

- `xtask sdk_usage_names_exist_in_source` fails on missing `--bathymetry-scale` in docs/sdk-usage.md: pre-existing (also noted in 16-04c), not touched.
- `engine-render-wgpu` test `denoise_gpu::a_moving_camera_leaves_no_ghost_trail` (16-04c) fails when the crate is built WITHOUT the `raytracing` feature (0 vs 0, it does not skip); passes with the feature. Not touched.
- No pose in the set demonstrates off-screen shadows (see above). Making `rt_casters` the default is a recommendation only: instance and raster savings are real, image effect in the set is zero, and the relaxed frustum takes selection budget (fjord).
- planetary-app test suite: UNFINISHED when this plan closed. Started once in the background (`D:/arc-frames/04d/planetary-tests.log`); lib tests (77) and `app_headless` (16) passed, `appearance_handover` and later binaries were still running (20+ minute binaries). Not re-run.

## Known Stubs

None.

## Self-Check

Commits 969ada7, 0b08a52, e6a4ffe, c9ef8f2 exist; `caster.rs`, this file and the ADR addendum exist. fmt check clean; clippy `-D warnings` workspace-wide with and without `planetary-app/raytracing` clean; engine-render, engine-sdk, planetary-core, planetary-terrain, engine-render-wgpu (both feature sets, incl. rt_gpu) pass; `cargo deny check`, check-deps, check-canary OK; xtask has the one pre-existing failure above.
