---
phase: quick-261205-clm
plan: 01
status: complete
subsystem: engine-render, engine-render-wgpu (ray tracing), planetary-app (F1 menu, settings file)
tags: [ray-tracing, performance, shadows, settings]
requires: [261205-bic]
provides: [RayTracingSettings::apply_token, shadow_rays token, shadow_half, shadow_km]
key-files:
  created:
    - .planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md
  modified:
    - crates/engine-render/src/post.rs
    - crates/engine-render-wgpu/src/post.rs
    - crates/engine-render-wgpu/src/rt/trace.rs
    - crates/engine-render-wgpu/src/shaders/rt.wgsl
    - crates/engine-render-wgpu/tests/rt_gpu.rs
    - extensions/planetary/planetary-app/src/user_settings.rs
    - extensions/planetary/planetary-app/src/settings_menu.rs
    - docs/sdk-usage.md
    - docs/limitations.md
    - docs/architecture/adr/0029-experimental-ray-tracing.md
decisions:
  - "RT shadows are bound by rays per pixel (1/2/4 rays: 0.64/1.15/2.15 ms median at 1080p); the AS build is 0.10-0.18 ms whatever the effect"
  - "Three opt-in RT shadow tokens ship (shadow_rays=N, shadow_half, shadow_km=<km>); none was dropped by the 0.2 ms / 10 % rule"
  - "RayTracingSettings::apply_token is the single RT token parser for the CLI, the settings file and the F1 menu"
  - "The shadow_half texture is rgba32float (rgba16float saturates at 65504 m) and its depth sigma is 0.5 % of the distance"
metrics:
  completed: 2026-12-05
---

# Quick 261205-clm: RT shadow cost options Summary

There are three opt-in RT shadow cost tokens: `shadow_rays=<1..16>`, `shadow_half` (a half-resolution trace with a depth- and normal-aware upsample) and `shadow_km=<km>` (a camera-distance cap). One engine-render parser handles them for `--rt`, the settings file and the F1 menu. The default output is unchanged byte for byte.

## Commits

| Commit | What |
|--------|------|
| 475a34d | docs: Task 1 cost measurement (MEASURE.md) |
| 19fc5ae | test: failing tests for the token parser and the GPU cap/ray tests (RED; does not compile on its own) |
| 95339c4 | feat: `apply_token`, `shadow_km`, `shadow_rays`, the `shadow_half` field, uniform r2.y/z, the shader cap |
| c551609 | test: failing GPU test for the half-resolution path (RED) |
| 4926184 | feat: `cs_shadow_half` and the upsample, trace.rs second pipeline. Also carries a `cargo fmt` fix of the Task 2 test |
| af2745a | docs: Task 4 measurements and verdicts |
| 37ff4b4 | feat: F1 rows, settings-file tokens through `apply_token`, `rt_token` emits the new tokens; docs |
| 354f86a | fix: `shadow_half` distance channel in f32, depth sigma 0.5 %, test requires interpolated columns |
| c29e795 | docs: `shadow_half` re-measured; default-cost check against the Task 1 binary |

## Per-pass split

Measured at 1920x1080 on the four review poses. Pose numbers are the GPU minimum over 15 frames.

- **AS build:** 0.10 to 0.18 ms for every effect.
- **Shadow trace:** 1.46 to 5.11 ms (median 2.15).
- **AO trace:** median 1.60 ms. AO costs about as much as shadows offscreen.
- **Reflections:** 0.08 ms, or 0.84 ms at the coast pose.
- **Denoise:** 0.4 to 0.5 ms.
- **Replay (vsync-locked):** `shadows` 0.67 ms and `all` 1.47 ms of trace.
- **Rays per pixel:** 1, 2 and 4 rays give 0.64, 1.15 and 2.15 ms, so the inference is confirmed.
- **Resolution:** 540p gives 0.93 ms.
- **16-04c's "4x slower with denoise":** this is a tail effect (p99 2.2 vs 1.0 ms), not the mean (0.68 vs 0.67 ms).

## Shipped options

Pose savings are on the median trace+denoise. Every replay run below was vsync-locked, with frame_ms mean between 16.67 and 16.72.

| option | poses: median ms (saving) | replay gpu_rt_ms B vs A (A spread) | image cost (viewed) |
|--------|---------------------------|------------------------------------|---------------------|
| `shadow_rays=2` | 1.151 (-1.07 ms, 48 %) | 0.443 vs 0.749 (-41 %, spread 0.023) | penumbra has two levels; isolated edge pixels, not visible at 1:1 |
| `shadow_rays=1` | 0.639 (-1.58 ms, 71 %) | not replayed (pose only) | hard, slightly stair-stepped edges, no penumbra |
| `shadow_half` (fixed build) | 0.782 (-1.36 ms, 64 %) | 0.356 vs 0.720 (-51 %, spread 0.012) | edges about a pixel softer, small speckles softened, no shift or halo in stills |
| `shadow_half,shadow_rays=2` | 0.459 (-1.68 ms, 79 %) | not replayed | as `shadow_half` |
| `shadow_km=100` | 1.624 (-0.59 ms, 27 %) | 0.545 / 0.557 vs 0.649 / 0.742 (-16 % / -25 %, spreads 0.17 / 0.12) | far valley and lee shadows vanish; no seam line seen; all shadows go at 900 km altitude |
| `shadow_km=30`, `=10` | 0.423, 0.075 (81 %, 97 %) | not replayed | middle-distance ranges lose their shadows and look flat |

