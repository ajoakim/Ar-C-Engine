# 261205-clm: RT shadow cost measurement

## Task 1 baseline (no code changes)

**HEAD:** 1b238db (`docs(261205-bic): summary and state row`), release build of that tree.
**Output:** `D:/arc-frames/clm/t1/` (PNGs, logs, CSVs, `progress.txt` with a process snapshot before every run).

### Machine state

- Wait: the 261205-bic planetary-app test run was still going at 09:17. The bounded poll saw no
  cargo, rustc or gate-target process after 483 s (09:25). No fallback was needed. bic then
  committed its SUMMARY (1b238db).
- Before each of the 19 timed runs the snapshot shows no foreign cargo, rustc or gate-target
  process.
- Desktop apps open during the runs (window titles): Firefox (Proxmox tab), Steam (webhelper),
  Windows Settings, Windows Terminal, the Warp terminal hosting the agent session. None of them was doing
  GPU work that I know of.
- Free space before the runs: C: 4.9 GB, D: 39 GB. Nothing was deleted.
- Python deviation: `python -I` hides user-site, where numpy and PIL live. The scratch script
  appends `site.getusersitepackages()` to `sys.path` and otherwise runs isolated.

### Noise floor (A)

`base_shadows` and `base_shadows_rep` are byte-identical on all four poses. A third run with the
same config (`spp4`, `ARC_ORBIT_RT_SAMPLES=4,8`) is byte-identical too. **Noise floor: 0 px.**

Timing spread over the three identical runs, per pose (max - min of gpu rt_ms): himalaya 0.004,
andes 0.032, terminator 0.008, coast 0.012 ms. The spread of the four-pose median is 0.006 ms.

Sahara flight.path frame 1500 at 1280x720, pixels differing from raster in any channel:

| run | > 10 | > 40 |
|-----|------|------|
| sahara_shadows | 8 | 0 |
| sahara_all | 8 | 0 |

This matches the 8 px that 16-04d measured.

### Per-effect split (B): 1920x1080, offscreen, min over 15 frames, no vsync

gpu ms per pose: as_build / rt (trace) / denoise.

| mode | himalaya_lowsun | coast_norway_150m | andes_lowsun | terminator_himalaya | median rt |
|------|-----------------|-------------------|--------------|---------------------|-----------|
| shadows | 0.159 / 1.457 / 0 | 0.170 / 1.833 / 0 | 0.119 / 5.107 / 0 | 0.101 / 2.460 / 0 | 2.147 |
| ao | 0.160 / 1.458 / 0 | 0.169 / 2.905 / 0 | 0.120 / 1.487 / 0 | 0.101 / 1.705 / 0 | 1.596 |
| reflections | 0.179 / 0.077 / 0 | 0.172 / 0.843 / 0 | 0.120 / 0.070 / 0 | 0.103 / 0.081 / 0 | 0.079 |
| all | 0.163 / 3.137 / 0 | 0.170 / 6.309 / 0 | 0.121 / 6.980 / 0 | 0.101 / 4.124 / 0 | 5.216 |

- The AS build is 0.10 to 0.18 ms whatever the effect, and the trace dominates.
- **Moon:** the harness does not report whether the moon is up (RtStats has no moon field and the
  log prints no moon state). The pose suns are `local:6,70`, `local:14,200`, `local:7,5` and
  `subsolar:10,-5`. The moon's `samples/2` share cannot be split out from these numbers.
- **"Only shadows cost" is only partly true offscreen.** AO costs about as much as shadows per pose
  (median 1.60 vs 2.15 ms) and is the larger one at the coast pose. Reflections are cheap except
  where there is water (coast 0.84 ms). The user's observation is about the replay, where
  `shadows` alone costs 0.67 ms of trace and `all` 1.47 ms (F below).

### Rays per pixel (C): shadows, `ARC_ORBIT_RT_SAMPLES=n,8`

| sun rays (moon rays) | himalaya | coast | andes | terminator | median rt | vs 4 |
|----------------------|----------|-------|-------|------------|-----------|------|
| 1 (1) | 0.437 | 0.546 | 1.402 | 0.730 | 0.638 | 0.30 |
| 2 (1) | 0.787 | 0.982 | 2.655 | 1.317 | 1.149 | 0.54 |
| 4 (2) | 1.457 | 1.845 | 5.075 | 2.456 | 2.151 | 1.00 |

**The inference holds: scaling is near-linear.** Going from 1 to 2 to 4 rays roughly doubles rt_ms
at each step, with a small fixed part (about 0.1 ms, from the 1-ray intercept). The trace is bound by
rays per pixel.

### Resolution (D): shadows at 960x540

Median rt 0.928 ms (himalaya 1.032, coast 0.704, andes 1.268, terminator 0.824) against 2.147 ms
at 1080p. The ratio (0.43, not 0.25) shows a per-pixel fixed cost plus the traversal of
distant geometry that does not shrink with pixel count.

- Projected C1 saving: 2.147 - 0.928 - 0.1 (upsample) = **1.12 ms (52 %)**.
- The half pass reads full-resolution depth and g-buffer for its source pixels, so the real figure
  will be somewhat lower.

### Denoise (E)

| mode | median rt | median denoise | median rt + denoise | vs shadows |
|------|-----------|----------------|---------------------|------------|
| shadows | 2.147 | 0 | 2.147 | - |
| shadows,denoise | 2.163 | 0.44 | 2.646 | +0.50 ms |
| shadows,denoise, 1 ray | 0.681 | 0.47 | 1.188 | -0.96 ms |

The denoiser costs about 0.4 to 0.5 ms at 1080p. One ray plus denoise is still about 1 ms cheaper than four rays.

### Windowed replay (F): flight.path, `--present-mode fifo`, `ARC_RT=1`, back to back

mean / p99 / max, first 10 frames skipped.

| run | frames | frame_ms | gpu_rt_ms | gpu_as_build_ms | gpu_denoise_ms | gpu_total_ms |
|-----|--------|----------|-----------|-----------------|----------------|--------------|
| A1 `shadows` | 6127 | 16.670 / 22.30 / 26.12 | 0.671 / 0.979 / 1.089 | 0.237 / 1.153 / 2.139 | 0 | 3.296 / 4.100 / 4.708 |
| B `shadows,denoise` | 6287 | 16.669 / 24.07 / 33.87 | 0.681 / 2.171 / 3.015 | 0.209 / 0.516 / 2.314 | 0.295 / 1.683 / 3.470 | 3.179 / 4.838 / 6.777 |
| A2 `shadows` | 6287 | 16.670 / 22.61 / 28.53 | 0.664 / 1.028 / 1.090 | 0.240 / 1.134 / 2.250 | 0 | 3.266 / 4.195 / 4.607 |
| `all` | 6287 | 16.670 / 22.30 / 30.50 | 1.474 / 2.197 / 2.454 | 0.201 / 0.906 / 2.347 | 0 | 2.798 / 3.488 / 3.860 |

- All four runs are vsync-locked (frame_ms mean 16.67 +- 0.1).
- **Spread between the two A runs:** gpu_rt_ms mean 0.007 ms, p99 0.05 ms.
- **16-04c's "trace 4x slower with denoise":** the mean is not reproduced (0.681 vs 0.67 ms). The
  tail is real: p99 2.17 vs about 1.0 ms and max 3.0 vs 1.09 ms. That makes it a tail effect,
  not a 4x mean. A likely cause is the denoiser's temporal history change interacting with the trace
  on some frames. I did not investigate further.
- The replay costs much less than the poses: the shadows trace is 0.67 ms at the window size
  against 2.15 ms on the 1080p poses. The 10 % share of the replay trace is 0.067 ms, so in
  the replay the 0.2 ms floor of the rule is what binds.

### C2 / C4 reading (G)

`cs_trace` already skips the following, and in each case vis stays 1.0:

- sky pixels (`depth > 0.0` fails)
- non-lit g-buffer (`g.w <= 0.5`)
- sun rays when `dot(n, sun) <= 0`
- moon rays when the moon is down (`m0.w <= 0`) or `dot(n, md) <= 0`

Night-side terrain has N.L <= 0 except near the terminator, where the rays are needed. The only new
C2 part is a per-pixel distance cap. C4 needs caster height (planet data), so in core it reduces
to the same cap and is folded into C2.

### Gate baseline (H), HEAD 1b238db

`cargo test -p xtask --locked`, `cargo test -p engine-render-wgpu --features raytracing` and
`cargo test -p engine-render-wgpu` all pass, with no failures. Logs are `D:/arc-frames/clm/t1/gate_*.log`.

### Drop rule

An option ships only if both hold:

- Its net saving on the four poses at 1080p is **>= 0.2 ms OR >= 10 % of gpu_rt_ms**. Net saving
  is the median over poses of (rt_ms + denoise_ms + any new pass) against `base_shadows`.
- The saving is **larger than the run-to-run spread**: 0.032 ms worst per-pose pose spread, 0.007 ms
  replay A-spread.

Every shipped option must also keep Sahara frame 1500 at no more than 8 px over 10 against raster
(noise floor 0).

### Decisions

- **C1 (shadow_half): BUILD.** The 540p bound projects 1.12 ms (52 %) net, far above 0.2 ms.
- **C2 (shadow_km distance cap): BUILD.** It is always built. Its saving is pose-dependent and can only be
  judged after implementation (Task 4).
- **C3 (shadow_rays): BUILD.** 1 ray saves 1.51 ms (70 %) and 2 rays save 1.00 ms (46 %) of median
  rt. With denoise, 1 ray still nets -0.96 ms.
- **C4: folded into C2** (see G).

Viewed images, `D:/arc-frames/clm/t1/crops_spp1/` (base | 1 ray | amplified diff):

- **Andes:** with one ray the soft penumbra gradient at shadow edges is gone. Edges become hard and
  slightly more stair-stepped. 1772 px differ by more than 8 (3 % of the RT-affected pixels).
- **Terminator:** a few bright peaks near the terminator band get blockier edges. 178 px differ.
- **Coast:** 39 px, invisible.