- **Pixel diffs:** the per-pose counts against `base_shadows`, and as a share of the RT-affected pixels, are in MEASURE.md.
- **Sahara frame 1500:** every option stays at or below the base 8 px over 10 against raster. With the fixed `shadow_half` it is 3 px. Every option has 0 px over 40.
- **No-token identity:** `shadows`, `all` and raster on the poses and on Sahara are byte-identical to Task 1. I checked this on 4926184 and again on 354f86a.
- **Default cost:** the replay `shadows` legs on the day of Task 4 ran 0.56 to 0.83 ms, against 0.67 ms in Task 1. I ran the Task 1 binary (1b238db, built in a D: worktree) back to back with the new one:
  - old: 0.684 and 0.771 ms
  - new: 0.712 and 0.695 ms

  The difference is machine state, not a regression.
- **`shadow_km` caveat:** it ships because the drop rule is judged on the poses. Its replay saving (0.10 to 0.19 ms) is close to the A spread and below 0.2 ms.

## Dropped options

None. Every built option saves more than 0.2 ms and 10 % on the poses, and more than the pose spread (0.13 ms worst). C4 (skip sub-pixel far shadows) needs caster heights, which are planet data, so it was folded into the generic distance cap.

## F1 menu and settings file

- **New rows:** `RT shadow resolution` (full/half), `RT shadow rays` (4/2/1) and `RT shadow distance` (unlimited/100/30/10 km).
- **Greying:** the rows grey out with `needs ARC_RT=1`, with `needs post`, or with `needs RT shadows`.
- **Settings file:** `rt_tokens_valid` now delegates to `RayTracingSettings::apply_token`, so there is no duplicated parsing.
- **Writing the file:** `rt_token` writes `shadow_half`, `shadow_rays=N` (when not 4) and `shadow_km=<km>`. The round-trip test asserts that each emitted string validates and re-parses to the same settings.
- **Menu render:** I viewed the offscreen menu PNG (`D:/arc-frames/clm/menu/settings_menu_post.png`). The three rows are visible and greyed, and the window is not clipped (it scrolls).
- **Limitation:** a file value that is not in the menu list (e.g. `shadow_rays=8` or `shadow_km=50`) shows as "4" or "unlimited" in the menu. The setting itself is kept until a row is edited.

## Gates (HEAD c29e795, all green)

- fmt
- clippy, without and with `planetary-app/raytracing`
- `cargo test -p engine-render -p engine-sdk`
- `cargo test -p engine-render-wgpu`, with and without `raytracing` (rt_gpu 5/5 on the Arc B580, Vulkan)
- `cargo test -p planetary-app --lib`, with and without `debug-overlay`
- `cargo test -p xtask --locked`
- check-deps, check-canary, `cargo deny check`

**Planetary-app integration suite:** EXIT=0, all test binaries ok. Log: `D:/arc-frames/clm/planetary-tests.log`.

- The first attempt never ran a test. It failed to link (C: full, LNK1318/LNK1180).
- I deleted `C:/development/gate-target/debug/incremental` (a cache) and ran it once after the `shadow_half` fix.

## Deviations

1. **[Rule 1 - Bug] `shadow_half` block replication.** The half texture was `rgba16float`, as the plan specified it. Distances beyond 65504 m saturated, so the upsample fell back to 2x2 block copies.
   - The advisor review caught it after Task 4. The Task 3 GPU test missed it because its strip edge lies on a block boundary.
   - **Fix:** `rgba32float`, plus a test that requires interpolated odd columns.
   - With working weights, the plan's depth sigma (2 % of the distance) bled 12 luma across the 300 km depth edge, against a limit of 8. Sigma is now 0.5 %, per the plan's "fix the weights" rule.
   - All `shadow_half` evidence was re-taken (Task 4b in MEASURE.md). Commit 354f86a.
2. **RED commits.** 19fc5ae does not compile on its own, because its tests reference fields that do not exist yet (TDD RED).
3. **fmt fix in the Task 3 commit.** `cargo fmt` reformatted a Task 2 test line, and that change landed in the Task 3 commit (4926184).
4. **`python -I`.** numpy and PIL live in user-site. The scratch script appends `site.getusersitepackages()` and otherwise runs isolated.
5. **Extra replay runs.**
   - I re-ran the km100 triple once (its first A spread was 0.17 ms).
   - I discarded the first fixed-half triple: foreign cargo/rustc were running and its A spread was 0.24 ms.
   - I built an extra worktree at 1b238db on D: (since removed) for the default-cost check.
6. **No fade band on the distance cap.** In the viewed crops there is no straight seam at the cap distance. A shadow crossing the cap just ends early, so per measure-first no fade was added.

## Wait fallbacks

- **Task 1:** the bic test run finished after 483 s. Then the machine was idle (no fallback).
- **Task 4:**
  - A short foreign cargo/planetary_flight run was seen at 10:01. It had exited before the batch started.
  - During Task 4b, foreign cargo/rustc appeared intermittently. The affected timing run was discarded and re-run idle (deviation 5).
- **Task 5:** the bic SUMMARY existed (1b238db) and no cargo was running. No fallback.

## Not verified

- **`shadow_half` and `shadow_rays` under camera motion** in a window: is there temporal shimmer of the half-resolution edges, or of the `frame & 3` offset under denoise? Only stills and replay timings were taken.
- **The real F1 menu in a window** on an RT device: only the offscreen PNG (no RT device) and unit tests.
- **Moon share of the rays:** whether the moon was up at each pose is not reported by the harness.
- **`shadow_rays=1` and the km 10/30 settings** were not replayed; pose numbers only.
- **AS build tail:** the replay p99 of gpu_as_build_ms (about 0.5 to 1.6 ms) is unchanged by these options and was not investigated.
- **16-04c denoise tail:** the p99 rise with denoise is reported but not explained.

## Self-Check: PASSED

The created and modified files exist, and all nine commits listed above are in `git log` (checked below).
